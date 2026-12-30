//! File texts kept while the search page is open, so that searching on every
//! keystroke reads each file once.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use super::text::Doc;

/// Files larger than this are skipped.
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// Text kept in memory while the page is open. Files past the budget are read
/// again for each query.
const CACHE_BYTES: usize = 128 * 1024 * 1024;

/// A file's modification time and length: the text is read again when either
/// changes.
type Stamp = (Option<SystemTime>, u64);

#[derive(Default)]
struct Cache {
    /// `None` marks a file that is not text (a PDF, an image).
    docs: HashMap<PathBuf, (Stamp, Option<Arc<Doc>>)>,
    bytes: usize,
}

/// The app drops its `Corpus` when the page closes, and the memory with it.
#[derive(Default)]
pub struct Corpus {
    cache: Mutex<Cache>,
    /// The newest search; an older one stops at its next file.
    latest: AtomicU64,
}

impl std::fmt::Debug for Corpus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Corpus").finish_non_exhaustive()
    }
}

impl Corpus {
    /// Make `seq` the search that counts.
    pub fn begin(&self, seq: u64) {
        self.latest.store(seq, Ordering::Relaxed);
    }

    pub fn is_current(&self, seq: u64) -> bool {
        self.latest.load(Ordering::Relaxed) == seq
    }

    /// No search has begun on it.
    pub fn is_idle(&self) -> bool {
        self.latest.load(Ordering::Relaxed) == 0
    }

    fn lock(&self) -> MutexGuard<'_, Cache> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The text of `path` as it is on disk now; `None` if it is missing, not
    /// text, over [`MAX_FILE_BYTES`], or a page rmdv exported from a note.
    pub fn load(&self, path: &Path) -> Option<Arc<Doc>> {
        let meta = std::fs::metadata(path).ok()?;
        if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
            return None;
        }
        let stamp = (meta.modified().ok(), meta.len());
        if let Some((cached, doc)) = self.lock().docs.get(path) {
            if *cached == stamp {
                return doc.clone();
            }
        }
        let doc = read(path, meta.len());
        let bytes = doc.as_ref().map_or(0, |doc| doc.bytes());
        let mut cache = self.lock();
        if let Some((_, Some(old))) = cache.docs.remove(path) {
            cache.bytes -= old.bytes();
        }
        if cache.bytes + bytes <= CACHE_BYTES {
            cache.bytes += bytes;
            cache.docs.insert(path.to_path_buf(), (stamp, doc.clone()));
        }
        doc
    }
}

/// The read itself is capped, so a file that grows after the size check still
/// cannot exceed the limit.
fn read(path: &Path, len: u64) -> Option<Arc<Doc>> {
    let mut bytes = Vec::with_capacity(len as usize + 1);
    std::fs::File::open(path)
        .ok()?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    let page = crate::formats::Format::of(path) == crate::formats::Format::Html;
    // Every hit in a page rmdv exported would repeat one in its note.
    if page && crate::export_html::is_rmdv_page(&bytes) {
        return None;
    }
    let decoded = crate::encoding::decode(bytes);
    let mut text = decoded.exact.then_some(decoded.text)?;
    if page {
        // What the page shows, on the lines of the file.
        text = crate::compat::page_text(&crate::compat::page_lines(text));
    }
    let markdown = path.extension().is_some_and(|ext| {
        ["md", "markdown", "mdown", "mkdn", "mkd", "mdx"]
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    });
    Some(Arc::new(Doc::new(text, markdown)))
}
