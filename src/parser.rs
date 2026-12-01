use crate::ast::{inlines_text, Block, BlockId, DiagramKind, Inline, ListItem};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::borrow::Cow;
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
        self.map_offsets(&|o| (o as i64 + delta).max(0) as u32);
    }

    /// Replace this location's offset, and every offset nested in it, by `f`
    /// of it.
    fn map_offsets(&mut self, f: &impl Fn(u32) -> u32) {
        let (Self::Leaf(o) | Self::Quote(o, _) | Self::List(o, _)) = self;
        *o = f(*o);
        match self {
            Self::Leaf(_) => {}
            Self::Quote(_, children) => children.iter_mut().for_each(|c| c.map_offsets(f)),
            Self::List(_, items) => items.iter_mut().flatten().for_each(|c| c.map_offsets(f)),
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
    let src = strip_frontmatter(src);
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
        let at = range.start as u32;
        if matches!(ev, Event::Start(_)) && state.stack.is_empty() {
            pending_offset = Some(at);
        }
        let before_len = state.blocks.len();
        state.handle(ev, at);
        if state.blocks.len() > before_len {
            for _ in before_len..state.blocks.len() {
                let off = state.emitted_offsets.pop_front();
                state.offsets.push(off.or(pending_offset).unwrap_or(at));
            }
            pending_offset = None;
        }
    }
    // Map block offsets from rewritten coordinates back onto the original `src`.
    if !inserts.is_empty() {
        for off in &mut state.offsets {
            *off = map_offset_back(*off, &inserts);
        }
        for loc in &mut state.locs {
            loc.map_offsets(&|o| map_offset_back(o, &inserts));
        }
    }
    let blocks: Vec<(BlockId, Block)> = state
        .blocks
        .into_iter()
        .enumerate()
        .map(|(pos, b)| (block_id(pos, &b, true), b))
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
fn mask_currency_dollars(cooked: Cow<'_, str>, opts: Options) -> (Cow<'_, str>, Option<char>) {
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
    (Cow::Owned(text), masked.then_some(DOLLAR_MARKER))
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

impl MarkerOccupancy {
    /// Build a fixed-size occupancy map in one forward pass over the source.
    /// Numeric references are decoded with pulldown-cmark's limits (six hex or
    /// seven decimal digits) because they become authored characters in events.
    fn from_source(src: &str) -> Self {
        let mut occupied = Self {
            words: [0; PUA_WORDS],
        };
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
pub(crate) fn preprocess_cjk_emphasis(src: &str) -> (Cow<'_, str>, Vec<u32>, Option<char>) {
    let unchanged = (Cow::Borrowed(src), Vec::new(), None);
    // Any rewrite needs both a `*` and a non-ASCII byte somewhere; bail cheaply
    // otherwise (covers virtually all English documents).
    let bytes = src.as_bytes();
    if !bytes.contains(&b'*') || bytes.iter().all(|b| b.is_ascii()) {
        return unchanged;
    }

    // Every BMP private-use scalar is three UTF-8 bytes, keeping offset mapping
    // constant. Literal and entity-authored scalars are reserved in one source
    // pass. If the range is full, preserve content and skip the rewrite.
    let Some(synthetic_marker) = MarkerOccupancy::from_source(src).first_free() else {
        return unchanged;
    };

    let mut out = String::with_capacity(src.len() + 8);
    let mut inserts: Vec<u32> = Vec::new();
    let mut fence: Option<(char, usize)> = None; // open fence: (marker char, run length)

    for line in src.split_inclusive('\n') {
        // A fenced-code delimiter line is an optionally-indented run of `` ` ``
        // or `~`. An opening fence needs ≥3 chars; a closing fence must match
        // the opener's char and be at least as long. Only a line that actually
        // toggles fence state is emitted verbatim as a delimiter — otherwise a
        // short `` `…` `` / `~…~` line (inline code, strikethrough) would be
        // wrongly skipped.
        let delimiter = fence_delimiter(line);
        let toggles = match (fence, delimiter) {
            (None, Some((_, len))) => len >= 3,
            (Some((fc, flen)), Some((marker, len))) => marker == fc && len >= flen,
            _ => false,
        };
        if toggles {
            fence = if fence.is_some() { None } else { delimiter };
        }
        if toggles || fence.is_some() {
            out.push_str(line);
        } else {
            rewrite_line(line, &mut out, &mut inserts, synthetic_marker);
        }
    }

    if inserts.is_empty() {
        unchanged
    } else {
        (Cow::Owned(out), inserts, Some(synthetic_marker))
    }
}

/// If `line` is a fenced-code delimiter (≤3 leading spaces then a run of ≥1
/// identical `` ` `` or `~`, then only whitespace), return `(marker, run_len)`.
fn fence_delimiter(line: &str) -> Option<(char, usize)> {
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
    Some((marker, run))
}

/// Rewrite one line (known to be outside a fenced block), appending to `out` and
/// recording marker insertion offsets (into `out`) in `inserts`. Inline code
/// spans (matched backtick runs) are passed through untouched.
fn rewrite_line(line: &str, out: &mut String, inserts: &mut Vec<u32>, synthetic_marker: char) {
    let mut chars = line.chars().peekable();
    let mut prev: Option<char> = None;
    let mut inline_code_run: usize = 0; // backtick run length holding an open span; 0 = outside code

    while let Some(c) = chars.next() {
        if c == '`' {
            let mut run = 1usize;
            while chars.next_if_eq(&'`').is_some() {
                run += 1;
            }
            for _ in 0..run {
                out.push('`');
            }
            if inline_code_run == 0 {
                inline_code_run = run;
            } else if inline_code_run == run {
                inline_code_run = 0;
            }
        } else if c == '*' && inline_code_run == 0 {
            // Closer: CJK punctuation flush against the start of a `*` run.
            if prev.is_some_and(is_cjk_punct) {
                inserts.push(out.len() as u32);
                out.push(synthetic_marker);
            }
            out.push(c);
            while chars.next_if_eq(&'*').is_some() {
                out.push('*');
            }
            // Opener: the `*` run flush against following CJK punctuation.
            if chars.peek().copied().is_some_and(is_cjk_punct) {
                inserts.push(out.len() as u32);
                out.push(synthetic_marker);
            }
        } else {
            out.push(c);
        }
        prev = Some(c);
    }
}

/// The id of the block at `pos`. `image_links` is false for LaTeX documents:
/// their images never carry a link, and keep the ids they had before a
/// Markdown image's link was hashed.
pub(crate) fn block_id(pos: usize, b: &Block, image_links: bool) -> BlockId {
    let mut h = DefaultHasher::new();
    // Mix position so identical adjacent blocks (e.g. two horizontal rules,
    // duplicated paragraphs) get distinct ids — required for height/widget keying.
    (pos as u64).hash(&mut h);
    fmt_block_for_hash(b, image_links, &mut h);
    BlockId(h.finish())
}

fn fmt_block_for_hash<H: Hasher>(b: &Block, image_links: bool, h: &mut H) {
    use std::mem::discriminant;
    discriminant(b).hash(h);
    match b {
        Block::Heading { level, id, inlines } => {
            level.hash(h);
            id.hash(h);
            fmt_inlines(inlines, h);
        }
        Block::Paragraph(inlines) => fmt_inlines(inlines, h),
        Block::CodeBlock { lang, code, .. } => {
            lang.hash(h);
            code.hash(h);
        }
        Block::Image { url, alt, link } => {
            url.hash(h);
            alt.hash(h);
            if image_links {
                link.hash(h);
            }
        }
        Block::Blockquote(blocks) => {
            for x in blocks {
                fmt_block_for_hash(x, image_links, h);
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
                    fmt_block_for_hash(x, image_links, h);
                }
            }
        }
        Block::Table { headers, rows } => {
            for cell in headers.iter().chain(rows.iter().flatten()) {
                fmt_inlines(cell, h);
            }
        }
        Block::Diagram { kind, source, hash } => {
            discriminant(kind).hash(h);
            source.hash(h);
            hash.hash(h);
        }
        Block::Rule => {}
    }
}

fn fmt_inlines<H: Hasher>(inlines: &[Inline], h: &mut H) {
    for i in inlines {
        std::mem::discriminant(i).hash(h);
        match i {
            Inline::Text(s) | Inline::Code(s) => s.hash(h),
            Inline::Emph(c) | Inline::Strong(c) | Inline::Strike(c) => fmt_inlines(c, h),
            Inline::Link { url, children } => {
                url.hash(h);
                fmt_inlines(children, h);
            }
        }
    }
}

/// A diagram block of `kind`. Its hash covers a tag for the kind and the
/// source, so identical diagrams dedupe across the Markdown and LaTeX
/// pipelines.
pub(crate) fn diagram_block(kind: DiagramKind, source: String) -> Block {
    let tag: u8 = match kind {
        DiagramKind::Mermaid => 0,
        DiagramKind::Dot => 1,
        DiagramKind::Math => 2,
    };
    let mut h = DefaultHasher::new();
    tag.hash(&mut h);
    source.hash(&mut h);
    let hash = h.finish();
    Block::Diagram { kind, source, hash }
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
    /// An emphasis, strong or strikethrough span, with the `Inline` variant
    /// that wraps its children when it closes.
    Styled(fn(Vec<Inline>) -> Inline, Vec<Inline>),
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
        current_row: Vec<Vec<Inline>>,
        current_cell: Vec<Inline>,
        start: u32,
    },
}

impl Frame {
    /// A frame that holds blocks: a block quote or a list item.
    fn is_container(&self) -> bool {
        matches!(self, Frame::Blockquote { .. } | Frame::Item { .. })
    }
}

impl ParseState {
    /// Remove this parse's synthetic CJK-emphasis marker from a payload before
    /// it enters the AST. The per-line preprocessor cannot see inside multiline
    /// inline-code, math, or link destinations, so this is the backstop that
    /// keeps the marker out of rendered text, URLs, search, copy, and hashes.
    /// No-op (and allocation-free) when no rewrite happened.
    fn clean(&self, s: impl Into<String>) -> String {
        let mut s = s.into();
        if self.dollar_marker.is_some() && s.contains(DOLLAR_MARKER) {
            s = s.replace(DOLLAR_MARKER, "$");
        }
        if let Some(marker) = self.synthetic_marker.filter(|&marker| s.contains(marker)) {
            s.retain(|c| c != marker);
        }
        s
    }

    fn handle(&mut self, ev: Event<'_>, offset: u32) {
        match ev {
            Event::Start(tag) => self.start(tag, offset),
            Event::End(tag) => self.end(tag, offset),
            Event::Text(s) => self.push_inline(Inline::Text(self.clean(s)), offset, true),
            Event::Code(s) => self.push_inline(Inline::Code(self.clean(s)), offset, true),
            Event::SoftBreak | Event::HardBreak => {
                self.push_inline(Inline::Text("\n".into()), offset, false)
            }
            // Block-only math scope: display math becomes a Math diagram block;
            // inline math renders as literal `$…$` source text for now. The hash
            // must be computed over the cleaned source so cache keys are stable.
            Event::DisplayMath(s) => {
                let block = diagram_block(DiagramKind::Math, self.clean(s));
                self.push_display_math(block, offset);
            }
            Event::InlineMath(s) => {
                let s = self.clean(s);
                self.push_inline(Inline::Text(format!("${}$", s)), offset, true)
            }
            Event::Rule => self.push_block(Block::Rule, BlockLoc::Leaf(offset)),
            Event::TaskListMarker(checked) => {
                if let Some(Frame::Item { task, .. }) = self.stack.last_mut() {
                    *task = Some(checked);
                }
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>, offset: u32) {
        let frame = match tag {
            Tag::Heading { level, .. } => Frame::Heading {
                level: level as u8,
                inlines: Vec::new(),
                start: offset,
            },
            Tag::Paragraph => {
                self.image_in_paragraph = false;
                Frame::Paragraph {
                    inlines: Vec::new(),
                    offset: Some(offset),
                }
            }
            Tag::Emphasis => Frame::Styled(Inline::Emph, Vec::new()),
            Tag::Strong => Frame::Styled(Inline::Strong, Vec::new()),
            Tag::Strikethrough => Frame::Styled(Inline::Strike, Vec::new()),
            Tag::Link { dest_url, .. } => Frame::Link {
                url: self.clean(dest_url),
                children: Vec::new(),
            },
            Tag::BlockQuote(_) => Frame::Blockquote {
                start: offset,
                blocks: Vec::new(),
                locs: Vec::new(),
            },
            Tag::List(start) => Frame::List {
                start_offset: offset,
                ordered: start.is_some(),
                start: start.unwrap_or(1),
                items: Vec::new(),
                item_locs: Vec::new(),
            },
            Tag::Item => Frame::Item {
                task: None,
                blocks: Vec::new(),
                locs: Vec::new(),
                loose_inlines: Vec::new(),
                loose_offset: None,
            },
            Tag::CodeBlock(kind) => Frame::CodeBlock {
                lang: match kind {
                    CodeBlockKind::Fenced(s) if !s.is_empty() => Some(s.into_string()),
                    _ => None,
                },
                code: String::new(),
                start: offset,
            },
            Tag::Image { dest_url, .. } => Frame::Image {
                url: self.clean(dest_url),
                alt: String::new(),
                // A badge: the image is (part of) a link's content.
                link: self
                    .stack
                    .iter()
                    .rev()
                    .take_while(|frame| matches!(frame, Frame::Styled(..) | Frame::Link { .. }))
                    .find_map(|frame| match frame {
                        Frame::Link { url, .. } => Some(url.clone()),
                        _ => None,
                    }),
                start: offset,
            },
            Tag::Table(_) => Frame::Table {
                headers: Vec::new(),
                rows: Vec::new(),
                current_row: Vec::new(),
                current_cell: Vec::new(),
                start: offset,
            },
            _ => return,
        };
        self.stack.push(frame);
    }

    fn end(&mut self, tag: TagEnd, offset: u32) {
        if matches!(
            tag,
            TagEnd::TableCell | TagEnd::TableRow | TagEnd::TableHead
        ) {
            if let Some(Frame::Table {
                headers,
                rows,
                current_row,
                current_cell,
                ..
            }) = self.stack.last_mut()
            {
                match tag {
                    TagEnd::TableCell => current_row.push(std::mem::take(current_cell)),
                    TagEnd::TableRow => rows.push(std::mem::take(current_row)),
                    _ => *headers = std::mem::take(current_row),
                }
            }
            return;
        }
        let Some(frame) = self.stack.pop() else {
            return;
        };
        match frame {
            Frame::Heading {
                level,
                inlines,
                start,
            } => {
                let id = slugify(&inlines_text(&inlines));
                self.push_block(Block::Heading { level, id, inlines }, BlockLoc::Leaf(start));
            }
            Frame::Paragraph {
                inlines,
                offset: block_offset,
            } => {
                // Only the spaces between images (a row of badges).
                let images_only =
                    std::mem::take(&mut self.image_in_paragraph) && is_blank(&inlines);
                // Also drop paragraphs left empty after display math split
                // their buffered inline content into sibling blocks.
                if inlines.is_empty() || images_only {
                    return;
                }
                match block_offset {
                    Some(o) => self.push_block_with_offset(Block::Paragraph(inlines), o),
                    None => self.push_block(Block::Paragraph(inlines), BlockLoc::Leaf(offset)),
                }
            }
            Frame::Styled(wrap, children) => self.push_inline(wrap(children), offset, true),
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
                // The image goes to the nearest open block quote or list
                // item, or the document, skipping the inline frames
                // (paragraph, link, emphasis) it sits in. The spaces between
                // badges in a tight item are dropped.
                let container = self.stack.iter().rposition(Frame::is_container);
                self.push_block_at(
                    container,
                    Block::Image { url, alt, link },
                    BlockLoc::Leaf(start),
                    true,
                );
            }
            Frame::Blockquote {
                start,
                blocks,
                locs,
            } => self.push_block(Block::Blockquote(blocks), BlockLoc::Quote(start, locs)),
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
            Frame::CodeBlock { lang, code, start } => {
                let block = match lang.as_deref() {
                    Some("mermaid") => diagram_block(DiagramKind::Mermaid, code),
                    Some("dot" | "graphviz") => diagram_block(DiagramKind::Dot, code),
                    _ => Block::CodeBlock {
                        lang,
                        code,
                        spans: Vec::new(),
                    },
                };
                self.push_block(block, BlockLoc::Leaf(start));
            }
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
        match self.stack.last_mut() {
            Some(
                Frame::Table {
                    current_cell: inlines,
                    ..
                }
                | Frame::Heading { inlines, .. }
                | Frame::Styled(_, inlines)
                | Frame::Link {
                    children: inlines, ..
                },
            ) => inlines.push(inl),
            Some(
                Frame::Paragraph { inlines, offset }
                | Frame::Item {
                    loose_inlines: inlines,
                    loose_offset: offset,
                    ..
                },
            ) => {
                if anchors_block_offset && offset.is_none() {
                    *offset = Some(src_offset);
                }
                inlines.push(inl);
            }
            Some(Frame::Image { alt, .. }) => {
                alt.push_str(&inlines_text(std::slice::from_ref(&inl)).replace('\n', " "));
            }
            Some(Frame::CodeBlock { code, .. }) => {
                if let Inline::Text(t) = inl {
                    code.push_str(&t);
                }
            }
            _ => {}
        }
    }

    /// Push `b` into the frame on top of the stack when that is a block quote
    /// or list item, else into the document.
    fn push_block(&mut self, b: Block, loc: BlockLoc) {
        let top = self.stack.len().checked_sub(1);
        let container = top.filter(|&i| self.stack[i].is_container());
        self.push_block_at(container, b, loc, false);
    }

    /// Push `b` into the block quote or list item at stack index `container`,
    /// or into the document. An item's pending loose text becomes a paragraph
    /// before `b`; with `drop_blank`, loose text that is only spaces is
    /// dropped instead.
    fn push_block_at(
        &mut self,
        container: Option<usize>,
        b: Block,
        loc: BlockLoc,
        drop_blank: bool,
    ) {
        let (blocks, locs) = match container.map(|i| &mut self.stack[i]) {
            Some(Frame::Blockquote { blocks, locs, .. }) => (blocks, locs),
            Some(Frame::Item {
                blocks,
                locs,
                loose_inlines,
                loose_offset,
                ..
            }) => {
                let inlines = std::mem::take(loose_inlines);
                let offset = loose_offset.take();
                if !inlines.is_empty() && !(drop_blank && is_blank(&inlines)) {
                    blocks.push(Block::Paragraph(inlines));
                    if self.record_locs {
                        locs.push(BlockLoc::Leaf(offset.unwrap_or_else(|| loc.offset())));
                    }
                }
                (blocks, locs)
            }
            _ => (&mut self.blocks, &mut self.locs),
        };
        blocks.push(b);
        if self.record_locs {
            locs.push(loc);
        }
    }

    fn push_block_with_offset(&mut self, b: Block, offset: u32) {
        let top = !self.stack.last().is_some_and(Frame::is_container);
        self.push_block(b, BlockLoc::Leaf(offset));
        if top {
            self.emitted_offsets.push_back(offset);
        }
    }

    fn push_display_math(&mut self, b: Block, offset: u32) {
        let Some(Frame::Paragraph {
            inlines,
            offset: paragraph_offset,
        }) = self.stack.last_mut()
        else {
            return self.push_block(b, BlockLoc::Leaf(offset));
        };
        let (inlines, paragraph_offset) = (std::mem::take(inlines), paragraph_offset.take());
        if !inlines.is_empty() {
            self.push_block_before_top_frame(
                Block::Paragraph(inlines),
                paragraph_offset.unwrap_or(offset),
            );
        }
        self.push_block_before_top_frame(b, offset);
    }

    /// Push `b` into the nearest block quote or list item below the top
    /// frame, or into the document.
    fn push_block_before_top_frame(&mut self, b: Block, offset: u32) {
        let below_top = &self.stack[..self.stack.len().saturating_sub(1)];
        let container = below_top.iter().rposition(Frame::is_container);
        self.push_block_at(container, b, BlockLoc::Leaf(offset), false);
        if container.is_none() {
            self.emitted_offsets.push_back(offset);
        }
    }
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

/// Only whitespace text: what a row of badges leaves between its images.
fn is_blank(inlines: &[Inline]) -> bool {
    inlines
        .iter()
        .all(|i| matches!(i, Inline::Text(t) if t.trim().is_empty()))
}

/// A heading's anchor id: letters and digits lowercased, whitespace as `-`,
/// everything else dropped.
pub(crate) fn slugify(s: &str) -> String {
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
        span_texts(src, true)
    }

    fn emph_texts(src: &str) -> Vec<String> {
        span_texts(src, false)
    }

    /// The text of every Strong span (Emph when `strong` is unset) in the
    /// parse's paragraphs and headings.
    fn span_texts(src: &str, strong: bool) -> Vec<String> {
        let mut out = Vec::new();
        for (_, b) in &parse(src).0 {
            if let Block::Paragraph(inlines) | Block::Heading { inlines, .. } = b {
                collect_spans(inlines, strong, &mut out);
            }
        }
        out
    }

    fn collect_spans(inlines: &[Inline], strong: bool, out: &mut Vec<String>) {
        for i in inlines {
            match i {
                Inline::Strong(c) if strong => out.push(inlines_text(c)),
                Inline::Emph(c) if !strong => out.push(inlines_text(c)),
                Inline::Emph(c)
                | Inline::Strong(c)
                | Inline::Strike(c)
                | Inline::Link { children: c, .. } => collect_spans(c, strong, out),
                _ => {}
            }
        }
    }

    /// The text of the first paragraph.
    fn first_paragraph(src: &str) -> String {
        let (blocks, _) = parse(src);
        blocks
            .iter()
            .find_map(|(_, block)| match block {
                Block::Paragraph(inlines) => Some(inlines_text(inlines)),
                _ => None,
            })
            .expect("paragraph")
    }

    /// The destination of the first link in a paragraph.
    fn first_link_url(src: &str) -> Option<String> {
        let (blocks, _) = parse(src);
        blocks.iter().find_map(|(_, block)| match block {
            Block::Paragraph(inlines) => inlines.iter().find_map(|inline| match inline {
                Inline::Link { url, .. } => Some(url.clone()),
                _ => None,
            }),
            _ => None,
        })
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
        let rendered = first_paragraph(src);

        assert_eq!(rendered.matches(ZWSP).count(), 1);
        assert!(rendered.contains("原文\u{200b}保留"));
        assert_eq!(strong_texts(src), vec!["內容（X）".to_string()]);
    }

    #[test]
    fn authored_literal_pua_survives_marker_collision() {
        let src = "保留\u{E000}字元，並且**內容（X）**的格式正確";
        let (_, _, marker) = preprocess_cjk_emphasis(src);
        assert_eq!(marker, Some('\u{E001}'));

        let rendered = first_paragraph(src);
        assert!(rendered.contains('\u{E000}'));
        assert_eq!(strong_texts(src), vec!["內容（X）".to_string()]);
    }

    #[test]
    fn decoded_pua_entity_survives_cjk_emphasis_rewrite() {
        let src = "保留 &#xE000; 字元，並且**內容（X）**的格式正確";
        let (_, _, marker) = preprocess_cjk_emphasis(src);
        assert_eq!(marker, Some('\u{E001}'));

        let rendered = first_paragraph(src);
        assert!(rendered.contains('\u{E000}'));
        assert_eq!(strong_texts(src), vec!["內容（X）".to_string()]);
    }

    #[test]
    fn decoded_pua_entity_survives_in_link_destination() {
        let src = "[連結](https://example.com/a&#X0E000;b/路徑（X）**的)";
        assert_eq!(
            first_link_url(src).as_deref(),
            Some("https://example.com/a\u{E000}b/路徑（X）**的")
        );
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
        assert_eq!(first_link_url(&src).as_deref(), Some(expected));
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
                    if id == "logo" && inlines_text(inlines) == "logo"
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
            Inline::Emph(c) | Inline::Strong(c) | Inline::Strike(c) => {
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
        let diagram_hash = |src: &str| {
            parse(src).0.iter().find_map(|(_, b)| match b {
                Block::Diagram { hash, .. } => Some(*hash),
                _ => None,
            })
        };
        let polluted_hash = diagram_hash(src);
        let clean_hash = diagram_hash("$$ x *y* $$");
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
        // Inline math renders as literal `$…$` text; no marker may appear in it.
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
                out.push_str(&inlines_text(inlines));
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
        for (src, want) in [
            ("$x^2$", "$x^2$"),
            ("$a$ and $b$", "$a$ and $b$"),
            ("$\\alpha$,", "$\\alpha$,"),
            ("($n$)", "($n$)"),
            ("$a+b$.", "$a+b$."),
        ] {
            assert_eq!(plain_text(src), want, "{src}");
        }
        // Math inside bold stays one bold span with the math source inside.
        assert_eq!(strong_texts("**$x^2$**"), vec!["$x^2$".to_string()]);
    }

    #[test]
    fn currency_masking_keeps_offsets() {
        let src = "intro\n\ncosts $5 and $10 today\n\nafter **bold** $x$\n";
        let (blocks, offsets) = parse(src);
        assert_eq!(blocks.len(), offsets.len());
        assert_eq!(offsets[1] as usize, src.find("costs").unwrap());
        assert_eq!(offsets[2] as usize, src.find("after").unwrap());
    }
}
