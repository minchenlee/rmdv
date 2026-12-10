//! Link completion in the editor: typing `[[` or `](` offers the
//! workspace's files, and `#` right after either offers this document's
//! headings. Pure text logic; the app owns the popup and the keys.

use std::path::{Component, Path, PathBuf};

/// Most suggestions one popup lists.
pub const MAX_ITEMS: usize = 8;

/// Most workspace files one keystroke scans.
const MAX_SCANNED_FILES: usize = 50_000;

/// What the text before the cursor is in the middle of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    pub kind: TriggerKind,
    /// The text typed since the opener (`[[` or `](`), up to the cursor.
    pub query: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    /// `[[name`: an Obsidian-style wikilink.
    Wiki,
    /// `[text](path`: a Markdown link destination.
    Markdown,
}

/// One suggestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// What the popup shows.
    pub label: String,
    /// A muted second part (the folder, or "heading").
    pub detail: String,
    /// What replaces the query, closer included (`]]` or `)`).
    pub insert: String,
}

/// The completion `before_cursor` (the cursor line's text up to the
/// cursor) is in, if any.
pub fn trigger(before_cursor: &str) -> Option<Trigger> {
    let wiki = before_cursor.rfind("[[");
    let md = before_cursor.rfind("](");
    let (kind, start) = match (wiki, md) {
        (Some(w), Some(m)) if w > m => (TriggerKind::Wiki, w + 2),
        (Some(w), None) => (TriggerKind::Wiki, w + 2),
        (_, Some(m)) => (TriggerKind::Markdown, m + 2),
        (None, None) => return None,
    };
    let query = &before_cursor[start..];
    let closed = match kind {
        TriggerKind::Wiki => query.contains("]]") || query.contains('|'),
        // A destination has no spaces unless it is in `<…>`; a space
        // most likely means the link ended (`](a) and more`).
        TriggerKind::Markdown => {
            query.contains(')') || query.starts_with('<') || query.contains(char::is_whitespace)
        }
    };
    if closed || query.contains('\n') {
        return None;
    }
    Some(Trigger {
        kind,
        query: query.to_string(),
    })
}

/// The suggestions for `t`: workspace `files` (paths) for a file query,
/// or `headings` (this document's titles) after `#`. `current` is the
/// edited file, which relative paths start from.
pub fn items(
    t: &Trigger,
    files: &[PathBuf],
    current: Option<&Path>,
    headings: &[&str],
) -> Vec<Item> {
    let closer = match t.kind {
        TriggerKind::Wiki => "]]",
        TriggerKind::Markdown => ")",
    };
    if let Some(fragment) = t.query.strip_prefix('#') {
        let want = fragment.to_lowercase();
        let mut seen = std::collections::HashSet::new();
        return headings
            .iter()
            .filter(|h| h.to_lowercase().contains(&want))
            .filter(|h| seen.insert(h.to_string()))
            .take(MAX_ITEMS)
            .map(|h| Item {
                label: (*h).to_string(),
                detail: "heading".into(),
                insert: match t.kind {
                    TriggerKind::Wiki => format!("#{h}{closer}"),
                    TriggerKind::Markdown => format!("#{}{closer}", slug(h)),
                },
            })
            .collect();
    }
    // `[[Note#`: headings of another file are not offered.
    if t.query.contains('#') {
        return Vec::new();
    }
    let want = t.query.to_lowercase().replace('\\', "/");
    let base = current.and_then(Path::parent);
    let mut scored: Vec<(u8, usize, &PathBuf)> = files
        .iter()
        .take(MAX_SCANNED_FILES)
        .filter(|p| Some(p.as_path()) != current)
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().to_lowercase();
            let shown = display(p, base).to_lowercase();
            let score = if want.is_empty() || name.starts_with(&want) {
                0
            } else if name.contains(&want) {
                1
            } else if shown.contains(&want) {
                2
            } else {
                return None;
            };
            Some((score, shown.len(), p))
        })
        .collect();
    scored.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(b.2)));
    scored
        .into_iter()
        .take(MAX_ITEMS)
        .map(|(_, _, p)| {
            let label = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let rel = display(p, base);
            let detail = Path::new(&rel)
                .parent()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_default();
            let insert = match t.kind {
                TriggerKind::Wiki => {
                    let stem = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let is_md = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"));
                    let name = if is_md { stem } else { label.clone() };
                    // Another file of the same name would win the lookup
                    // (beside this file first): write the path instead.
                    let shared = files
                        .iter()
                        .any(|o| o != p && o.file_name() == p.file_name());
                    let name = if shared {
                        let rel = rel.strip_suffix(".md").unwrap_or(&rel);
                        rel.to_string()
                    } else {
                        name
                    };
                    format!("{name}{closer}")
                }
                TriggerKind::Markdown => format!("{}{closer}", encode_path(&rel)),
            };
            Item {
                label,
                detail,
                insert,
            }
        })
        .collect()
}

/// The ATX headings (`# Title`) of Markdown `text`, outside code fences,
/// as the reader titles them (closing `#`s and inline marks dropped).
pub fn headings_in(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut fence: Option<String> = None;
    for line in text.lines() {
        let t = line.trim_start();
        if line.len() - t.len() > 3 {
            continue;
        }
        let ticks: String = t.chars().take_while(|&c| c == '`' || c == '~').collect();
        if ticks.len() >= 3 && ticks.chars().all(|c| c == ticks.chars().next().unwrap()) {
            match &fence {
                Some(open) if ticks.starts_with(open.as_str()) => fence = None,
                None => fence = Some(ticks),
                _ => {}
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        let level = t.chars().take_while(|&c| c == '#').count();
        if !(1..=6).contains(&level) {
            continue;
        }
        let rest = &t[level..];
        if !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
            continue;
        }
        let title = plain_title(rest.trim().trim_end_matches('#').trim_end());
        if !title.is_empty() {
            out.push(title);
        }
    }
    out
}

/// A heading's text as the reader shows it: code spans kept literally
/// (backticks dropped), `*` emphasis marks dropped, and `_` dropped only
/// where it opens or closes a word (`_x_`), not inside one (`API_KEY`).
fn plain_title(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let word = |j: Option<usize>| {
        j.and_then(|j| chars.get(j))
            .is_some_and(|c| c.is_alphanumeric())
    };
    let mut out = String::new();
    let mut in_code = false;
    for (i, &c) in chars.iter().enumerate() {
        if c == '`' {
            in_code = !in_code;
            continue;
        }
        if in_code {
            out.push(c);
            continue;
        }
        match c {
            '*' => {}
            '_' if !(word(i.checked_sub(1)) && word(Some(i + 1))) => {}
            c => out.push(c),
        }
    }
    out
}

/// `p` relative to `base` (with `../` as needed), `/`-separated; `p`
/// itself when there is no base.
fn display(p: &Path, base: Option<&Path>) -> String {
    let rel = match base {
        Some(b) => relative(p, b),
        None => p.to_path_buf(),
    };
    rel.to_string_lossy().replace('\\', "/")
}

fn relative(path: &Path, base: &Path) -> PathBuf {
    let p: Vec<Component> = path.components().collect();
    let b: Vec<Component> = base.components().collect();
    let common = p.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if common == 0 {
        return path.to_path_buf();
    }
    let mut out = PathBuf::new();
    for _ in common..b.len() {
        out.push("..");
    }
    for c in &p[common..] {
        out.push(c.as_os_str());
    }
    out
}

/// A link destination: spaces and the characters that end or break one
/// percent-encoded (rmdv and other readers decode them).
fn encode_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            // First, so a name like `100%20.md` survives decoding.
            '%' => out.push_str("%25"),
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '#' => out.push_str("%23"),
            c => out.push(c),
        }
    }
    out
}

/// The heading anchor the reader resolves (`crate::app::slugify`).
fn slug(title: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Option<Trigger> {
        trigger(s)
    }

    #[test]
    fn openers_start_a_completion_and_closers_end_it() {
        assert_eq!(
            t("see [[Pro").unwrap(),
            Trigger {
                kind: TriggerKind::Wiki,
                query: "Pro".into()
            }
        );
        assert_eq!(t("see [x](./no").unwrap().kind, TriggerKind::Markdown);
        assert_eq!(t("see [x](").unwrap().query, "");
        assert!(t("see [[Done]] and").is_none());
        assert!(t("see [x](a.md) and").is_none());
        assert!(t("see [x](a.md and").is_none());
        assert!(t("[[a|alias").is_none());
        assert!(t("plain text").is_none());
        // The later opener wins.
        assert_eq!(t("[[a]] then [b](c").unwrap().kind, TriggerKind::Markdown);
        assert_eq!(t("[b](c) then [[d").unwrap().kind, TriggerKind::Wiki);
    }

    #[test]
    fn files_rank_by_name_prefix_and_insert_relative_paths() {
        let files: Vec<PathBuf> = [
            "/w/notes/here.md",
            "/w/notes/Project Plan.md",
            "/w/archive/old project.md",
            "/w/zeta.md",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        let cur = Path::new("/w/notes/here.md");
        let md = Trigger {
            kind: TriggerKind::Markdown,
            query: "pro".into(),
        };
        let got = items(&md, &files, Some(cur), &[]);
        let inserts: Vec<_> = got.iter().map(|i| i.insert.as_str()).collect();
        assert_eq!(
            inserts,
            ["Project%20Plan.md)", "../archive/old%20project.md)"]
        );
        assert_eq!(got[1].detail, "../archive");
        let odd = [PathBuf::from("/w/notes/100%20.md")];
        let q = Trigger {
            kind: TriggerKind::Markdown,
            query: "100".into(),
        };
        assert_eq!(items(&q, &odd, Some(cur), &[])[0].insert, "100%2520.md)");

        let wiki = Trigger {
            kind: TriggerKind::Wiki,
            query: "".into(),
        };
        let got = items(&wiki, &files, Some(cur), &[]);
        assert_eq!(got.len(), 3, "the edited file is not offered");
        assert!(got.iter().any(|i| i.insert == "Project Plan]]"));
    }

    #[test]
    fn headings_are_read_from_the_text_outside_fences() {
        let text = "# One\n\n```\n# not\n```\n## Two **bold** ##\n#nospace\n    # indented code\n";
        assert_eq!(headings_in(text), ["One", "Two bold"]);
        assert_eq!(
            headings_in("# `API_KEY` and _x_ and snake_case\n"),
            ["API_KEY and x and snake_case"]
        );
    }

    #[test]
    fn a_wikilink_to_a_shared_name_writes_its_path() {
        let files: Vec<PathBuf> = ["/w/a/Note.md", "/w/b/Note.md", "/w/a/here.md"]
            .iter()
            .map(PathBuf::from)
            .collect();
        let wiki = Trigger {
            kind: TriggerKind::Wiki,
            query: "note".into(),
        };
        let got = items(&wiki, &files, Some(Path::new("/w/a/here.md")), &[]);
        let inserts: Vec<_> = got.iter().map(|i| i.insert.as_str()).collect();
        assert_eq!(inserts, ["Note]]", "../b/Note]]"]);
    }

    #[test]
    fn a_hash_offers_this_documents_headings() {
        let heads = ["Intro", "Next Steps", "Intro"];
        let md = Trigger {
            kind: TriggerKind::Markdown,
            query: "#ne".into(),
        };
        let got = items(&md, &[], None, &heads);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].insert, "#next-steps)");
        let wiki = Trigger {
            kind: TriggerKind::Wiki,
            query: "#".into(),
        };
        let got = items(&wiki, &[], None, &heads);
        assert_eq!(got.len(), 2, "duplicates are listed once");
        assert_eq!(got[0].insert, "#Intro]]");
        let other = Trigger {
            kind: TriggerKind::Wiki,
            query: "Note#".into(),
        };
        assert!(items(&other, &[], None, &heads).is_empty());
    }
}
