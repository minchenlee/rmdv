//! Async document, workspace, and image loading with size limits.

use super::*;

pub(super) async fn load_file(p: PathBuf) -> Result<(PathBuf, String), String> {
    let p = canonicalize_existing_path(p);
    #[cfg(feature = "pdf")]
    if p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    {
        let path = p.clone();
        // PDFium is sync + holds a process-global lock; run off the async runtime.
        let md = tokio::task::spawn_blocking(move || crate::pdf::pdf_to_markdown(&path))
            .await
            .map_err(|e| e.to_string())??;
        return Ok((p, md));
    }
    if is_image_path(Some(&p)) {
        // The picture itself is read into the image cache.
        tokio::fs::metadata(&p).await.map_err(|e| e.to_string())?;
        let document = crate::formats::image_document(&p);
        return Ok((p, document));
    }
    let bytes = read_document_bytes(&p).await?;
    if is_csv_path(Some(&p)) {
        let path = p.clone();
        let text = document_text(&path, bytes);
        let md = tokio::task::spawn_blocking(move || csv_document(&path, &text))
            .await
            .map_err(|e| e.to_string())?;
        return Ok((p, md));
    }
    let mut text = document_text(&p, bytes);
    if is_html_path(Some(&p)) {
        text = crate::compat::page_lines(text);
    }
    Ok((p, text))
}

/// A CSV file (a Notion database export) as a Markdown table. First-column
/// values link to the row's page when the folder beside the CSV, named like
/// it, holds a Markdown file of that name (Notion ids ignored). Blocking.
pub(super) fn csv_document(path: &Path, text: &str) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let base = stem.strip_suffix("_all").unwrap_or(&stem).to_string();
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut pages: std::collections::HashMap<String, String> = Default::default();
    for dir_name in [
        base.clone(),
        crate::compat::strip_notion_id(&base).to_string(),
    ] {
        let Ok(entries) = std::fs::read_dir(parent.join(&dir_name)) else {
            continue;
        };
        for entry in entries.flatten().take(10_000) {
            let p = entry.path();
            let is_md = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"));
            let Some(file_stem) = p.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            if is_md {
                let key = crate::compat::strip_notion_id(&file_stem).to_string();
                let name = entry.file_name().to_string_lossy().into_owned();
                pages
                    .entry(key)
                    .or_insert_with(|| format!("{dir_name}/{name}"));
            }
        }
        if !pages.is_empty() {
            break;
        }
    }
    let title = crate::compat::strip_notion_id(&base).to_string();
    crate::compat::csv_to_markdown(&title, text, &|v| pages.get(v).cloned())
}

/// Largest document the main viewer will read. Files past this are refused
/// before reading instead of being pulled whole into memory.
pub(super) const MAX_DOCUMENT_BYTES: u64 = 64 * 1024 * 1024;

pub(super) async fn read_document_bytes(p: &Path) -> Result<Vec<u8>, String> {
    use tokio::io::AsyncReadExt;

    let file = tokio::fs::File::open(p).await.map_err(|e| e.to_string())?;
    let len = file.metadata().await.map_err(|e| e.to_string())?.len();
    if len > MAX_DOCUMENT_BYTES {
        return Err(too_large_message(len));
    }
    // The size can change between the check and the read; never read past
    // the cap either way.
    let mut bytes = Vec::with_capacity(len as usize);
    file.take(MAX_DOCUMENT_BYTES + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
        return Err(too_large_message(bytes.len() as u64));
    }
    Ok(bytes)
}

pub(super) fn too_large_message(len: u64) -> String {
    format!(
        "File is too large to open ({} MB; the limit is {} MB)",
        len / (1024 * 1024),
        MAX_DOCUMENT_BYTES / (1024 * 1024)
    )
}

/// The text of the document at `path`, whose encoding its saves keep once
/// the text is accepted ([`crate::encoding::accept`]).
/// Valid UTF-8 is not copied.
pub(super) fn document_text(path: &Path, bytes: Vec<u8>) -> String {
    crate::encoding::read_document(path, bytes)
}

/// Why a document can be neither edited nor saved: the text on screen is not
/// what its file holds, so writing it back would destroy the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewOnly {
    /// Text extracted from a PDF.
    Pdf,
    /// A CSV file converted to a Markdown table.
    Csv,
    /// A web page: its text without its tags.
    Html,
    /// An image.
    Image,
    /// Source code, shown for reading.
    Code,
    /// Not text in an encoding rmdv knows (a Word document, an image, a
    /// damaged file): encoding what is shown would not give its bytes.
    NotText,
}

impl ViewOnly {
    /// For the document at `path`, loaded as `text`. The read tells whether
    /// the text can be written back, but a later read of a changed file may
    /// have replaced its answer. So for a text with a U+FFFD, which text may
    /// also hold by itself, the file is read again: ask on a worker when the
    /// text is long.
    pub(super) fn of(path: &Path, text: &str) -> Option<Self> {
        if is_pdf_path(Some(path)) {
            Some(Self::Pdf)
        } else if is_csv_path(Some(path)) {
            Some(Self::Csv)
        } else if is_image_path(Some(path)) {
            Some(Self::Image)
        } else if is_html_path(Some(path)) {
            // Its lines may not be the file's (`page_lines`).
            Some(Self::Html)
        } else {
            let unsure = text.contains(char::REPLACEMENT_CHARACTER);
            (!crate::encoding::is_exact(path, text) || unsure && !file_is(path, text))
                .then_some(Self::NotText)
                .or(Self::by_format(path))
        }
    }

    /// Formats that are read and never written, whatever the file holds.
    fn by_format(path: &Path) -> Option<Self> {
        use crate::formats::Format;
        match Format::of(path) {
            Format::Pdf => Some(Self::Pdf),
            Format::Csv => Some(Self::Csv),
            Format::Html => Some(Self::Html),
            Format::Image => Some(Self::Image),
            Format::Code(_) => Some(Self::Code),
            Format::Markdown | Format::Tex | Format::Data(_) | Format::Text => None,
        }
    }

    /// What can be told without the file: `false` when [`Self::of`] is sure
    /// to find `None`.
    pub(super) fn possible(path: &Path, text: &str) -> bool {
        Self::by_format(path).is_some()
            || text.contains(char::REPLACEMENT_CHARACTER)
            || !crate::encoding::is_exact(path, text)
    }

    pub(super) fn reason(self) -> &'static str {
        match self {
            Self::Pdf => "PDFs are view-only",
            Self::Csv => "CSV files are view-only",
            Self::Html => "HTML pages are view-only",
            Self::Image => "Images are view-only",
            Self::Code => "Code files are view-only",
            Self::NotText => "This file isn't plain text rmdv can save, so it's view-only",
        }
    }
}

/// A long document read, checked and parsed on a worker.
pub type PreparedDocument =
    std::sync::Arc<Result<(PathBuf, String, Option<ViewOnly>, crate::prepare::Prepared), String>>;

/// Whether the file at `path` holds `text`, byte for byte, in its encoding. When in doubt it
/// does not, but a file that is gone has nothing left to protect.
fn file_is(path: &Path, text: &str) -> bool {
    use std::io::Read;

    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) => return error.kind() == std::io::ErrorKind::NotFound,
    };
    let expected = crate::encoding::bytes_read(path, text);
    // One byte more than expected tells a longer file.
    let mut bytes = Vec::with_capacity(expected.len() + 1);
    let read = file.take(expected.len() as u64 + 1).read_to_end(&mut bytes);
    read.is_ok() && bytes == expected
}

/// Build the tree and file-finder index together on a blocking worker. The
/// tree-side entry/file budgets guarantee a very large project cannot grow
/// this task without bound.
pub(super) async fn load_workspace_snapshot(
    path: PathBuf,
    show_hidden: bool,
) -> Result<(PathBuf, tree::WorkspaceSnapshot), String> {
    let scan_path = path.clone();
    let snapshot =
        tokio::task::spawn_blocking(move || tree::build_workspace(&scan_path, show_hidden))
            .await
            .map_err(|error| error.to_string())??;
    Ok((path, snapshot))
}

pub(super) async fn load_full_mindmap_folder(
    path: PathBuf,
    show_hidden: bool,
) -> Result<(PathBuf, tree::ExpandedFolderSnapshot), String> {
    let scan_path = path.clone();
    let snapshot =
        tokio::task::spawn_blocking(move || tree::load_expanded_folder(&scan_path, show_hidden))
            .await
            .map_err(|error| error.to_string())??;
    Ok((path, snapshot))
}

/// Remote images larger than this are refused instead of buffered whole.
pub(super) const MAX_REMOTE_IMAGE_BYTES: usize = 25 * 1024 * 1024;

/// Concurrent remote image downloads; a document with many images queues the
/// rest instead of opening one connection per image at once.
pub(super) const REMOTE_IMAGE_CONCURRENCY: usize = 4;

/// One HTTP client for every image fetch, so TLS setup and pooled connections
/// are reused. Iced drives all tasks on a single runtime, which the pool needs.
pub(super) static IMAGE_CLIENT: std::sync::LazyLock<Result<reqwest::Client, String>> =
    std::sync::LazyLock::new(|| {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .user_agent(concat!("rmdv/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| e.to_string())
    });

pub(super) static IMAGE_FETCH_PERMITS: std::sync::LazyLock<tokio::sync::Semaphore> =
    std::sync::LazyLock::new(|| tokio::sync::Semaphore::new(REMOTE_IMAGE_CONCURRENCY));

pub(super) async fn fetch_image(url: String) -> (String, Result<Vec<u8>, String>) {
    let res = async {
        if crate::net::is_offline() {
            return Err(crate::net::OFFLINE_BLOCKED.to_string());
        }
        let client = IMAGE_CLIENT.as_ref().map_err(Clone::clone)?;
        let _permit = IMAGE_FETCH_PERMITS
            .acquire()
            .await
            .map_err(|e| e.to_string())?;
        // Offline may have been switched on while this fetch waited its turn.
        if crate::net::is_offline() {
            return Err(crate::net::OFFLINE_BLOCKED.to_string());
        }
        let mut resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("http {}", resp.status()));
        }
        let too_large = || format!("image larger than {} MB", MAX_REMOTE_IMAGE_BYTES >> 20);
        let declared = resp.content_length().unwrap_or(0) as usize;
        if declared > MAX_REMOTE_IMAGE_BYTES {
            return Err(too_large());
        }
        // Stream so an undeclared or lying length still stops at the cap.
        let mut bytes = Vec::with_capacity(declared);
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            if bytes.len() + chunk.len() > MAX_REMOTE_IMAGE_BYTES {
                return Err(too_large());
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok::<Vec<u8>, String>(bytes)
    }
    .await;
    (url, res)
}

/// Local images larger than this are not loaded.
pub(super) const MAX_LOCAL_IMAGE_BYTES: u64 = 64 * 1024 * 1024;

/// Cache key for a document's local image: its resolved path. The zoom modal
/// opens the same key.
pub(super) fn local_image_key(url: &str, current_file: Option<&std::path::Path>) -> Option<String> {
    resolve_image_path(url, current_file).map(|path| path.to_string_lossy().into_owned())
}

/// Read a local image off the UI thread, keyed like `fetch_image` results.
pub(super) async fn read_local_image(key: String) -> (String, Result<Vec<u8>, String>) {
    let res = async {
        let path = std::path::Path::new(&key);
        let len = tokio::fs::metadata(path)
            .await
            .map_err(|e| e.to_string())?
            .len();
        if len > MAX_LOCAL_IMAGE_BYTES {
            return Err(format!(
                "image larger than {} MB",
                MAX_LOCAL_IMAGE_BYTES >> 20
            ));
        }
        tokio::fs::read(path).await.map_err(|e| e.to_string())
    }
    .await;
    (key, res)
}

/// Rasterize SVG bytes to RGBA. Target ~2048px on the longer side.
pub fn rasterize_svg(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    use resvg::tiny_skia;
    use resvg::usvg;
    const TARGET: f32 = 2048.0;
    // usvg starts with no fonts and drops text it has no font for.
    let opt = usvg::Options {
        fontdb: crate::diagram::drawing_fonts(crate::fonts::simplified_shapes()),
        ..usvg::Options::default()
    };
    let tree = usvg::Tree::from_data(bytes, &opt).map_err(|e| e.to_string())?;
    let sz = tree.size();
    let (w, h) = (sz.width(), sz.height());
    if w <= 0.0 || h <= 0.0 {
        return Err("svg has zero size".into());
    }
    let scale = (TARGET / w.max(h)).max(1.0);
    let pw = (w * scale).round() as u32;
    let ph = (h * scale).round() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(pw, ph).ok_or("pixmap alloc failed")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Ok((pixmap.take(), pw, ph))
}

pub fn is_svg_bytes(b: &[u8]) -> bool {
    let head = &b[..b.len().min(512)];
    let s = std::str::from_utf8(head).unwrap_or("");
    let s = s.trim_start();
    s.starts_with("<svg") || s.starts_with("<?xml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_in_an_svg_image_is_painted_for_the_zoomed_view() {
        // A family that rmdv brings along, so no system font is needed.
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="50">
            <text x="10" y="30" font-family="Noto Sans TC" font-size="20">Label</text></svg>"#;
        let (rgba, _, _) = rasterize_svg(svg).unwrap();
        assert!(rgba.chunks_exact(4).any(|pixel| pixel[3] > 0));
    }
}
