//! Broken links: a local link whose file is missing, a `#fragment` that
//! names no heading, footnote or block id of this document, or a
//! `[[wikilink]]` that names no note. They draw in the danger color, and
//! the link pill says the target is missing.

use super::*;
use crate::compat::WIKI_SCHEME;

/// Most distinct urls one document checks; past that the rest are taken
/// as fine (each check may touch the filesystem).
const MAX_CHECKED_URLS: usize = 4_096;

impl App {
    /// Recompute [`App::broken_links`] for the installed document.
    pub(super) fn check_links(&mut self) {
        let mut urls = HashSet::new();
        for (_, b) in &self.ast {
            collect_block_urls(b, &mut urls);
        }
        if urls.is_empty() {
            self.broken_links.clear();
            return;
        }
        // Gathering them reads the whole source, and few documents link to a
        // place within themselves.
        let page = is_html_path(self.file.as_deref());
        if page {
            // Paths from the root of the site, and `#top`, which every page has.
            urls.retain(|url| !url.starts_with('/') && url != "#top");
        }
        let anchors = if page {
            Anchors::of_page(
                &self.source,
                self.outline_sections.iter().map(|s| s.title.as_str()),
            )
        } else if urls.iter().any(|url| url.starts_with(['#', '?'])) {
            Anchors::new(
                &self.source,
                self.outline_sections.iter().map(|s| s.title.as_str()),
            )
        } else {
            Anchors::default()
        };
        self.broken_links = urls
            .into_iter()
            .take(MAX_CHECKED_URLS)
            .filter(|url| is_broken(url, &anchors, self.file.as_deref()))
            .collect();
    }
}

/// What a `#fragment` in this document can name, gathered once: heading
/// slugs, footnote labels (`[^label]:`) and Obsidian block ids (a line
/// ending in ` ^label`). Matches [`line_for_fragment`].
#[derive(Default)]
pub(super) struct Anchors {
    slugs: HashSet<String>,
    labels: HashSet<String>,
    /// The document has notes written `^[note]`, which the reader numbers.
    inline_notes: bool,
    /// The `id`s of a web page.
    ids: HashSet<String>,
}

impl Anchors {
    fn of_page<'a>(html: &str, headings: impl Iterator<Item = &'a str>) -> Self {
        Self {
            slugs: headings.map(slugify).collect(),
            ids: crate::compat::page_anchors(html)
                .into_iter()
                .map(|(_, id)| id.to_string())
                .collect(),
            ..Self::default()
        }
    }

    pub(super) fn new<'a>(source: &str, headings: impl Iterator<Item = &'a str>) -> Self {
        let slugs = headings.map(slugify).collect();
        let mut labels = HashSet::new();
        for line in source.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("[^") {
                if let Some((label, _)) = rest.split_once("]:") {
                    labels.insert(label.to_string());
                }
            }
            if let Some((_, id)) = t.rsplit_once(" ^") {
                if !id.is_empty() && !id.contains(char::is_whitespace) {
                    labels.insert(id.to_string());
                }
            }
        }
        Self {
            slugs,
            labels,
            inline_notes: source.contains("^["),
            ids: HashSet::new(),
        }
    }

    fn has(&self, fragment: &str) -> bool {
        let fragment = crate::compat::percent_decoded(fragment);
        if self.ids.contains(&*fragment) {
            return true;
        }
        match fragment.strip_prefix('^') {
            Some(label) => {
                self.labels.contains(label)
                    || self.inline_notes && label.bytes().all(|b| b.is_ascii_digit())
            }
            None => self.slugs.contains(&slugify(&fragment)),
        }
    }
}

/// Whether `url`, written in the document `anchors` describes, whose path
/// is `current_file`, points at nothing.
pub(super) fn is_broken(
    url: &str,
    anchors: &Anchors,
    current_file: Option<&std::path::Path>,
) -> bool {
    if url.is_empty() || is_external_link(url) {
        return false;
    }
    // A `[[wikilink]]` still carrying its scheme found no note.
    if url.starts_with(WIKI_SCHEME) {
        return true;
    }
    let (target, fragment) = match url.split_once('#') {
        Some((t, f)) => (t, Some(f)),
        None => (url, None),
    };
    // `?query` on a local link is not part of its path.
    let target = target.split_once('?').map_or(target, |(t, _)| t);
    if target.is_empty() {
        // `#fragment` alone: this document.
        return match fragment {
            Some(f) if !f.is_empty() => !anchors.has(f),
            _ => false,
        };
    }
    // Some other scheme (`obsidian:`, `notion:`, `x-devonthink-item:`):
    // not ours to judge.
    if has_scheme(target) {
        return false;
    }
    match resolve_image_path(target, current_file) {
        Some(path) => !path.exists(),
        None => false,
    }
}

/// `name:` before any `/`, where `name` is a URL scheme (two characters
/// or more, so a Windows drive `C:` is not one).
fn has_scheme(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once(':') else {
        return false;
    };
    scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn collect_inline_urls(inlines: &[Inline], out: &mut HashSet<String>) {
    for i in inlines {
        match i {
            Inline::Link { url, children } => {
                out.insert(url.clone());
                collect_inline_urls(children, out);
            }
            Inline::Emph(c)
            | Inline::Strong(c)
            | Inline::Strike(c)
            | Inline::Highlight(c)
            | Inline::Tag { children: c, .. } => collect_inline_urls(c, out),
            Inline::Text(_) | Inline::Code(_) | Inline::Math { .. } | Inline::Image { .. } => {}
        }
    }
}

fn collect_block_urls(b: &Block, out: &mut HashSet<String>) {
    match b {
        Block::Heading { inlines, .. } | Block::Paragraph(inlines) => {
            collect_inline_urls(inlines, out)
        }
        Block::Blockquote(blocks) => blocks.iter().for_each(|b| collect_block_urls(b, out)),
        Block::Embed { title, .. } => collect_inline_urls(title, out),
        Block::Callout { title, blocks, .. } => {
            collect_inline_urls(title, out);
            blocks.iter().for_each(|b| collect_block_urls(b, out));
        }
        Block::List { items, .. } => items
            .iter()
            .flat_map(|i| i.blocks.iter())
            .for_each(|b| collect_block_urls(b, out)),
        Block::Table { headers, rows, .. } => {
            headers.iter().for_each(|c| collect_inline_urls(c, out));
            rows.iter()
                .flat_map(|r| r.iter())
                .for_each(|c| collect_inline_urls(c, out));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{is_broken, Anchors};

    fn anchors(src: &str) -> Anchors {
        let titles: Vec<String> = crate::ipc::sections::list_sections_for(src, false)
            .into_iter()
            .map(|s| s.title)
            .collect();
        Anchors::new(src, titles.iter().map(String::as_str))
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rmdv-link-check-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("here.md"), "# Top\n\n## Next Part\n").unwrap();
        std::fs::write(d.join("other file.md"), "x").unwrap();
        d
    }

    #[test]
    fn missing_local_files_are_broken_and_present_ones_are_not() {
        let d = dir("files");
        let cur = d.join("here.md");
        let a = anchors(&std::fs::read_to_string(&cur).unwrap());
        let b = |u: &str| is_broken(u, &a, Some(&cur));
        assert!(!b("other%20file.md"));
        assert!(!b("other file.md#anything"));
        assert!(!b("./here.md"));
        assert!(b("nope.md"));
        assert!(b("sub/nope.md#top"));
    }

    #[test]
    fn fragments_are_checked_against_this_document() {
        let d = dir("fragments");
        let cur = d.join("here.md");
        let a = anchors(&std::fs::read_to_string(&cur).unwrap());
        let b = |u: &str| is_broken(u, &a, Some(&cur));
        assert!(!b("#top"));
        assert!(!b("#next-part"));
        assert!(b("#no-such-heading"));
        assert!(!b("#"));
    }

    #[test]
    fn footnotes_and_block_ids_are_fragments_too() {
        let a = anchors("Text[^n1] here ^blk\n\n[^n1]: The note.\n");
        let b = |u: &str| is_broken(u, &a, None);
        assert!(!b("#^n1"));
        assert!(!b("#^blk"));
        assert!(b("#^gone"));
        assert!(b("#^1"));
        let a = anchors("Text^[An inline note.]\n");
        assert!(!is_broken("#^1", &a, None));
    }

    #[test]
    fn web_links_other_schemes_and_unresolved_wikilinks() {
        let a = anchors("");
        let b = |u: &str| is_broken(u, &a, None);
        assert!(!b("https://example.com/missing"));
        assert!(!b("mailto:a@b.c"));
        assert!(!b("obsidian:open?vault=x"));
        assert!(b("wiki:Nowhere"));
    }
}
