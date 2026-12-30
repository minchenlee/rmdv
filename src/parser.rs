use crate::ast::{Align, Block, BlockId, DiagramKind, Inline, InlineTag, ListItem};
use crate::compat::{Attrs, BlockTag, FILLER};
use pulldown_cmark::{Alignment, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Where a block starts in the source, and for a Markdown quote or list, where
/// the blocks in it start. Everything else, a callout or an HTML list too, is
/// a leaf.
#[derive(Clone, Debug)]
pub(crate) enum BlockLoc {
    Leaf(u32),
    Quote(u32, Vec<BlockLoc>),
    List(u32, Vec<Vec<BlockLoc>>),
}

impl BlockLoc {
    pub(crate) fn offset(&self) -> u32 {
        match self {
            Self::Leaf(o) | Self::Quote(o, _) | Self::List(o, _) => *o,
        }
    }

    pub(crate) fn shift(&mut self, delta: i64) {
        let adj = |o: &mut u32| *o = (*o as i64 + delta).max(0) as u32;
        match self {
            Self::Leaf(o) => adj(o),
            Self::Quote(o, children) => {
                adj(o);
                for c in children {
                    c.shift(delta);
                }
            }
            Self::List(o, items) => {
                adj(o);
                for item in items {
                    for c in item {
                        c.shift(delta);
                    }
                }
            }
        }
    }

    fn map_back(&mut self, inserts: &[u32]) {
        match self {
            Self::Leaf(o) => *o = map_offset_back(*o, inserts),
            Self::Quote(o, children) => {
                *o = map_offset_back(*o, inserts);
                for c in children {
                    c.map_back(inserts);
                }
            }
            Self::List(o, items) => {
                *o = map_offset_back(*o, inserts);
                for item in items {
                    for c in item {
                        c.map_back(inserts);
                    }
                }
            }
        }
    }
}

pub fn parse(src: &str) -> (Vec<(BlockId, Block)>, Vec<u32>) {
    let (blocks, offsets, _) = parse_impl(src, false);
    (blocks, offsets)
}

/// Read a whole web page: its text, headings, lists, tables, code and
/// images, without its styles and scripts. Unlike HTML inside Markdown, the
/// text between the tags is only text.
pub fn parse_html(src: &str) -> (Vec<(BlockId, Block)>, Vec<u32>) {
    let mut state = ParseState {
        page: true,
        ..ParseState::default()
    };
    // Where the outermost open element starts.
    let mut open_at = 0;
    for (at, piece) in crate::compat::page_pieces(src) {
        let was_open = !state.stack.is_empty();
        state.html_piece(piece, &mut String::new());
        let from = if was_open { open_at } else { at as u32 };
        state.offsets.resize(state.blocks.len(), from);
        if !was_open || state.stack.is_empty() {
            open_at = at as u32;
        }
    }
    state.finish();
    state.offsets.resize(state.blocks.len(), open_at);
    let blocks = (state.blocks.into_iter().enumerate())
        .map(|(i, block)| (BlockId(i as u64), block))
        .collect();
    (blocks, state.offsets)
}

/// [`parse`], with where every block inside quotes and lists starts too.
pub(crate) fn parse_with_locs(src: &str) -> (Vec<(BlockId, Block)>, Vec<u32>, Vec<BlockLoc>) {
    parse_impl(src, true)
}

fn parse_impl(src: &str, record_locs: bool) -> (Vec<(BlockId, Block)>, Vec<u32>, Vec<BlockLoc>) {
    let body = strip_frontmatter(src);
    // Offsets are bytes into the whole `src`, front matter included, so a
    // block's line matches the file (MDV-042: they were shifted up by the
    // front matter's lines).
    let front_matter = (src.len() - body.len()) as u32;
    let (mut blocks, mut offsets, mut locs) = read_blocks(body, record_locs);
    // Inline footnotes, wikilinks, highlights and image embeds (other apps'
    // syntax).
    inline_footnotes(&mut blocks, &mut offsets);
    if record_locs {
        let end = offsets.last().copied().unwrap_or(0);
        locs.resize(blocks.len(), BlockLoc::Leaf(end));
    }
    let (blocks, mut offsets, mut locs) = enrich_blocks(blocks, offsets, locs);
    if front_matter > 0 {
        for off in &mut offsets {
            *off += front_matter;
        }
        for loc in &mut locs {
            loc.shift(front_matter as i64);
        }
    }
    let blocks: Vec<(BlockId, Block)> = blocks
        .into_iter()
        .enumerate()
        .map(|(pos, b)| (block_id(pos, &b), b))
        .collect();
    (blocks, offsets, locs)
}

/// The blocks of `src`, which has no front matter, and where each starts.
/// Inline text is still as CommonMark reads it; see [`enrich_blocks`]. The
/// last list is empty unless `record_locs`.
fn read_blocks(src: &str, record_locs: bool) -> (Vec<Block>, Vec<u32>, Vec<BlockLoc>) {
    // Comments and TeX delimiters of other apps; same length, like the
    // dollar signs below.
    let masked = crate::compat::mask_source(src);
    let src = masked.as_ref();
    // CommonMark's flanking rules refuse to close `*`/`**` when the closing
    // delimiter sits between punctuation (e.g. `）`) and a letter (e.g. `的`)
    // with no surrounding spaces — common in Chinese/Japanese/Korean prose,
    // which doesn't use spaces. Insert a synthetic marker next to such a
    // delimiter so the parser closes the emphasis. `inserts` records the
    // byte positions (in the rewritten string) so block offsets can be mapped
    // back to coordinates in the original `src`. See issue #6.
    let (cooked, inserts, synthetic_markers) = preprocess_cjk_emphasis(src);
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_SMART_PUNCTUATION);
    opts.insert(Options::ENABLE_MATH);
    opts.insert(Options::ENABLE_FOOTNOTES);
    let mut urls = BareUrls::find(&cooked, synthetic_markers);
    // Same-length rewrite, so no offset mapping is needed (see the function).
    let (cooked, dollar_marker) = mask_currency_dollars(cooked, opts);
    let parser = Parser::new_ext(&cooked, opts).into_offset_iter();
    let mut state = ParseState {
        synthetic_markers,
        dollar_marker,
        record_locs,
        ..ParseState::default()
    };
    let mut pending_offset: Option<u32> = None;
    for (ev, range) in parser {
        if matches!(ev, Event::Start(_)) && state.stack.is_empty() {
            pending_offset = Some(range.start as u32);
        }
        if state.flatten(&ev) {
            continue;
        }
        state.here = range.start as u32;
        let before_len = state.blocks.len();
        let take_offset = pending_offset;
        let clean = |s: &str| state.clean_synthetic_marker(s.to_string());
        match urls.link(ev, &range, &cooked, state.may_link(), clean) {
            Linked::No(ev) => state.handle(ev, range.start as u32),
            Linked::Parts(parts) => {
                for (part, at) in parts {
                    state.push_inline(part, at as u32, true);
                }
            }
        }
        if state.blocks.len() > before_len {
            for _ in before_len..state.blocks.len() {
                let off = state
                    .emitted_offsets
                    .pop_front()
                    .unwrap_or_else(|| take_offset.or(Some(range.start as u32)).unwrap_or(0));
                state.offsets.push(off);
            }
            pending_offset = None;
        }
    }
    // Frames a document leaves open (an `<aside>` never closed) still show.
    let before_len = state.blocks.len();
    state.finish();
    for _ in before_len..state.blocks.len() {
        let off = state
            .emitted_offsets
            .pop_front()
            .or(pending_offset)
            .unwrap_or(0);
        state.offsets.push(off);
    }
    // Map block offsets from rewritten coordinates back onto the original `src`.
    if !inserts.is_empty() {
        for off in &mut state.offsets {
            *off = map_offset_back(*off, &inserts);
        }
        for loc in &mut state.locs {
            loc.map_back(&inserts);
        }
    }
    (state.blocks, state.offsets, state.locs)
}

/// The bare web addresses of a document, linked as its events go by.
struct BareUrls {
    ranges: Vec<std::ops::Range<usize>>,
    /// The first of them that no event has passed yet.
    next: usize,
    /// Text of the addresses, kept from before any dollar sign is masked.
    text: Vec<String>,
    /// The last address that became a link: events inside it are its own
    /// characters (`_`, `--`, `&amp;`), which the link already shows.
    done: std::ops::Range<usize>,
}

enum Linked<'a> {
    /// The event has no address in it.
    No(Event<'a>),
    /// What the event stands for, with source offsets.
    Parts(Vec<(Inline, usize)>),
}

impl BareUrls {
    fn find(src: &str, markers: Option<Markers>) -> Self {
        let ranges = crate::compat::bare_urls(src, markers);
        Self {
            text: ranges.iter().map(|r| src[r.clone()].to_string()).collect(),
            ranges,
            next: 0,
            done: 0..0,
        }
    }

    fn link<'a>(
        &mut self,
        ev: Event<'a>,
        range: &std::ops::Range<usize>,
        src: &str,
        may_link: bool,
        clean: impl Fn(&str) -> String,
    ) -> Linked<'a> {
        if range.start >= self.done.start && range.end <= self.done.end && !range.is_empty() {
            return Linked::Parts(Vec::new());
        }
        if self.next == self.ranges.len() && range.start >= self.done.end {
            return Linked::No(ev);
        }
        // Only text that reads as its source can be cut at a source offset.
        let Event::Text(t) = &ev else {
            return Linked::No(ev);
        };
        if src.get(range.clone()) != Some(&**t) || !may_link {
            return Linked::No(ev);
        }
        while self
            .ranges
            .get(self.next)
            .is_some_and(|u| u.start < range.start)
        {
            self.next += 1;
        }
        let mut parts = Vec::new();
        let mut at = range.start;
        if self.done.contains(&at) {
            at = self.done.end;
        }
        let cut = at > range.start;
        // Nothing is left of a text that was only the reader's own marks.
        let text = |r: std::ops::Range<usize>| {
            let s = clean(&src[r.clone()]);
            (!s.is_empty()).then_some((Inline::Text(s), r.start))
        };
        while let Some(u) = self.ranges.get(self.next).filter(|u| u.start < range.end) {
            if at < u.start {
                parts.extend(text(at..u.start));
            }
            let shown = self.text[self.next].clone();
            let url = if shown.starts_with("www.") {
                format!("https://{shown}")
            } else {
                shown.clone()
            };
            parts.push((
                Inline::Link {
                    url,
                    children: vec![Inline::Text(shown)],
                },
                u.start,
            ));
            at = u.end;
            self.done = u.clone();
            self.next += 1;
        }
        if parts.is_empty() && !cut {
            return Linked::No(ev);
        }
        if at < range.end {
            parts.extend(text(at..range.end));
        }
        Linked::Parts(parts)
    }
}

/// The synthetic markers of a document: one that CommonMark takes for a
/// symbol and one that it takes for a letter.
pub(crate) type Markers = [char; 2];
/// Where they are taken from: SignWriting signs and private use, at the same
/// index. No character reference has a name for one of these.
const MARKER_STARTS: [u32; 2] = [0x1D800, 0xF0000];
const MARKER_COUNT: usize = 512;
const MARKER_WORDS: usize = MARKER_COUNT / u64::BITS as usize;
/// Width of a marker in UTF-8.
const SYNTHETIC_MARKER_LEN: u32 = 4;
#[cfg(test)]
const ZWSP: char = '\u{200b}';

/// Placeholder for a `$` that opens a span which is not math (see
/// `mask_currency_dollars`). ASCII and one byte like `$`, so offsets stay valid.
const DOLLAR_MARKER: char = '\u{1}';

/// Pandoc's `tex_math_dollars` rule: the opening `$` must be followed by a
/// non-space, the closing `$` must follow a non-space and must not be followed
/// by a digit. pulldown-cmark does not enforce it, so `$3.3 billion **a**, $5`
/// becomes one math span and swallows the bold. Find each violating
/// `InlineMath` span with a probe parse and swap its opening `$` for
/// `DOLLAR_MARKER`; the real parse then reads it as plain text, and `handle`
/// restores the `$`. Replacing one byte with one byte keeps every source
/// offset (goto, search, edit-mode sync) identical, unlike inserting `\`.
/// Each pass masks at least one `$`, so the loop ends; it is capped anyway.
pub(crate) fn mask_currency_dollars<'a>(
    cooked: std::borrow::Cow<'a, str>,
    opts: Options,
) -> (std::borrow::Cow<'a, str>, Option<char>) {
    if !cooked.contains('$') || cooked.contains(DOLLAR_MARKER) {
        return (cooked, None);
    }
    let mut text = cooked.into_owned();
    let mut masked = false;
    for _ in 0..16 {
        let bad: Vec<usize> = Parser::new_ext(&text, opts)
            .into_offset_iter()
            .filter_map(|(ev, range)| match ev {
                Event::InlineMath(body) if !is_tex_inline_math(&body, &text[range.end..]) => {
                    Some(range.start)
                }
                _ => None,
            })
            .collect();
        if bad.is_empty() {
            break;
        }
        let mut bytes = text.into_bytes();
        for at in bad {
            if bytes[at] == b'$' {
                bytes[at] = DOLLAR_MARKER as u8;
            }
        }
        text = String::from_utf8(bytes).expect("ASCII-for-ASCII replacement");
        masked = true;
    }
    (
        std::borrow::Cow::Owned(text),
        masked.then_some(DOLLAR_MARKER),
    )
}

fn is_tex_inline_math(body: &str, after: &str) -> bool {
    let (Some(first), Some(last)) = (body.chars().next(), body.chars().next_back()) else {
        return false;
    };
    !first.is_whitespace()
        && !last.is_whitespace()
        && !after.chars().next().is_some_and(|c| c.is_ascii_digit())
}

/// Translate a byte offset in the marker-injected string back to the
/// equivalent offset in the original source: subtract `SYNTHETIC_MARKER_LEN`
/// for every
/// insertion that occurred strictly before `off`. `inserts` is sorted ascending.
pub(crate) fn map_offset_back(off: u32, inserts: &[u32]) -> u32 {
    let before = inserts.partition_point(|&p| p < off);
    off - before as u32 * SYNTHETIC_MARKER_LEN
}

/// Returns true for punctuation/symbol characters that, in CJK typography,
/// commonly sit immediately before a closing `*`/`**` with no separating space.
/// Deliberately narrow: only East-Asian-width punctuation in the CJK Symbols,
/// Vertical Forms, CJK-compatibility, and Fullwidth/Halfwidth-forms ranges.
/// ASCII punctuation is intentionally excluded so CommonMark semantics for
/// English text (e.g. `**C++**var` staying literal) are unchanged.
pub(crate) fn is_cjk_punct(c: char) -> bool {
    matches!(c,
        // CJK Symbols and Punctuation 。、「」『』《》【】…—— etc. — start at
        // U+3001 to skip U+3000 (ideographic space), which is whitespace and
        // already flanks correctly without our help.
        '\u{3001}'..='\u{303F}'
        | '\u{2018}'..='\u{201F}' // curly quotes ‘’ “” (used as CJK quotes)
        | '\u{2025}'..='\u{2027}' // ‥ … ‧
        | '\u{30FB}'              // ・ katakana middle dot
        | '\u{FE10}'..='\u{FE19}' // vertical forms
        | '\u{FE30}'..='\u{FE4F}' // CJK compatibility forms
        | '\u{FF01}'..='\u{FF60}' // fullwidth forms （）！？，：；～ etc.
        | '\u{FFE0}'..='\u{FFE6}' // fullwidth signs
    )
}

/// Punctuation and symbols as pulldown-cmark's flanking rules take them. A
/// joiner, a variation selector or a combining mark is part of the character
/// before it.
pub(crate) fn is_punct(c: char) -> bool {
    !c.is_alphanumeric()
        && !c.is_whitespace()
        && !matches!(c,
            '\u{300}'..='\u{36f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2060}'..='\u{2064}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{302a}'..='\u{302f}'
            | '\u{3099}'..='\u{309a}'
            | '\u{fe00}'..='\u{fe0f}'
        )
}

/// What is neither blank nor punctuation.
fn is_word(c: char) -> bool {
    !c.is_whitespace() && !is_punct(c)
}

/// A letter of Chinese, Japanese or Korean, where the next word (in Korean,
/// a particle) follows without a space.
fn is_cjk_letter(c: char) -> bool {
    is_word(c)
        && matches!(c,
            '\u{1100}'..='\u{11ff}' // Hangul Jamo
            | '\u{2e80}'..='\u{9fff}' // radicals, kana, Bopomofo, ideographs
            | '\u{a960}'..='\u{a97f}'
            | '\u{ac00}'..='\u{d7ff}' // Hangul syllables
            | '\u{f900}'..='\u{faff}'
            | '\u{ff00}'..='\u{ffef}' // full- and half-width forms
            | '\u{20000}'..='\u{3ffff}'
        )
}

/// The markers that go before and after a run of `len` stars that stands
/// between `before` and `after`.
///
/// Between punctuation and a letter CommonMark lets a run work one way only:
/// `）**的` opens, so the bold before it never closes. English has a space
/// there, CJK text has none.
///
/// * Bold: where the punctuation or the letter is CJK, a symbol between the
///   run and the letter. Then the run opens and closes, as it does between two
///   punctuation characters (`**12%**，`).
/// * A single star: CJK punctuation next to it counts as a letter (issue #6).
///   Beside other punctuation it is more often a wildcard or a footnote mark
///   (`foo-*、bar-*`) than emphasis, and stays as it is.
///
/// Next to a bracket the run goes the way the bracket says. So it does next
/// to a character reference: the Markdown writer puts `&#30340;` there for
/// that reason.
fn run_markers(
    before: Option<char>,
    after: Option<char>,
    len: usize,
    [symbol, letter]: Markers,
) -> (Option<char>, Option<char>) {
    if len == 1 {
        let beside = |c: Option<char>| c.is_some_and(is_cjk_punct).then_some(letter);
        return (beside(before), beside(after));
    }
    let (Some(p), Some(n)) = (before, after) else {
        return (None, None);
    };
    let cjk = |punct, letter| is_cjk_punct(punct) || is_cjk_letter(letter);
    if is_punct(p) && is_word(n) && cjk(p, n) && !"([{<|;\\".contains(p) {
        (None, Some(symbol))
    } else if is_word(p) && is_punct(n) && cjk(n, p) && !")]}>|&".contains(n) {
        (Some(symbol), None)
    } else {
        (None, None)
    }
}

struct MarkerOccupancy {
    words: [u64; MARKER_WORDS],
}

impl Default for MarkerOccupancy {
    fn default() -> Self {
        Self {
            words: [0; MARKER_WORDS],
        }
    }
}

impl MarkerOccupancy {
    /// Build a fixed-size occupancy map in one forward pass over the source.
    /// Numeric references are decoded with pulldown-cmark's limits (six hex or
    /// seven decimal digits) because they become authored characters in events.
    fn from_source(src: &str) -> Self {
        let mut occupied = Self::default();
        let bytes = src.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'&' {
                if let Some((codepoint, consumed)) = scan_numeric_reference(&bytes[i..]) {
                    occupied.mark_codepoint(codepoint);
                    i += consumed;
                    continue;
                }
            }

            let c = src[i..]
                .chars()
                .next()
                .expect("i always points at a UTF-8 character boundary");
            occupied.mark_codepoint(c as u32);
            i += c.len_utf8();
        }
        occupied
    }

    fn mark_codepoint(&mut self, codepoint: u32) {
        for start in MARKER_STARTS {
            let index = codepoint.wrapping_sub(start) as usize;
            if index < MARKER_COUNT {
                self.words[index / u64::BITS as usize] |= 1 << (index % u64::BITS as usize);
            }
        }
    }

    fn first_free(&self) -> Option<Markers> {
        self.words
            .iter()
            .enumerate()
            .find_map(|(word_index, &word)| {
                if word == u64::MAX {
                    return None;
                }
                let bit = (!word).trailing_zeros() as usize;
                let index = word_index * u64::BITS as usize + bit;
                (index < MARKER_COUNT).then(|| {
                    MARKER_STARTS.map(|start| {
                        char::from_u32(start + index as u32).expect("both ranges are valid scalars")
                    })
                })
            })
    }
}

/// Match pulldown-cmark's numeric character reference grammar closely enough
/// to reserve any marker character it will decode into an event payload.
fn scan_numeric_reference(bytes: &[u8]) -> Option<(u32, usize)> {
    if bytes.get(0..2) != Some(b"&#") {
        return None;
    }

    let mut i = 2;
    let (radix, limit): (u32, usize) = if bytes.get(i).is_some_and(|&b| b | 0x20 == b'x') {
        i += 1;
        (16, 6)
    } else {
        (10, 7)
    };
    let start = i;
    let mut value = 0u32;
    while i - start < limit {
        let Some(&b) = bytes.get(i) else {
            break;
        };
        let digit = match b {
            b'0'..=b'9' => u32::from(b - b'0'),
            b'a'..=b'f' if radix == 16 => u32::from(b - b'a' + 10),
            b'A'..=b'F' if radix == 16 => u32::from(b - b'A' + 10),
            _ => break,
        };
        value = value * radix + digit;
        i += 1;
    }

    (i > start && bytes.get(i) == Some(&b';')).then_some((value, i + 1))
}

/// Insert a synthetic marker beside the runs of `*` delimiters that CommonMark's
/// flanking rules read otherwise than CJK text means them ([`run_markers`]).
///
/// Fenced code blocks and inline code spans are emitted verbatim so code is
/// never polluted. The markers are guaranteed not to occur in the source, so
/// cleanup cannot remove authored content such as U+200B. Returns the
/// rewritten text, sorted marker byte positions, and the markers. When nothing
/// matches, the input is returned borrowed with an empty insertion list and no
/// markers — the common ASCII / no-`*` case pays only a single scan and no
/// allocation.
pub(crate) fn preprocess_cjk_emphasis(
    src: &str,
) -> (std::borrow::Cow<'_, str>, Vec<u32>, Option<Markers>) {
    // Any rewrite needs both a `*` and a non-ASCII byte somewhere; bail cheaply
    // otherwise (covers virtually all English documents).
    let bytes = src.as_bytes();
    if !bytes.contains(&b'*') || bytes.iter().all(|b| b.is_ascii()) {
        return (std::borrow::Cow::Borrowed(src), Vec::new(), None);
    }

    // Literal and entity-authored scalars are reserved in one source pass. If
    // the range is full, preserve content and skip the rewrite.
    let Some(markers) = MarkerOccupancy::from_source(src).first_free() else {
        return (std::borrow::Cow::Borrowed(src), Vec::new(), None);
    };

    let mut out = String::with_capacity(src.len() + 8);
    let mut inserts: Vec<u32> = Vec::new();
    let mut fences = FenceTracker::default();

    for line in src.split_inclusive('\n') {
        if fences.is_code(line) {
            out.push_str(line);
            continue;
        }
        rewrite_line(line, &mut out, &mut inserts, markers);
    }

    if inserts.is_empty() {
        (std::borrow::Cow::Borrowed(src), Vec::new(), None)
    } else {
        (std::borrow::Cow::Owned(out), inserts, Some(markers))
    }
}

/// A block that can hold other blocks, as the start of its lines shows it.
#[derive(Clone, Copy)]
enum Outer {
    Quote,
    /// A list item: the blanks its later lines start with.
    Item(usize),
}

/// Which lines belong to fenced code, also inside quotes and list items.
#[derive(Default)]
struct FenceTracker {
    outer: Vec<Outer>,
    /// The open fence: its marker and the length of the run.
    open: Option<(char, usize)>,
}

impl FenceTracker {
    /// Whether the next `line` is fenced code or one of its delimiters.
    fn is_code(&mut self, line: &str) -> bool {
        let mut rest = line;
        let mut kept = 0;
        for outer in &self.outer {
            let Some(inner) = continue_outer(rest, *outer) else {
                break;
            };
            rest = inner;
            kept += 1;
        }
        // Code has no lazy lines: it ends with the quote or item it is in.
        if kept < self.outer.len() {
            self.outer.truncate(kept);
            self.open = None;
        }
        if let Some((marker, len)) = self.open {
            // Text after a run is an info string: only an opener has one.
            if fence_delimiter(rest).is_some_and(|(m, l, bare)| m == marker && l >= len && bare) {
                self.open = None;
            }
            return true;
        }
        while let Some((outer, inner)) = open_outer(rest) {
            self.outer.push(outer);
            rest = inner;
        }
        // An opening fence needs three characters. A shorter run is inline
        // code or strikethrough.
        self.open = fence_delimiter(rest)
            .filter(|(_, len, _)| *len >= 3)
            .map(|(marker, len, _)| (marker, len));
        self.open.is_some()
    }
}

/// `line` split after its leading blanks, at most `max` columns of them.
fn split_blanks(line: &str, max: usize) -> (usize, &str) {
    let mut width = 0;
    for (i, c) in line.char_indices() {
        let next = match c {
            ' ' => width + 1,
            '\t' => width + 4 - width % 4,
            _ => return (width, &line[i..]),
        };
        if width >= max {
            return (width, &line[i..]);
        }
        width = next;
    }
    (width, "")
}

/// What `line` holds inside `outer`, or `None` when `outer` ended before it.
fn continue_outer(line: &str, outer: Outer) -> Option<&str> {
    match outer {
        Outer::Quote => {
            let (width, rest) = split_blanks(line, 4);
            let inner = rest.strip_prefix('>').filter(|_| width < 4)?;
            Some(inner.strip_prefix(' ').unwrap_or(inner))
        }
        Outer::Item(indent) => {
            let (width, rest) = split_blanks(line, indent);
            (width >= indent || rest.trim().is_empty()).then_some(rest)
        }
    }
}

/// The quote or list item that starts at the start of `line`, and what is in it.
fn open_outer(line: &str) -> Option<(Outer, &str)> {
    if let Some(inner) = continue_outer(line, Outer::Quote) {
        return Some((Outer::Quote, inner));
    }
    let (before, rest) = split_blanks(line, 4);
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let marker = match rest.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => 1,
        b'.' | b')' if (1..=9).contains(&digits) => digits + 1,
        _ => return None,
    };
    let after = &rest[marker..];
    if before >= 4 || !after.starts_with([' ', '\t', '\r', '\n']) {
        return None;
    }
    let (blanks, text) = split_blanks(after, usize::MAX);
    // Five blanks are one blank and indented code.
    let (blanks, text) = match blanks {
        1..=4 if !text.trim().is_empty() => (blanks, text),
        _ => (1, after.strip_prefix([' ', '\t']).unwrap_or(after)),
    };
    Some((Outer::Item(before + marker + blanks), text))
}

/// If `line` is a fenced-code delimiter (≤3 leading spaces then a run of ≥1
/// identical `` ` `` or `~`), return `(marker, run_len, nothing after it)`.
fn fence_delimiter(line: &str) -> Option<(char, usize, bool)> {
    let body = line.trim_end_matches(['\r', '\n']);
    let indent = body.len() - body.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &body[indent..];
    let marker = rest.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let run = rest.chars().take_while(|&c| c == marker).count();
    // Backtick info strings may not contain backticks; for our purposes any
    // trailing text after the run is fine for `~`, and for `` ` `` the run is a
    // valid delimiter as long as the rest has no backtick.
    let after = &rest[run..];
    if marker == '`' && after.contains('`') {
        return None;
    }
    Some((marker, run, after.trim().is_empty()))
}

/// Rewrite one line (known to be outside a fenced block), appending to `out` and
/// recording marker insertion offsets (into `out`) in `inserts`. Inline code
/// spans (matched backtick runs) are passed through untouched.
fn rewrite_line(line: &str, out: &mut String, inserts: &mut Vec<u32>, markers: Markers) {
    let mut chars = line.char_indices().peekable();
    let mut prev: Option<char> = None;
    let mut inline_code_run: usize = 0; // backtick run length holding an open span; 0 = outside code

    while let Some((_i, c)) = chars.next() {
        if c == '`' {
            let mut run = 1usize;
            while matches!(chars.peek(), Some(&(_, '`'))) {
                run += 1;
                chars.next();
            }
            for _ in 0..run {
                out.push('`');
            }
            if inline_code_run == 0 {
                inline_code_run = run;
            } else if inline_code_run == run {
                inline_code_run = 0;
            }
            prev = Some('`');
            continue;
        }
        if inline_code_run > 0 {
            out.push(c);
            prev = Some(c);
            continue;
        }

        if c == '*' {
            let mut run = 1usize;
            while matches!(chars.peek(), Some(&(_, '*'))) {
                run += 1;
                chars.next();
            }
            let next = chars.peek().map(|&(_, n)| n);
            let (before, after) = run_markers(prev, next, run, markers);
            if let Some(marker) = before {
                inserts.push(out.len() as u32);
                out.push(marker);
            }
            for _ in 0..run {
                out.push('*');
            }
            if let Some(marker) = after {
                inserts.push(out.len() as u32);
                out.push(marker);
            }
            prev = Some('*');
            continue;
        }

        out.push(c);
        prev = Some(c);
    }
}

fn block_id(pos: usize, b: &Block) -> BlockId {
    let mut h = DefaultHasher::new();
    // Mix position so identical adjacent blocks (e.g. two horizontal rules,
    // duplicated paragraphs) get distinct ids — required for height/widget keying.
    (pos as u64).hash(&mut h);
    fmt_block_for_hash(b, &mut h);
    BlockId(h.finish())
}

/// Hash of a block's content alone, without its position (MDV-033): equal
/// blocks get equal keys wherever they sit.
pub fn content_key(b: &Block) -> u64 {
    let mut h = DefaultHasher::new();
    fmt_block_for_hash(b, &mut h);
    h.finish()
}

fn fmt_block_for_hash<H: Hasher>(b: &Block, h: &mut H) {
    use std::mem::discriminant;
    discriminant(b).hash(h);
    match b {
        Block::Heading { level, id, inlines } => {
            level.hash(h);
            id.hash(h);
            for i in inlines {
                fmt_inline(i, h);
            }
        }
        Block::Paragraph(inlines) => {
            for i in inlines {
                fmt_inline(i, h);
            }
        }
        Block::CodeBlock { lang, code, .. } => {
            lang.hash(h);
            code.hash(h);
        }
        Block::Image {
            url,
            alt,
            link,
            width,
        } => {
            url.hash(h);
            alt.hash(h);
            link.hash(h);
            if let Some(w) = width {
                w.hash(h);
            }
        }
        Block::Blockquote(blocks) => {
            for x in blocks {
                fmt_block_for_hash(x, h);
            }
        }
        Block::List {
            ordered,
            start,
            items,
        } => {
            ordered.hash(h);
            if *start != 1 {
                start.hash(h);
            }
            for it in items {
                it.task.hash(h);
                for x in &it.blocks {
                    fmt_block_for_hash(x, h);
                }
            }
        }
        Block::Table {
            aligns,
            headers,
            rows,
        } => {
            if aligns.iter().any(|a| *a != Align::None) {
                aligns.hash(h);
            }
            for c in headers {
                for i in c {
                    fmt_inline(i, h);
                }
            }
            for r in rows {
                for c in r {
                    for i in c {
                        fmt_inline(i, h);
                    }
                }
            }
        }
        Block::Diagram { kind, source, hash } => {
            std::mem::discriminant(kind).hash(h);
            source.hash(h);
            hash.hash(h);
        }
        Block::Rule => {}
        Block::Callout {
            kind,
            title,
            blocks,
            fold,
        } => {
            kind.hash(h);
            fold.hash(h);
            for i in title {
                fmt_inline(i, h);
            }
            for x in blocks {
                fmt_block_for_hash(x, h);
            }
        }
        // Its note is not the document's.
        Block::Embed { title, .. } => title.iter().for_each(|i| fmt_inline(i, h)),
    }
}

fn fmt_inline<H: Hasher>(i: &Inline, h: &mut H) {
    use std::mem::discriminant;
    discriminant(i).hash(h);
    match i {
        Inline::Text(s) | Inline::Code(s) | Inline::Math { text: s, .. } => s.hash(h),
        Inline::Emph(c) | Inline::Strong(c) | Inline::Strike(c) | Inline::Highlight(c) => {
            for x in c {
                fmt_inline(x, h);
            }
        }
        Inline::Tag { tag, children } => {
            tag.hash(h);
            for x in children {
                fmt_inline(x, h);
            }
        }
        Inline::Image {
            url,
            alt,
            link,
            width,
        } => (url, alt, link, width).hash(h),
        Inline::Link { url, children } => {
            url.hash(h);
            for x in children {
                fmt_inline(x, h);
            }
        }
    }
}

#[derive(Default)]
struct ParseState {
    blocks: Vec<Block>,
    offsets: Vec<u32>,
    emitted_offsets: VecDeque<u32>,
    stack: Vec<Frame>,
    /// Marker selected for this parse's CJK-emphasis rewrite. It is absent from
    /// the original source, so removing it cannot remove authored content.
    synthetic_markers: Option<Markers>,
    /// Set when `mask_currency_dollars` replaced non-math `$` signs; `handle`
    /// turns them back into `$`.
    dollar_marker: Option<char>,
    /// The open paragraph held an image. Images become their own blocks, so
    /// a paragraph left with only the spaces between badges is dropped.
    image_in_paragraph: bool,
    /// The open containers of the source, innermost last: whether each was
    /// left out for being nested too deep ([`ParseState::flatten`]).
    left_out: Vec<bool>,
    /// Whether to keep where nested blocks start ([`parse_with_locs`]).
    record_locs: bool,
    /// Where each of `blocks` starts, if `record_locs`.
    locs: Vec<BlockLoc>,
    /// Where the event being read starts.
    here: u32,
    /// A web page is read ([`parse_html`]): text is not Markdown.
    page: bool,
}

enum Frame {
    Heading {
        level: u8,
        inlines: Vec<Inline>,
    },
    Paragraph {
        inlines: Vec<Inline>,
        offset: Option<u32>,
    },
    Emph(Vec<Inline>),
    Strong(Vec<Inline>),
    Strike(Vec<Inline>),
    /// An inline HTML tag (`<b>`, `<a href>`), open until its closing tag or
    /// the end of what holds it.
    Tag {
        name: String,
        /// `<a href>`.
        url: Option<String>,
        children: Vec<Inline>,
    },
    Link {
        url: String,
        children: Vec<Inline>,
    },
    /// An image; its description (alt) text collects here.
    Image {
        url: String,
        alt: String,
        link: Option<String>,
    },
    Blockquote {
        blocks: Vec<Block>,
        locs: Vec<BlockLoc>,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<ListItem>,
        item_locs: Vec<Vec<BlockLoc>>,
    },
    Item {
        task: Option<bool>,
        blocks: Vec<Block>,
        locs: Vec<BlockLoc>,
        loose_inlines: Vec<Inline>,
        /// Where the first of `loose_inlines` starts.
        loose_offset: u32,
    },
    CodeBlock {
        lang: Option<String>,
        code: String,
    },
    Table {
        aligns: Vec<Align>,
        headers: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        in_head: bool,
        current_row: Vec<Vec<Inline>>,
        current_cell: Vec<Inline>,
    },
    /// A raw HTML block; its text collects until the block ends.
    Html(String),
    /// An HTML block tag being filled, by HTML or by the Markdown between
    /// its tags.
    Element {
        tag: BlockTag,
        attrs: Attrs,
        blocks: Vec<Block>,
        /// The items of a list, closed so far.
        items: Vec<ListItem>,
        /// The rows of a table, closed so far; a row holds only its own.
        rows: Vec<Vec<HtmlCell>>,
    },
    /// An `<aside>`, `<details>` or footnote definition being filled.
    Callout {
        kind: String,
        title: Vec<Inline>,
        blocks: Vec<Block>,
        fold: Option<bool>,
    },
}

/// One `<td>` or `<th>`.
struct HtmlCell {
    head: bool,
    attrs: Attrs,
    content: Vec<Inline>,
}

impl Frame {
    /// The blocks this frame collects, if it holds blocks.
    fn blocks_mut(&mut self) -> Option<&mut Vec<Block>> {
        match self {
            Frame::Blockquote { blocks, .. }
            | Frame::Callout { blocks, .. }
            | Frame::Item { blocks, .. }
            | Frame::Element { blocks, .. } => Some(blocks),
            _ => None,
        }
    }

    /// Opened by an HTML tag, so only HTML (or the end of the Markdown block
    /// around it) closes it.
    fn is_html(&self) -> bool {
        match self {
            Frame::Element { .. } => true,
            Frame::Callout { kind, .. } => kind == "aside" || kind == "details",
            _ => false,
        }
    }

    fn is_tag(&self, tag: BlockTag) -> bool {
        match self {
            Frame::Element { tag: t, .. } => {
                *t == tag || (is_cell(*t) && is_cell(tag)) || (is_list(*t) && is_list(tag))
            }
            Frame::Callout { kind, .. } => match tag {
                BlockTag::Aside => kind == "aside",
                BlockTag::Details => kind == "details",
                _ => false,
            },
            _ => false,
        }
    }
}

fn is_cell(tag: BlockTag) -> bool {
    matches!(tag, BlockTag::Cell | BlockTag::HeadCell)
}

fn is_list(tag: BlockTag) -> bool {
    matches!(tag, BlockTag::List | BlockTag::OrderedList)
}

impl ParseState {
    /// Whether to leave out `ev`, the start or end of a container nested
    /// deeper than [`crate::ast::MAX_NESTING`]. Its content joins the
    /// container around it.
    fn flatten(&mut self, ev: &Event<'_>) -> bool {
        match ev {
            Event::Start(tag) => {
                let frames = match tag {
                    // A list and its item are kept or left out together.
                    Tag::Item => {
                        let list_left_out = self.left_out.last().copied().unwrap_or(false);
                        self.left_out.push(list_left_out);
                        return list_left_out;
                    }
                    Tag::List(_) => 2,
                    Tag::BlockQuote(_)
                    | Tag::FootnoteDefinition(_)
                    | Tag::Emphasis
                    | Tag::Strong
                    | Tag::Strikethrough
                    | Tag::Link { .. } => 1,
                    _ => return false,
                };
                let deep = self.stack.len() + frames > crate::ast::MAX_NESTING;
                self.left_out.push(deep);
                deep
            }
            Event::End(
                TagEnd::Item
                | TagEnd::List(_)
                | TagEnd::BlockQuote(_)
                | TagEnd::FootnoteDefinition
                | TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link,
            ) => self.left_out.pop().unwrap_or(false),
            _ => false,
        }
    }

    /// Remove this parse's synthetic CJK-emphasis marker from a payload before
    /// it enters the AST. The per-line preprocessor cannot see inside multiline
    /// inline-code, math, or link destinations, so this is the backstop that
    /// keeps the marker out of rendered text, URLs, search, copy, and hashes.
    /// No-op (and allocation-free) when no rewrite happened.
    fn clean_synthetic_marker(&self, s: String) -> String {
        let s = if self.dollar_marker.is_some() && s.contains(DOLLAR_MARKER) {
            s.replace(DOLLAR_MARKER, "$")
        } else {
            s
        };
        let dropped =
            |c: char| c == FILLER || self.synthetic_markers.is_some_and(|m| m.contains(&c));
        if s.contains(dropped) {
            let mut s = s;
            s.retain(|c| !dropped(c));
            s
        } else {
            s
        }
    }

    fn handle(&mut self, ev: Event<'_>, offset: u32) {
        match ev {
            Event::Start(tag) => self.start(tag, offset),
            Event::End(tag) => self.end(tag, offset),
            Event::Text(s) => {
                let s = self.clean_synthetic_marker(s.into_string());
                let s = self.take_image_size(s);
                if !s.is_empty() {
                    self.push_inline(Inline::Text(s), offset, true)
                }
            }
            Event::Code(s) => {
                let s = self.clean_synthetic_marker(s.into_string());
                self.push_inline(Inline::Code(s), offset, true)
            }
            Event::SoftBreak | Event::HardBreak => self.push_break(offset),
            // Display math becomes a Math diagram block, except where only
            // inline text fits (a table cell, a heading); inline math becomes
            // `Inline::Math`, read as Unicode text in the paragraph. The hash
            // must be computed over the cleaned source so cache keys are stable.
            Event::DisplayMath(s) => {
                let source = self.clean_synthetic_marker(s.into_string());
                if matches!(
                    self.stack.last(),
                    None | Some(Frame::Paragraph { .. } | Frame::Item { .. })
                ) {
                    self.push_display_math(math_block(source), offset);
                } else {
                    self.push_inline(inline_math(source.trim()), offset, true);
                }
            }
            Event::InlineMath(s) => {
                let tex = self.clean_synthetic_marker(s.into_string());
                self.push_inline(inline_math(&tex), offset, true)
            }
            Event::Rule => {
                self.close_tags(offset);
                self.push_block(Block::Rule)
            }
            Event::TaskListMarker(checked) => {
                if let Some(Frame::Item { task, .. }) = self.stack.last_mut() {
                    *task = Some(checked);
                }
            }
            Event::Html(s) => {
                if let Some(Frame::Html(buf)) = self.stack.last_mut() {
                    buf.push_str(&s);
                }
            }
            Event::InlineHtml(s) => {
                let s = self.clean_synthetic_marker(s.into_string());
                self.inline_html(&s, offset)
            }
            Event::FootnoteReference(label) => {
                let label = label.into_string();
                self.push_inline(
                    Inline::Link {
                        url: format!("#^{label}"),
                        children: vec![Inline::Text(format!("[{label}]"))],
                    },
                    offset,
                    true,
                )
            }
        }
    }

    /// Close the frames a document left open: unclosed HTML blocks keep
    /// their content.
    fn finish(&mut self) {
        while let Some(frame) = self.stack.last() {
            if frame.is_html() {
                self.close_element();
            } else if let Some(Frame::Html(html)) = self.stack.pop() {
                self.html_block(&html);
            }
        }
    }

    /// Whether a bare address may become a link here.
    fn may_link(&self) -> bool {
        !self.stack.iter().any(|f| {
            matches!(
                f,
                Frame::Link { .. }
                    | Frame::Image { .. }
                    | Frame::CodeBlock { .. }
                    | Frame::Html(_)
                    | Frame::Tag { url: Some(_), .. }
            )
        })
    }

    /// The link an image is (part of) the content of: a badge.
    fn link_around(&self) -> Option<String> {
        self.stack
            .iter()
            .rev()
            .take_while(|frame| {
                matches!(
                    frame,
                    Frame::Emph(_)
                        | Frame::Strong(_)
                        | Frame::Strike(_)
                        | Frame::Link { .. }
                        | Frame::Tag { .. }
                )
            })
            .find_map(|frame| match frame {
                Frame::Link { url, .. } => Some(url.clone()),
                Frame::Tag { url, .. } => url.clone(),
                _ => None,
            })
    }

    /// Place an image: inline in a table cell, as a block elsewhere. The
    /// text before it in its paragraph becomes a paragraph of its own.
    fn push_image(
        &mut self,
        url: String,
        alt: String,
        link: Option<String>,
        width: Option<u32>,
        offset: u32,
    ) {
        if let Some(Frame::Table { current_cell, .. }) = self
            .stack
            .iter_mut()
            .rfind(|f| matches!(f, Frame::Table { .. }))
        {
            current_cell.push(Inline::Image {
                url,
                alt,
                link,
                width,
            });
            return;
        }
        if self
            .stack
            .iter()
            .any(|f| matches!(f, Frame::Paragraph { .. }))
        {
            self.image_in_paragraph = true;
            self.flush_paragraph(offset);
        }
        let image = Block::Image {
            url,
            alt: alt.clone(),
            link,
            width,
        };
        if self
            .stack
            .iter()
            .any(|frame| matches!(frame, Frame::Heading { .. }))
        {
            // A heading keeps the alt text as its title (and anchor), as it
            // did before images became their own blocks. The image goes
            // before it, so it takes the heading's place in the source.
            if !alt.is_empty() {
                self.push_inline(Inline::Text(alt), offset, false);
            }
            self.push_block(image);
        } else {
            self.push_block_with_offset(image, offset);
        }
    }

    /// The width of the image right before this point, if there is one and
    /// it has none yet.
    fn image_before(&mut self) -> Option<&mut Option<u32>> {
        let width = if matches!(self.stack.last(), Some(Frame::Table { .. })) {
            let Some(Frame::Table { current_cell, .. }) = self.stack.last_mut() else {
                return None;
            };
            let Some(Inline::Image { width, .. }) = current_cell.last_mut() else {
                return None;
            };
            width
        } else {
            match self.stack.last() {
                Some(
                    Frame::Paragraph {
                        inlines: before, ..
                    }
                    | Frame::Item {
                        loose_inlines: before,
                        ..
                    },
                ) if before.is_empty() => {}
                _ => return None,
            }
            let blocks = match self.container() {
                Some(at) => self.stack[at].blocks_mut()?,
                None => &mut self.blocks,
            };
            match blocks.last_mut() {
                Some(Block::Image { width, .. }) => width,
                _ => return None,
            }
        };
        width.is_none().then_some(width)
    }

    /// Take a size written after an image (`{:height 200, :width 400}`) off
    /// the start of `s` and give it to the image.
    fn take_image_size(&mut self, s: String) -> String {
        if !s.starts_with("{:") {
            return s;
        }
        let Some(end) = s.find('}') else { return s };
        let Some(w) = crate::compat::trailing_width(&s[..=end]) else {
            return s;
        };
        match self.image_before() {
            Some(width) => {
                *width = Some(w);
                s[end + 1..].to_string()
            }
            None => s,
        }
    }

    /// A line break, unless nothing comes before it in its paragraph.
    fn push_break(&mut self, offset: u32) {
        let first = match self.stack.last() {
            Some(Frame::Paragraph { inlines, .. }) => inlines.is_empty(),
            Some(Frame::Item { loose_inlines, .. }) => loose_inlines.is_empty(),
            _ => false,
        };
        if !first {
            self.push_inline(Inline::Text("\n".into()), offset, false)
        }
    }

    /// One tag inside a paragraph, heading or table cell. Tags with no style
    /// of their own (`<span>`, `<font>`) are dropped and their text kept.
    fn inline_html(&mut self, html: &str, offset: u32) {
        if matches!(self.stack.last(), Some(Frame::Image { .. })) {
            return;
        }
        if html.starts_with("<!--") {
            if let Some(w) = crate::compat::trailing_width(html) {
                if let Some(width) = self.image_before() {
                    *width = Some(w);
                }
            }
            return;
        }
        let tag = html.trim_start_matches('<').trim_end_matches('>');
        let name = crate::compat::tag_name(tag);
        if tag.starts_with('/') {
            let open = self
                .stack
                .iter()
                .rev()
                .map_while(|f| match f {
                    Frame::Tag { name, .. } => Some(name),
                    _ => None,
                })
                .position(|n| *n == name);
            for _ in 0..open.map_or(0, |n| n + 1) {
                self.close_tag(offset);
            }
            return;
        }
        let mut url = None;
        match &*name {
            "br" => return self.push_break(offset),
            "img" => {
                if let Some((src, alt, width)) = crate::compat::image_tag(tag) {
                    let link = self.link_around();
                    self.push_image(src, alt, link, width, offset);
                }
                return;
            }
            "a" => {
                url = crate::compat::attr(tag, "href")
                    .map(|href| crate::compat::decode_entities(&href));
                if url.is_none() {
                    return;
                }
            }
            "b" | "strong" | "i" | "em" | "cite" | "var" | "dfn" | "s" | "del" | "strike" | "u"
            | "ins" | "mark" | "sub" | "sup" | "kbd" | "code" | "tt" | "samp" => {}
            _ => return,
        }
        // Too deep: the text joins the tag around it.
        if self.stack.len() >= crate::ast::MAX_NESTING {
            return;
        }
        self.stack.push(Frame::Tag {
            name,
            url,
            children: Vec::new(),
        });
    }

    /// Close the inline tags open at the top of the stack.
    fn close_tags(&mut self, offset: u32) {
        while matches!(self.stack.last(), Some(Frame::Tag { .. })) {
            self.close_tag(offset);
        }
    }

    fn close_tag(&mut self, offset: u32) {
        let Some(Frame::Tag {
            name,
            url,
            children,
        }) = self.stack.pop()
        else {
            return;
        };
        // Empty, or around an image that already carries the link.
        if children.is_empty() {
            return;
        }
        let styled = |tag| move |children| Inline::Tag { tag, children };
        let inline = match &*name {
            "b" | "strong" => Inline::Strong(children),
            "i" | "em" | "cite" | "var" | "dfn" => Inline::Emph(children),
            "s" | "del" | "strike" => Inline::Strike(children),
            "mark" => Inline::Highlight(children),
            "u" | "ins" => styled(InlineTag::Underline)(children),
            "sub" => styled(InlineTag::Sub)(children),
            "sup" => styled(InlineTag::Sup)(children),
            "kbd" => styled(InlineTag::Kbd)(children),
            "a" => Inline::Link {
                url: url.unwrap_or_default(),
                children,
            },
            _ => Inline::Code(inline_to_string(&children)),
        };
        self.push_inline(inline, offset, true);
    }

    /// Show what an HTML block holds. A block tag opens a frame that later
    /// blocks fill until its closing tag, which may be in another HTML
    /// block; text between tags is read as Markdown.
    fn html_block(&mut self, html: &str) {
        use crate::compat::HtmlPiece;
        // Markers go: the text is parsed again, with its own.
        let html = self.clean_synthetic_marker(html.to_string());
        let mut text = String::new();
        for piece in crate::compat::html_pieces(&html) {
            if !matches!(piece, HtmlPiece::Text(_) | HtmlPiece::Break) {
                self.push_markdown(&std::mem::take(&mut text));
            }
            self.html_piece(piece, &mut text);
        }
        self.push_markdown(&text);
    }

    /// `text` collects the Markdown between block tags. A web page has none.
    fn html_piece(&mut self, piece: crate::compat::HtmlPiece, text: &mut String) {
        use crate::compat::{literal_markdown, HtmlPiece};
        match piece {
            HtmlPiece::Text(t) if self.page => self.push_markdown(&literal_markdown(&t)),
            HtmlPiece::Text(t) => text.push_str(&markdown_of(&t)),
            HtmlPiece::Break => text.push_str("\n\n"),
            HtmlPiece::Open(tag, attrs) => self.open_element(tag, attrs),
            HtmlPiece::Close(tag) => {
                if let Some(open) = self.html_frames(|f| f.is_tag(tag)) {
                    self.close_elements_to(open);
                }
            }
            HtmlPiece::Summary(s) => {
                let page = self.page;
                if let Some(Frame::Callout { title, .. }) = self.stack.last_mut() {
                    *title = if page {
                        inline_markdown(&literal_markdown(&s))
                    } else {
                        inline_markdown(&s)
                    };
                } else if page {
                    self.push_markdown(&literal_markdown(&s));
                } else {
                    text.push_str(&markdown_of(&s));
                    text.push_str("\n\n");
                }
            }
            HtmlPiece::Pre { lang, code } => self.push_block(Block::CodeBlock {
                lang,
                code,
                spans: Vec::new(),
            }),
            HtmlPiece::Rule => self.push_block(Block::Rule),
            HtmlPiece::Media(url) => self.push_block(Block::Paragraph(vec![Inline::Link {
                children: vec![Inline::Text(url.clone())],
                url,
            }])),
        }
    }

    /// The innermost frame that `want` accepts, among the HTML frames at the
    /// top of the stack.
    fn html_frames(&self, want: impl Fn(&Frame) -> bool) -> Option<usize> {
        let mut at = self.stack.len();
        while at > 0 && self.stack[at - 1].is_html() {
            at -= 1;
            if want(&self.stack[at]) {
                return Some(at);
            }
        }
        None
    }

    fn close_elements_to(&mut self, len: usize) {
        while self.stack.len() > len {
            self.close_element();
        }
    }

    fn open_element(&mut self, tag: BlockTag, attrs: Attrs) {
        // Too deep: the content joins the block around it. A table, its rows
        // and its cells, or a list and its items, are kept together.
        let frames = match tag {
            BlockTag::Table => 3,
            BlockTag::List | BlockTag::OrderedList => 2,
            _ => 1,
        };
        if self.stack.len() + frames > crate::ast::MAX_NESTING {
            return;
        }
        // `</li>`, `</tr>` and `</td>` may be left out: a new item, row or
        // cell ends the last one.
        let parent = match tag {
            BlockTag::Item => self.html_frames(|f| f.is_tag(BlockTag::List)),
            BlockTag::Row => self.html_frames(|f| f.is_tag(BlockTag::Table)),
            BlockTag::Cell | BlockTag::HeadCell => {
                let row = self.html_frames(|f| f.is_tag(BlockTag::Row));
                let table = self.html_frames(|f| f.is_tag(BlockTag::Table));
                match (row, table) {
                    (Some(row), Some(table)) if row > table => Some(row),
                    (_, Some(table)) => {
                        self.close_elements_to(table + 1);
                        self.open_element(BlockTag::Row, Attrs::default());
                        Some(table + 1)
                    }
                    _ => None,
                }
            }
            _ => Some(self.stack.len()),
        };
        // An item outside a list, or a cell outside a table: only its text.
        let Some(parent) = parent else { return };
        self.close_elements_to(parent + 1);
        self.stack.push(match tag {
            BlockTag::Aside | BlockTag::Details => Frame::Callout {
                kind: if tag == BlockTag::Aside {
                    "aside".into()
                } else {
                    "details".into()
                },
                title: Vec::new(),
                blocks: Vec::new(),
                fold: (tag == BlockTag::Details).then_some(!attrs.open),
            },
            _ => Frame::Element {
                tag,
                attrs,
                blocks: Vec::new(),
                items: Vec::new(),
                rows: Vec::new(),
            },
        });
    }

    /// Close the HTML frame at the top of the stack.
    fn close_element(&mut self) {
        let (tag, attrs, blocks, items, rows) = match self.stack.pop() {
            Some(Frame::Element {
                tag,
                attrs,
                blocks,
                items,
                rows,
            }) => (tag, attrs, blocks, items, rows),
            Some(Frame::Callout {
                kind,
                title,
                blocks,
                fold,
            }) => {
                return self.push_block(Block::Callout {
                    kind,
                    title,
                    blocks,
                    fold,
                })
            }
            _ => return,
        };
        match (tag, self.stack.last_mut()) {
            (BlockTag::Item, Some(Frame::Element { items, .. })) => {
                items.push(ListItem { task: None, blocks });
            }
            (BlockTag::Cell | BlockTag::HeadCell, Some(Frame::Element { rows, .. })) => {
                let cell = HtmlCell {
                    head: tag == BlockTag::HeadCell,
                    attrs,
                    content: cell_content(blocks),
                };
                match rows.last_mut() {
                    Some(row) => row.push(cell),
                    None => rows.push(vec![cell]),
                }
            }
            (BlockTag::Row, Some(Frame::Element { rows: all, .. })) => all.extend(rows),
            (BlockTag::Quote, _) => self.push_block(Block::Blockquote(blocks)),
            (BlockTag::Heading(level), _) => {
                let mut inlines = Vec::new();
                for b in blocks {
                    match b {
                        Block::Paragraph(i) => {
                            if !inlines.is_empty() {
                                inlines.push(Inline::Text(" ".into()));
                            }
                            inlines.extend(i);
                        }
                        other => self.push_block(other),
                    }
                }
                if !inlines.is_empty() {
                    let id = slugify(&inline_to_string(&inlines));
                    self.push_block(Block::Heading { level, id, inlines });
                }
            }
            _ => {
                // Text outside any item or cell, such as a caption.
                for b in blocks {
                    self.push_block(b);
                }
                if !items.is_empty() {
                    self.push_block(Block::List {
                        ordered: tag == BlockTag::OrderedList,
                        start: attrs.start.unwrap_or(1),
                        items,
                    });
                }
                if !rows.is_empty() {
                    self.push_block(html_table(rows, attrs.header_row));
                }
            }
        }
    }

    /// Parse `md` on its own and add its blocks where the parse stands.
    fn push_markdown(&mut self, md: &str) {
        if md.trim().is_empty() {
            return;
        }
        for b in read_blocks(md, false).0 {
            self.push_block(b);
        }
    }

    fn start(&mut self, tag: Tag<'_>, offset: u32) {
        // `<b>` left open in a tight list item ends where the next block does.
        if !matches!(
            tag,
            Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }
        ) {
            self.close_tags(offset);
        }
        match tag {
            Tag::Heading { level, .. } => {
                self.stack.push(Frame::Heading {
                    level: heading_level(level),
                    inlines: Vec::new(),
                });
            }
            Tag::Paragraph => {
                self.image_in_paragraph = false;
                self.stack.push(Frame::Paragraph {
                    inlines: Vec::new(),
                    offset: Some(offset),
                })
            }
            Tag::Emphasis => self.stack.push(Frame::Emph(Vec::new())),
            Tag::Strong => self.stack.push(Frame::Strong(Vec::new())),
            Tag::Strikethrough => self.stack.push(Frame::Strike(Vec::new())),
            Tag::Link {
                dest_url,
                link_type,
                ..
            } => {
                let mut url = self.clean_synthetic_marker(dest_url.into_string());
                if link_type == LinkType::Email {
                    url.insert_str(0, "mailto:");
                }
                self.stack.push(Frame::Link {
                    url,
                    children: Vec::new(),
                });
            }
            Tag::BlockQuote(_) => self.stack.push(Frame::Blockquote {
                blocks: Vec::new(),
                locs: Vec::new(),
            }),
            Tag::List(start) => self.stack.push(Frame::List {
                ordered: start.is_some(),
                start: start.unwrap_or(1),
                items: Vec::new(),
                item_locs: Vec::new(),
            }),
            Tag::Item => self.stack.push(Frame::Item {
                task: None,
                blocks: Vec::new(),
                locs: Vec::new(),
                loose_inlines: Vec::new(),
                loose_offset: offset,
            }),
            Tag::CodeBlock(kind) => {
                let lang = match kind {
                    pulldown_cmark::CodeBlockKind::Fenced(s) if !s.is_empty() => fence_language(&s),
                    _ => None,
                };
                self.stack.push(Frame::CodeBlock {
                    lang,
                    code: String::new(),
                });
            }
            Tag::Image { dest_url, .. } => {
                let url = self.clean_synthetic_marker(dest_url.into_string());
                let link = self.link_around();
                self.stack.push(Frame::Image {
                    url,
                    alt: String::new(),
                    link,
                });
            }
            Tag::Table(aligns) => self.stack.push(Frame::Table {
                aligns: aligns
                    .into_iter()
                    .map(|a| match a {
                        Alignment::None => Align::None,
                        Alignment::Left => Align::Left,
                        Alignment::Center => Align::Center,
                        Alignment::Right => Align::Right,
                    })
                    .collect(),
                headers: Vec::new(),
                rows: Vec::new(),
                in_head: false,
                current_row: Vec::new(),
                current_cell: Vec::new(),
            }),
            Tag::TableHead => {
                if let Some(Frame::Table { in_head, .. }) = self.stack.last_mut() {
                    *in_head = true;
                }
            }
            Tag::HtmlBlock => self.stack.push(Frame::Html(String::new())),
            Tag::FootnoteDefinition(label) => self.stack.push(Frame::Callout {
                kind: "footnote".into(),
                title: vec![Inline::Text(label.into_string())],
                blocks: Vec::new(),
                fold: None,
            }),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd, offset: u32) {
        self.close_tags(offset);
        while self.stack.last().is_some_and(|f| f.is_html()) {
            // The footnote or quote around an unclosed `<details>` ends.
            self.close_element();
        }
        match tag {
            TagEnd::TableCell => {
                if let Some(Frame::Table {
                    current_cell,
                    current_row,
                    ..
                }) = self.stack.last_mut()
                {
                    current_row.push(std::mem::take(current_cell));
                }
                return;
            }
            TagEnd::TableRow => {
                if let Some(Frame::Table {
                    current_row, rows, ..
                }) = self.stack.last_mut()
                {
                    rows.push(std::mem::take(current_row));
                }
                return;
            }
            TagEnd::TableHead => {
                if let Some(Frame::Table {
                    in_head,
                    current_row,
                    headers,
                    ..
                }) = self.stack.last_mut()
                {
                    *headers = std::mem::take(current_row);
                    *in_head = false;
                }
                return;
            }
            _ => {}
        }
        let Some(frame) = self.stack.pop() else {
            return;
        };
        let images_only = match &frame {
            Frame::Paragraph { inlines, .. } => {
                std::mem::take(&mut self.image_in_paragraph) && is_blank(inlines)
            }
            _ => false,
        };
        match frame {
            Frame::Heading { level, inlines } => {
                let id = slugify(&inline_to_string(&inlines));
                self.push_block(Block::Heading { level, id, inlines });
            }
            // Drop paragraphs left empty after display math split their
            // buffered inline content into sibling blocks.
            Frame::Paragraph { inlines, .. } if inlines.is_empty() => {}
            // Only the spaces between images (a row of badges).
            Frame::Paragraph { .. } if images_only => {}
            Frame::Paragraph {
                inlines,
                offset: Some(block_offset),
            } => self.push_block_with_offset(Block::Paragraph(inlines), block_offset),
            Frame::Paragraph {
                inlines,
                offset: None,
            } => self.push_block(Block::Paragraph(inlines)),
            Frame::Emph(children) => self.push_inline(Inline::Emph(children), offset, true),
            Frame::Strong(children) => self.push_inline(Inline::Strong(children), offset, true),
            Frame::Strike(children) => self.push_inline(Inline::Strike(children), offset, true),
            // A link around images only: each image carries the link.
            Frame::Link { children, .. } if is_blank(&children) => {}
            Frame::Link { url, children } => {
                self.push_inline(Inline::Link { url, children }, offset, true)
            }
            // Closed by `close_tags` and `close_element`.
            Frame::Tag { .. } | Frame::Element { .. } => {}
            Frame::Image { url, alt, link } => {
                let (alt, width) = crate::compat::split_image_size(&alt);
                self.push_image(url, alt.to_string(), link, width, offset);
            }
            Frame::Blockquote { blocks, mut locs } => {
                let block = blockquote_or_callout(blocks);
                if let Block::Callout { blocks, .. } = &block {
                    // The title's paragraph is gone when it had no more.
                    let gone = locs.len().saturating_sub(blocks.len());
                    locs.drain(..gone);
                }
                let loc = BlockLoc::Quote(offset, locs);
                self.place(block, None, loc);
            }
            Frame::Html(html) => self.html_block(&html),
            Frame::Callout {
                kind,
                title,
                blocks,
                fold,
            } => self.push_block(Block::Callout {
                kind,
                title,
                blocks,
                fold,
            }),
            Frame::List {
                ordered,
                start,
                items,
                item_locs,
            } => self.place(
                Block::List {
                    ordered,
                    start,
                    items,
                },
                None,
                BlockLoc::List(offset, item_locs),
            ),
            Frame::Item {
                task,
                mut blocks,
                mut locs,
                loose_inlines,
                loose_offset,
            } => {
                // The spaces after the last of a row of badges are not a
                // paragraph of their own.
                let trailing_spaces = !blocks.is_empty() && is_blank(&loose_inlines);
                if !loose_inlines.is_empty() && !trailing_spaces {
                    blocks.push(Block::Paragraph(loose_inlines));
                    if self.record_locs {
                        locs.push(BlockLoc::Leaf(loose_offset));
                    }
                }
                let item = app_item(ListItem { task, blocks }, &mut locs);
                if let Some(Frame::List {
                    items, item_locs, ..
                }) = self.stack.last_mut()
                {
                    items.push(item);
                    if self.record_locs {
                        item_locs.push(locs);
                    }
                }
            }
            Frame::CodeBlock { lang, code } => match lang.as_deref() {
                Some("mermaid") => {
                    let mut h = DefaultHasher::new();
                    0u8.hash(&mut h);
                    code.hash(&mut h);
                    self.push_block(Block::Diagram {
                        kind: DiagramKind::Mermaid,
                        source: code,
                        hash: h.finish(),
                    });
                }
                Some("dot") | Some("graphviz") => {
                    let mut h = DefaultHasher::new();
                    1u8.hash(&mut h);
                    code.hash(&mut h);
                    self.push_block(Block::Diagram {
                        kind: DiagramKind::Dot,
                        source: code,
                        hash: h.finish(),
                    });
                }
                Some("math") => self.push_block(math_block(code)),
                _ => self.push_block(Block::CodeBlock {
                    lang,
                    code,
                    spans: Vec::new(),
                }),
            },
            Frame::Table {
                aligns,
                headers,
                rows,
                ..
            } => self.push_block(Block::Table {
                aligns,
                headers,
                rows,
            }),
        }
    }

    fn push_inline(&mut self, inl: Inline, src_offset: u32, anchors_block_offset: bool) {
        if let Some(Frame::Table { current_cell, .. }) = self.stack.last_mut() {
            current_cell.push(inl);
            return;
        }
        if let Some(top) = self.stack.last_mut() {
            match top {
                Frame::Heading { inlines, .. }
                | Frame::Emph(inlines)
                | Frame::Strong(inlines)
                | Frame::Strike(inlines)
                | Frame::Tag {
                    children: inlines, ..
                } => inlines.push(inl),
                Frame::Paragraph { inlines, offset } => {
                    if anchors_block_offset && offset.is_none() {
                        *offset = Some(src_offset);
                    }
                    inlines.push(inl);
                }
                Frame::Link { children, .. } => children.push(inl),
                Frame::Image { alt, .. } => {
                    let mut text = String::new();
                    stringify_inline(&inl, &mut text);
                    alt.push_str(&text.replace('\n', " "));
                }
                Frame::CodeBlock { code, .. } => {
                    if let Inline::Text(t) = inl {
                        code.push_str(&t);
                    }
                }
                Frame::Item {
                    loose_inlines,
                    loose_offset,
                    ..
                } => {
                    if loose_inlines.is_empty() {
                        *loose_offset = src_offset;
                    }
                    loose_inlines.push(inl)
                }
                // The text of a list item that was left out (`flatten`).
                Frame::Blockquote { blocks, locs } if self.left_out.last() == Some(&true) => {
                    match blocks.last_mut() {
                        Some(Block::Paragraph(inlines)) => inlines.push(inl),
                        _ => {
                            blocks.push(Block::Paragraph(vec![inl]));
                            if self.record_locs {
                                locs.push(BlockLoc::Leaf(src_offset));
                            }
                        }
                    }
                }
                Frame::Callout { blocks, .. } | Frame::Element { blocks, .. }
                    if self.left_out.last() == Some(&true) =>
                {
                    match blocks.last_mut() {
                        Some(Block::Paragraph(inlines)) => inlines.push(inl),
                        _ => blocks.push(Block::Paragraph(vec![inl])),
                    }
                }
                _ => {}
            }
        }
    }

    /// The innermost open frame that holds blocks.
    fn container(&self) -> Option<usize> {
        self.stack.iter().rposition(|frame| {
            matches!(
                frame,
                Frame::Blockquote { .. }
                    | Frame::Item { .. }
                    | Frame::Callout { .. }
                    | Frame::Element { .. }
            )
        })
    }

    /// Add `b` to the innermost block quote, list item or HTML element, or
    /// to the document, skipping the inline frames (paragraph, link,
    /// emphasis) an image sits in.
    fn push_block(&mut self, b: Block) {
        self.place(b, None, BlockLoc::Leaf(self.here))
    }

    /// Like [`Self::push_block`], for a block whose place in the source is
    /// not where the open top-level block starts.
    fn push_block_with_offset(&mut self, b: Block, offset: u32) {
        self.place(b, Some(offset), BlockLoc::Leaf(offset))
    }

    fn place(&mut self, b: Block, offset: Option<u32>, loc: BlockLoc) {
        let Some(at) = self.container() else {
            self.blocks.push(b);
            self.emitted_offsets.extend(offset);
            if self.record_locs {
                self.locs.push(loc);
            }
            return;
        };
        let frame = &mut self.stack[at];
        if let Frame::Item {
            blocks,
            locs,
            loose_inlines,
            loose_offset,
            ..
        } = frame
        {
            // The spaces between badges in a tight item are dropped.
            let inlines = std::mem::take(loose_inlines);
            if !is_blank(&inlines) {
                blocks.push(Block::Paragraph(trim_breaks(inlines)));
                if self.record_locs {
                    locs.push(BlockLoc::Leaf(*loose_offset));
                }
            }
        }
        if self.record_locs {
            if let Frame::Blockquote { locs, .. } | Frame::Item { locs, .. } = frame {
                locs.push(loc);
            }
        }
        if let Some(blocks) = frame.blocks_mut() {
            blocks.push(b);
        }
    }

    fn push_display_math(&mut self, b: Block, offset: u32) {
        self.flush_paragraph(offset);
        self.push_block_with_offset(b, offset);
    }

    /// Emit what the open paragraph holds so far, because a block (an image,
    /// display math) comes next in it.
    fn flush_paragraph(&mut self, src_offset: u32) {
        let Some(Frame::Paragraph { inlines, offset }) = self
            .stack
            .iter_mut()
            .rfind(|f| matches!(f, Frame::Paragraph { .. }))
        else {
            return;
        };
        let inlines = std::mem::take(inlines);
        let start = offset.take().unwrap_or(src_offset);
        if !is_blank(&inlines) {
            self.push_block_with_offset(Block::Paragraph(trim_breaks(inlines)), start);
        }
    }
}

fn math_block(source: String) -> Block {
    let mut h = DefaultHasher::new();
    2u8.hash(&mut h);
    source.hash(&mut h);
    Block::Diagram {
        kind: DiagramKind::Math,
        source,
        hash: h.finish(),
    }
}

fn inline_math(tex: &str) -> Inline {
    Inline::Math {
        text: crate::tex_unicode::to_unicode(tex),
        shown: crate::tex_unicode::to_math_text(tex),
        tex: tex.to_string(),
    }
}

/// The language of a fence's info string. Pandoc's `{.python .numberLines}`
/// and Quarto's `{mermaid}` name it in braces; the diagram languages match
/// in any case.
fn fence_language(info: &str) -> Option<String> {
    let info = info.trim();
    let lang = match info.strip_prefix('{') {
        Some(attrs) => attrs
            .split(|c: char| c.is_whitespace() || matches!(c, ',' | '}'))
            .next()
            .unwrap_or("")
            .trim_start_matches('.'),
        None => info,
    };
    let first = lang.split_whitespace().next()?.to_ascii_lowercase();
    if matches!(&*first, "mermaid" | "dot" | "graphviz" | "math") {
        return Some(first);
    }
    Some(lang.to_string())
}

/// A list item as the app that wrote it shows it: task states beyond `[ ]`
/// and `[x]`, and block properties hidden.
/// `locs` drops what the item does.
fn app_item(mut item: ListItem, locs: &mut Vec<BlockLoc>) -> ListItem {
    if item.task.is_none() {
        if let Some(Block::Paragraph(first)) = item.blocks.first_mut() {
            if let Some((checked, text)) = crate::compat::custom_task(first) {
                item.task = Some(checked);
                *first = text;
            }
        }
    }
    let mut at = 0;
    item.blocks = item
        .blocks
        .into_iter()
        .filter_map(|b| {
            let kept = match b {
                Block::Paragraph(inlines) if !inlines.is_empty() => {
                    let inlines = crate::compat::strip_block_properties(inlines);
                    (!inlines.is_empty()).then_some(Block::Paragraph(inlines))
                }
                other => Some(other),
            };
            if kept.is_some() {
                at += 1;
            } else if at < locs.len() {
                locs.remove(at);
            }
            kept
        })
        .collect();
    item
}

/// Drop the line breaks at both ends of a paragraph cut around an image.
fn trim_breaks(mut v: Vec<Inline>) -> Vec<Inline> {
    let is_break = |i: Option<&Inline>| matches!(i, Some(Inline::Text(t)) if t == "\n");
    while is_break(v.last()) {
        v.pop();
    }
    while is_break(v.first()) {
        v.remove(0);
    }
    v
}

/// Text of an HTML block, ready to be parsed as Markdown: without the
/// indentation of the tags around it, which would make it a code block. A
/// line may not start with `<`, or it would start another HTML block and
/// send the parse back here forever.
fn markdown_of(text: &str) -> String {
    let indent = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
    let shared = text
        .lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(indent)
        .min()
        .unwrap_or(0);
    let mut out = String::with_capacity(text.len());
    for (n, line) in text.split_inclusive('\n').enumerate() {
        let line = if n == 0 {
            line.trim_start_matches([' ', '\t'])
        } else {
            &line[shared.min(indent(line))..]
        };
        let body = line.trim_start();
        if body.starts_with('<') {
            out.push(FILLER);
            out.push_str(body);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The blocks of an HTML cell as one run of text, since a cell holds
/// inline content only.
fn cell_content(blocks: Vec<Block>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    for b in blocks {
        let content = match b {
            Block::Paragraph(i) => i,
            Block::Heading { inlines, .. } => vec![Inline::Strong(inlines)],
            Block::Image {
                url,
                alt,
                link,
                width,
            } => vec![Inline::Image {
                url,
                alt,
                link,
                width,
            }],
            Block::CodeBlock { code, .. } => vec![Inline::Code(code.trim_end().to_string())],
            Block::Diagram {
                kind: DiagramKind::Math,
                source,
                ..
            } => vec![inline_math(source.trim())],
            Block::Diagram { source, .. } => vec![Inline::Code(source.trim_end().to_string())],
            Block::List {
                ordered,
                start,
                items,
            } => {
                let mut lines = Vec::new();
                for (n, item) in (start..).zip(items) {
                    if !lines.is_empty() {
                        lines.push(Inline::Text("\n".into()));
                    }
                    lines.push(Inline::Text(match (item.task, ordered) {
                        (Some(true), _) => "☑ ".into(),
                        (Some(false), _) => "☐ ".into(),
                        (None, true) => format!("{n}. "),
                        (None, false) => "• ".into(),
                    }));
                    lines.extend(cell_content(item.blocks));
                }
                lines
            }
            Block::Blockquote(blocks) | Block::Callout { blocks, .. } => cell_content(blocks),
            Block::Embed { title, .. } => title,
            Block::Table { headers, rows, .. } => {
                let mut lines = Vec::new();
                for row in std::iter::once(headers).chain(rows) {
                    if row.iter().all(|c| c.is_empty()) {
                        continue;
                    }
                    if !lines.is_empty() {
                        lines.push(Inline::Text("\n".into()));
                    }
                    for (n, cell) in row.into_iter().enumerate() {
                        if n > 0 {
                            lines.push(Inline::Text(" | ".into()));
                        }
                        lines.extend(cell);
                    }
                }
                lines
            }
            Block::Rule => continue,
        };
        if !out.is_empty() && !content.is_empty() {
            out.push(Inline::Text("\n".into()));
        }
        out.extend(content);
    }
    out
}

/// Lay out `<tr>` rows as a table. A cell that spans columns or rows fills
/// the first of them and leaves the others empty. Without a header row the
/// headers are blank.
fn html_table(rows: Vec<Vec<HtmlCell>>, header_row: bool) -> Block {
    let has_header =
        header_row || rows.len() > 1 && rows[0].iter().all(|c| c.head) && !rows[0].is_empty();
    let mut grid: Vec<Vec<Option<Vec<Inline>>>> = Vec::with_capacity(rows.len());
    let mut aligns: Vec<Align> = Vec::new();
    let height = rows.len();
    grid.resize_with(height, Vec::new);
    for (y, row) in rows.into_iter().enumerate() {
        let mut x = 0;
        for cell in row {
            // Columns taken by a cell that reaches down from above.
            while grid[y].get(x).is_some_and(|c| c.is_some()) {
                x += 1;
            }
            let (w, h) = (cell.attrs.colspan, cell.attrs.rowspan);
            for line in &mut grid[y..height.min(y + h)] {
                if line.len() < x + w {
                    line.resize(x + w, None);
                }
                line[x..x + w].fill(Some(Vec::new()));
            }
            grid[y][x] = Some(cell.content);
            if aligns.len() < x + w {
                aligns.resize(x + w, Align::None);
            }
            if aligns[x] == Align::None && w == 1 {
                aligns[x] = cell.attrs.align;
            }
            x += w;
        }
    }
    let width = aligns.len();
    let mut rows = grid.into_iter().map(|mut row| {
        row.resize(width, None);
        row.into_iter().map(Option::unwrap_or_default).collect()
    });
    let headers = if has_header { rows.next() } else { None };
    Block::Table {
        headers: headers.unwrap_or_else(|| vec![Vec::new(); width]),
        rows: rows.collect(),
        aligns,
    }
}

/// A block quote whose first line is `[!kind] Title` (Obsidian callouts,
/// GitHub alerts) becomes a callout; any other stays a quote.
fn blockquote_or_callout(mut blocks: Vec<Block>) -> Block {
    let Some(Block::Paragraph(first)) = blocks.first() else {
        return Block::Blockquote(blocks);
    };
    let starts_like = matches!(first.first(), Some(Inline::Text(t)) if t.starts_with('['));
    if !starts_like {
        return Block::Blockquote(blocks);
    }
    let Block::Paragraph(first) = blocks.remove(0) else {
        unreachable!()
    };
    match crate::compat::split_callout_paragraph(first.clone()) {
        Some((head, title, body)) => {
            if !body.is_empty() {
                blocks.insert(0, Block::Paragraph(body));
            }
            Block::Callout {
                kind: head.kind,
                title,
                blocks,
                fold: head.fold,
            }
        }
        None => {
            blocks.insert(0, Block::Paragraph(first));
            Block::Blockquote(blocks)
        }
    }
}

/// Inline content of a one-line Markdown snippet (a `<summary>`).
fn inline_markdown(md: &str) -> Vec<Inline> {
    let (blocks, ..) = read_blocks(&markdown_of(md), false);
    blocks
        .into_iter()
        .find_map(|b| match b {
            Block::Paragraph(inlines) | Block::Heading { inlines, .. } => Some(inlines),
            _ => None,
        })
        .unwrap_or_else(|| vec![Inline::Text(md.to_string())])
}

/// The text of the `^[note]` that `src` shows as footnote `label`.
pub fn inline_footnote(src: &str, label: &str) -> Option<String> {
    if !src.contains("^[") || src.contains(&format!("[^{label}]:")) {
        return None;
    }
    let (mut blocks, mut offsets, _) = read_blocks(strip_frontmatter(src), false);
    let known = blocks.len();
    inline_footnotes(&mut blocks, &mut offsets);
    blocks[known..].iter().find_map(|b| match b {
        Block::Callout { title, blocks, .. } if inline_to_string(title) == label => {
            match blocks.as_slice() {
                [Block::Paragraph(note)] => Some(inline_to_string(note)),
                _ => None,
            }
        }
        _ => None,
    })
}

/// Move every `^[note]` to a footnote at the end of the document, numbered
/// past the footnotes the document names itself.
fn inline_footnotes(blocks: &mut Vec<Block>, offsets: &mut Vec<u32>) {
    fn named(b: &Block, out: &mut u64) {
        if let Block::Callout { kind, title, .. } = b {
            if kind == "footnote" {
                *out = (*out).max(inline_to_string(title).parse().unwrap_or(0));
            }
        }
    }
    fn walk(b: &mut Block, take: &mut impl FnMut(&mut Vec<Inline>)) {
        match b {
            Block::Heading { inlines, .. } | Block::Paragraph(inlines) => take(inlines),
            Block::Blockquote(blocks) | Block::Callout { blocks, .. } => {
                blocks.iter_mut().for_each(|b| walk(b, take))
            }
            Block::List { items, .. } => items
                .iter_mut()
                .flat_map(|i| &mut i.blocks)
                .for_each(|b| walk(b, take)),
            Block::Table { headers, rows, .. } => headers
                .iter_mut()
                .chain(rows.iter_mut().flatten())
                .for_each(take),
            _ => {}
        }
    }
    // Each note sits at the end, so offsets still ascend.
    let end = offsets.last().copied().unwrap_or(0);
    let mut last = 0;
    blocks.iter().for_each(|b| named(b, &mut last));
    let mut notes = Vec::new();
    for b in blocks.iter_mut() {
        walk(b, &mut |inlines| {
            while let Some(note) =
                crate::compat::take_inline_footnote(inlines, &(last + 1).to_string())
            {
                last += 1;
                notes.push(Block::Callout {
                    kind: "footnote".into(),
                    title: vec![Inline::Text(last.to_string())],
                    blocks: vec![Block::Paragraph(note)],
                    fold: None,
                });
            }
        });
    }
    offsets.extend(notes.iter().map(|_| end));
    blocks.extend(notes);
}

/// Apply [`crate::compat::enrich_inlines`] through the document. An image
/// embed (`![[pic.png]]`) becomes an image block where it stands, with the
/// paragraph's offset; a paragraph left empty is dropped.
fn enrich_blocks(
    blocks: Vec<Block>,
    offsets: Vec<u32>,
    mut locs: Vec<BlockLoc>,
) -> (Vec<Block>, Vec<u32>, Vec<BlockLoc>) {
    let mut out = Vec::with_capacity(blocks.len());
    let mut out_off = Vec::with_capacity(offsets.len());
    let mut out_locs = Vec::with_capacity(locs.len());
    for (i, b) in blocks.into_iter().enumerate() {
        let off = offsets.get(i).copied().unwrap_or(0);
        out.extend(enrich_block(b, locs.get_mut(i)));
        out_off.resize(out.len(), off);
        if let Some(loc) = locs.get_mut(i) {
            spread_loc(loc, out.len(), &mut out_locs);
        }
    }
    (out, out_off, out_locs)
}

/// Grow `out` to `len` for the blocks that the block at `loc` became: the
/// first is that block, the others are what was cut out of it.
fn spread_loc(loc: &mut BlockLoc, len: usize, out: &mut Vec<BlockLoc>) {
    if out.len() < len {
        let rest = BlockLoc::Leaf(loc.offset());
        out.push(std::mem::replace(loc, rest.clone()));
        out.resize(len, rest);
    }
}

fn enrich_block(b: Block, loc: Option<&mut BlockLoc>) -> Vec<Block> {
    use crate::compat::enrich_inlines;
    match b {
        Block::Paragraph(inlines) => {
            if let Some(notes) = crate::compat::embedded_notes(&inlines) {
                let embed = |link| Block::Embed {
                    title: vec![link],
                    note: None,
                };
                return notes.into_iter().map(embed).collect();
            }
            let (blocks, images) = split_images(enrich_inlines(inlines));
            let mut blocks: Vec<Block> = blocks
                .into_iter()
                .map(|b| match b {
                    Block::Paragraph(i) => Block::Paragraph(crate::compat::strip_block_id(i)),
                    other => other,
                })
                .collect();
            blocks.extend(images);
            blocks
        }
        Block::Heading { level, id, inlines } => {
            let mut inlines = enrich_inlines(inlines);
            let images = take_images(&mut inlines);
            let mut out = vec![Block::Heading { level, id, inlines }];
            out.extend(images);
            out
        }
        Block::Blockquote(blocks) => {
            let locs = match loc {
                Some(BlockLoc::Quote(_, locs)) => Some(locs),
                _ => None,
            };
            vec![Block::Blockquote(enrich_children(blocks, locs))]
        }
        Block::Callout {
            kind,
            title,
            blocks,
            fold,
        } => {
            let locs = match loc {
                Some(BlockLoc::Quote(_, locs)) => Some(locs),
                _ => None,
            };
            let mut title = enrich_inlines(title);
            let images = take_images(&mut title);
            let mut out = vec![Block::Callout {
                kind,
                title,
                blocks: enrich_children(blocks, locs),
                fold,
            }];
            out.extend(images);
            out
        }
        Block::List {
            ordered,
            start,
            items,
        } => {
            let mut item_locs = match loc {
                Some(BlockLoc::List(_, item_locs)) => item_locs.iter_mut(),
                _ => Default::default(),
            };
            vec![Block::List {
                ordered,
                start,
                items: items
                    .into_iter()
                    .map(|it| ListItem {
                        task: it.task,
                        blocks: enrich_children(it.blocks, item_locs.next()),
                    })
                    .collect(),
            }]
        }
        Block::Table {
            aligns,
            headers,
            rows,
        } => vec![Block::Table {
            aligns,
            headers: headers.into_iter().map(enrich_inlines).collect(),
            rows: rows
                .into_iter()
                .map(|r| r.into_iter().map(enrich_inlines).collect())
                .collect(),
        }],
        other => vec![other],
    }
}

/// Cut a paragraph at the images in it. The second list holds images from
/// inside bold or other styled text, which cannot be cut.
fn split_images(inlines: Vec<Inline>) -> (Vec<Block>, Vec<Block>) {
    if !inlines.iter().any(has_image) {
        return (vec![Block::Paragraph(inlines)], Vec::new());
    }
    let mut blocks = Vec::new();
    let mut nested = Vec::new();
    let mut run = Vec::new();
    let flush = |run: &mut Vec<Inline>, blocks: &mut Vec<Block>| {
        let run = std::mem::take(run);
        if !is_blank(&run) {
            blocks.push(Block::Paragraph(trim_breaks(run)));
        }
    };
    for i in inlines {
        let mut one = vec![i];
        let images = take_images(&mut one);
        if one.is_empty() {
            flush(&mut run, &mut blocks);
            blocks.extend(images);
        } else {
            nested.extend(images);
            run.extend(one);
        }
    }
    flush(&mut run, &mut blocks);
    (blocks, nested)
}

fn has_image(i: &Inline) -> bool {
    match i {
        Inline::Image { .. } => true,
        Inline::Emph(c)
        | Inline::Strong(c)
        | Inline::Strike(c)
        | Inline::Highlight(c)
        | Inline::Tag { children: c, .. }
        | Inline::Link { children: c, .. } => c.iter().any(has_image),
        _ => false,
    }
}

/// Take every image out of `v`, as blocks. Styled text left empty goes too.
fn take_images(v: &mut Vec<Inline>) -> Vec<Block> {
    let mut out = Vec::new();
    if !v.iter().any(has_image) {
        return out;
    }
    v.retain_mut(|i| match i {
        Inline::Image {
            url,
            alt,
            link,
            width,
        } => {
            out.push(Block::Image {
                url: std::mem::take(url),
                alt: std::mem::take(alt),
                link: link.take(),
                width: *width,
            });
            false
        }
        Inline::Emph(c)
        | Inline::Strong(c)
        | Inline::Strike(c)
        | Inline::Highlight(c)
        | Inline::Tag { children: c, .. }
        | Inline::Link { children: c, .. } => {
            out.extend(take_images(c));
            !c.is_empty()
        }
        _ => true,
    });
    out
}

fn enrich_children(blocks: Vec<Block>, locs: Option<&mut Vec<BlockLoc>>) -> Vec<Block> {
    let Some(locs) = locs else {
        return blocks
            .into_iter()
            .flat_map(|b| enrich_block(b, None))
            .collect();
    };
    let mut out = Vec::with_capacity(blocks.len());
    let mut out_locs = Vec::with_capacity(locs.len());
    for (i, b) in blocks.into_iter().enumerate() {
        out.extend(enrich_block(b, locs.get_mut(i)));
        if let Some(loc) = locs.get_mut(i) {
            spread_loc(loc, out.len(), &mut out_locs);
        }
    }
    *locs = out_locs;
    out
}

pub(crate) fn strip_frontmatter(src: &str) -> &str {
    let trimmed = src.trim_start_matches('\u{feff}');
    if !trimmed.starts_with("---") {
        return src;
    }
    let after = &trimmed[3..];
    let rest = after
        .strip_prefix("\r\n")
        .or_else(|| after.strip_prefix('\n'));
    let Some(rest) = rest else { return src };
    let mut idx = 0;
    for line in rest.split_inclusive('\n') {
        let l = line.trim_end_matches(['\r', '\n']);
        if l == "---" || l == "..." {
            return &rest[idx + line.len()..];
        }
        idx += line.len();
    }
    src
}

fn heading_level(l: HeadingLevel) -> u8 {
    match l {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// Only whitespace text: what a row of badges leaves between its images.
fn is_blank(inlines: &[Inline]) -> bool {
    inlines
        .iter()
        .all(|i| matches!(i, Inline::Text(t) if t.trim().is_empty()))
}

fn inline_to_string(v: &[Inline]) -> String {
    let mut s = String::new();
    for i in v {
        stringify_inline(i, &mut s);
    }
    s
}

fn stringify_inline(i: &Inline, s: &mut String) {
    match i {
        Inline::Text(t) | Inline::Code(t) | Inline::Math { text: t, .. } => s.push_str(t),
        Inline::Emph(c)
        | Inline::Strong(c)
        | Inline::Strike(c)
        | Inline::Highlight(c)
        | Inline::Tag { children: c, .. } => {
            for x in c {
                stringify_inline(x, s);
            }
        }
        Inline::Link { children, .. } => {
            for x in children {
                stringify_inline(x, s);
            }
        }
        Inline::Image { alt, .. } => s.push_str(alt),
    }
}

/// The heading id rmdv gives a heading's text (also used by HTML export).
pub fn slugify(s: &str) -> String {
    s.chars()
        .filter_map(|c| {
            if c.is_alphanumeric() {
                Some(c.to_ascii_lowercase())
            } else if c.is_whitespace() {
                Some('-')
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Collect the rendered (text) content of every Strong span in the parse.
    fn strong_texts(src: &str) -> Vec<String> {
        let (blocks, _) = parse(src);
        let mut out = Vec::new();
        for (_, b) in &blocks {
            if let Block::Paragraph(inlines) | Block::Heading { inlines, .. } = b {
                collect_strong(inlines, &mut out);
            }
        }
        out
    }

    fn emph_texts(src: &str) -> Vec<String> {
        let (blocks, _) = parse(src);
        let mut out = Vec::new();
        for (_, b) in &blocks {
            if let Block::Paragraph(inlines) | Block::Heading { inlines, .. } = b {
                collect_emph(inlines, &mut out);
            }
        }
        out
    }

    fn collect_strong(inlines: &[Inline], out: &mut Vec<String>) {
        for i in inlines {
            match i {
                Inline::Strong(c) => out.push(inline_to_string(c)),
                Inline::Emph(c) | Inline::Strike(c) | Inline::Link { children: c, .. } => {
                    collect_strong(c, out)
                }
                _ => {}
            }
        }
    }

    fn collect_emph(inlines: &[Inline], out: &mut Vec<String>) {
        for i in inlines {
            match i {
                Inline::Emph(c) => out.push(inline_to_string(c)),
                Inline::Strong(c)
                | Inline::Strike(c)
                | Inline::Highlight(c)
                | Inline::Tag { children: c, .. }
                | Inline::Link { children: c, .. } => collect_emph(c, out),
                _ => {}
            }
        }
    }

    #[test]
    fn cjk_strong_after_fullwidth_paren() {
        // Issue #6: `）**的` — closing `**` is preceded by a CJK punctuation
        // and followed by a CJK letter, which CommonMark flanking rules refuse
        // to close. rmdv should still render it bold.
        let src = "這個模型改善了**卷積神經網路（CNN）**的特徵提取效率。";
        assert_eq!(strong_texts(src), vec!["卷積神經網路（CNN）".to_string()]);
    }

    #[test]
    fn cjk_emph_after_fullwidth_paren() {
        // Same failure mode for single-asterisk emphasis.
        let src = "前綴*卷積（X）*的後綴";
        assert_eq!(emph_texts(src), vec!["卷積（X）".to_string()]);
    }

    #[test]
    fn cjk_strong_after_ideographic_period() {
        // CJK full stop 。 (U+3002) before the closing `**`.
        let src = "說明**重點。**接著繼續";
        assert_eq!(strong_texts(src), vec!["重點。".to_string()]);
    }

    #[test]
    fn cjk_strong_after_closing_quote() {
        // Right corner bracket 」 before the close.
        let src = "他說**「你好」**然後離開";
        assert_eq!(strong_texts(src), vec!["「你好」".to_string()]);
    }

    #[test]
    fn ascii_bold_unaffected() {
        // Plain ASCII bold still works and is byte-identical (no marker
        // injected, borrowed fast path).
        let src = "this is **bold** text";
        assert_eq!(strong_texts(src), vec!["bold".to_string()]);
        let (cooked, inserts, marker) = preprocess_cjk_emphasis(src);
        assert!(matches!(cooked, std::borrow::Cow::Borrowed(_)));
        assert!(inserts.is_empty());
        assert!(marker.is_none());
    }

    #[test]
    fn ascii_punct_before_close_not_rewritten() {
        // CommonMark intentionally leaves `**(foo)**bar` literal (punct before,
        // letter after, no space). We must NOT change ASCII semantics: no marker
        // is inserted, so it stays literal exactly as upstream / CommonMark.
        let src = "a **(foo)**bar";
        let (_, inserts, _) = preprocess_cjk_emphasis(src);
        assert!(
            inserts.is_empty(),
            "ASCII punctuation must not trigger a rewrite"
        );
        assert_eq!(strong_texts(src), Vec::<String>::new());
    }

    /// Bold that ends in `%`, `)`, `!` or code, before Chinese punctuation.
    #[test]
    fn strong_between_punctuation_on_both_sides() {
        for (src, bold) in [
            ("成長 **12%**，主要來自企業方案。", "12%"),
            ("成長**12%**，主要來自企業方案。", "12%"),
            ("這是 **(重點)**，說明。", "(重點)"),
            ("這是 **重點!**，說明。", "重點!"),
            ("速度 **快 3×**，很好。", "快 3×"),
            ("執行 **`cargo build`**，然後等。", "cargo build"),
            ("狀態 **完成 ✅**，下一步。", "完成 ✅"),
            ("⚠️**「注意」**請看。", "「注意」"),
            ("請看：**[連結](https://a.b)**。", "連結"),
            ("他說，**\"好\"**。", "“好”"),
            ("共「**12%**」。", "12%"),
            ("**_重點_**，說明。", "重點"),
            ("說明：**_重點_**。", "重點"),
            ("**~重點~**，說明。", "重點"),
        ] {
            assert_eq!(strong_texts(src).join("|"), bold, "{src}");
            assert!(!any_synthetic_marker_in_ast(src), "{src}");
        }
        let (blocks, _) = parse("| 項目 |\n| --- |\n| **12%**，主要 |\n");
        let [(_, Block::Table { rows, .. })] = &blocks[..] else {
            panic!("{blocks:?}");
        };
        assert!(
            matches!(&rows[0][0][..], [Inline::Strong(_), ..]),
            "{rows:?}"
        );
        assert_eq!(emph_texts("說明：**_重點_**。"), ["重點"]);
    }

    /// The same next to a letter, where English has a space.
    #[test]
    fn strong_with_other_punctuation_beside_a_cjk_letter() {
        for (src, bold) in [
            ("**100%**完成。", "100%"),
            ("**注意:**請先備份。", "注意:"),
            ("使用**`cargo build`**指令。", "cargo build"),
            ("看**(重點)**的說明。", "(重點)"),
            ("這是**\"核心\"**概念。", "“核心”"),
            ("修改**.env**檔案。", ".env"),
            ("見**[文件](https://a.b)**說明。", "文件"),
            ("共**-5%**與**+3%**兩種。", "-5%|+3%"),
            ("***100%***完成。", "100%"),
            ("進捗は**100%**です。", "100%"),
            ("이것은 **\"단어\"**입니다.", "“단어”"),
            ("(**重點**)與|**重點**|。", "重點|重點"),
        ] {
            assert_eq!(strong_texts(src).join("|"), bold, "{src}");
            assert!(!any_synthetic_marker_in_ast(src), "{src}");
        }
    }

    /// Bold holds the same between two letters as it does between spaces,
    /// where the parser needs no help.
    #[test]
    fn strong_reads_the_same_without_spaces_around_it() {
        fn strong(inlines: &[Inline]) -> Option<&Inline> {
            inlines.iter().find(|i| matches!(i, Inline::Strong(_)))
        }
        for text in [
            "(重點)",
            "\"核心\"",
            "'核心'",
            "他說\"好\"",
            "\"好\"他說",
            "it's",
            "3.5\"",
            "100%",
            "$100",
            "#標籤",
            "C++",
            "`cargo build`",
            "[連結](https://a.b)",
            "[[筆記]]",
            "<https://a.b/c>",
            "https://a.b/c)",
            "見 https://a.b/c?",
            "見 https://a.b/c）",
            "==重點==",
            "$x+1$",
            "<kbd>K</kbd>",
            "*斜*!",
            ":tada:",
            "完成 ✅",
            "...",
        ] {
            let of = |src: String| {
                let (blocks, _) = parse(&src);
                let [(_, Block::Paragraph(inlines))] = &blocks[..] else {
                    panic!("{src}: {blocks:?}");
                };
                assert!(!any_synthetic_marker_in_ast(&src), "{src}");
                strong(inlines).cloned()
            };
            let spaced = of(format!("甲 **{text}** 乙"));
            assert!(spaced.is_some(), "{text}");
            assert_eq!(of(format!("甲**{text}**乙")), spaced, "{text}");
            assert_eq!(of(format!("甲，**{text}**。乙")), spaced, "{text}");
        }
    }

    /// What pulldown-cmark takes the markers for.
    #[test]
    fn a_marker_is_a_symbol_or_a_letter() {
        let bold = |marker: char| {
            assert_eq!(marker.len_utf8() as u32, SYNTHETIC_MARKER_LEN);
            let src = format!("a **(b)**{marker}c");
            Parser::new(&src).any(|e| matches!(e, Event::Start(Tag::Strong)))
        };
        for index in 0..MARKER_COUNT as u32 {
            let [symbol, letter] = MARKER_STARTS.map(|s| char::from_u32(s + index).unwrap());
            assert!(bold(symbol) && !bold(letter), "{index}");
        }
    }

    #[test]
    fn stars_that_are_no_emphasis_stay() {
        for src in [
            // Footnote marks and wildcards.
            "價格*, 數量*",
            "單價 100%*，運費 20%*。",
            "套件 foo-*、bar-*、baz。",
            // Between a Latin letter and punctuation nothing changes.
            "中文 **(foo)**bar 中文",
            "中文 a**(foo)** 中文",
            // Escaped.
            "完成\\*，真的\\*。",
            "完成 100%\\**重點",
        ] {
            assert_eq!(strong_texts(src), Vec::<String>::new(), "{src}");
            assert_eq!(emph_texts(src), Vec::<String>::new(), "{src}");
            assert!(!any_synthetic_marker_in_ast(src), "{src}");
        }
    }

    #[test]
    fn fenced_code_block_untouched() {
        // Asterisks after CJK punctuation inside a fenced block must not get a
        // marker — code is rendered verbatim.
        let src = "```\n（X）**的\n```\n";
        let (_, inserts, _) = preprocess_cjk_emphasis(src);
        assert!(inserts.is_empty(), "fenced code must not be rewritten");
    }

    #[test]
    fn inline_code_untouched() {
        // Inline code span content is verbatim too.
        let src = "看這個 `（X）**的` 範例";
        let (_, inserts, _) = preprocess_cjk_emphasis(src);
        assert!(inserts.is_empty(), "inline code must not be rewritten");
    }

    #[test]
    fn cjk_emphasis_outside_code_still_rewritten_with_code_present() {
        // A real emphasis outside code is rewritten even when an inline code
        // span containing `*` precedes it on the same line.
        let src = "`a*b` 與**重點（X）**的對比";
        assert_eq!(strong_texts(src), vec!["重點（X）".to_string()]);
    }

    #[test]
    fn block_offsets_map_to_original_coordinates() {
        // Marker injection must not corrupt the byte offsets parse() returns:
        // each block's offset must point at the right line in the ORIGINAL src.
        // First line is a heading, second a paragraph that triggers a rewrite.
        let src = "# 標題\n\n這是**內容（X）**的段落\n";
        let (blocks, offsets) = parse(src);
        assert_eq!(blocks.len(), offsets.len());
        // Offsets must be non-decreasing and land within the original source.
        assert!(offsets.windows(2).all(|w| w[0] <= w[1]));
        assert!(offsets.iter().all(|&o| (o as usize) <= src.len()));
        // The paragraph block's offset must point at the paragraph's start
        // ("這是…"), i.e. the byte index of "這" in the ORIGINAL string.
        let para_start = src.find("這是").unwrap() as u32;
        let para_off = *offsets.last().unwrap();
        assert_eq!(
            para_off, para_start,
            "paragraph offset must map back to original coordinates"
        );
        // And it actually parsed as Strong.
        assert_eq!(strong_texts(src), vec!["內容（X）".to_string()]);
    }

    #[test]
    fn cjk_strong_opener_followed_by_punct() {
        // Issue #6 mirror case: the OPENING `**` is immediately followed by CJK
        // punctuation (`**「`), which also fails CommonMark flanking. Needs a
        // a marker after the opener AND before the closer.
        let src = "他說**「你好，世界」**然後離開";
        assert_eq!(strong_texts(src), vec!["「你好，世界」".to_string()]);
    }

    #[test]
    fn fence_ends_with_its_quote_or_item() {
        for src in [
            "> ```\n> code\n\n這是**重點（X）**的段落\n",
            "- ```\n  code\n\n這是**重點（X）**的段落\n",
            "- > ~~~\n  > code\n- 這是**重點（X）**的段落\n",
            "> - ```\n>   code\n>\n> 這是**重點（X）**的段落\n",
        ] {
            let (_, inserts, _) = preprocess_cjk_emphasis(src);
            assert_eq!(inserts.len(), 1, "{src:?}");
        }
    }

    #[test]
    fn fence_goes_on_inside_its_quote_or_item() {
        for src in [
            "> ```\n> 這是**重點（X）**的\n>\n> 這是**重點（X）**的\n> ```\n",
            "- a\n\n  ```\n  這是**重點（X）**的\n\n  - 這是**重點（X）**的\n  ```\n",
            "```\n> ```\n這是**重點（X）**的\n```\n",
            "10. ```\n    這是**重點（X）**的\n    ```\n",
        ] {
            let (_, inserts, _) = preprocess_cjk_emphasis(src);
            assert!(inserts.is_empty(), "{src:?}");
        }
    }

    #[test]
    fn tilde_fence_untouched() {
        // `~~~`-fenced blocks are skipped just like ```-fenced ones.
        let src = "~~~\n（X）**的\n~~~\n";
        let (_, inserts, _) = preprocess_cjk_emphasis(src);
        assert!(inserts.is_empty(), "~~~ fenced code must not be rewritten");
    }

    #[test]
    fn strikethrough_line_still_rewritten() {
        // A line starting with `~` for strikethrough must NOT be mistaken for a
        // fence delimiter; emphasis on it is still rewritten.
        let src = "~~刪除~~ 與**重點（X）**的對比";
        assert_eq!(strong_texts(src), vec!["重點（X）".to_string()]);
    }

    #[test]
    fn offsets_with_opener_insert_map_back() {
        // Opener-side inserts shift bytes too; offsets must still map back.
        let src = "# 標題\n\n他說**「話」**然後\n";
        let (blocks, offsets) = parse(src);
        assert_eq!(blocks.len(), offsets.len());
        assert!(offsets.windows(2).all(|w| w[0] <= w[1]));
        assert!(offsets.iter().all(|&o| (o as usize) <= src.len()));
        let para_start = src.find("他說").unwrap() as u32;
        assert_eq!(*offsets.last().unwrap(), para_start);
    }

    #[test]
    fn no_synthetic_marker_leaks_into_text() {
        // The injected marker must be stripped from rendered/searchable text.
        let src = "這是**內容（X）**的段落";
        assert!(!any_synthetic_marker_in_ast(src));
    }

    #[test]
    fn authored_zwsp_survives_cjk_emphasis_rewrite() {
        let src = "原文\u{200b}保留，並且**內容（X）**的格式正確";
        let (blocks, _) = parse(src);
        let rendered = blocks
            .iter()
            .find_map(|(_, block)| match block {
                Block::Paragraph(inlines) => Some(inline_to_string(inlines)),
                _ => None,
            })
            .expect("paragraph");

        assert_eq!(rendered.matches(ZWSP).count(), 1);
        assert!(rendered.contains("原文\u{200b}保留"));
        assert_eq!(strong_texts(src), vec!["內容（X）".to_string()]);
    }

    #[test]
    fn authored_literal_marker_survives_marker_collision() {
        let src = "保留\u{1D800}字元，並且**內容（X）**的格式正確";
        let (_, _, marker) = preprocess_cjk_emphasis(src);
        assert_eq!(marker, Some(['\u{1D801}', '\u{F0001}']));

        let (blocks, _) = parse(src);
        let rendered = blocks
            .iter()
            .find_map(|(_, block)| match block {
                Block::Paragraph(inlines) => Some(inline_to_string(inlines)),
                _ => None,
            })
            .expect("paragraph");
        assert!(rendered.contains('\u{1D800}'));
        assert_eq!(strong_texts(src), vec!["內容（X）".to_string()]);
    }

    #[test]
    fn decoded_marker_entity_survives_cjk_emphasis_rewrite() {
        let src = "保留 &#x1D800; 字元，並且**內容（X）**的格式正確";
        let (_, _, marker) = preprocess_cjk_emphasis(src);
        assert_eq!(marker, Some(['\u{1D801}', '\u{F0001}']));

        let (blocks, _) = parse(src);
        let rendered = blocks
            .iter()
            .find_map(|(_, block)| match block {
                Block::Paragraph(inlines) => Some(inline_to_string(inlines)),
                _ => None,
            })
            .expect("paragraph");
        assert!(rendered.contains('\u{1D800}'));
        assert_eq!(strong_texts(src), vec!["內容（X）".to_string()]);
    }

    #[test]
    fn decoded_marker_entity_survives_in_link_destination() {
        let src = "[連結](https://example.com/a&#X01D800;b/路徑（X）**的)";
        let (blocks, _) = parse(src);
        let url = blocks.iter().find_map(|(_, block)| match block {
            Block::Paragraph(inlines) => inlines.iter().find_map(|inline| match inline {
                Inline::Link { url, .. } => Some(url.as_str()),
                _ => None,
            }),
            _ => None,
        });

        assert_eq!(url, Some("https://example.com/a\u{1D800}b/路徑（X）**的"));
    }

    #[test]
    fn marker_occupancy_uses_one_pass_fixed_map() {
        let src = "\u{1D800} &#xF0001; &#X01D802; &#0120835; \u{F0004}";
        assert_eq!(
            MarkerOccupancy::from_source(src).first_free(),
            Some(['\u{1D805}', '\u{F0005}'])
        );
    }

    #[test]
    fn all_marker_characters_fall_back_without_marker() {
        let mut src = String::new();
        let range = MARKER_STARTS[0]..MARKER_STARTS[0] + MARKER_COUNT as u32;
        src.extend(range.filter_map(char::from_u32));
        src.push_str(" 並且**內容（X）**的格式正確");

        assert!(MarkerOccupancy::from_source(&src).first_free().is_none());
        let (cooked, inserts, marker) = preprocess_cjk_emphasis(&src);
        assert!(matches!(cooked, std::borrow::Cow::Borrowed(_)));
        assert!(inserts.is_empty());
        assert!(marker.is_none());
    }

    #[test]
    fn synthetic_marker_is_removed_from_link_destination() {
        let expected = "https://example.com/路徑（X）**的";
        let src = format!("[連結]({expected})");
        let (blocks, _) = parse(&src);
        let url = blocks.iter().find_map(|(_, block)| match block {
            Block::Paragraph(inlines) => inlines.iter().find_map(|inline| match inline {
                Inline::Link { url, .. } => Some(url.as_str()),
                _ => None,
            }),
            _ => None,
        });

        assert_eq!(url, Some(expected));
    }

    /// Every image in `blocks`, nested ones included, as (url, alt, link).
    fn images(blocks: &[Block]) -> Vec<(String, String, Option<String>)> {
        let mut out = Vec::new();
        for block in blocks {
            match block {
                Block::Image { url, alt, link, .. } => {
                    out.push((url.clone(), alt.clone(), link.clone()))
                }
                Block::Blockquote(inner) => out.extend(images(inner)),
                Block::List { items, .. } => {
                    for item in items {
                        out.extend(images(&item.blocks));
                    }
                }
                Block::Table { headers, rows, .. } => {
                    for i in headers.iter().chain(rows.iter().flatten()).flatten() {
                        if let Inline::Image { url, alt, link, .. } = i {
                            out.push((url.clone(), alt.clone(), link.clone()));
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn blocks_of(src: &str) -> Vec<Block> {
        parse(src).0.into_iter().map(|(_, b)| b).collect()
    }

    fn image(url: &str, alt: &str, link: Option<&str>) -> (String, String, Option<String>) {
        (url.into(), alt.into(), link.map(Into::into))
    }

    #[test]
    fn an_image_wrapped_in_a_link_keeps_the_link() {
        let blocks =
            blocks_of("[![build](https://img.example/b.svg)](https://ci.example.com)\n\nAfter.\n");
        assert_eq!(
            images(&blocks),
            vec![image(
                "https://img.example/b.svg",
                "build",
                Some("https://ci.example.com")
            )]
        );
        assert_eq!(
            blocks[1..],
            [Block::Paragraph(vec![Inline::Text("After.".into())])],
            "the alt text is not left behind as a link paragraph"
        );
    }

    #[test]
    fn an_unlinked_image_has_no_link_and_keeps_its_alt_text() {
        let blocks = blocks_of("![a *nice* plot](plot.png)\n\nNext.\n");
        assert_eq!(
            images(&blocks),
            vec![image("plot.png", "a nice plot", None)]
        );
        assert_eq!(
            blocks[1..],
            [Block::Paragraph(vec![Inline::Text("Next.".into())])]
        );
    }

    #[test]
    fn a_row_of_badges_keeps_each_link() {
        let blocks = blocks_of(
            "[![a](a.svg)](https://a.example) [![b](b.svg)](https://b.example)\n\nAfter.\n",
        );
        assert_eq!(
            images(&blocks),
            vec![
                image("a.svg", "a", Some("https://a.example")),
                image("b.svg", "b", Some("https://b.example")),
            ]
        );
        assert_eq!(
            blocks[2..],
            [Block::Paragraph(vec![Inline::Text("After.".into())])],
            "no blank paragraph is left between the badges"
        );
    }

    #[test]
    fn a_linked_image_in_a_list_item_keeps_its_link() {
        let blocks = blocks_of("- [![x](x.svg)](docs/x.md)\n- two\n");
        assert_eq!(
            images(&blocks),
            vec![image("x.svg", "x", Some("docs/x.md"))]
        );
        let Some(Block::List { items, .. }) = blocks.first() else {
            panic!("a list: {blocks:?}");
        };
        assert_eq!(items.len(), 2, "{blocks:?}");
    }

    #[test]
    fn a_badge_in_a_table_cell_does_not_end_the_table() {
        let blocks = blocks_of(
            "| Name | Status |\n|---|---|\n| one | [![ok](ok.svg)](https://ci.example) |\n| two | done |\n",
        );
        assert_eq!(
            images(&blocks),
            vec![image("ok.svg", "ok", Some("https://ci.example"))]
        );
        let table = blocks
            .iter()
            .find_map(|b| match b {
                Block::Table { rows, .. } => Some(rows),
                _ => None,
            })
            .expect("a table");
        assert_eq!(table.len(), 2, "both rows stay in the table: {blocks:?}");
    }

    #[test]
    fn a_heading_with_an_image_keeps_the_alt_text_as_its_title() {
        let blocks = blocks_of("# ![logo](l.png)\n\ntext\n");
        assert_eq!(images(&blocks), vec![image("l.png", "logo", None)]);
        assert!(
            blocks.iter().any(|b| matches!(
                b,
                Block::Heading { id, inlines, .. }
                    if id == "logo" && inline_to_string(inlines) == "logo"
            )),
            "{blocks:?}"
        );
        let blocks = blocks_of("# ![logo](l.png) Title\n");
        assert!(
            blocks.iter().any(|b| matches!(
                b,
                Block::Heading { id, .. } if id == "logo-title"
            )),
            "the anchor stays logo-title: {blocks:?}"
        );
    }

    #[test]
    fn a_row_of_badges_in_a_list_item_leaves_no_blank_paragraph() {
        let blocks = blocks_of("- [![a](a.svg)](u1) [![b](b.svg)](u2)\n- two\n");
        let Some(Block::List { items, .. }) = blocks.first() else {
            panic!("a list: {blocks:?}");
        };
        assert_eq!(
            items[0].blocks,
            vec![
                Block::Image {
                    url: "a.svg".into(),
                    alt: "a".into(),
                    link: Some("u1".into()),
                    width: None,
                },
                Block::Image {
                    url: "b.svg".into(),
                    alt: "b".into(),
                    link: Some("u2".into()),
                    width: None,
                },
            ]
        );
    }

    #[test]
    fn a_link_with_an_image_and_text_keeps_both() {
        let blocks = blocks_of("[![logo](l.png) Project](https://p.example)\n");
        assert_eq!(
            images(&blocks),
            vec![image("l.png", "logo", Some("https://p.example"))]
        );
        assert!(
            blocks.iter().any(|b| matches!(
                b,
                Block::Paragraph(inlines) if matches!(
                    inlines.as_slice(),
                    [Inline::Link { url, children }]
                        if url == "https://p.example"
                            && children == &vec![Inline::Text(" Project".into())]
                )
            )),
            "{blocks:?}"
        );
    }

    #[test]
    fn synthetic_marker_is_removed_from_image_destination() {
        let expected = "https://example.com/圖片（X）**的.png";
        let src = format!("![圖片]({expected})");
        let (blocks, _) = parse(&src);
        let url = blocks.iter().find_map(|(_, block)| match block {
            Block::Image { url, .. } => Some(url.as_str()),
            _ => None,
        });

        assert_eq!(url, Some(expected));
    }

    /// True if a BMP private-use marker appears anywhere in the parsed AST.
    /// Test inputs do not author private-use scalars, so any match leaked from
    /// preprocessing.
    fn any_synthetic_marker_in_ast(src: &str) -> bool {
        let (blocks, _) = parse(src);
        blocks.iter().any(|(_, b)| block_has_synthetic_marker(b))
    }

    fn is_marker(c: char) -> bool {
        let in_range = |start| (start..start + MARKER_COUNT as u32).contains(&(c as u32));
        MARKER_STARTS.into_iter().any(in_range)
    }

    fn has_synthetic_marker(s: &str) -> bool {
        s.chars().any(is_marker)
    }

    fn block_has_synthetic_marker(b: &Block) -> bool {
        match b {
            Block::Paragraph(inl) | Block::Heading { inlines: inl, .. } => {
                inl.iter().any(inline_has_synthetic_marker)
            }
            Block::CodeBlock { code, .. } => has_synthetic_marker(code),
            Block::Diagram { source, .. } => has_synthetic_marker(source),
            Block::Blockquote(bs) => bs.iter().any(block_has_synthetic_marker),
            Block::List { items, .. } => items
                .iter()
                .any(|it| it.blocks.iter().any(block_has_synthetic_marker)),
            Block::Table { headers, rows, .. } => {
                headers.iter().flatten().any(inline_has_synthetic_marker)
                    || rows
                        .iter()
                        .flatten()
                        .flatten()
                        .any(inline_has_synthetic_marker)
            }
            _ => false,
        }
    }

    fn inline_has_synthetic_marker(i: &Inline) -> bool {
        match i {
            Inline::Text(s) | Inline::Code(s) => has_synthetic_marker(s),
            Inline::Math { tex, text, .. } => {
                has_synthetic_marker(tex) || has_synthetic_marker(text)
            }
            Inline::Emph(c)
            | Inline::Strong(c)
            | Inline::Strike(c)
            | Inline::Highlight(c)
            | Inline::Tag { children: c, .. } => c.iter().any(inline_has_synthetic_marker),
            Inline::Link { url, children } => {
                has_synthetic_marker(url) || children.iter().any(inline_has_synthetic_marker)
            }
            Inline::Image { url, alt, .. } => {
                has_synthetic_marker(url) || has_synthetic_marker(alt)
            }
        }
    }

    #[test]
    fn no_synthetic_marker_leaks_into_multiline_inline_code() {
        // An inline code span that spans a soft break: the per-line preprocessor
        // can't see it's inside code, so it may inject a marker that pulldown
        // emits as Event::Code. That marker must still be stripped.
        let src = "`\n（X）**字`";
        assert!(
            !any_synthetic_marker_in_ast(src),
            "marker must not leak into multi-line inline code"
        );
    }

    #[test]
    fn no_synthetic_marker_leaks_into_display_math() {
        // Display math `$$…$$` contains `*` as LaTeX, not emphasis. No marker
        // may reach the math source or its content hash.
        let src = "$$（X）*的*$$";
        assert!(!any_synthetic_marker_in_ast(src));
        // The content hash must match the same math written without any CJK-punct
        // trigger — i.e. the hash is computed over clean source.
        let polluted = parse(src);
        let clean = parse("$$ x *y* $$");
        let polluted_hash = polluted.0.iter().find_map(|(_, b)| match b {
            Block::Diagram { hash, .. } => Some(*hash),
            _ => None,
        });
        let clean_hash = clean.0.iter().find_map(|(_, b)| match b {
            Block::Diagram { hash, .. } => Some(*hash),
            _ => None,
        });
        assert!(polluted_hash.is_some() && clean_hash.is_some());
        // (Different content → different hash; the point is the polluted hash is
        // over clean "（X）*的*", without the marker. Recompute the expected.)
        let mut h = DefaultHasher::new();
        2u8.hash(&mut h);
        "（X）*的*".hash(&mut h);
        assert_eq!(
            polluted_hash.unwrap(),
            h.finish(),
            "display-math hash must be over marker-free source"
        );
    }

    #[test]
    fn no_synthetic_marker_leaks_into_inline_math() {
        // No marker may appear in inline math's TeX or its Unicode reading.
        let src = "計算 $x（X）*的*$ 完成";
        assert!(
            !any_synthetic_marker_in_ast(src),
            "marker must not leak into inline math text"
        );
    }

    #[test]
    fn map_offset_back_boundary() {
        // An insertion at byte 5 (rewritten coords) means a marker occupies
        // [5, 9). An offset exactly at 5 must NOT shift back (the marker starts
        // at/after it); only insertions strictly before it count.
        assert_eq!(map_offset_back(5, &[5]), 5);
        assert_eq!(map_offset_back(9, &[5]), 5); // right after the marker
        assert_eq!(map_offset_back(4, &[5]), 4); // before the insertion, unchanged
        assert_eq!(map_offset_back(20, &[5, 10, 15]), 20 - 12);
        assert_eq!(map_offset_back(10, &[5, 10, 15]), 10 - 4); // one strictly before
    }

    #[test]
    fn degenerate_asterisks_do_not_panic() {
        // Trailing/leading `*` runs and punct-adjacent stars at string edges
        // must never panic or produce out-of-bounds offsets.
        for s in [
            "*",
            "**",
            "（X）*",
            "（X）**",
            "*（",
            "**（",
            "（）*的*（）",
        ] {
            let _ = preprocess_cjk_emphasis(s);
            let (blocks, offsets) = parse(s);
            assert_eq!(blocks.len(), offsets.len());
            assert!(offsets.iter().all(|&o| (o as usize) <= s.len()));
        }
    }

    #[test]
    fn ideographic_space_does_not_trigger_rewrite() {
        // U+3000 is whitespace; `*` adjacent to it already flanks correctly, so
        // we must not waste a marker there. Bold still renders (via the space).
        let src = "標題　**內容**　結束"; // 　 is U+3000
        let (_, inserts, _) = preprocess_cjk_emphasis(src);
        assert!(
            inserts.is_empty(),
            "ideographic space must not trigger a rewrite"
        );
        assert_eq!(strong_texts(src), vec!["內容".to_string()]);
    }

    #[test]
    fn crlf_line_endings() {
        let src = "標題\r\n\r\n這是**內容（X）**的\r\n";
        let (blocks, offsets) = parse(src);
        assert_eq!(blocks.len(), offsets.len());
        assert!(offsets.iter().all(|&o| (o as usize) <= src.len()));
        assert_eq!(strong_texts(src), vec!["內容（X）".to_string()]);
    }

    fn plain_text(src: &str) -> String {
        let (blocks, _) = parse(src);
        let mut out = String::new();
        for (_, b) in &blocks {
            if let Block::Paragraph(inlines) = b {
                out.push_str(&inline_to_string(inlines));
            }
        }
        out
    }

    #[test]
    fn currency_amounts_do_not_open_inline_math() {
        let src = "For Q3 2026, management guided to approximately **$3.3 billion revenue**, **48–49% non-GAAP operating margin**, and **$1.06–$1.08 non-GAAP diluted EPS.** These are forward-looking.";
        assert_eq!(
            strong_texts(src),
            vec![
                "$3.3 billion revenue".to_string(),
                "48–49% non-GAAP operating margin".to_string(),
                "$1.06–$1.08 non-GAAP diluted EPS.".to_string(),
            ]
        );
        let text = plain_text(src);
        assert!(!text.contains('\u{1}'));
        assert!(text.contains("$3.3 billion revenue"));
    }

    #[test]
    fn currency_plain_text_keeps_dollar_signs() {
        assert_eq!(
            plain_text("costs $5 and $10 today"),
            "costs $5 and $10 today"
        );
        assert_eq!(plain_text("a $ b and $ c"), "a $ b and $ c");
    }

    #[test]
    fn real_inline_math_still_parses_as_math() {
        // Inline math reads as Unicode (`crate::tex_unicode`).
        for (src, want) in [
            ("$x^2$", "x²"),
            ("$a$ and $b$", "a and b"),
            ("$\\alpha$,", "α,"),
            ("($n$)", "(n)"),
            ("$a+b$.", "a+b."),
        ] {
            assert_eq!(plain_text(src), want, "{src}");
        }
        // Math inside bold stays one bold span with the math inside.
        assert_eq!(strong_texts("**$x^2$**"), vec!["x²".to_string()]);
        let (blocks, _) = parse("Energy $E=mc^2$ here");
        let Block::Paragraph(inlines) = &blocks[0].1 else {
            panic!("paragraph");
        };
        assert!(inlines.contains(&Inline::Math {
            tex: "E=mc^2".into(),
            text: "E = mc²".into(),
            shown: "𝐸 = 𝑚𝑐²".into(),
        }));
    }

    #[test]
    fn currency_masking_keeps_offsets() {
        let src = "intro\n\ncosts $5 and $10 today\n\nafter **bold** $x$\n";
        let (blocks, offsets) = parse(src);
        assert_eq!(blocks.len(), offsets.len());
        assert_eq!(offsets[1] as usize, src.find("costs").unwrap());
        assert_eq!(offsets[2] as usize, src.find("after").unwrap());
    }

    fn text(s: &str) -> Inline {
        Inline::Text(s.into())
    }

    #[test]
    fn notion_aside_becomes_a_callout_that_keeps_its_text() {
        let src = "# Page\n\n<aside>\n💡 Remember **this**\n\n</aside>\n\nAfter\n";
        let (blocks, offsets) = parse(src);
        assert_eq!(blocks.len(), offsets.len());
        let b: Vec<_> = blocks.into_iter().map(|(_, b)| b).collect();
        assert_eq!(b.len(), 3, "{b:?}");
        let Block::Callout {
            kind,
            blocks: inner,
            fold,
            ..
        } = &b[1]
        else {
            panic!("{:?}", b[1])
        };
        assert_eq!((kind.as_str(), *fold), ("aside", None));
        assert_eq!(
            inner,
            &vec![Block::Paragraph(vec![
                text("💡 Remember "),
                Inline::Strong(vec![text("this")])
            ])]
        );
        assert_eq!(offsets[1] as usize, src.find("<aside>").unwrap());
        assert_eq!(b[2], Block::Paragraph(vec![text("After")]));
    }

    #[test]
    fn notion_aside_spanning_several_blocks_holds_them_all() {
        let b = blocks_of("<aside>\nOne\n\n- a\n- b\n\n</aside>\n");
        let Block::Callout { blocks, .. } = &b[0] else {
            panic!("{b:?}")
        };
        assert_eq!(blocks.len(), 2, "{blocks:?}");
        assert!(matches!(blocks[1], Block::List { .. }));
    }

    #[test]
    fn details_toggle_has_summary_title_and_starts_folded() {
        let b = blocks_of(
            "<details>\n<summary>More</summary>\nHidden body\n\n</details>\n\n<details open><summary>Open</summary>x</details>\n",
        );
        assert_eq!(
            b[0],
            Block::Callout {
                kind: "details".into(),
                title: vec![text("More")],
                blocks: vec![Block::Paragraph(vec![text("Hidden body")])],
                fold: Some(true),
            }
        );
        assert!(matches!(
            &b[1],
            Block::Callout {
                fold: Some(false),
                ..
            }
        ));
    }

    #[test]
    fn a_web_page_reads_as_text_not_as_markdown() {
        let text = |html: &str| match &parse_html(html).0[..] {
            [(_, Block::Paragraph(inlines))] => inline_to_string(inlines),
            other => panic!("{html}: {other:?}"),
        };
        for shown in [
            "2 * 3 * 4 and *stars*",
            "# not a heading",
            "- not a list",
            "1. not a list either",
            "$5 and $6",
            "a [b](c) `d` ~e~ {f} x^2^",
            "--flag, a::b, 100%%, ==x==, [[y]]",
            "snake_case_name and _this_",
            "C:\\(path\\)",
            "=====",
        ] {
            assert_eq!(text(&format!("<p>{shown}</p>")), shown);
        }
        assert_eq!(
            text("<p>\n   one\n\n        two <span>three</span>\n</p>"),
            "one two three"
        );
        assert_eq!(text("<p>1 &lt; 2 &amp;&copy;</p>"), "1 < 2 &©");
    }

    #[test]
    fn a_web_page_keeps_its_structure_and_drops_what_does_not_show() {
        let (blocks, offsets) = parse_html(
            "<html><head><title>no</title><body><header>Top</header>\
             <svg><text>no</text></svg><script>if (a < b) no()</script>\
             <table><thead><tr><th>A<tbody><tr><td><a href=x>1</a></table>\
             <pre><code class=language-py>x = 1\n</code></pre><img src=a.png>",
        );
        let kinds: Vec<_> = blocks
            .iter()
            .map(|(_, b)| match b {
                Block::Paragraph(i) => inline_to_string(i),
                Block::Table { .. } => "table".into(),
                Block::CodeBlock { lang, .. } => format!("code {lang:?}"),
                Block::Image { url, .. } => url.clone(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(kinds, ["Top", "table", "code Some(\"py\")", "a.png"]);
        assert_eq!(offsets.len(), blocks.len());
        assert!(offsets.windows(2).all(|w| w[0] < w[1]), "{offsets:?}");
    }

    #[test]
    fn unfinished_html_tag_does_not_recurse() {
        let b = blocks_of("<div\n");
        assert!(
            matches!(b.as_slice(), [Block::Paragraph(p)] if inline_to_string(p) == "<div"),
            "{b:?}"
        );
        let b = blocks_of("<aside>\n<span\n");
        assert!(
            matches!(&b[0], Block::Callout { blocks, .. } if !blocks.is_empty()),
            "{b:?}"
        );
    }

    #[test]
    fn unclosed_aside_still_shows_its_content() {
        let b = blocks_of("<aside>\nText\n\nMore\n");
        assert!(
            matches!(&b[0], Block::Callout { blocks, .. } if blocks.len() == 2),
            "{b:?}"
        );
    }

    #[test]
    fn html_inside_a_list_item_does_not_break_the_list() {
        let b = blocks_of("- a\n\n  <div>x</div>\n\n- b\n");
        let Block::List { items, .. } = &b[0] else {
            panic!("{b:?}")
        };
        assert_eq!(items.len(), 2, "{b:?}");
    }

    #[test]
    fn html_img_becomes_an_image_and_other_tags_keep_text() {
        let b = blocks_of(
            "<p align=\"center\"><img src=\"a.png\" width=\"200\"></p>\n\n<div>Hello</div>\n",
        );
        assert_eq!(
            b,
            vec![
                Block::Image {
                    url: "a.png".into(),
                    alt: String::new(),
                    link: None,
                    width: Some(200),
                },
                Block::Paragraph(vec![text("Hello")]),
            ]
        );
    }

    #[test]
    fn obsidian_and_github_callouts_parse_kind_title_and_fold() {
        let b = blocks_of("> [!warning]- Careful *now*\n> Body line\n\n> [!NOTE]\n> Plain note\n\n> just a quote\n");
        assert_eq!(
            b[0],
            Block::Callout {
                kind: "warning".into(),
                title: vec![text("Careful "), Inline::Emph(vec![text("now")])],
                blocks: vec![Block::Paragraph(vec![text("Body line")])],
                fold: Some(true),
            }
        );
        assert_eq!(
            b[1],
            Block::Callout {
                kind: "note".into(),
                title: vec![],
                blocks: vec![Block::Paragraph(vec![text("Plain note")])],
                fold: None,
            }
        );
        assert!(matches!(b[2], Block::Blockquote(_)));
    }

    #[test]
    fn footnotes_link_to_their_definitions() {
        let b = blocks_of("Text[^1].\n\n[^1]: The note.\n");
        assert_eq!(
            b[0],
            Block::Paragraph(vec![
                text("Text"),
                Inline::Link {
                    url: "#^1".into(),
                    children: vec![text("[1]")]
                },
                text("."),
            ])
        );
        assert_eq!(
            b[1],
            Block::Callout {
                kind: "footnote".into(),
                title: vec![text("1")],
                blocks: vec![Block::Paragraph(vec![text("The note.")])],
                fold: None,
            }
        );
    }

    #[test]
    fn wikilinks_highlights_and_embeds_in_documents() {
        let (blocks, offsets) =
            parse("See [[Note|this]] and ==that==.\n\n![[pic.png]]\n\n| a |\n| - |\n| [[X]] |\n");
        assert_eq!(blocks.len(), offsets.len());
        let b: Vec<_> = blocks.into_iter().map(|(_, b)| b).collect();
        assert_eq!(
            b[0],
            Block::Paragraph(vec![
                text("See "),
                Inline::Link {
                    url: "wiki:Note".into(),
                    children: vec![text("this")]
                },
                text(" and "),
                Inline::Highlight(vec![text("that")]),
                text("."),
            ])
        );
        assert_eq!(
            b[1],
            Block::Image {
                url: "wiki:pic.png".into(),
                alt: "pic.png".into(),
                link: None,
                width: None,
            }
        );
        let Block::Table { rows, .. } = &b[2] else {
            panic!("{b:?}")
        };
        assert!(matches!(&rows[0][0][0], Inline::Link { url, .. } if url == "wiki:X"));
    }

    #[test]
    fn code_keeps_wiki_and_highlight_syntax_literally() {
        let b = blocks_of("`[[x]] ==y==`\n");
        assert_eq!(
            b[0],
            Block::Paragraph(vec![Inline::Code("[[x]] ==y==".into())])
        );
    }

    #[test]
    fn html_tables_lay_out_spans_and_left_out_closing_tags() {
        let b = blocks_of(
            "<table><tr><th colspan=2>AB<th>C\n<tr><td rowspan=2>x<td>1<td>2\n\
             <tr><td>3<td><ul><li>p<li>q</ul></table>\n",
        );
        let [Block::Table { headers, rows, .. }] = b.as_slice() else {
            panic!("{b:?}")
        };
        let row = |r: &[Vec<Inline>]| r.iter().map(|c| inline_to_string(c)).collect::<Vec<_>>();
        assert_eq!(row(headers), ["AB", "", "C"]);
        assert_eq!(row(&rows[0]), ["x", "1", "2"]);
        assert_eq!(row(&rows[1]), ["", "3", "• p\n• q"]);
    }

    #[test]
    fn html_left_open_in_a_container_ends_with_it() {
        let b = blocks_of("> <details>\n> <summary>S</summary>\n> inner\n\nafter <b>bold\n");
        let [Block::Blockquote(q), Block::Paragraph(p)] = b.as_slice() else {
            panic!("{b:?}")
        };
        assert!(matches!(q.as_slice(), [Block::Callout { kind, .. }] if kind == "details"));
        assert_eq!(p[1], Inline::Strong(vec![text("bold")]));
    }

    #[test]
    fn broken_html_neither_hangs_nor_loses_text() {
        for src in [
            "<div",
            "<div>\n<div <p>a</p>\n",
            "- <img src=a.png>\n- <?php echo 1 ?>\n",
            "</td></table></li>\n\ntext\n",
            "<table><li>a</table>\n",
            "<li>a\n<td>b\n",
            "<!DOCTYPE html>\n<html><body>\ntext\n",
            "<a href=\"x",
            "<table><tr><td colspan=999999999 rowspan=999999999>a</table>\n",
        ] {
            parse(src);
        }
        let b = blocks_of("</td></table></li>\n\ntext\n");
        assert_eq!(b, vec![Block::Paragraph(vec![text("text")])]);
        let b = blocks_of("<li>a</li>\n");
        assert_eq!(b, vec![Block::Paragraph(vec![text("a")])]);
    }

    #[test]
    fn blocks_cut_out_of_a_paragraph_keep_their_lines() {
        let src = "one\n![a](a.png)\ntwo https://a.b/c\n\n\\[ x^2 \\]\n\nthree\n";
        let (blocks, offsets) = parse(src);
        let lines: Vec<usize> = offsets
            .iter()
            .map(|&o| src[..o as usize].matches('\n').count() + 1)
            .collect();
        assert_eq!(blocks.len(), 5, "{blocks:?}");
        assert_eq!(lines, [1, 2, 3, 5, 7]);
    }

    #[test]
    fn dollar_signs_in_an_address_stay_in_it() {
        let b = blocks_of("https://a.b/?x=$1&y=$2 and $5\n");
        let [Block::Paragraph(p)] = b.as_slice() else {
            panic!("{b:?}")
        };
        assert!(
            matches!(&p[0], Inline::Link { url, .. } if url == "https://a.b/?x=$1&y=$2"),
            "{p:?}"
        );
        assert_eq!(inline_to_string(p), "https://a.b/?x=$1&y=$2 and $5");
    }

    #[test]
    fn inline_footnotes_are_numbered_after_named_ones() {
        let b = blocks_of("A^[one [x] *y*] B[^1] C^[note two]\n\n[^1]: named\n");
        let labels: Vec<String> = b
            .iter()
            .filter_map(|b| match b {
                Block::Callout { title, .. } => Some(inline_to_string(title)),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["1", "2", "3"]);
        let Block::Paragraph(p) = &b[0] else {
            panic!("{b:?}")
        };
        assert_eq!(inline_to_string(p), "A[2] B[1] C[3]");
        let src = "A^[one [x] *y*] B[^1] C^[note two]\n\n[^1]: named\n";
        assert_eq!(inline_footnote(src, "3").as_deref(), Some("note two"));
        assert_eq!(inline_footnote(src, "1"), None);
        let b = blocks_of("IDEA = /^[+a]\\s/ and ^[a-z] here\n");
        assert_eq!(b.len(), 1, "{b:?}");
    }

    #[test]
    fn plain_blocks_keep_the_ids_they_had() {
        // Fold state and scroll anchors are kept by these.
        let ids = |src: &str| parse(src).0.iter().map(|(id, _)| id.0).collect::<Vec<_>>();
        assert_eq!(ids("| a |\n|---|\n| b |\n"), [17_836_875_344_060_938_043]);
        assert_ne!(ids("| a |\n|---|\n| b |\n"), ids("| a |\n|--:|\n| b |\n"));
        assert_ne!(ids("1. a\n"), ids("2. a\n"));
    }
}
