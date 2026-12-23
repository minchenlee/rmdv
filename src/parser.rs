use crate::ast::{Block, BlockId, DiagramKind, Inline, ListItem};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};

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

pub(crate) fn parse_with_locs(src: &str) -> (Vec<(BlockId, Block)>, Vec<u32>, Vec<BlockLoc>) {
    parse_impl(src, true)
}

fn parse_impl(src: &str, record_locs: bool) -> (Vec<(BlockId, Block)>, Vec<u32>, Vec<BlockLoc>) {
    let body = strip_frontmatter(src);
    // Offsets are bytes into the whole `src`, front matter included, so a
    // block's line matches the file (MDV-042: they were shifted up by the
    // front matter's lines).
    let front_matter = (src.len() - body.len()) as u32;
    let src = body;
    // CommonMark's flanking rules refuse to close `*`/`**` when the closing
    // delimiter sits between CJK punctuation (e.g. `）`) and a CJK letter
    // (e.g. `的`) with no surrounding spaces — common in Chinese/Japanese/Korean
    // prose, which doesn't use spaces. Insert a synthetic non-punctuation
    // marker before such a delimiter so the parser closes the emphasis.
    // `inserts` records the
    // byte positions (in the rewritten string) so block offsets can be mapped
    // back to coordinates in the original `src`. See issue #6.
    let (cooked, inserts, synthetic_marker) = preprocess_cjk_emphasis(src);
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_SMART_PUNCTUATION);
    opts.insert(Options::ENABLE_MATH);
    opts.insert(Options::ENABLE_FOOTNOTES);
    // Same-length rewrite, so no offset mapping is needed (see the function).
    let (cooked, dollar_marker) = mask_currency_dollars(cooked, opts);
    let parser = Parser::new_ext(&cooked, opts).into_offset_iter();
    let mut state = ParseState {
        synthetic_marker,
        dollar_marker,
        record_locs,
        ..ParseState::default()
    };
    let mut pending_offset: Option<u32> = None;
    for (ev, range) in parser {
        if matches!(ev, Event::Start(_)) && state.stack.is_empty() {
            pending_offset = Some(range.start as u32);
        }
        let before_len = state.blocks.len();
        let take_offset = pending_offset;
        state.handle(ev, range.start as u32);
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
    // Wikilinks, highlights and image embeds (other apps' syntax).
    let (blocks, offsets, locs) =
        enrich_blocks(state.blocks, state.offsets, state.locs, record_locs);
    state.blocks = blocks;
    state.offsets = offsets;
    state.locs = locs;
    // Map block offsets from rewritten coordinates back onto the original `src`.
    if !inserts.is_empty() {
        for off in &mut state.offsets {
            *off = map_offset_back(*off, &inserts);
        }
        for loc in &mut state.locs {
            loc.map_back(&inserts);
        }
    }
    if front_matter > 0 {
        for off in &mut state.offsets {
            *off += front_matter;
        }
        for loc in &mut state.locs {
            loc.shift(front_matter as i64);
        }
    }
    let blocks: Vec<(BlockId, Block)> = state
        .blocks
        .into_iter()
        .enumerate()
        .map(|(pos, b)| (block_id(pos, &b), b))
        .collect();
    (blocks, state.offsets, state.locs)
}

/// Width of the BMP private-use marker in UTF-8.
const SYNTHETIC_MARKER_LEN: u32 = 3;
const PUA_START: u32 = 0xE000;
const PUA_END: u32 = 0xF8FF;
const PUA_COUNT: usize = (PUA_END - PUA_START + 1) as usize;
const PUA_WORDS: usize = PUA_COUNT / u64::BITS as usize;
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
fn mask_currency_dollars<'a>(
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

struct MarkerOccupancy {
    words: [u64; PUA_WORDS],
}

impl Default for MarkerOccupancy {
    fn default() -> Self {
        Self {
            words: [0; PUA_WORDS],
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
        if !(PUA_START..=PUA_END).contains(&codepoint) {
            return;
        }
        let index = (codepoint - PUA_START) as usize;
        self.words[index / u64::BITS as usize] |= 1 << (index % u64::BITS as usize);
    }

    fn first_free(&self) -> Option<char> {
        self.words
            .iter()
            .enumerate()
            .find_map(|(word_index, &word)| {
                if word == u64::MAX {
                    return None;
                }
                let bit = (!word).trailing_zeros() as usize;
                let index = word_index * u64::BITS as usize + bit;
                (index < PUA_COUNT).then(|| {
                    char::from_u32(PUA_START + index as u32)
                        .expect("BMP private-use values are valid scalars")
                })
            })
    }
}

/// Match pulldown-cmark's numeric character reference grammar closely enough
/// to reserve any BMP private-use scalar it will decode into an event payload.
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

/// Insert a synthetic marker where a run of `*` delimiters sits flush against a
/// CJK punctuation character, so CommonMark's flanking rules will open/close
/// the emphasis. Two symmetric placements (see issue #6):
///
/// * **closer:** `CJK-punct` immediately followed by `*…` → marker *before* the
///   run
/// * **opener:** `*…` immediately followed by `CJK-punct` → marker *after* the
///   run
///
/// Fenced code blocks and inline code spans are emitted verbatim so code is
/// never polluted. The marker is selected from the BMP private-use range and is
/// guaranteed not to occur in the source, so cleanup cannot remove authored
/// content such as U+200B. Returns the rewritten text, sorted marker byte
/// positions, and the selected marker. When nothing matches, the input is
/// returned borrowed with an empty insertion list and no marker — the common
/// ASCII / no-`*` case pays only a single scan and no allocation.
pub(crate) fn preprocess_cjk_emphasis(
    src: &str,
) -> (std::borrow::Cow<'_, str>, Vec<u32>, Option<char>) {
    // Any rewrite needs both a `*` and a non-ASCII byte somewhere; bail cheaply
    // otherwise (covers virtually all English documents).
    let bytes = src.as_bytes();
    if !bytes.contains(&b'*') || bytes.iter().all(|b| b.is_ascii()) {
        return (std::borrow::Cow::Borrowed(src), Vec::new(), None);
    }

    // Every BMP private-use scalar is three UTF-8 bytes, keeping offset mapping
    // constant. Literal and entity-authored scalars are reserved in one source
    // pass. If the range is full, preserve content and skip the rewrite.
    let Some(synthetic_marker) = MarkerOccupancy::from_source(src).first_free() else {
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
        rewrite_line(line, &mut out, &mut inserts, synthetic_marker);
    }

    if inserts.is_empty() {
        (std::borrow::Cow::Borrowed(src), Vec::new(), None)
    } else {
        (
            std::borrow::Cow::Owned(out),
            inserts,
            Some(synthetic_marker),
        )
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
fn rewrite_line(line: &str, out: &mut String, inserts: &mut Vec<u32>, synthetic_marker: char) {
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

        // Closer: CJK punctuation flush against the start of a `*` run.
        if c == '*' && prev.is_some_and(is_cjk_punct) {
            inserts.push(out.len() as u32);
            out.push(synthetic_marker);
            out.push(c);
            // Emit the rest of the `*` run, then, if it abuts CJK punctuation,
            // also apply the opener fix after the run.
            while matches!(chars.peek(), Some(&(_, '*'))) {
                out.push('*');
                chars.next();
            }
            if matches!(chars.peek(), Some(&(_, n)) if is_cjk_punct(n)) {
                inserts.push(out.len() as u32);
                out.push(synthetic_marker);
            }
            prev = Some('*');
            continue;
        }

        // Opener: a `*` run flush against following CJK punctuation (and not
        // already handled by the closer branch above).
        if c == '*' {
            out.push(c);
            while matches!(chars.peek(), Some(&(_, '*'))) {
                out.push('*');
                chars.next();
            }
            if matches!(chars.peek(), Some(&(_, n)) if is_cjk_punct(n)) {
                inserts.push(out.len() as u32);
                out.push(synthetic_marker);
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
        Block::Image { url, alt, link } => {
            url.hash(h);
            alt.hash(h);
            link.hash(h);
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
            // Only a start other than 1 is hashed: lists from 1 keep the
            // ids they had before the start was kept.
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
        Block::Table { headers, rows } => {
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
    locs: Vec<BlockLoc>,
    record_locs: bool,
    emitted_offsets: VecDeque<u32>,
    stack: Vec<Frame>,
    /// Marker selected for this parse's CJK-emphasis rewrite. It is absent from
    /// the original source, so removing it cannot remove authored content.
    synthetic_marker: Option<char>,
    /// Set when `mask_currency_dollars` replaced non-math `$` signs; `handle`
    /// turns them back into `$`.
    dollar_marker: Option<char>,
    /// The open paragraph held an image. Images become their own blocks, so
    /// a paragraph left with only the spaces between badges is dropped.
    image_in_paragraph: bool,
}

enum Frame {
    Heading {
        level: u8,
        inlines: Vec<Inline>,
        start: u32,
    },
    Paragraph {
        inlines: Vec<Inline>,
        offset: Option<u32>,
    },
    Emph(Vec<Inline>),
    Strong(Vec<Inline>),
    Strike(Vec<Inline>),
    Link {
        url: String,
        children: Vec<Inline>,
    },
    /// An image; its description (alt) text collects here.
    Image {
        url: String,
        alt: String,
        link: Option<String>,
        start: u32,
    },
    Blockquote {
        start: u32,
        blocks: Vec<Block>,
        locs: Vec<BlockLoc>,
    },
    List {
        start_offset: u32,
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
        loose_offset: Option<u32>,
    },
    CodeBlock {
        lang: Option<String>,
        code: String,
        start: u32,
    },
    Table {
        headers: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        in_head: bool,
        current_row: Vec<Vec<Inline>>,
        current_cell: Vec<Inline>,
        start: u32,
    },
    /// A raw HTML block; its text collects until the block ends.
    Html {
        text: String,
        start: u32,
    },
    /// An `<aside>`, `<details>` or footnote definition being filled.
    Callout {
        kind: String,
        title: Vec<Inline>,
        blocks: Vec<Block>,
        fold: Option<bool>,
        start: u32,
    },
}

impl ParseState {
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
        if let Some(marker) = self.synthetic_marker.filter(|&marker| s.contains(marker)) {
            let mut s = s;
            s.retain(|c| c != marker);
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
                self.push_inline(Inline::Text(s), offset, true)
            }
            Event::Code(s) => {
                let s = self.clean_synthetic_marker(s.into_string());
                self.push_inline(Inline::Code(s), offset, true)
            }
            Event::SoftBreak | Event::HardBreak => {
                self.push_inline(Inline::Text("\n".into()), offset, false)
            }
            // Display math becomes a Math diagram block; inline math becomes
            // `Inline::Math`, read as Unicode text in the paragraph. The hash
            // must be computed over the cleaned source so cache keys are stable.
            Event::DisplayMath(s) => {
                let source = self.clean_synthetic_marker(s.into_string());
                let mut h = DefaultHasher::new();
                2u8.hash(&mut h);
                source.hash(&mut h);
                self.push_display_math(
                    Block::Diagram {
                        kind: DiagramKind::Math,
                        source,
                        hash: h.finish(),
                    },
                    offset,
                );
            }
            Event::InlineMath(s) => {
                let tex = self.clean_synthetic_marker(s.into_string());
                let text = crate::tex_unicode::to_unicode(&tex);
                let shown = crate::tex_unicode::to_math_text(&tex);
                self.push_inline(Inline::Math { tex, text, shown }, offset, true)
            }
            Event::Rule => self.push_block(Block::Rule, BlockLoc::Leaf(offset)),
            Event::TaskListMarker(checked) => {
                if let Some(Frame::Item { task, .. }) = self.stack.last_mut() {
                    *task = Some(checked);
                }
            }
            Event::Html(s) => {
                if let Some(Frame::Html { text, .. }) = self.stack.last_mut() {
                    text.push_str(&s);
                }
            }
            Event::InlineHtml(s) => {
                if let Some(t) = crate::compat::inline_html_text(&s) {
                    self.push_inline(Inline::Text(t.into()), offset, false)
                }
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

    /// Close the frames a document left open: unclosed `<aside>` and
    /// `<details>` blocks keep their content.
    fn finish(&mut self) {
        while let Some(frame) = self.stack.pop() {
            match frame {
                Frame::Callout {
                    kind,
                    title,
                    blocks,
                    fold,
                    start,
                } => self.push_block(
                    Block::Callout {
                        kind,
                        title,
                        blocks,
                        fold,
                    },
                    BlockLoc::Leaf(start),
                ),
                Frame::Html { text, start } => self.html_block(&text, start),
                _ => {}
            }
        }
    }

    /// Show what an HTML block holds: Notion's `<aside>` callouts and
    /// `<details>` toggles open a callout frame that later blocks fill until
    /// the closing tag; text between tags is read as Markdown; `<img>`
    /// becomes an image; every other tag is dropped and its text kept.
    fn html_block(&mut self, html: &str, offset: u32) {
        use crate::compat::HtmlPiece;
        let mut text = String::new();
        for piece in crate::compat::html_pieces(html) {
            if !matches!(piece, HtmlPiece::Text(_) | HtmlPiece::Break) {
                self.push_markdown(&std::mem::take(&mut text), offset);
            }
            match piece {
                HtmlPiece::Text(t) => text.push_str(&t),
                HtmlPiece::Break => text.push_str("\n\n"),
                HtmlPiece::OpenAside => self.stack.push(Frame::Callout {
                    kind: "aside".into(),
                    title: Vec::new(),
                    blocks: Vec::new(),
                    fold: None,
                    start: offset,
                }),
                HtmlPiece::OpenDetails(open) => self.stack.push(Frame::Callout {
                    kind: "details".into(),
                    title: Vec::new(),
                    blocks: Vec::new(),
                    fold: Some(!open),
                    start: offset,
                }),
                HtmlPiece::Summary(s) => {
                    if let Some(Frame::Callout { title, .. }) = self.stack.last_mut() {
                        *title = inline_markdown(&s);
                    } else {
                        text.push_str(&s);
                        text.push_str("\n\n");
                    }
                }
                HtmlPiece::CloseAside | HtmlPiece::CloseDetails => {
                    let want = if matches!(piece, HtmlPiece::CloseAside) {
                        "aside"
                    } else {
                        "details"
                    };
                    if matches!(self.stack.last(), Some(Frame::Callout { kind, .. }) if kind == want)
                    {
                        if let Some(Frame::Callout {
                            kind,
                            title,
                            blocks,
                            fold,
                            start,
                        }) = self.stack.pop()
                        {
                            self.push_block(
                                Block::Callout {
                                    kind,
                                    title,
                                    blocks,
                                    fold,
                                },
                                BlockLoc::Leaf(start),
                            );
                        }
                    }
                }
                HtmlPiece::Image { src, alt } => self.push_block(
                    Block::Image {
                        url: src,
                        alt,
                        link: None,
                    },
                    BlockLoc::Leaf(offset),
                ),
            }
        }
        self.push_markdown(&text, offset);
    }

    /// Parse `md` on its own and add its blocks where the parse stands.
    fn push_markdown(&mut self, md: &str, offset: u32) {
        if md.trim().is_empty() {
            return;
        }
        // Every complete tag was taken out already; a `<` left over (an
        // unfinished `<div`) is literal. Escaped, it cannot start another
        // HTML block and send this parse back here forever.
        let md = md.replace('<', "\\<");
        let (blocks, _) = parse(&md);
        for (_, b) in blocks {
            self.push_block(b, BlockLoc::Leaf(offset));
        }
    }

    fn start(&mut self, tag: Tag<'_>, offset: u32) {
        match tag {
            Tag::Heading { level, .. } => {
                self.stack.push(Frame::Heading {
                    level: heading_level(level),
                    inlines: Vec::new(),
                    start: offset,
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
            Tag::Link { dest_url, .. } => {
                let url = self.clean_synthetic_marker(dest_url.into_string());
                self.stack.push(Frame::Link {
                    url,
                    children: Vec::new(),
                });
            }
            Tag::BlockQuote(_) => self.stack.push(Frame::Blockquote {
                start: offset,
                blocks: Vec::new(),
                locs: Vec::new(),
            }),
            Tag::List(start) => self.stack.push(Frame::List {
                start_offset: offset,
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
                loose_offset: None,
            }),
            Tag::CodeBlock(kind) => {
                let lang = match kind {
                    pulldown_cmark::CodeBlockKind::Fenced(s) if !s.is_empty() => {
                        Some(s.into_string())
                    }
                    _ => None,
                };
                self.stack.push(Frame::CodeBlock {
                    lang,
                    code: String::new(),
                    start: offset,
                });
            }
            Tag::Image { dest_url, .. } => {
                let url = self.clean_synthetic_marker(dest_url.into_string());
                // A badge: the image is (part of) a link's content.
                let link = self
                    .stack
                    .iter()
                    .rev()
                    .take_while(|frame| {
                        matches!(
                            frame,
                            Frame::Emph(_)
                                | Frame::Strong(_)
                                | Frame::Strike(_)
                                | Frame::Link { .. }
                        )
                    })
                    .find_map(|frame| match frame {
                        Frame::Link { url, .. } => Some(url.clone()),
                        _ => None,
                    });
                self.stack.push(Frame::Image {
                    url,
                    alt: String::new(),
                    link,
                    start: offset,
                });
            }
            Tag::Table(_) => self.stack.push(Frame::Table {
                headers: Vec::new(),
                rows: Vec::new(),
                in_head: false,
                current_row: Vec::new(),
                current_cell: Vec::new(),
                start: offset,
            }),
            Tag::TableHead => {
                if let Some(Frame::Table { in_head, .. }) = self.stack.last_mut() {
                    *in_head = true;
                }
            }
            Tag::HtmlBlock => self.stack.push(Frame::Html {
                text: String::new(),
                start: offset,
            }),
            Tag::FootnoteDefinition(label) => self.stack.push(Frame::Callout {
                kind: "footnote".into(),
                title: vec![Inline::Text(label.into_string())],
                blocks: Vec::new(),
                fold: None,
                start: offset,
            }),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd, offset: u32) {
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
            Frame::Heading {
                level,
                inlines,
                start,
            } => {
                let id = slugify(&inline_to_string(&inlines));
                self.push_block(Block::Heading { level, id, inlines }, BlockLoc::Leaf(start));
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
            } => self.push_block(Block::Paragraph(inlines), BlockLoc::Leaf(offset)),
            Frame::Emph(children) => self.push_inline(Inline::Emph(children), offset, true),
            Frame::Strong(children) => self.push_inline(Inline::Strong(children), offset, true),
            Frame::Strike(children) => self.push_inline(Inline::Strike(children), offset, true),
            // A link around images only: each image carries the link.
            Frame::Link { children, .. } if children.is_empty() => {}
            Frame::Link { url, children } => {
                self.push_inline(Inline::Link { url, children }, offset, true)
            }
            Frame::Image {
                url,
                alt,
                link,
                start,
            } => {
                if self
                    .stack
                    .iter()
                    .any(|frame| matches!(frame, Frame::Paragraph { .. }))
                {
                    self.image_in_paragraph = true;
                }
                // A heading keeps the alt text as its title (and anchor),
                // as it did before images became their own blocks.
                if !alt.is_empty()
                    && self
                        .stack
                        .iter()
                        .any(|frame| matches!(frame, Frame::Heading { .. }))
                {
                    self.push_inline(Inline::Text(alt.clone()), offset, false);
                }
                self.push_block_in_container(
                    Block::Image { url, alt, link },
                    BlockLoc::Leaf(start),
                );
            }
            Frame::Blockquote {
                start,
                blocks,
                locs,
            } => {
                let block = blockquote_or_callout(blocks);
                let loc = if matches!(block, Block::Blockquote(_)) {
                    BlockLoc::Quote(start, locs)
                } else {
                    BlockLoc::Leaf(start)
                };
                self.push_block(block, loc);
            }
            Frame::Html { text, start } => self.html_block(&text, start),
            Frame::Callout {
                kind,
                title,
                blocks,
                fold,
                start,
            } => self.push_block(
                Block::Callout {
                    kind,
                    title,
                    blocks,
                    fold,
                },
                BlockLoc::Leaf(start),
            ),
            Frame::List {
                start_offset,
                ordered,
                start,
                items,
                item_locs,
            } => self.push_block(
                Block::List {
                    ordered,
                    start,
                    items,
                },
                BlockLoc::List(start_offset, item_locs),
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
                        locs.push(BlockLoc::Leaf(loose_offset.unwrap_or(offset)));
                    }
                }
                if let Some(Frame::List {
                    items, item_locs, ..
                }) = self.stack.last_mut()
                {
                    items.push(ListItem { task, blocks });
                    if self.record_locs {
                        item_locs.push(locs);
                    }
                }
            }
            Frame::CodeBlock { lang, code, start } => match lang.as_deref() {
                Some("mermaid") => {
                    let mut h = DefaultHasher::new();
                    0u8.hash(&mut h);
                    code.hash(&mut h);
                    self.push_block(
                        Block::Diagram {
                            kind: DiagramKind::Mermaid,
                            source: code,
                            hash: h.finish(),
                        },
                        BlockLoc::Leaf(start),
                    );
                }
                Some("dot") | Some("graphviz") => {
                    let mut h = DefaultHasher::new();
                    1u8.hash(&mut h);
                    code.hash(&mut h);
                    self.push_block(
                        Block::Diagram {
                            kind: DiagramKind::Dot,
                            source: code,
                            hash: h.finish(),
                        },
                        BlockLoc::Leaf(start),
                    );
                }
                _ => self.push_block(
                    Block::CodeBlock {
                        lang,
                        code,
                        spans: Vec::new(),
                    },
                    BlockLoc::Leaf(start),
                ),
            },
            Frame::Table {
                headers,
                rows,
                start,
                ..
            } => {
                self.push_block(Block::Table { headers, rows }, BlockLoc::Leaf(start));
            }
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
                | Frame::Strike(inlines) => inlines.push(inl),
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
                    if anchors_block_offset && loose_offset.is_none() {
                        *loose_offset = Some(src_offset);
                    }
                    loose_inlines.push(inl);
                }
                _ => {}
            }
        }
    }

    fn push_block(&mut self, b: Block, loc: BlockLoc) {
        match self.stack.last_mut() {
            Some(Frame::Blockquote { blocks, locs, .. }) => {
                blocks.push(b);
                if self.record_locs {
                    locs.push(loc);
                }
            }
            Some(Frame::Callout { blocks, .. }) => blocks.push(b),
            Some(Frame::Item {
                blocks,
                locs,
                loose_inlines,
                loose_offset,
                ..
            }) => {
                if !loose_inlines.is_empty() {
                    blocks.push(Block::Paragraph(std::mem::take(loose_inlines)));
                    if self.record_locs {
                        locs.push(BlockLoc::Leaf(
                            loose_offset.take().unwrap_or_else(|| loc.offset()),
                        ));
                    }
                }
                blocks.push(b);
                if self.record_locs {
                    locs.push(loc);
                }
            }
            _ => {
                self.blocks.push(b);
                if self.record_locs {
                    self.locs.push(loc);
                }
            }
        }
    }

    /// Push `b` into the nearest open block quote, callout, or list item, or
    /// the document, skipping the inline frames (paragraph, link, emphasis) an
    /// image sits in.
    fn push_block_in_container(&mut self, b: Block, loc: BlockLoc) {
        let container = self.stack.iter().rposition(|frame| {
            matches!(
                frame,
                Frame::Blockquote { .. } | Frame::Item { .. } | Frame::Callout { .. }
            )
        });
        match container.map(|i| &mut self.stack[i]) {
            Some(Frame::Blockquote { blocks, locs, .. }) => {
                blocks.push(b);
                if self.record_locs {
                    locs.push(loc);
                }
            }
            Some(Frame::Callout { blocks, .. }) => blocks.push(b),
            Some(Frame::Item {
                blocks,
                locs,
                loose_inlines,
                loose_offset,
                ..
            }) => {
                // The spaces between badges in a tight item are dropped.
                let inlines = std::mem::take(loose_inlines);
                let loff = loose_offset.take();
                if !inlines.is_empty() && !is_blank(&inlines) {
                    blocks.push(Block::Paragraph(inlines));
                    if self.record_locs {
                        locs.push(BlockLoc::Leaf(loff.unwrap_or_else(|| loc.offset())));
                    }
                }
                blocks.push(b);
                if self.record_locs {
                    locs.push(loc);
                }
            }
            _ => {
                self.blocks.push(b);
                if self.record_locs {
                    self.locs.push(loc);
                }
            }
        }
    }

    fn push_block_with_offset(&mut self, b: Block, offset: u32) {
        let top = !matches!(
            self.stack.last(),
            Some(Frame::Blockquote { .. } | Frame::Item { .. } | Frame::Callout { .. })
        );
        self.push_block(b, BlockLoc::Leaf(offset));
        if top {
            self.emitted_offsets.push_back(offset);
        }
    }

    fn push_display_math(&mut self, b: Block, offset: u32) {
        let paragraph = match self.stack.last_mut() {
            Some(Frame::Paragraph {
                inlines,
                offset: paragraph_offset,
            }) => Some((std::mem::take(inlines), paragraph_offset.take())),
            _ => None,
        };

        if let Some((inlines, paragraph_offset)) = paragraph {
            if !inlines.is_empty() {
                self.push_block_before_top_frame(
                    Block::Paragraph(inlines),
                    paragraph_offset.unwrap_or(offset),
                );
            }
            self.push_block_before_top_frame(b, offset);
            return;
        }

        self.push_block(b, BlockLoc::Leaf(offset));
    }

    fn push_block_before_top_frame(&mut self, b: Block, offset: u32) {
        let end = self.stack.len().saturating_sub(1);
        let target = (0..end).rev().find(|&i| {
            matches!(
                self.stack[i],
                Frame::Blockquote { .. } | Frame::Item { .. } | Frame::Callout { .. }
            )
        });

        match target {
            Some(i) => match &mut self.stack[i] {
                Frame::Blockquote { blocks, locs, .. } => {
                    blocks.push(b);
                    if self.record_locs {
                        locs.push(BlockLoc::Leaf(offset));
                    }
                }
                Frame::Callout { blocks, .. } => blocks.push(b),
                Frame::Item {
                    blocks,
                    locs,
                    loose_inlines,
                    loose_offset,
                    ..
                } => {
                    if !loose_inlines.is_empty() {
                        blocks.push(Block::Paragraph(std::mem::take(loose_inlines)));
                        if self.record_locs {
                            locs.push(BlockLoc::Leaf(loose_offset.take().unwrap_or(offset)));
                        }
                    }
                    blocks.push(b);
                    if self.record_locs {
                        locs.push(BlockLoc::Leaf(offset));
                    }
                }
                _ => unreachable!(),
            },
            None => {
                self.blocks.push(b);
                if self.record_locs {
                    self.locs.push(BlockLoc::Leaf(offset));
                }
                self.emitted_offsets.push_back(offset);
            }
        }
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
    let (blocks, _) = parse(md);
    blocks
        .into_iter()
        .find_map(|(_, b)| match b {
            Block::Paragraph(inlines) | Block::Heading { inlines, .. } => Some(inlines),
            _ => None,
        })
        .unwrap_or_else(|| vec![Inline::Text(md.to_string())])
}

/// Apply [`crate::compat::enrich_inlines`] through the document. An image
/// embed (`![[pic.png]]`) becomes an image block after its paragraph, with
/// the paragraph's offset; a paragraph left empty is dropped.
fn enrich_blocks(
    blocks: Vec<Block>,
    offsets: Vec<u32>,
    locs: Vec<BlockLoc>,
    record_locs: bool,
) -> (Vec<Block>, Vec<u32>, Vec<BlockLoc>) {
    let mut out = Vec::with_capacity(blocks.len());
    let mut out_off = Vec::with_capacity(offsets.len());
    let mut out_locs = if record_locs {
        Vec::with_capacity(locs.len())
    } else {
        Vec::new()
    };
    let mut loc_iter = locs.into_iter();
    for (i, b) in blocks.into_iter().enumerate() {
        let off = offsets.get(i).copied().unwrap_or(0);
        let mut loc = loc_iter.next();
        for nb in enrich_block(b) {
            out.push(nb);
            out_off.push(off);
            if record_locs {
                out_locs.push(loc.take().unwrap_or(BlockLoc::Leaf(off)));
            }
        }
    }
    (out, out_off, out_locs)
}

fn enrich_block(b: Block) -> Vec<Block> {
    use crate::compat::enrich_inlines;
    let mut embeds = Vec::new();
    let mut out = match b {
        Block::Paragraph(inlines) => {
            let inlines = crate::compat::strip_block_id(enrich_inlines(inlines, &mut embeds));
            if embeds.is_empty() || !is_blank(&inlines) {
                vec![Block::Paragraph(inlines)]
            } else {
                Vec::new()
            }
        }
        Block::Heading { level, id, inlines } => vec![Block::Heading {
            level,
            id,
            inlines: enrich_inlines(inlines, &mut embeds),
        }],
        Block::Blockquote(blocks) => vec![Block::Blockquote(enrich_children(blocks))],
        Block::Callout {
            kind,
            title,
            blocks,
            fold,
        } => vec![Block::Callout {
            kind,
            title: enrich_inlines(title, &mut embeds),
            blocks: enrich_children(blocks),
            fold,
        }],
        Block::List {
            ordered,
            start,
            items,
        } => vec![Block::List {
            ordered,
            start,
            items: items
                .into_iter()
                .map(|it| ListItem {
                    task: it.task,
                    blocks: enrich_children(it.blocks),
                })
                .collect(),
        }],
        Block::Table { headers, rows } => {
            let mut cell = |c: Vec<Inline>| enrich_inlines(c, &mut embeds);
            let headers = headers.into_iter().map(&mut cell).collect();
            let rows = rows
                .into_iter()
                .map(|r| r.into_iter().map(&mut cell).collect())
                .collect();
            vec![Block::Table { headers, rows }]
        }
        other => vec![other],
    };
    out.extend(embeds.into_iter().map(|(url, alt)| Block::Image {
        url,
        alt,
        link: None,
    }));
    out
}

fn enrich_children(blocks: Vec<Block>) -> Vec<Block> {
    blocks.into_iter().flat_map(enrich_block).collect()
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
        Inline::Emph(c) | Inline::Strong(c) | Inline::Strike(c) | Inline::Highlight(c) => {
            for x in c {
                stringify_inline(x, s);
            }
        }
        Inline::Link { children, .. } => {
            for x in children {
                stringify_inline(x, s);
            }
        }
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
    fn authored_literal_pua_survives_marker_collision() {
        let src = "保留\u{E000}字元，並且**內容（X）**的格式正確";
        let (_, _, marker) = preprocess_cjk_emphasis(src);
        assert_eq!(marker, Some('\u{E001}'));

        let (blocks, _) = parse(src);
        let rendered = blocks
            .iter()
            .find_map(|(_, block)| match block {
                Block::Paragraph(inlines) => Some(inline_to_string(inlines)),
                _ => None,
            })
            .expect("paragraph");
        assert!(rendered.contains('\u{E000}'));
        assert_eq!(strong_texts(src), vec!["內容（X）".to_string()]);
    }

    #[test]
    fn decoded_pua_entity_survives_cjk_emphasis_rewrite() {
        let src = "保留 &#xE000; 字元，並且**內容（X）**的格式正確";
        let (_, _, marker) = preprocess_cjk_emphasis(src);
        assert_eq!(marker, Some('\u{E001}'));

        let (blocks, _) = parse(src);
        let rendered = blocks
            .iter()
            .find_map(|(_, block)| match block {
                Block::Paragraph(inlines) => Some(inline_to_string(inlines)),
                _ => None,
            })
            .expect("paragraph");
        assert!(rendered.contains('\u{E000}'));
        assert_eq!(strong_texts(src), vec!["內容（X）".to_string()]);
    }

    #[test]
    fn decoded_pua_entity_survives_in_link_destination() {
        let src = "[連結](https://example.com/a&#X0E000;b/路徑（X）**的)";
        let (blocks, _) = parse(src);
        let url = blocks.iter().find_map(|(_, block)| match block {
            Block::Paragraph(inlines) => inlines.iter().find_map(|inline| match inline {
                Inline::Link { url, .. } => Some(url.as_str()),
                _ => None,
            }),
            _ => None,
        });

        assert_eq!(url, Some("https://example.com/a\u{E000}b/路徑（X）**的"));
    }

    #[test]
    fn marker_occupancy_uses_one_pass_fixed_map() {
        let src = "\u{E000} &#xE001; &#X00E002; &#0057347;";
        assert_eq!(
            MarkerOccupancy::from_source(src).first_free(),
            Some('\u{E004}')
        );
    }

    #[test]
    fn all_pua_scalars_fall_back_without_marker() {
        let mut src = String::with_capacity(PUA_COUNT * 3 + 32);
        for codepoint in PUA_START..=PUA_END {
            src.push(char::from_u32(codepoint).unwrap());
        }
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
                Block::Image { url, alt, link } => {
                    out.push((url.clone(), alt.clone(), link.clone()))
                }
                Block::Blockquote(inner) => out.extend(images(inner)),
                Block::List { items, .. } => {
                    for item in items {
                        out.extend(images(&item.blocks));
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
                },
                Block::Image {
                    url: "b.svg".into(),
                    alt: "b".into(),
                    link: Some("u2".into()),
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

    fn has_synthetic_marker(s: &str) -> bool {
        s.chars().any(|c| matches!(c, '\u{E000}'..='\u{F8FF}'))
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
            Block::Table { headers, rows } => {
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
            Inline::Emph(c) | Inline::Strong(c) | Inline::Strike(c) | Inline::Highlight(c) => {
                c.iter().any(inline_has_synthetic_marker)
            }
            Inline::Link { url, children } => {
                has_synthetic_marker(url) || children.iter().any(inline_has_synthetic_marker)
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
        // [5, 8). An offset exactly at 5 must NOT shift back (the marker starts
        // at/after it); only insertions strictly before it count.
        assert_eq!(map_offset_back(5, &[5]), 5);
        assert_eq!(map_offset_back(6, &[5]), 3); // 6 - 3
        assert_eq!(map_offset_back(4, &[5]), 4); // before the insertion, unchanged
        assert_eq!(map_offset_back(20, &[5, 10, 15]), 20 - 9);
        assert_eq!(map_offset_back(10, &[5, 10, 15]), 10 - 3); // one strictly before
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
    fn unfinished_html_tag_does_not_recurse() {
        let b = blocks_of("<div\n");
        assert_eq!(b, vec![Block::Paragraph(vec![text("<div")])]);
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
                    link: None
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
                link: None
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
}
