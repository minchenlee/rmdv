//! Path, URL, and link helpers shared by loading, rendering, and IPC.

use super::*;

/// True for `.tex` files, which route through the LaTeX parser instead of
/// the markdown one.
pub(super) fn is_tex_path(path: Option<&std::path::Path>) -> bool {
    path.and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("tex"))
}

pub(super) fn canonicalize_existing_path(path: PathBuf) -> PathBuf {
    std::fs::canonicalize(&path).unwrap_or(path)
}

/// A path pasted into the file finder (⌘P): absolute, `~/…`, or a
/// `file://` URL, optionally wrapped in quotes or shell-escaped
/// (`a\ \(1\).md`, as Terminal pastes a dragged file). The path as
/// written wins; the unescaped form is tried only when it does not exist.
/// Returns a path only when it exists, so fuzzy queries are unaffected.
pub(super) fn pasted_finder_path(query: &str, home: Option<&std::path::Path>) -> Option<PathBuf> {
    let mut s = query.trim();
    for q in ['"', '\''] {
        if s.len() >= 2 && s.starts_with(q) && s.ends_with(q) {
            s = &s[1..s.len() - 1];
        }
    }
    if let Some(rest) = s.strip_prefix("file://") {
        // `file://localhost/x` and `file:///x` both name `/x`.
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        let decoded = crate::compat::percent_decoded(rest);
        // `file:///C:/x` names `C:/x` on Windows.
        let b = decoded.as_bytes();
        let path = if b.len() > 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
            &decoded[1..]
        } else {
            &decoded[..]
        };
        return existing_pasted_path(path, home);
    }
    existing_pasted_path(s, home).or_else(|| {
        // Terminal backslash-escapes spaces and punctuation in a dragged
        // path. Windows paths use `\\` as the separator, so not there.
        if cfg!(windows) || !s.contains('\\') {
            return None;
        }
        let mut out = String::with_capacity(s.len());
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
            } else {
                out.push(c);
            }
        }
        existing_pasted_path(&out, home)
    })
}

fn existing_pasted_path(s: &str, home: Option<&std::path::Path>) -> Option<PathBuf> {
    // A bare `/` or `~` is a fuzzy query, not a request to open a root.
    if s == "/" || s == "~" {
        return None;
    }
    let path = if let Some(rest) = s.strip_prefix("~/") {
        home?.join(rest)
    } else if std::path::Path::new(s).is_absolute() {
        PathBuf::from(s)
    } else {
        return None;
    };
    path.exists().then_some(path)
}

/// `path` with the home folder written as `~`, for display.
pub(super) fn tilde_path(path: &std::path::Path, home: Option<&std::path::Path>) -> String {
    match home.and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~/{}", rest.to_string_lossy()),
        None => path.to_string_lossy().into_owned(),
    }
}

/// PDFs are extracted to markdown for viewing only; their source isn't editable
/// text, so the source view (`ViewMode::Raw`) is disabled for them.
pub(super) fn is_pdf_path(path: Option<&std::path::Path>) -> bool {
    path.and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// `.csv` files: shown as a table converted to Markdown, so view-only.
pub(super) fn is_csv_path(path: Option<&std::path::Path>) -> bool {
    path.and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
}

/// How to read the text of the file at `path`.
pub(super) fn document_kind(path: Option<&std::path::Path>) -> crate::prepare::Kind {
    use crate::formats::Format;
    use crate::prepare::Kind;
    match path.map_or(Format::Markdown, Format::of) {
        Format::Data(lang) => Kind::Data(lang),
        Format::Tex => Kind::Tex,
        Format::Html => Kind::Html,
        Format::Text => Kind::Code(None),
        Format::Code(lang) => Kind::Code(lang),
        Format::Image => Kind::Image,
        // PDF and CSV files are converted to Markdown as they are read.
        Format::Markdown | Format::Csv | Format::Pdf => Kind::Markdown,
    }
}

/// A web page.
pub(super) fn is_html_path(path: Option<&std::path::Path>) -> bool {
    document_kind(path) == crate::prepare::Kind::Html
}

/// An image file, shown as a document with that image.
pub(super) fn is_image_path(path: Option<&std::path::Path>) -> bool {
    document_kind(path) == crate::prepare::Kind::Image
}

pub(super) fn data_lang_for(path: Option<&std::path::Path>) -> Option<&'static str> {
    let ext = path.and_then(|p| p.extension()).and_then(|e| e.to_str())?;
    match ext.to_ascii_lowercase().as_str() {
        "json" => Some("json"),
        "yaml" | "yml" => Some("yaml"),
        "toml" => Some("toml"),
        _ => None,
    }
}

/// Whether a link to `path` opens inside rmdv rather than in another app.
/// The extension's case does not matter (`README.MD`).
pub(super) fn link_opens_in_app(path: &std::path::Path) -> bool {
    crate::formats::opens(path)
}

/// What the link pill shows for `url`: a web link or a `#fragment` as
/// written; a local link as the file it resolves to, relative to the
/// workspace (or from `~` outside it), keeping its `#fragment`. Long labels
/// keep their start and end.
pub(super) fn link_destination_label(
    url: &str,
    current_file: Option<&std::path::Path>,
    workspace: Option<&std::path::Path>,
) -> String {
    let (target, fragment) = match url.split_once('#') {
        Some((target, fragment)) => (target, Some(fragment)),
        None => (url, None),
    };
    let label = match resolve_image_path(target, current_file) {
        Some(path) if !target.is_empty() && !is_external_link(target) => {
            let path = normalize_lexically(&path);
            let mut label = match workspace.and_then(|root| path.strip_prefix(root).ok()) {
                Some(rest) => rest.display().to_string(),
                None => match dirs::home_dir().and_then(|h| path.strip_prefix(h).ok()) {
                    Some(rest) => format!("~/{}", rest.display()),
                    None => path.display().to_string(),
                },
            };
            label = crate::compat::display_path(&label);
            if let Some(fragment) = fragment {
                label.push('#');
                label.push_str(fragment);
            }
            label
        }
        _ => url.to_string(),
    };
    shorten_middle(&label, LINK_LABEL_MAX_CHARS)
}

const LINK_LABEL_MAX_CHARS: usize = 120;

fn shorten_middle(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        return s.to_string();
    }
    let tail = max / 3;
    let head = max - tail - 1;
    let mut out: String = s.chars().take(head).collect();
    out.push('…');
    out.extend(s.chars().skip(count - tail));
    out
}

/// `a/./b/../c` as `a/c`, without touching the filesystem.
fn normalize_lexically(path: &std::path::Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `open -g <url>`: opens a link without bringing its app to the front.
/// `None` for a target that `open` would read as an option.
#[cfg(target_os = "macos")]
pub(super) fn background_open_command(target: &str) -> Option<std::process::Command> {
    if !target.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut command = std::process::Command::new("open");
    command.arg("-g").arg(target);
    Some(command)
}

pub fn is_remote_url(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}

/// True for links that should hand off to the OS rather than open in-app:
/// remote URLs and any scheme:// / mailto:-style target.
pub fn is_external_link(s: &str) -> bool {
    is_remote_url(s) || s.contains("://") || s.starts_with("mailto:") || s.starts_with("tel:")
}

/// GitHub-style heading slug: lowercase, runs of space/`-`/`_` collapse to a
/// single `-`, other punctuation dropped, leading/trailing `-` trimmed. A
/// single space and a run of spaces both yield one `-` so hand-written anchors
/// (`#results-discussion`) match titles with incidental double spacing.
pub fn slugify(title: &str) -> String {
    let mut out = String::new();
    let mut pending_sep = false;
    for c in title.chars() {
        if c.is_alphanumeric() {
            if pending_sep && !out.is_empty() {
                out.push('-');
            }
            pending_sep = false;
            out.extend(c.to_lowercase());
        } else if c == ' ' || c == '-' || c == '_' {
            pending_sep = true;
        }
    }
    out
}

/// Resolve a link `#fragment` to a heading line in `src`, matching the
/// GitHub-style slug of each heading title. `is_tex` selects the LaTeX parser
/// so `.tex` documents' `\section{}` headings are seen.
pub fn line_for_fragment(src: &str, fragment: &str, is_tex: bool) -> Option<u32> {
    let fragment = crate::compat::percent_decoded(fragment);
    // `#^label`: a footnote definition (`[^label]:`) or an Obsidian block
    // id (a line ending in ` ^label`).
    if let Some(label) = fragment.strip_prefix('^') {
        let def = format!("[^{label}]:");
        let block = format!(" ^{label}");
        return src
            .lines()
            .position(|l| {
                let t = l.trim();
                t.starts_with(&def) || t.ends_with(&block)
            })
            .map(|i| i as u32 + 1)
            // The reader puts the notes written `^[note]` after the last line.
            .or_else(|| {
                crate::parser::inline_footnote(src, label)?;
                Some(src.lines().count() as u32)
            });
    }
    let want = slugify(&fragment);
    // A heading's own text (`#Some Heading`, as wikilinks write it) works
    // as well as its slug.
    crate::ipc::sections::list_sections_for(src, is_tex)
        .into_iter()
        .find(|s| slugify(&s.title) == want)
        .map(|s| s.line)
}

pub fn resolve_image_path(url: &str, current_file: Option<&std::path::Path>) -> Option<PathBuf> {
    // An unresolved `[[wikilink]]` (see `App::resolve_wiki_urls`): the
    // note it names, beside the current file.
    if let Some(target) = url.strip_prefix(crate::compat::WIKI_SCHEME) {
        let base = current_file.and_then(|f| f.parent())?;
        let p = base.join(target);
        return Some(if p.extension().is_some() {
            p
        } else {
            p.with_extension("md")
        });
    }
    // Link destinations are URLs: `Page%20Name.md` names `Page Name.md`
    // (Notion, Apple Notes and most exporters write them so).
    let decoded = crate::compat::percent_decoded(url);
    let url = decoded.as_ref();
    let p = std::path::Path::new(url);
    if p.is_absolute() {
        return Some(p.to_path_buf());
    }
    let base = current_file.and_then(|f| f.parent())?;
    Some(base.join(url))
}
