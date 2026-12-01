use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_md: bool,
}

#[derive(Debug, Clone)]
pub struct Picker {
    pub cwd: PathBuf,
    pub entries: Vec<Entry>,
    pub error: Option<String>,
    pub mode: PickerMode,
    pub show_hidden: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerMode {
    /// Pick any folder or markdown file (used when no workspace yet).
    OpenAny,
    /// Pick only folders (workspace root selection).
    Folder,
}

impl Picker {
    pub fn new(start: Option<PathBuf>, mode: PickerMode, show_hidden: bool) -> Self {
        let cwd = start
            .or_else(|| dirs::home_dir())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("/"));
        let mut p = Self {
            cwd,
            entries: Vec::new(),
            error: None,
            mode,
            show_hidden,
        };
        p.refresh();
        p
    }

    pub fn refresh(&mut self) {
        self.entries.clear();
        self.error = None;
        let rd = match std::fs::read_dir(&self.cwd) {
            Ok(rd) => rd,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        let mut items: Vec<Entry> = rd
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let path = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                // Always skip .git (huge, never wanted); other dot-entries
                // are gated by the toggle.
                if name == ".git" || (!self.show_hidden && name.starts_with('.')) {
                    return None;
                }
                let is_dir = path.is_dir();
                let is_md = !is_dir && is_markdown_path(&path);
                let wanted = match self.mode {
                    PickerMode::OpenAny => is_dir || is_md,
                    PickerMode::Folder => is_dir,
                };
                wanted.then_some(Entry {
                    name,
                    path,
                    is_dir,
                    is_md,
                })
            })
            .collect();
        items.sort_by(|a, b| {
            // Optional dot entries are additive. Keep ordinary folders
            // first so enabling hidden files cannot crowd familiar
            // destinations out of the initial Full Mindmap viewport.
            a.name
                .starts_with('.')
                .cmp(&b.name.starts_with('.'))
                .then_with(|| b.is_dir.cmp(&a.is_dir))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        self.entries = items;
    }

    pub fn navigate_to(&mut self, p: PathBuf) {
        self.cwd = p;
        self.refresh();
    }

    pub fn parent(&mut self) {
        if let Some(parent) = self.cwd.parent() {
            self.cwd = parent.to_path_buf();
            self.refresh();
        }
    }

    pub fn home() -> Option<PathBuf> {
        dirs::home_dir()
    }

    pub fn breadcrumbs(&self) -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        let mut acc = PathBuf::new();
        for c in self.cwd.components() {
            acc.push(c.as_os_str());
            let label = match c {
                std::path::Component::Normal(s) => s,
                std::path::Component::Prefix(p) => p.as_os_str(),
                _ => continue,
            };
            out.push((label.to_string_lossy().into_owned(), acc.clone()));
        }
        out
    }
}

pub fn is_markdown_path(p: &Path) -> bool {
    let ext = p.extension().and_then(|s| s.to_str());
    // PDFs are viewable (extracted to markdown) only when the `pdf` feature is
    // compiled in, so only surface them in the explorer then.
    #[cfg(feature = "pdf")]
    if ext.is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
        return true;
    }
    matches!(
        ext,
        Some("md" | "markdown" | "tex" | "json" | "yaml" | "yml" | "toml")
    )
}

pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    fuzzy_score_lowered(&query.to_lowercase(), candidate)
}

/// [`fuzzy_score`] with the query already lowercased, for scoring many
/// candidates against one query. ASCII candidates are lowercased on the fly
/// instead of into a fresh `String`.
pub fn fuzzy_score_lowered(query: &str, candidate: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    if candidate.is_ascii() {
        let lowered = candidate.chars().map(|ch| ch.to_ascii_lowercase());
        score_lowered(query, lowered, candidate.len())
    } else {
        score_lowered(query, candidate.to_lowercase().chars(), candidate.len())
    }
}

/// Subsequence score of `query` over the lowercased candidate `chars`;
/// `candidate_len` is the original candidate's byte length.
fn score_lowered(
    query: &str,
    chars: impl Iterator<Item = char>,
    candidate_len: usize,
) -> Option<i32> {
    let mut q_iter = query.chars().peekable();
    let mut score = 0i32;
    let mut prev_match = -1i32;
    let mut prev_char = ' ';
    for (i, ch) in chars.enumerate() {
        if q_iter.peek() == Some(&ch) {
            let i = i as i32;
            score += 10;
            if prev_match >= 0 && i == prev_match + 1 {
                score += 15; // contiguous bonus
            }
            if matches!(prev_char, '/' | '_' | '-' | ' ') || i == 0 {
                score += 8; // boundary bonus
            }
            prev_match = i;
            q_iter.next();
        }
        prev_char = ch;
    }
    if q_iter.peek().is_some() {
        return None;
    }
    score -= candidate_len as i32 / 4;
    Some(score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The previous allocate-both-sides scorer, kept as the oracle.
    fn fuzzy_score_reference(query: &str, candidate: &str) -> Option<i32> {
        if query.is_empty() {
            return Some(0);
        }
        let q = query.to_lowercase();
        let c = candidate.to_lowercase();
        let mut q_iter = q.chars().peekable();
        let mut score = 0i32;
        let mut prev_match = -1i32;
        let mut prev_char = ' ';
        for (i, ch) in c.chars().enumerate() {
            if let Some(qc) = q_iter.peek() {
                if *qc == ch {
                    let i = i as i32;
                    score += 10;
                    if prev_match >= 0 && i == prev_match + 1 {
                        score += 15;
                    }
                    if matches!(prev_char, '/' | '_' | '-' | ' ') || i == 0 {
                        score += 8;
                    }
                    prev_match = i;
                    q_iter.next();
                }
            }
            prev_char = ch;
        }
        if q_iter.peek().is_some() {
            return None;
        }
        score -= candidate.len() as i32 / 4;
        Some(score)
    }

    #[test]
    fn fuzzy_score_matches_the_allocating_reference() {
        let candidates = [
            "",
            "README.md",
            "docs/plans/active/MDV-002-search.md",
            "notes/Straße/ΟΔΟΣ.md",
            "İstanbul trip.md",
            "a_b-c d/e.MD",
            "日本語/メモ.md",
        ];
        let queries = [
            "", "r", "rdm", "DOCS", "plan act", "ss", "οδος", "i", "日メ", "zzz", "md",
        ];
        for candidate in candidates {
            for query in queries {
                assert_eq!(
                    fuzzy_score(query, candidate),
                    fuzzy_score_reference(query, candidate),
                    "query={query:?} candidate={candidate:?}"
                );
                assert_eq!(
                    fuzzy_score_lowered(&query.to_lowercase(), candidate),
                    fuzzy_score_reference(query, candidate),
                    "query={query:?} candidate={candidate:?}"
                );
            }
        }
    }

    #[cfg(feature = "pdf")]
    #[test]
    fn pdf_is_listed_when_feature_on() {
        assert!(is_markdown_path(Path::new("doc.pdf")));
        assert!(is_markdown_path(Path::new("DOC.PDF"))); // case-insensitive
    }

    #[cfg(not(feature = "pdf"))]
    #[test]
    fn pdf_not_listed_when_feature_off() {
        assert!(!is_markdown_path(Path::new("doc.pdf")));
    }

    #[test]
    fn markdown_and_data_listed_but_binary_not() {
        assert!(is_markdown_path(Path::new("a.md")));
        assert!(is_markdown_path(Path::new("a.yaml")));
        assert!(!is_markdown_path(Path::new("a.bin")));
        assert!(!is_markdown_path(Path::new("a.png")));
    }

    #[test]
    fn showing_hidden_folders_is_additive_and_keeps_documents_first() {
        let root = std::env::temp_dir().join(format!(
            "rmdv-picker-hidden-union-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("Documents")).unwrap();
        std::fs::create_dir_all(root.join("Downloads")).unwrap();
        std::fs::create_dir_all(root.join(".cache")).unwrap();

        let names = |picker: &Picker| -> Vec<String> {
            picker.entries.iter().map(|e| e.name.clone()).collect()
        };
        let mut picker = Picker::new(Some(root.clone()), PickerMode::Folder, true);
        assert_eq!(names(&picker), ["Documents", "Downloads", ".cache"]);

        picker.show_hidden = false;
        picker.refresh();
        assert_eq!(names(&picker), ["Documents", "Downloads"]);

        let _ = std::fs::remove_dir_all(root);
    }
}
