//! One file's text, prepared once and reused for every query on it.

/// Lowercase `text` without moving a byte, so an offset into the result is an
/// offset into `text`. A char whose lowercase form has another UTF-8 length
/// (`İ`, `ẞ`, the Kelvin sign) stays as it is. Queries go through the same
/// function, so such a char still matches itself.
pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii() {
            out.push(ch.to_ascii_lowercase());
            continue;
        }
        let mut lower = ch.to_lowercase();
        match (lower.next(), lower.next()) {
            (Some(low), None) if low.len_utf8() == ch.len_utf8() => out.push(low),
            _ => out.push(ch),
        }
    }
    out
}

/// Scripts written without spaces: every char is its own word, so a match
/// inside a run of them is as good as a match at its edge.
pub fn is_unspaced(ch: char) -> bool {
    matches!(ch as u32,
        0x0E00..=0x0EFF        // Thai, Lao
        | 0x1000..=0x109F      // Myanmar
        | 0x1780..=0x17FF      // Khmer
        | 0x3040..=0x30FF      // Kana
        | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF // Han
        | 0xAC00..=0xD7AF      // Hangul
        | 0x20000..=0x3FFFF)
}

/// How well a match sits on word edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    Inside,
    Prefix,
    Word,
}

impl Fit {
    pub fn weight(self) -> f32 {
        match self {
            Fit::Word => 1.0,
            Fit::Prefix => 0.7,
            Fit::Inside => 0.25,
        }
    }
}

/// The [`Fit`] of `text[start..end]`; both offsets are char boundaries.
pub fn fit(text: &str, start: usize, end: usize) -> Fit {
    let joins = |a: Option<char>, b: Option<char>| match (a, b) {
        (Some(a), Some(b)) => {
            a.is_alphanumeric() && b.is_alphanumeric() && !is_unspaced(a) && !is_unspaced(b)
        }
        _ => false,
    };
    let inner = &text[start..end];
    if joins(text[..start].chars().next_back(), inner.chars().next()) {
        Fit::Inside
    } else if joins(inner.chars().next_back(), text[end..].chars().next()) {
        Fit::Prefix
    } else {
        Fit::Word
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    /// 0-based line.
    pub line: usize,
    pub level: u8,
    pub title: String,
}

#[derive(Debug)]
pub struct Doc {
    pub text: String,
    /// [`fold`] of `text`: same byte offsets.
    pub folded: String,
    /// Byte offset of the start of each line.
    line_starts: Vec<usize>,
    /// In line order; empty unless the file is Markdown.
    pub headings: Vec<Heading>,
}

impl Doc {
    pub fn new(text: String, markdown: bool) -> Self {
        let folded = fold(&text);
        let line_starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        let headings = if markdown {
            headings(&text)
        } else {
            Vec::new()
        };
        Self {
            text,
            folded,
            line_starts,
            headings,
        }
    }

    /// Heap bytes this document keeps alive, near enough for a budget.
    pub fn bytes(&self) -> usize {
        self.text.capacity()
            + self.folded.capacity()
            + self.line_starts.capacity() * size_of::<usize>()
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// 0-based line holding byte `at`.
    pub fn line_of(&self, at: usize) -> usize {
        self.line_starts.partition_point(|&start| start <= at) - 1
    }

    /// End of 0-based `line`, past its newline.
    pub fn line_end(&self, line: usize) -> usize {
        self.line_starts
            .get(line + 1)
            .copied()
            .unwrap_or(self.text.len())
    }

    /// 0-based `line` without its line ending.
    pub fn line(&self, line: usize) -> &str {
        self.text[self.line_starts[line]..self.line_end(line)].trim_end_matches(['\n', '\r'])
    }

    pub fn is_heading(&self, line: usize) -> bool {
        self.headings
            .binary_search_by_key(&line, |heading| heading.line)
            .is_ok()
    }

    /// Titles of the headings `line` sits under, outermost first. A heading is
    /// not under itself.
    pub fn section(&self, line: usize) -> Vec<&str> {
        let mut path: Vec<&Heading> = Vec::new();
        let mut below = if self.is_heading(line) {
            let at = self.headings.partition_point(|h| h.line < line);
            self.headings[at].level
        } else {
            u8::MAX
        };
        for heading in self.headings.iter().rev().filter(|h| h.line < line) {
            if heading.level < below {
                below = heading.level;
                path.push(heading);
            }
        }
        path.iter().rev().map(|h| h.title.as_str()).collect()
    }
}

/// A line scan for headings: enough to say where a match is, without a full
/// parse of every file in the folder. Skips front matter and fenced code.
fn headings(text: &str) -> Vec<Heading> {
    let mut out = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut front_matter = false;
    let mut previous = "";
    for (line, raw) in text.lines().enumerate() {
        let body = raw.trim_end();
        if line == 0 && body == "---" {
            front_matter = true;
            continue;
        }
        if front_matter {
            front_matter = !matches!(body, "---" | "...");
            continue;
        }
        let indent = body.len() - body.trim_start_matches(' ').len();
        let body = body.trim_start_matches(' ');
        let before = std::mem::take(&mut previous);
        if indent > 3 && fence.is_none() {
            continue;
        }
        let mark = body.chars().next().unwrap_or(' ');
        let run = body.chars().take_while(|&c| c == mark).count();
        if let Some((open, len)) = fence {
            if mark == open && run >= len && body.len() == run {
                fence = None;
            }
            continue;
        }
        match mark {
            '`' | '~' if run >= 3 => fence = Some((mark, run)),
            '#' if run <= 6 && body[run..].starts_with([' ', '\t']) => {
                push_heading(&mut out, line, run as u8, &body[run..]);
            }
            // An underlined heading; the title is the line above.
            '=' | '-' if run == body.len() && !before.is_empty() => {
                push_heading(&mut out, line - 1, if mark == '=' { 1 } else { 2 }, before);
            }
            // A list item, quote or table row is not an underlined title.
            '-' | '*' | '+' | '>' | '|' | '#' | ' ' => {}
            _ => previous = body,
        }
    }
    out
}

fn push_heading(out: &mut Vec<Heading>, line: usize, level: u8, raw: &str) {
    let raw = raw.trim();
    // A closing run of #s counts only after a space ("C#" keeps its own).
    let open = raw.trim_end_matches('#');
    let raw = if open.is_empty() || open.ends_with(' ') {
        open.trim_end()
    } else {
        raw
    };
    let title: String = raw.chars().filter(|c| !matches!(c, '*' | '`')).collect();
    if !title.is_empty() {
        out.push(Heading { line, level, title });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_keeps_every_byte_offset() {
        for text in ["Hello", "ÀÉÎ Σίσυφος", "İstanbul ẞ K", "設定 Setup", "ﬁn"] {
            let folded = fold(text);
            assert_eq!(folded.len(), text.len(), "{text}");
            let at = |s: &str| s.char_indices().map(|(i, _)| i).collect::<Vec<_>>();
            assert_eq!(at(&folded), at(text), "{text}");
        }
        assert_eq!(fold("ÀÉ Σ"), "àé σ");
    }

    #[test]
    fn fit_reads_word_edges_and_treats_cjk_chars_as_words() {
        let at = |text: &str, needle: &str| {
            let start = text.find(needle).unwrap();
            fit(text, start, start + needle.len())
        };
        assert_eq!(at("the cat sat", "cat"), Fit::Word);
        assert_eq!(at("(cat)", "cat"), Fit::Word);
        assert_eq!(at("category", "cat"), Fit::Prefix);
        assert_eq!(at("concat", "cat"), Fit::Inside);
        assert_eq!(at("重新設定密碼", "設定"), Fit::Word);
        assert_eq!(at("使用token登入", "token"), Fit::Word);
    }

    #[test]
    fn sections_follow_the_heading_tree() {
        let doc = Doc::new(
            "---\n# not a heading\n---\n# Guide\nintro\n## Install ##\n```sh\n# comment\n```\n\
             ### `macOS`\nbrew\n## Use C#\nrun\nTitle\n=====\nend\n- item\n---\nlast"
                .into(),
            true,
        );
        let titles: Vec<_> = doc
            .headings
            .iter()
            .map(|h| (h.line, h.level, h.title.as_str()))
            .collect();
        assert_eq!(
            titles,
            [
                (3, 1, "Guide"),
                (5, 2, "Install"),
                (9, 3, "macOS"),
                (11, 2, "Use C#"),
                (13, 1, "Title"),
            ]
        );
        assert_eq!(doc.section(10), ["Guide", "Install", "macOS"]);
        assert_eq!(doc.section(9), ["Guide", "Install"]);
        assert_eq!(doc.section(12), ["Guide", "Use C#"]);
        assert_eq!(doc.section(18), ["Title"]);
        assert!(doc.section(0).is_empty());
    }

    #[test]
    fn lines_split_on_either_ending() {
        let doc = Doc::new("a\r\nbé\n\nlast".into(), false);
        assert_eq!(doc.line_count(), 4);
        let lines: Vec<_> = (0..4).map(|i| doc.line(i)).collect();
        assert_eq!(lines, ["a", "bé", "", "last"]);
        assert_eq!(doc.line_of(0), 0);
        assert_eq!(doc.line_of(3), 1);
        assert_eq!(doc.line_of(doc.text.len()), 3);
    }
}
