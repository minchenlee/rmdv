use crate::ast::{HlSpan, HlStyle};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use streaming_iterator::StreamingIterator;
use tree_sitter::{Language, Parser, Query, QueryCursor};

/// Per-language cache of the parsed `Language` plus its **compiled** highlight
/// `Query`. Compiling a tree-sitter query (parsing the `.scm` DSL) is expensive;
/// caching the `Arc<Query>` turns per-call recompilation into a one-time cost.
type LangEntry = (Language, std::sync::Arc<Query>);

fn lang_cache() -> &'static Mutex<HashMap<String, Option<LangEntry>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<LangEntry>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Whether a line starts deeper than the YAML and Markdown grammars can keep
/// track of: they save one entry per open level in a fixed 1024-byte buffer,
/// and tree-sitter aborts the process when that overflows. Such code shows
/// without colors.
fn indents_too_deep(lang: &str, code: &str) -> bool {
    const MAX_COLUMNS: usize = 128;
    let lang = lang.trim().to_ascii_lowercase();
    matches!(lang.as_str(), "yaml" | "yml" | "markdown" | "md")
        && code.lines().any(|line| {
            line.bytes()
                .take_while(|b| b" \t-?>*+0123456789.)".contains(b))
                .count()
                > MAX_COLUMNS
        })
}

/// Whether code in `lang` gets colors.
pub fn knows(lang: &str) -> bool {
    entry(lang).is_some()
}

fn entry(lang: &str) -> Option<LangEntry> {
    let key = lang.trim().to_ascii_lowercase();
    let mut guard = lang_cache().lock().unwrap();
    guard
        .entry(key.clone())
        .or_insert_with(|| {
            let (language, queries) = lang_for(&key)?;
            let query = Query::new(&language, queries).ok()?;
            Some((language, std::sync::Arc::new(query)))
        })
        .clone()
}

/// The styled captures of `query` in `code` (within `range`, when given),
/// unsorted.
fn captures(
    query: &Query,
    tree: &tree_sitter::Tree,
    code: &str,
    range: Option<std::ops::Range<usize>>,
    out: &mut Vec<HlSpan>,
) {
    let mut cursor = QueryCursor::new();
    if let Some(r) = range {
        cursor.set_byte_range(r);
    }
    let mut matches = cursor.matches(query, tree.root_node(), code.as_bytes());
    while let Some(m) = matches.next() {
        for cap in m.captures {
            let name = &query.capture_names()[cap.index as usize];
            let style = capture_to_style(name);
            if matches!(style, HlStyle::Plain) {
                continue;
            }
            let r = cap.node.byte_range();
            if r.start >= r.end {
                continue;
            }
            out.push(HlSpan { range: r, style });
        }
    }
}

/// Innermost / most specific capture wins: shorter ranges first at any start,
/// then earlier starts overall. Anything that overlaps a span already claimed
/// is dropped, so the spans are ascending and disjoint and a reader of part of
/// the code can start at any of them.
fn sort_spans(out: &mut Vec<HlSpan>) {
    out.sort_by_key(|s| (s.range.start, s.range.end - s.range.start));
    let mut claimed = 0;
    out.retain(|s| {
        let free = s.range.start >= claimed;
        if free {
            claimed = s.range.end;
        }
        free
    });
}

pub fn highlight(lang: &str, code: &str) -> Vec<HlSpan> {
    let Some((language, query)) = entry(lang) else {
        return Vec::new();
    };
    if indents_too_deep(lang, code) {
        return Vec::new();
    }
    let mut parser = Parser::new();
    if parser.set_language(&language).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(code, None) else {
        return Vec::new();
    };
    let mut out: Vec<HlSpan> = Vec::new();
    captures(&query, &tree, code, None, &mut out);
    sort_spans(&mut out);
    out
}

/// The highlight of one code block that is being edited (MDV-051 M4). It
/// keeps the syntax tree: after an edit it reparses with the old tree and
/// queries only the lines whose tree changed, so a key in a 200-line block
/// costs about 0.15 ms instead of a full highlight (about 3.5 ms).
#[derive(Default)]
pub struct Incremental {
    lang: String,
    state: Option<(Parser, tree_sitter::Tree, std::sync::Arc<Query>)>,
    text: String,
    spans: Vec<HlSpan>,
    /// Parses from scratch (a new language or the first text).
    full_parses: u32,
}

fn point_at(text: &str, byte: usize) -> tree_sitter::Point {
    let before = &text.as_bytes()[..byte];
    let row = before.iter().filter(|&&b| b == b'\n').count();
    let col = byte
        - before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |p| p + 1);
    tree_sitter::Point::new(row, col)
}

impl Incremental {
    /// How many times this highlighter parsed from scratch.
    pub fn full_parses(&self) -> u32 {
        self.full_parses
    }

    /// The spans of `code` in `lang`, the same as `highlight(lang, code)`
    /// gives, up to spans that the renderer's cursor walk drops.
    pub fn update(&mut self, lang: &str, code: &str) -> &[HlSpan] {
        if indents_too_deep(lang, code) {
            // The next code that is safe to parse starts afresh.
            *self = Self {
                full_parses: self.full_parses,
                ..Self::default()
            };
            return &self.spans;
        }
        let key = lang.trim().to_ascii_lowercase();
        if key != self.lang {
            self.lang = key.clone();
            self.state = None;
            self.text.clear();
            self.spans.clear();
            self.full_parses += 1;
            self.state = entry(&key).and_then(|(language, query)| {
                let mut parser = Parser::new();
                parser.set_language(&language).ok()?;
                let tree = parser.parse(code, None)?;
                let mut out = Vec::new();
                captures(&query, &tree, code, None, &mut out);
                sort_spans(&mut out);
                self.spans = out;
                Some((parser, tree, query))
            });
            self.text = code.to_string();
            return &self.spans;
        }
        if code == self.text {
            return &self.spans;
        }
        let Some((parser, tree, query)) = self.state.as_mut() else {
            self.text = code.to_string();
            return &self.spans;
        };
        // The changed span: common prefix and suffix, on char boundaries.
        let old = self.text.as_str();
        let mut start = old
            .bytes()
            .zip(code.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        while !old.is_char_boundary(start) || !code.is_char_boundary(start) {
            start -= 1;
        }
        let max_tail = old.len().min(code.len()) - start;
        let mut tail = old
            .bytes()
            .rev()
            .zip(code.bytes().rev())
            .take(max_tail)
            .take_while(|(a, b)| a == b)
            .count();
        while !old.is_char_boundary(old.len() - tail) || !code.is_char_boundary(code.len() - tail) {
            tail -= 1;
        }
        let (old_end, new_end) = (old.len() - tail, code.len() - tail);
        tree.edit(&tree_sitter::InputEdit {
            start_byte: start,
            old_end_byte: old_end,
            new_end_byte: new_end,
            start_position: point_at(old, start),
            old_end_position: point_at(old, old_end),
            new_end_position: point_at(code, new_end),
        });
        let Some(new_tree) = parser.parse(code, Some(tree)) else {
            self.state = None;
            self.text = code.to_string();
            self.spans.clear();
            return &self.spans;
        };
        // Requery the edited bytes and every range whose tree changed,
        // widened to whole lines.
        let (mut lo, mut hi) = (start, new_end);
        for r in tree.changed_ranges(&new_tree) {
            lo = lo.min(r.start_byte);
            hi = hi.max(r.end_byte);
        }
        let hi = hi.min(code.len());
        let lo = code[..lo.min(code.len())].rfind('\n').map_or(0, |p| p + 1);
        let hi = code[hi..].find('\n').map_or(code.len(), |p| hi + p);
        let delta = new_end as isize - old_end as isize;
        // In place: a long block has thousands of spans and this runs per
        // key (gate 3).
        let mut out = std::mem::take(&mut self.spans);
        out.retain_mut(|s| {
            if s.range.start >= old_end {
                s.range = (s.range.start as isize + delta) as usize
                    ..(s.range.end as isize + delta) as usize;
            } else if s.range.end > start {
                return false;
            }
            s.range.end <= lo || s.range.start >= hi
        });
        captures(query, &new_tree, code, Some(lo..hi), &mut out);
        sort_spans(&mut out);
        out.dedup_by(|a, b| a.range == b.range && a.style == b.style);
        *tree = new_tree;
        self.spans = out;
        self.text = code.to_string();
        &self.spans
    }
}

/// C++ highlights = C base query + C++-specific query (the upstream `.scm`
/// files are split this way). Combined once and leaked to `'static`.
fn cpp_highlight_query() -> &'static str {
    static Q: OnceLock<String> = OnceLock::new();
    Q.get_or_init(|| {
        format!(
            "{}\n{}",
            tree_sitter_c::HIGHLIGHT_QUERY,
            tree_sitter_cpp::HIGHLIGHT_QUERY
        )
    })
    .as_str()
}

fn lang_for(name: &str) -> Option<(Language, &'static str)> {
    let n = name.trim().to_ascii_lowercase();
    match n.as_str() {
        "rust" | "rs" => Some((
            tree_sitter_rust::LANGUAGE.into(),
            tree_sitter_rust::HIGHLIGHTS_QUERY,
        )),
        "python" | "py" => Some((
            tree_sitter_python::LANGUAGE.into(),
            tree_sitter_python::HIGHLIGHTS_QUERY,
        )),
        "js" | "javascript" | "jsx" | "mjs" | "cjs" => Some((
            tree_sitter_javascript::LANGUAGE.into(),
            tree_sitter_javascript::HIGHLIGHT_QUERY,
        )),
        "ts" | "typescript" | "tsx" => Some((
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            tree_sitter_typescript::HIGHLIGHTS_QUERY,
        )),
        "go" => Some((
            tree_sitter_go::LANGUAGE.into(),
            tree_sitter_go::HIGHLIGHTS_QUERY,
        )),
        "c" | "h" => Some((
            tree_sitter_c::LANGUAGE.into(),
            tree_sitter_c::HIGHLIGHT_QUERY,
        )),
        "cpp" | "c++" | "cc" | "cxx" | "hpp" | "hxx" | "hh" => Some((
            tree_sitter_cpp::LANGUAGE.into(),
            // The C++ grammar's highlight query only covers C++-specific nodes;
            // it inherits the C query for the shared subset. Concatenate both.
            cpp_highlight_query(),
        )),
        "java" => Some((
            tree_sitter_java::LANGUAGE.into(),
            tree_sitter_java::HIGHLIGHTS_QUERY,
        )),
        "sql" => Some((
            tree_sitter_sequel::LANGUAGE.into(),
            tree_sitter_sequel::HIGHLIGHTS_QUERY,
        )),
        "sh" | "bash" | "shell" | "zsh" => Some((
            tree_sitter_bash::LANGUAGE.into(),
            tree_sitter_bash::HIGHLIGHT_QUERY,
        )),
        "json" => Some((
            tree_sitter_json::LANGUAGE.into(),
            tree_sitter_json::HIGHLIGHTS_QUERY,
        )),
        "html" | "htm" => Some((
            tree_sitter_html::LANGUAGE.into(),
            tree_sitter_html::HIGHLIGHTS_QUERY,
        )),
        "md" | "markdown" => Some((
            tree_sitter_md::LANGUAGE.into(),
            tree_sitter_md::HIGHLIGHT_QUERY_BLOCK,
        )),
        "yaml" | "yml" => Some((
            tree_sitter_yaml::LANGUAGE.into(),
            tree_sitter_yaml::HIGHLIGHTS_QUERY,
        )),
        "toml" => Some((
            tree_sitter_toml_ng::LANGUAGE.into(),
            tree_sitter_toml_ng::HIGHLIGHTS_QUERY,
        )),
        _ => None,
    }
}

use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Most blocks the cache keeps.
const CACHE_MAX: usize = 200;
/// Most memory the kept spans take together: the colors of roughly 5 MB of
/// code. The oldest make room for new ones. Code that finds no room is
/// colored all the same, only worked out again the next time.
pub const CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default)]
pub struct HlCache {
    map: HashMap<(String, u64), Vec<HlSpan>>,
    order: VecDeque<(String, u64)>,
    /// What the spans in `map` take.
    bytes: usize,
}

fn span_bytes(spans: &Vec<HlSpan>) -> usize {
    spans.capacity() * std::mem::size_of::<HlSpan>()
}

impl HlCache {
    pub fn highlight(&mut self, lang: &str, code: &str) -> Vec<HlSpan> {
        self.cached(lang, code).unwrap_or_else(|| {
            let spans = highlight(lang, code);
            self.keep(lang, code, spans.clone());
            spans
        })
    }

    fn key(lang: &str, code: &str) -> (String, u64) {
        let mut h = DefaultHasher::new();
        code.hash(&mut h);
        (lang.to_ascii_lowercase(), h.finish())
    }

    /// Spans worked out before, if they are still kept.
    pub fn cached(&self, lang: &str, code: &str) -> Option<Vec<HlSpan>> {
        self.map.get(&Self::key(lang, code)).cloned()
    }

    /// Keep `spans`, what [`highlight`] made of `code`.
    pub fn keep(&mut self, lang: &str, code: &str, mut spans: Vec<HlSpan>) {
        spans.shrink_to_fit();
        let bytes = span_bytes(&spans);
        // More than everything else together: keeping it would empty the
        // cache for one block.
        if bytes > CACHE_MAX_BYTES {
            return;
        }
        let key = Self::key(lang, code);
        if self.map.contains_key(&key) {
            return;
        }
        while self.map.len() >= CACHE_MAX || self.bytes + bytes > CACHE_MAX_BYTES {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(spans) = self.map.remove(&old) {
                self.bytes -= span_bytes(&spans);
            }
        }
        self.bytes += bytes;
        self.order.push_back(key.clone());
        self.map.insert(key, spans);
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Memory the kept spans take, at most [`CACHE_MAX_BYTES`].
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

fn capture_to_style(name: &str) -> HlStyle {
    let base = name.split('.').next().unwrap_or(name);
    match base {
        "keyword" => HlStyle::Keyword,
        "type" => HlStyle::Type,
        "function" | "method" => HlStyle::Function,
        "string" => HlStyle::String,
        "number" => HlStyle::Number,
        "comment" => HlStyle::Comment,
        "operator" => HlStyle::Operator,
        "constant" => HlStyle::Constant,
        "variable" => HlStyle::Variable,
        "punctuation" => HlStyle::Punctuation,
        _ => HlStyle::Plain,
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    fn spans(count: usize) -> Vec<HlSpan> {
        let span = |i| HlSpan {
            range: i..i + 1,
            style: HlStyle::Keyword,
        };
        (0..count).map(span).collect()
    }

    const PER_MB: usize = 1024 * 1024 / std::mem::size_of::<HlSpan>();

    fn held(cache: &HlCache) -> usize {
        cache.map.values().map(span_bytes).sum()
    }

    /// Every save of a long code block is new code to the cache.
    #[test]
    fn versions_of_a_huge_block_stay_within_the_byte_budget() {
        let mut cache = HlCache::default();
        for version in 0..100 {
            cache.keep("rust", &format!("版本 {version}"), spans(5 * PER_MB));
            assert!(cache.bytes() <= CACHE_MAX_BYTES);
            assert_eq!(cache.bytes(), held(&cache));
        }
        assert_eq!(cache.len(), 6);
        assert_eq!(cache.order.len(), 6);
        // The newest are the ones kept.
        assert!(cache.cached("rust", "版本 93").is_none());
        for version in 94..100 {
            assert!(cache.cached("Rust", &format!("版本 {version}")).is_some());
        }
    }

    #[test]
    fn small_blocks_are_bounded_by_their_number() {
        let mut cache = HlCache::default();
        for i in 0..CACHE_MAX + 50 {
            cache.keep("rust", &i.to_string(), spans(3));
        }
        assert_eq!(cache.len(), CACHE_MAX);
        assert_eq!(cache.bytes(), held(&cache));
        assert!(cache.cached("rust", "49").is_none());
        assert!(cache.cached("rust", "50").is_some());
    }

    #[test]
    fn a_block_over_the_budget_evicts_nothing_and_is_still_colored() {
        let mut cache = HlCache::default();
        let small = cache.highlight("rust", "fn main() {}");
        cache.keep("rust", "huge", spans(33 * PER_MB));
        assert!(cache.cached("rust", "huge").is_none());
        assert_eq!(cache.cached("rust", "fn main() {}"), Some(small.clone()));
        assert_eq!(cache.highlight("rust", "fn main() {}"), small);
    }

    #[test]
    fn keeping_the_same_code_twice_counts_once() {
        let mut cache = HlCache::default();
        cache.keep("rust", "a", spans(10));
        let bytes = cache.bytes();
        cache.keep("rust", "a", spans(10));
        assert_eq!((cache.len(), cache.bytes()), (1, bytes));
    }
}

#[cfg(test)]
mod ts_smoke {
    #[test]
    fn spans_are_ascending_and_disjoint() {
        let code = "/// Doc\nfn f<'a>(x: &'a str) -> String { format!(\"{x}\\n\") } // end";
        let spans = super::highlight("rust", code);
        assert!(spans.len() > 5);
        assert!(spans.windows(2).all(|w| w[0].range.end <= w[1].range.start));
    }

    #[test]
    fn new_grammars_emit_spans() {
        for (lang, code) in [
            (
                "cpp",
                "#include <vector>\nint main() { std::vector<int> v; return 0; }",
            ),
            (
                "java",
                "public class A { public static void main(String[] a) { int x = 1; } }",
            ),
            (
                "sql",
                "SELECT id, name FROM users WHERE age > 18 ORDER BY name;",
            ),
        ] {
            let spans = super::highlight(lang, code);
            assert!(!spans.is_empty(), "{lang} produced no highlight spans");
        }
    }
}

#[cfg(test)]
mod incremental_tests {
    use super::*;

    /// The style of each byte as the reader paints it (its cursor walk).
    fn paint(code: &str, spans: &[HlSpan]) -> Vec<Option<HlStyle>> {
        let mut out = vec![None; code.len()];
        let mut cursor = 0;
        for s in spans {
            if s.range.start < cursor || s.range.end > code.len() {
                continue;
            }
            for b in &mut out[s.range.clone()] {
                *b = Some(s.style);
            }
            cursor = s.range.end;
        }
        out
    }

    /// `robustness` covers the same limit for a block that is only read.
    #[test]
    fn deep_indents_are_edited_without_colors() {
        let deep = "- ".repeat(5_000) + "a";
        let mut inc = Incremental::default();
        assert!(inc.update("yaml", &deep).is_empty());
        assert!(!inc.update("yaml", "a: 1").is_empty());
        assert!(inc.update("yaml", &deep).is_empty());
        assert!(!inc.update("yaml", "a: 1").is_empty());
    }

    #[test]
    fn rich_blocks_highlight_incremental_matches_a_full_highlight() {
        let mut code = String::new();
        for i in 0..40 {
            code.push_str(&format!(
                "fn f{i}(x: u32) -> u32 {{ let s = \"a{i}\"; x * {i} }}\n"
            ));
        }
        let mut inc = Incremental::default();
        assert_eq!(
            paint(&code, inc.update("rust", &code)),
            paint(&code, &highlight("rust", &code))
        );
        // Inserts and deletes, including ones that open and close a string
        // or a block comment across many lines.
        let mut seed = 7u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let pieces = ["x", "\"", "/*", "*/", "\n", "{", "}", "let ", "é", "中"];
        for step in 0..300 {
            let mut at = next() % (code.len() + 1);
            while !code.is_char_boundary(at) {
                at -= 1;
            }
            if next() % 3 == 0 && at < code.len() {
                let mut end = (at + 1 + next() % 6).min(code.len());
                while !code.is_char_boundary(end) {
                    end += 1;
                }
                code.replace_range(at..end, "");
            } else {
                code.insert_str(at, pieces[next() % pieces.len()]);
            }
            let got = paint(&code, inc.update("rust", &code));
            let want = paint(&code, &highlight("rust", &code));
            assert_eq!(got, want, "step {step}: {code:?}");
        }
        // Another language starts over.
        assert_eq!(
            paint(&code, inc.update("python", &code)),
            paint(&code, &highlight("python", &code))
        );
    }
}
