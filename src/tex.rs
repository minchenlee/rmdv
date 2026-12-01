//! Hand-rolled common-subset LaTeX-document parser that emits rmdv's AST.
//!
//! Covers the academic-paper subset: sectioning, inline formatting, display
//! math (routed to `DiagramKind::Math`), lists, tabular, figures, verbatim,
//! and cross-refs. Never panics — unrecognized constructs degrade gracefully
//! to their textual content.
//!
//! Block ids, math hashes and heading slugs use `parser.rs`'s scheme, so
//! identical equations dedupe across the markdown and tex pipelines.

use crate::ast::{inlines_text, Block, BlockId, DiagramKind, Inline, ListItem};
use crate::parser::{block_id, diagram_block, slugify};

pub fn parse(src: &str) -> (Vec<(BlockId, Block)>, Vec<u32>) {
    let body = document_body(src);
    let mut p = Parser {
        bytes: body.as_bytes(),
        src: body,
        pos: 0,
        base: (body.as_ptr() as usize - src.as_ptr() as usize) as u32,
        pending: std::collections::VecDeque::new(),
    };
    p.blocks_until(None)
        .into_iter()
        .enumerate()
        .map(|(pos, e)| ((block_id(pos, &e.block, false), e.block), e.offset))
        .unzip()
}

/// Slice out the `\begin{document}`…`\end{document}` body when present, else
/// the whole input (so bare fragments parse). Returns a sub-slice of `src` so
/// byte offsets stay anchored to the original.
fn document_body(src: &str) -> &str {
    let Some(begin) = find_uncommented(src, "\\begin{document}", 0) else {
        return src;
    };
    let after = begin + "\\begin{document}".len();
    let end = find_uncommented(src, "\\end{document}", after).unwrap_or(src.len());
    &src[after..end]
}

/// Find `needle` at/after `from`, skipping matches that sit after an unescaped
/// `%` on their own line (i.e. inside a LaTeX comment). Returns a byte index
/// into `src` so callers' offsets stay anchored to the original document.
fn find_uncommented(src: &str, needle: &str, from: usize) -> Option<usize> {
    let mut search = from;
    while let Some(rel) = src[search..].find(needle) {
        let idx = search + rel;
        // Scan back to line start; a match is commented if an unescaped `%`
        // precedes it on the same line.
        let line_start = src[..idx].rfind('\n').map(|n| n + 1).unwrap_or(0);
        let prefix = src[line_start..idx].as_bytes();
        let mut commented = false;
        let mut i = 0;
        while i < prefix.len() {
            match prefix[i] {
                b'\\' => i += 2, // escaped char, skip next
                b'%' => {
                    commented = true;
                    break;
                }
                _ => i += 1,
            }
        }
        if !commented {
            return Some(idx);
        }
        search = idx + needle.len();
    }
    None
}

// ---- parser ----

struct Parser<'a> {
    bytes: &'a [u8],
    src: &'a str,
    pos: usize,
    /// Byte offset of `src` within the original document (for line-nav).
    base: u32,
    /// Extra blocks produced by a single `parse_block` call (e.g. the trailing
    /// blocks of an unknown multi-block environment). Drained by `blocks_until`
    /// before parsing the next construct so no content is dropped.
    pending: std::collections::VecDeque<Block>,
}

/// A buffered top-level block plus the byte offset where it started.
struct Emitted {
    block: Block,
    offset: u32,
}

impl<'a> Parser<'a> {
    /// Parse blocks until `stop` (an `\end{env}` env name) or EOF. The
    /// terminator is consumed when matched.
    fn blocks_until(&mut self, stop: Option<&str>) -> Vec<Emitted> {
        let mut out = Vec::new();
        loop {
            self.skip_blank();
            if self.pos >= self.bytes.len() {
                break;
            }
            let start = self.pos;
            // Check for the stopping \end{env}.
            if let Some(env) = stop {
                if self.at_end_env(env) {
                    self.consume_end_env(env);
                    break;
                }
            }
            // A stray \end{..} we are not waiting for: consume + ignore so we
            // don't loop forever on it.
            if self.at_str("\\end{") {
                self.skip_command_token();
                continue;
            }
            if let Some(block) = self.parse_block() {
                let offset = self.base + start as u32;
                out.push(Emitted { block, offset });
                // Flush any trailing blocks the construct buffered (unknown
                // multi-block env), anchored at the same start offset.
                let extra = self.pending.drain(..);
                out.extend(extra.map(|block| Emitted { block, offset }));
            } else if self.pos == start {
                // Defensive: never spin.
                self.pos += 1;
            }
        }
        out
    }

    fn parse_block(&mut self) -> Option<Block> {
        self.skip_blank();
        if *self.bytes.get(self.pos)? == b'\\' {
            if let Some(b) = self.try_command_block() {
                return Some(b);
            }
        }
        // Display math openers ($$ / \[) become Diagram blocks.
        if self.at_str("$$") {
            return Some(self.parse_display_math("$$"));
        }
        if self.at_str("\\[") {
            return Some(self.parse_display_math("\\]"));
        }
        // Otherwise a paragraph of inline content up to a blank line.
        self.parse_paragraph()
    }

    /// Block-level commands and environments. Returns None when the command is
    /// inline (e.g. `\textbf`) so it gets folded into a paragraph instead, and
    /// after consuming a command that gives no block.
    fn try_command_block(&mut self) -> Option<Block> {
        match control_word(&self.src[self.pos..]).as_str() {
            "section" | "title" => Some(self.heading(1)),
            "subsection" => Some(self.heading(2)),
            "subsubsection" => Some(self.heading(3)),
            "author" | "date" => {
                self.skip_command_token();
                let arg = self.read_group_or_empty();
                Some(Block::Paragraph(parse_inlines(&arg)))
            }
            "begin" => self.parse_environment(),
            "hrule" => {
                self.skip_command_token();
                Some(Block::Rule)
            }
            "rule" => {
                self.skip_command_token();
                let _ = self.read_optional();
                let _ = self.read_group_or_empty();
                let _ = self.read_group_or_empty();
                Some(Block::Rule)
            }
            "maketitle" | "tableofcontents" | "newpage" | "clearpage" | "bigskip" | "medskip"
            | "smallskip" | "noindent" | "centering" | "hline" | "vfill" | "hfill" => {
                self.skip_command_token();
                None
            }
            // Cross-ref anchor / index entry: drop command + its braced arg.
            "label" | "index" => {
                self.skip_command_token();
                let _ = self.read_group_or_empty();
                None
            }
            _ => None,
        }
    }

    /// `\section[*]{...}` → heading. Star form is handled identically.
    fn heading(&mut self, level: u8) -> Block {
        self.skip_command_token(); // consumes name + trailing '*'
        let text = self.read_group_or_empty();
        let inlines = parse_inlines(&text);
        let id = slugify(&inlines_text(&inlines));
        Block::Heading { level, id, inlines }
    }

    fn parse_environment(&mut self) -> Option<Block> {
        self.skip_command_token(); // \begin
        let env = self.read_group_or_empty();
        let env = env.trim();
        Some(match env {
            "itemize" => self.parse_list(false),
            "enumerate" => self.parse_list(true),
            "equation" | "equation*" | "align" | "align*" | "gather" | "gather*" | "multline"
            | "multline*" => self.parse_env_math(env),
            "tabular" => self.parse_tabular(),
            "verbatim" | "lstlisting" => self.parse_verbatim(env),
            "figure" => self.parse_figure(),
            "quote" | "quotation" => {
                let inner = self.blocks_until(Some(env));
                Block::Blockquote(inner.into_iter().map(|e| e.block).collect())
            }
            _ => {
                // Unknown environment: render its body inline. Return the first
                // block; buffer the rest in `pending` so multi-paragraph envs
                // (abstract, theorem, proof, …) don't lose content.
                let mut inner = self.blocks_until(Some(env)).into_iter();
                let first = inner.next().map(|e| e.block);
                self.pending.extend(inner.map(|e| e.block));
                return first;
            }
        })
    }

    /// The text from here up to `close` (or to the end of input when it never
    /// comes), leaving the position just past `close`.
    fn take_until(&mut self, close: &str) -> &'a str {
        let start = self.pos;
        let end = self.src[start..]
            .find(close)
            .map_or(self.bytes.len(), |e| start + e);
        self.pos = (end + close.len()).min(self.bytes.len());
        &self.src[start..end]
    }

    // ---- math ----

    /// `$$…$$` or `\[…\]`, standing at the two-byte opener.
    fn parse_display_math(&mut self, close: &str) -> Block {
        self.pos += 2;
        let body = strip_math_meta(self.take_until(close));
        diagram_block(DiagramKind::Math, body.trim().to_string())
    }

    /// `equation`/`align`/… — the body is passed to iced_math *with* the
    /// `\begin{env}…\end{env}` wrapper, which pulldown-latex parses natively.
    fn parse_env_math(&mut self, env: &str) -> Block {
        let inner = strip_math_meta(self.take_until(&format!("\\end{{{env}}}")));
        let source = format!("\\begin{{{env}}}{}\\end{{{env}}}", inner);
        diagram_block(DiagramKind::Math, source)
    }

    // ---- lists ----

    fn parse_list(&mut self, ordered: bool) -> Block {
        let end_marker = if ordered { "enumerate" } else { "itemize" };
        let mut items: Vec<ListItem> = Vec::new();
        let mut seen_item = false;
        let mut item_text = String::new();
        let mut nested: Vec<Block> = Vec::new();

        loop {
            // Skip only comments here — NOT whitespace, which is meaningful
            // inter-word spacing inside item text (collapsed later in make_item).
            self.skip_comments();
            if self.pos >= self.bytes.len() || self.at_end_env(end_marker) {
                self.consume_end_env(end_marker);
                break;
            }
            if self.at_str("\\item") {
                if seen_item {
                    items.push(make_item(
                        std::mem::take(&mut item_text),
                        std::mem::take(&mut nested),
                    ));
                }
                seen_item = true;
                self.skip_command_token();
                let _ = self.read_optional();
                continue;
            }
            // Nested list inside the current item.
            if self.at_str("\\begin{itemize}") || self.at_str("\\begin{enumerate}") {
                self.skip_command_token(); // \begin
                let env = self.read_group_or_empty();
                let sub_ordered = env.trim() == "enumerate";
                nested.push(self.parse_list(sub_ordered));
                continue;
            }
            // Accumulate raw item text up to the next control point.
            let stops = ["\\item", "\\begin{itemize}", "\\begin{enumerate}", "\\end{"];
            let Some(ch) = self.next_text_char(&stops) else {
                break;
            };
            item_text.push_str(&ch);
        }
        if seen_item {
            items.push(make_item(item_text, nested));
        }
        Block::List {
            ordered,
            start: 1,
            items,
        }
    }

    // ---- tabular ----

    fn parse_tabular(&mut self) -> Block {
        let _ = self.read_optional(); // optional positional arg [t]/[b]
        let _spec = self.read_group_or_empty(); // column spec
        let body = self.take_until("\\end{tabular}");

        let mut rows: Vec<Vec<Vec<Inline>>> = Vec::new();
        for raw_row in split_rows(body) {
            let row = raw_row.trim();
            if row.is_empty() {
                continue;
            }
            let cells: Vec<Vec<Inline>> = split_cells(row)
                .into_iter()
                .map(|c| parse_inlines(&flatten_multicolumn(c.trim())))
                .collect();
            if cells.iter().all(|c| c.is_empty()) {
                continue;
            }
            rows.push(cells);
        }
        let headers = if rows.is_empty() {
            Vec::new()
        } else {
            rows.remove(0)
        };
        Block::Table { headers, rows }
    }

    // ---- verbatim / code ----

    fn parse_verbatim(&mut self, env: &str) -> Block {
        // lstlisting may carry `[options]` on the SAME line as \begin. Only
        // consume them there — read_optional()'s skip_inline_ws crosses newlines
        // and would otherwise swallow a body line that starts with `[`.
        if env == "lstlisting" && self.opt_on_current_line() {
            let _ = self.read_optional();
        }
        // Skip a single leading newline right after \begin{env}.
        if self.at_str("\r\n") {
            self.pos += 2;
        } else if self.bytes.get(self.pos) == Some(&b'\n') {
            self.pos += 1;
        }
        let mut code = self.take_until(&format!("\\end{{{env}}}")).to_string();
        // Drop a single trailing newline before \end.
        if code.ends_with('\n') {
            code.pop();
            if code.ends_with('\r') {
                code.pop();
            }
        }
        Block::CodeBlock {
            lang: None,
            code,
            spans: Vec::new(),
        }
    }

    // ---- figure ----

    fn parse_figure(&mut self) -> Block {
        let _ = self.read_optional(); // [htbp] placement
        let body = self.take_until("\\end{figure}");
        let image = |url| Block::Image {
            url,
            alt: String::new(),
            link: None,
        };
        // Emit one Image per graphic (subfigures), then the caption as an
        // emphasized paragraph. Extras go to `pending`; return the first block.
        let mut blocks: Vec<Block> = find_all_includegraphics(body)
            .into_iter()
            .map(image)
            .collect();
        if let Some(cap) = find_caption(body) {
            let inlines = parse_inlines(&cap);
            if !inlines.is_empty() {
                blocks.push(Block::Paragraph(vec![Inline::Emph(inlines)]));
            }
        }
        if blocks.is_empty() {
            // No graphic found: emit an empty image so the figure isn't dropped.
            return image(String::new());
        }
        let first = blocks.remove(0);
        self.pending.extend(blocks);
        first
    }

    // ---- paragraph ----

    fn parse_paragraph(&mut self) -> Option<Block> {
        let mut buf = String::new();
        // Blank line terminates the paragraph.
        while self.pos < self.bytes.len() && !self.at_blank_line() {
            if self.bytes[self.pos] == b'%' {
                self.skip_comment();
                continue;
            }
            // A block-level construct mid-text ends the paragraph so it can be
            // handled as its own block on the next loop.
            if self.at_block_boundary() {
                break;
            }
            let Some(ch) = self.next_text_char(&[]) else {
                break;
            };
            buf.push_str(&ch);
        }
        let inlines = parse_inlines(buf.trim());
        (!inlines.is_empty()).then_some(Block::Paragraph(inlines))
    }

    /// True if the upcoming command/environment must start its own block.
    fn at_block_boundary(&self) -> bool {
        [
            "$$",
            "\\[",
            "\\begin{",
            "\\end{",
            "\\section",
            "\\subsection",
            "\\subsubsection",
            "\\title",
            "\\maketitle",
            "\\item",
            "\\hrule",
        ]
        .iter()
        .any(|kw| self.at_str(kw))
    }

    // ---- low-level scanning ----

    /// Reads one logical text unit (an escape sequence, a control word with its
    /// trailing whitespace, or a single char), appending nothing block-level.
    /// Stops (returns None) when at one of `stops`. Used to slurp raw runs that
    /// `parse_inlines` later interprets.
    fn next_text_char(&mut self, stops: &[&str]) -> Option<String> {
        if self.pos >= self.bytes.len() || stops.iter().any(|s| self.at_str(s)) {
            return None;
        }
        let start = self.pos;
        let c = self.bytes[start];
        if c == b'\\' {
            // Keep the whole control sequence verbatim for the inline pass.
            self.pos += 1;
            match self.bytes.get(self.pos) {
                Some(nc) if nc.is_ascii_alphabetic() => self.skip_alphabetic(),
                // Escaped symbol or \\ — take exactly one following char.
                // Must advance a full UTF-8 char so the `src[start..pos]`
                // slice below never lands mid-codepoint (e.g. `\é`).
                Some(&nc) => self.pos = (self.pos + utf8_len(nc)).min(self.bytes.len()),
                None => {}
            }
        } else {
            // Advance one UTF-8 char.
            self.pos = (self.pos + utf8_len(c)).min(self.bytes.len());
        }
        Some(self.src[start..self.pos].to_string())
    }

    fn skip_alphabetic(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_alphabetic() {
            self.pos += 1;
        }
    }

    /// Consumes `\name` plus an optional trailing `*`.
    fn skip_command_token(&mut self) {
        if self.bytes.get(self.pos) != Some(&b'\\') {
            return;
        }
        self.pos += 1;
        match self.bytes.get(self.pos) {
            Some(c) if c.is_ascii_alphabetic() => self.skip_alphabetic(),
            Some(_) => self.pos += 1, // single-char control symbol
            None => {}
        }
        if self.bytes.get(self.pos) == Some(&b'*') {
            self.pos += 1;
        }
    }

    /// Reads a balanced `{...}` group (leading whitespace allowed), returning
    /// inner text. Returns empty string if no group is present.
    fn read_group_or_empty(&mut self) -> String {
        self.skip_inline_ws();
        if self.bytes.get(self.pos) != Some(&b'{') {
            return String::new();
        }
        self.pos += 1;
        let start = self.pos;
        let mut depth = 1;
        while self.pos < self.bytes.len() {
            let c = self.bytes[self.pos];
            if c == b'\\' {
                self.pos = (self.pos + 2).min(self.bytes.len());
                continue;
            }
            if c == b'{' {
                depth += 1;
            } else if c == b'}' {
                depth -= 1;
                if depth == 0 {
                    let s = self.src[start..self.pos].to_string();
                    self.pos += 1;
                    return s;
                }
            }
            self.pos += 1;
        }
        self.src[start..self.pos].to_string()
    }

    /// True if an optional `[...]` group begins on the current line (only
    /// spaces/tabs before the `[`, no intervening newline).
    fn opt_on_current_line(&self) -> bool {
        let mut i = self.pos;
        while matches!(self.bytes.get(i), Some(b' ' | b'\t')) {
            i += 1;
        }
        self.bytes.get(i) == Some(&b'[')
    }

    /// Reads an optional `[...]` argument, returning its inner text if present.
    fn read_optional(&mut self) -> Option<String> {
        self.skip_inline_ws();
        if self.bytes.get(self.pos) != Some(&b'[') {
            return None;
        }
        self.pos += 1;
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos] != b']' {
            self.pos += 1;
        }
        let s = self.src[start..self.pos].to_string();
        if self.pos < self.bytes.len() {
            self.pos += 1;
        }
        Some(s)
    }

    fn at_str(&self, s: &str) -> bool {
        self.src[self.pos.min(self.src.len())..].starts_with(s)
    }

    fn at_end_env(&self, env: &str) -> bool {
        self.at_str(&format!("\\end{{{env}}}"))
    }

    fn consume_end_env(&mut self, env: &str) {
        if self.at_end_env(env) {
            self.pos += "\\end{}".len() + env.len();
        }
    }

    /// At an end of line that is followed, after spaces or tabs only, by
    /// another end of line.
    fn at_blank_line(&self) -> bool {
        let mut i = self.pos;
        if !matches!(self.bytes.get(i), Some(b'\n' | b'\r')) {
            return false;
        }
        // consume one EOL
        if self.bytes[i] == b'\r' {
            i += 1;
        }
        if self.bytes.get(i) == Some(&b'\n') {
            i += 1;
        }
        // skip inline ws then require another EOL
        while matches!(self.bytes.get(i), Some(b' ' | b'\t')) {
            i += 1;
        }
        matches!(self.bytes.get(i), Some(b'\n' | b'\r'))
    }

    /// Skips whitespace and comment lines.
    fn skip_blank(&mut self) {
        self.skip_comments();
        self.skip_ws();
    }

    /// Skips comment lines (and the leading whitespace before a comment), but
    /// preserves whitespace that precedes real content.
    fn skip_comments(&mut self) {
        loop {
            let save = self.pos;
            self.skip_ws();
            if self.bytes.get(self.pos) != Some(&b'%') {
                self.pos = save;
                break;
            }
            self.skip_comment();
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn skip_inline_ws(&mut self) {
        while matches!(self.bytes.get(self.pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn skip_comment(&mut self) {
        // Consume `%` … to end of line (caller guarantees it is unescaped).
        while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
            self.pos += 1;
        }
        if self.pos < self.bytes.len() {
            self.pos += 1;
        }
    }
}

// ---- list item helpers ----

fn make_item(text: String, nested: Vec<Block>) -> ListItem {
    let mut blocks: Vec<Block> = Vec::new();
    // LaTeX collapses whitespace runs (incl. newlines/indentation) to one space.
    let inlines = parse_inlines(&collapse_ws(text.trim()));
    if !inlines.is_empty() {
        blocks.push(Block::Paragraph(inlines));
    }
    blocks.extend(nested);
    ListItem { task: None, blocks }
}

/// Collapse runs of whitespace to a single space (LaTeX inter-word spacing).
fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for c in s.chars() {
        if !c.is_whitespace() {
            out.push(c);
        } else if !prev_ws {
            out.push(' ');
        }
        prev_ws = c.is_whitespace();
    }
    out
}

// ---- table helpers ----

/// Split tabular body into rows on unescaped `\\`.
fn split_rows(body: &str) -> Vec<String> {
    let bytes = body.as_bytes();
    let mut rows = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'\\') {
            rows.push(body[start..i].to_string());
            i += 2;
            // Skip an optional [len] after \\.
            while bytes.get(i) == Some(&b' ') {
                i += 1;
            }
            if bytes.get(i) == Some(&b'[') {
                while i < bytes.len() && bytes[i] != b']' {
                    i += 1;
                }
                if i < bytes.len() {
                    i += 1;
                }
            }
            start = i;
            continue;
        }
        if bytes[i] == b'\\' {
            i += 2; // skip escaped command/char
            continue;
        }
        i += 1;
    }
    if start < body.len() {
        rows.push(body[start..].to_string());
    }
    rows
}

/// Split a row into cells on unescaped `&`, dropping rule macros. Arg-less
/// rules (`\hline`, booktabs `\toprule`/`\midrule`/`\bottomrule`) are removed by
/// the unknown-macro path in `parse_inlines`; the ones that carry a braced/paren
/// argument (`\cline{1-2}`, `\cmidrule(lr){2-3}`) would leak that argument as
/// cell text, so strip them here.
fn split_cells(row: &str) -> Vec<String> {
    let row = strip_partial_rules(&row.replace("\\hline", ""));
    let bytes = row.as_bytes();
    let mut cells = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'&' {
            cells.push(row[start..i].to_string());
            start = i + 1;
        }
        i += 1;
    }
    cells.push(row[start..].to_string());
    cells
}

/// Remove `\cline{..}` and `\cmidrule[(..)]{..}` (with their arguments) so the
/// span specs don't leak into cell text.
fn strip_partial_rules(row: &str) -> String {
    let mut out = String::with_capacity(row.len());
    let mut rest = row;
    'outer: while !rest.is_empty() {
        for name in ["\\cmidrule", "\\cline"] {
            if rest.starts_with(name) {
                let mut s = rest[name.len()..].trim_start();
                // optional `(lr)` trim spec before the brace group
                if s.starts_with('(') {
                    if let Some(j) = s.find(')') {
                        s = &s[j + 1..];
                    }
                }
                let s = s.trim_start();
                rest = read_leading_group(s).map_or(s, |(_, after)| after);
                continue 'outer;
            }
        }
        let mut chars = rest.chars();
        let c = chars.next().unwrap();
        out.push(c);
        rest = chars.as_str();
    }
    out
}

/// `\multicolumn{n}{a}{text}` → its `text`, discarding span/alignment.
fn flatten_multicolumn(cell: &str) -> String {
    let Some(idx) = cell.find("\\multicolumn") else {
        return cell.to_string();
    };
    // Read three brace groups; return the third.
    let mut s = &cell[idx + "\\multicolumn".len()..];
    let mut last = String::new();
    for _ in 0..3 {
        let Some((inner, after)) = read_leading_group(s) else {
            break;
        };
        last = inner;
        s = after;
    }
    let prefix = &cell[..idx];
    format!("{prefix}{last}{s}")
}

/// Reads a leading `{...}` group from `s` (after optional whitespace).
fn read_leading_group(s: &str) -> Option<(String, &str)> {
    let t = s.trim_start();
    let b = t.as_bytes();
    if b.first() != Some(&b'{') {
        return None;
    }
    let mut depth = 1;
    let mut i = 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return Some((t[1..i - 1].to_string(), &t[i..]));
                }
            }
            _ => i += 1,
        }
    }
    Some((t[1..].to_string(), ""))
}

// ---- figure helper ----

/// All `\includegraphics` targets in a figure body, in order (subfigures).
fn find_all_includegraphics(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(idx) = rest.find("\\includegraphics") {
        let after = skip_optional(&rest[idx + "\\includegraphics".len()..]);
        match read_leading_group(after) {
            Some((inner, tail)) => {
                let url = inner.trim().to_string();
                if !url.is_empty() {
                    out.push(url);
                }
                rest = tail;
            }
            None => rest = after,
        }
    }
    out
}

/// The `\caption{...}` text of a figure, if any.
fn find_caption(body: &str) -> Option<String> {
    let idx = body.find("\\caption")?;
    let after = skip_optional(&body[idx + "\\caption".len()..]);
    read_leading_group(after).map(|(inner, _)| inner.trim().to_string())
}

fn skip_optional(s: &str) -> &str {
    let t = s.trim_start();
    if !t.starts_with('[') {
        return t;
    }
    match t.find(']') {
        Some(i) => &t[i + 1..],
        None => t,
    }
}

// ---- math body cleanup ----

/// Strips `\label{..}` and `\tag{..}` from a math body (they'd error in
/// pulldown-latex).
fn strip_math_meta(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if let Some(after) = match_macro_with_arg(&body[i..], "\\label")
            .or_else(|| match_macro_with_arg(&body[i..], "\\tag"))
        {
            i += after;
            continue;
        }
        let ch_len = utf8_len(bytes[i]);
        out.push_str(&body[i..(i + ch_len).min(body.len())]);
        i += ch_len;
    }
    out
}

/// If `s` begins with `macro{...}` (optional ws between), returns the number of
/// bytes the whole `macro{...}` occupies.
fn match_macro_with_arg(s: &str, name: &str) -> Option<usize> {
    if !s.starts_with(name) {
        return None;
    }
    let rest = &s[name.len()..];
    let trimmed = rest.trim_start();
    let ws = rest.len() - trimmed.len();
    let (_, after) = read_leading_group(trimmed)?;
    Some(name.len() + ws + (trimmed.len() - after.len()))
}

// ---- inline parsing ----

/// Parses a raw text run into inline nodes.
pub fn parse_inlines(s: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut text = String::new();
    let bytes = s.as_bytes();
    let mut i = 0;

    while i < s.len() {
        let c = bytes[i];
        if c == b'%' {
            // Comment to end of line.
            while i < s.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Inline math literal `$...$` (not display $$).
        if c == b'$' && bytes.get(i + 1) != Some(&b'$') {
            if let Some(end_rel) = find_unescaped_dollar(&s[i + 1..]) {
                let end = i + 1 + end_rel;
                text.push_str(&s[i..=end]); // keep delimiters
                i = end + 1;
                continue;
            }
        }
        // Inline math `\(...\)` literal → re-emit as `$...$`.
        if s[i..].starts_with("\\(") {
            if let Some(rel) = s[i + 2..].find("\\)") {
                let inner = &s[i + 2..i + 2 + rel];
                text.push('$');
                text.push_str(inner);
                text.push('$');
                i = i + 2 + rel + 2;
                continue;
            }
        }
        if c == b'~' {
            text.push(' ');
            i += 1;
            continue;
        }
        if c == b'\\' {
            let (inl, consumed, literal) = parse_control(&s[i..]);
            if let Some(lit) = literal {
                text.push_str(&lit);
            } else if let Some(node) = inl {
                if !text.is_empty() {
                    out.push(Inline::Text(std::mem::take(&mut text)));
                }
                out.push(node);
            }
            i += consumed;
            continue;
        }
        if c == b'{' || c == b'}' {
            // Bare braces are grouping in plain text — drop them.
            i += 1;
            continue;
        }
        let ch_len = utf8_len(c);
        text.push_str(&s[i..(i + ch_len).min(s.len())]);
        i += ch_len;
    }
    if !text.is_empty() {
        out.push(Inline::Text(text));
    }
    out
}

/// Handles a control sequence at the start of `s`. Returns
/// `(maybe_inline_node, bytes_consumed, maybe_literal_text)`. When `literal`
/// is Some it should be appended to the running text buffer instead.
fn parse_control(s: &str) -> (Option<Inline>, usize, Option<String>) {
    let bytes = s.as_bytes();
    debug_assert_eq!(bytes[0], b'\\');
    // Escaped symbol: \$ \% \& \# \_ \{ \} and \\ line break.
    if let Some(&c) = bytes.get(1) {
        match c {
            b'$' | b'%' | b'&' | b'#' | b'_' | b'{' | b'}' => {
                return (None, 2, Some((c as char).to_string()));
            }
            b'\\' => return (None, 2, Some("\n".to_string())),
            b',' | b' ' => return (None, 2, Some(" ".to_string())),
            _ => {}
        }
    }
    let name = control_word(s);
    let after_name = 1 + name.len();
    let consume_to = |after: &str| s.len() - after.len();
    // The command's braced argument, and the bytes consumed through it.
    let braced_arg = || {
        let (arg, after) = take_arg(&s[after_name..]);
        (arg, consume_to(after))
    };

    match name.as_str() {
        "textbf" | "bf" | "textsf" | "paragraph" | "subparagraph" => {
            let (arg, consumed) = braced_arg();
            (Some(Inline::Strong(parse_inlines(&arg))), consumed, None)
        }
        "textit" | "emph" | "it" => {
            let (arg, consumed) = braced_arg();
            (Some(Inline::Emph(parse_inlines(&arg))), consumed, None)
        }
        "texttt" => {
            let (arg, consumed) = braced_arg();
            let code = inlines_text(&parse_inlines(&arg));
            (Some(Inline::Code(code)), consumed, None)
        }
        "sout" => {
            let (arg, consumed) = braced_arg();
            (Some(Inline::Strike(parse_inlines(&arg))), consumed, None)
        }
        "verb" => {
            // \verb<delim>...<delim> — delim is a single char (may be multibyte).
            if let Some(d) = s[after_name..].chars().next() {
                let d_len = d.len_utf8();
                let rest = &s[after_name + d_len..];
                if let Some(end) = rest.find(d) {
                    let code = rest[..end].to_string();
                    let total = after_name + d_len + end + d_len;
                    return (Some(Inline::Code(code)), total, None);
                }
            }
            (None, after_name, None)
        }
        "href" => {
            let (url, a1) = take_arg(&s[after_name..]);
            let (txt, a2) = take_arg(a1);
            let link = Inline::Link {
                url: url.trim().to_string(),
                children: parse_inlines(&txt),
            };
            (Some(link), consume_to(a2), None)
        }
        "url" => {
            let (url, consumed) = braced_arg();
            let url = url.trim().to_string();
            let link = Inline::Link {
                children: vec![Inline::Text(url.clone())],
                url,
            };
            (Some(link), consumed, None)
        }
        "ref" | "pageref" => {
            let (k, consumed) = braced_arg();
            (None, consumed, Some(k.trim().to_string()))
        }
        "eqref" => {
            let (k, consumed) = braced_arg();
            (None, consumed, Some(format!("({})", k.trim())))
        }
        "cite" | "citep" | "citet" => {
            let (k, consumed) = braced_arg();
            (None, consumed, Some(format!("[{}]", k.trim())))
        }
        "footnote" => {
            let (txt, consumed) = braced_arg();
            (None, consumed, Some(format!(" ({})", txt.trim())))
        }
        // Cross-ref anchors / index entries: consume the braced arg, emit nothing.
        "label" | "index" => (None, braced_arg().1, None),
        // No-content layout commands: drop the command entirely.
        "maketitle" | "centering" | "noindent" | "bigskip" | "medskip" | "smallskip"
        | "clearpage" | "newpage" | "vfill" | "hfill" => (None, after_name, None),
        // A lone backslash followed by punctuation already handled above;
        // here just drop it.
        "" => (None, 1, None),
        _ => {
            // Unknown macro: if it has a brace arg, surface the arg as text;
            // otherwise drop the command (and any trailing star).
            let after = &s[after_name..];
            let after = after.strip_prefix('*').unwrap_or(after);
            if after.trim_start().starts_with('{') {
                let (arg, rest) = take_arg(after);
                // Re-parse the arg as inlines, but we must return a single
                // node; wrap multiple into… we only return literal text here.
                let inner = inlines_text(&parse_inlines(&arg));
                (None, consume_to(rest), Some(inner))
            } else {
                (None, consume_to(after), None)
            }
        }
    }
}

/// The letters after the backslash that `s` starts with.
fn control_word(s: &str) -> String {
    let len = s
        .bytes()
        .skip(1)
        .take_while(u8::is_ascii_alphabetic)
        .count();
    s[1..1 + len].to_string()
}

/// Reads a `{...}` argument (skipping leading ws). Returns inner + remainder.
/// If no brace, takes the next single token (char or control word).
fn take_arg(s: &str) -> (String, &str) {
    let t = s.trim_start();
    // No group: single following char (common with \bf-style — but those are
    // switches; here we just grab nothing to stay safe).
    read_leading_group(t).unwrap_or((String::new(), t))
}

fn find_unescaped_dollar(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i] == b'$' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn utf8_len(first: u8) -> usize {
    if first < 0x80 {
        1
    } else if first >> 5 == 0b110 {
        2
    } else if first >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(src: &str) -> Vec<Block> {
        parse(src).0.into_iter().map(|(_, b)| b).collect()
    }

    /// The inlines of the first block, which must be a paragraph.
    fn paragraph(src: &str) -> Vec<Inline> {
        match blocks(src).into_iter().next() {
            Some(Block::Paragraph(inl)) => inl,
            other => panic!("expected paragraph, got {other:?}"),
        }
    }

    /// The source of the first block, which must be a Math diagram.
    fn math(src: &str) -> String {
        match blocks(src).into_iter().next() {
            Some(Block::Diagram {
                kind: DiagramKind::Math,
                source,
                ..
            }) => source,
            other => panic!("expected math diagram, got {other:?}"),
        }
    }

    /// `(ordered, items)` of the first block, which must be a list.
    fn list(src: &str) -> (bool, Vec<ListItem>) {
        match blocks(src).into_iter().next() {
            Some(Block::List { ordered, items, .. }) => (ordered, items),
            other => panic!("expected list, got {other:?}"),
        }
    }

    /// `(lang, code)` of the first block, which must be a code block.
    fn code_block(src: &str) -> (Option<String>, String) {
        match blocks(src).into_iter().next() {
            Some(Block::CodeBlock { lang, code, .. }) => (lang, code),
            other => panic!("expected code block, got {other:?}"),
        }
    }

    #[test]
    fn section_heading() {
        let b = blocks("\\section{Intro}");
        assert_eq!(b.len(), 1);
        match &b[0] {
            Block::Heading { level, inlines, .. } => {
                assert_eq!(*level, 1);
                assert_eq!(inlines, &vec![Inline::Text("Intro".into())]);
            }
            other => panic!("expected heading, got {other:?}"),
        }
    }

    #[test]
    fn subsection_levels() {
        assert!(matches!(
            blocks("\\subsection{A}")[0],
            Block::Heading { level: 2, .. }
        ));
        assert!(matches!(
            blocks("\\subsubsection{A}")[0],
            Block::Heading { level: 3, .. }
        ));
        // star form
        assert!(matches!(
            blocks("\\section*{A}")[0],
            Block::Heading { level: 1, .. }
        ));
    }

    #[test]
    fn textbf_strong() {
        let inl = paragraph("This is \\textbf{bold} text.");
        assert!(inl.iter().any(|i| matches!(i, Inline::Strong(c)
            if c == &vec![Inline::Text("bold".into())])));
    }

    #[test]
    fn itemize_unordered() {
        let (ordered, items) = list("\\begin{itemize}\\item a\\item b\\end{itemize}");
        assert!(!ordered);
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn enumerate_ordered() {
        let (ordered, items) = list("\\begin{enumerate}\\item a\\item b\\end{enumerate}");
        assert!(ordered);
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn nested_list() {
        let src = "\\begin{itemize}\\item a\\begin{enumerate}\\item x\\item y\\end{enumerate}\\item b\\end{itemize}";
        let (_, items) = list(src);
        assert_eq!(items.len(), 2);
        // first item should contain a nested ordered list block
        let has_nested = items[0]
            .blocks
            .iter()
            .any(|bl| matches!(bl, Block::List { ordered: true, .. }));
        assert!(has_nested, "first item should nest an enumerate");
    }

    #[test]
    fn dollar_display_math() {
        assert_eq!(math("$$x^2$$"), "x^2");
    }

    #[test]
    fn align_env_preserves_wrapper() {
        let source = math("\\begin{align} a &= b \\\\ c &= d \\end{align}");
        assert!(
            source.contains("\\begin{align}"),
            "wrapper must be preserved, got: {source}"
        );
        assert!(source.contains("\\end{align}"));
    }

    #[test]
    fn bracket_math_trimmed() {
        assert_eq!(math("\\[ y \\]"), "y");
    }

    #[test]
    fn inline_math_literal() {
        let inl = paragraph("Energy $x$ here.");
        let joined = inlines_text(&inl);
        assert!(joined.contains("$x$"), "got: {joined}");
        // Must be a Text node, not a diagram/code.
        assert!(inl.iter().all(|i| matches!(i, Inline::Text(_))));
    }

    #[test]
    fn tabular_table() {
        let b = blocks("\\begin{tabular}{ll} a & b \\\\ c & d \\end{tabular}");
        match &b[0] {
            Block::Table { headers, rows } => {
                assert_eq!(inlines_text(&headers[0]), "a");
                assert_eq!(inlines_text(&headers[1]), "b");
                assert_eq!(rows.len(), 1);
                assert_eq!(inlines_text(&rows[0][0]), "c");
                assert_eq!(inlines_text(&rows[0][1]), "d");
            }
            other => panic!("expected table, got {other:?}"),
        }
    }

    #[test]
    fn figure_includegraphics() {
        let src = "\\begin{figure}\\centering\\includegraphics[width=0.5\\textwidth]{fig.png}\\caption{x}\\end{figure}";
        let b = blocks(src);
        let img = b.iter().find_map(|bl| match bl {
            Block::Image { url, .. } => Some(url.clone()),
            _ => None,
        });
        assert_eq!(img.as_deref(), Some("fig.png"));
    }

    #[test]
    fn includegraphics_no_opts() {
        let b = blocks("\\begin{figure}\\includegraphics{fig.png}\\end{figure}");
        assert!(b
            .iter()
            .any(|bl| matches!(bl, Block::Image { url, .. } if url == "fig.png")));
    }

    #[test]
    fn comment_stripped_and_escaped_dollar() {
        let joined = inlines_text(&paragraph("Cost is \\$5 % this is a comment\nper unit."));
        assert!(joined.contains("$5"), "got: {joined}");
        assert!(!joined.contains("comment"), "comment leaked: {joined}");
    }

    #[test]
    fn unknown_macro_graceful() {
        let joined = inlines_text(&paragraph("Start \\foobar{hello} end."));
        assert!(joined.contains("hello"), "got: {joined}");
    }

    #[test]
    fn skips_preamble_before_document() {
        let src = "\\documentclass{article}\n\\usepackage{amsmath}\n\\begin{document}\n\\section{Body}\n\\end{document}";
        let b = blocks(src);
        assert_eq!(b.len(), 1);
        assert!(matches!(&b[0], Block::Heading { level: 1, .. }));
    }

    #[test]
    fn fragment_without_document() {
        // No \begin{document}: parse whole input.
        let b = blocks("\\section{Frag}\nbody text");
        assert!(b.iter().any(|bl| matches!(bl, Block::Heading { .. })));
        assert!(b.iter().any(|bl| matches!(bl, Block::Paragraph(_))));
    }

    #[test]
    fn href_link() {
        let inl = paragraph("See \\href{http://x.com}{click} now.");
        let link = inl.iter().find_map(|i| match i {
            Inline::Link { url, children } => Some((url.clone(), children.clone())),
            _ => None,
        });
        let (url, children) = link.expect("link node");
        assert_eq!(url, "http://x.com");
        assert_eq!(children, vec![Inline::Text("click".into())]);
    }

    #[test]
    fn url_link() {
        let inl = paragraph("\\url{http://y.com}");
        assert!(inl
            .iter()
            .any(|i| matches!(i, Inline::Link { url, children }
            if url == "http://y.com" && children == &vec![Inline::Text("http://y.com".into())])));
    }

    #[test]
    fn offsets_invariants() {
        let src = "\\section{A}\n\nFirst para.\n\n\\section{B}\n\nSecond para.\n\n$$z$$";
        let (blocks, offsets) = parse(src);
        assert_eq!(blocks.len(), offsets.len());
        assert!(
            offsets.windows(2).all(|w| w[0] <= w[1]),
            "offsets must be non-decreasing: {offsets:?}"
        );
        // Real offsets, not all zero.
        assert!(offsets.iter().any(|&o| o > 0));
    }

    #[test]
    fn offsets_skip_preamble() {
        let src = "\\documentclass{article}\n\\begin{document}\n\\section{Body}\n\\end{document}";
        let (_blocks, offsets) = parse(src);
        // The heading lives well past the preamble, so its offset is large.
        assert!(offsets[0] as usize > src.find("\\section").unwrap() - 1);
    }

    #[test]
    fn verbatim_block() {
        let (lang, code) = code_block("\\begin{verbatim}\nraw $not math$ & x\n\\end{verbatim}");
        assert!(lang.is_none());
        assert!(code.contains("raw $not math$"), "got: {code:?}");
    }

    #[test]
    fn lstlisting_block() {
        let src = "\\begin{lstlisting}[language=Rust]\nfn main() {}\n\\end{lstlisting}";
        let b = blocks(src);
        assert!(b
            .iter()
            .any(|bl| matches!(bl, Block::CodeBlock { code, .. } if code.contains("fn main"))));
    }

    #[test]
    fn equation_env_math() {
        let source = math("\\begin{equation}\nE = mc^2 \\label{eq:e}\n\\end{equation}");
        assert!(source.contains("\\begin{equation}"));
        assert!(
            !source.contains("\\label"),
            "label must be stripped: {source}"
        );
    }

    #[test]
    fn texttt_inline_code() {
        let inl = paragraph("Run \\texttt{ls -la} now.");
        assert!(inl
            .iter()
            .any(|i| matches!(i, Inline::Code(c) if c == "ls -la")));
    }

    #[test]
    fn verb_inline_code() {
        let inl = paragraph("Type \\verb|x = 1| please.");
        assert!(inl
            .iter()
            .any(|i| matches!(i, Inline::Code(c) if c == "x = 1")));
    }

    #[test]
    fn cite_and_ref_as_text() {
        let joined = inlines_text(&paragraph("See \\cite{foo} and \\ref{sec:bar}."));
        assert!(joined.contains("[foo]"), "got: {joined}");
        assert!(joined.contains("sec:bar"), "got: {joined}");
    }

    #[test]
    fn hrule_rule() {
        let b = blocks("\\hrule");
        assert!(matches!(b[0], Block::Rule));
    }

    #[test]
    fn quote_blockquote() {
        let b = blocks("\\begin{quote}A wise saying.\\end{quote}");
        match &b[0] {
            Block::Blockquote(inner) => {
                assert!(inner.iter().any(|bl| matches!(bl, Block::Paragraph(_))));
            }
            other => panic!("expected blockquote, got {other:?}"),
        }
    }

    #[test]
    fn paragraph_split_on_blank_line() {
        let b = blocks("First paragraph.\n\nSecond paragraph.");
        let paras: Vec<_> = b
            .iter()
            .filter(|bl| matches!(bl, Block::Paragraph(_)))
            .collect();
        assert_eq!(paras.len(), 2);
    }

    #[test]
    fn ids_position_distinct() {
        // Two identical rules must get distinct ids (position-mixed).
        let pairs = parse("\\hrule\n\n\\hrule").0;
        assert_eq!(pairs.len(), 2);
        assert_ne!(pairs[0].0, pairs[1].0);
    }

    #[test]
    fn never_panics_on_malformed() {
        // Unbalanced braces / stray ends must not panic.
        let _ = parse("\\textbf{unclosed \\section{a} $$ x ");
        let _ = parse("\\end{itemize} stray");
        let _ = parse("\\begin{tabular}{ll} a & b");
        let _ = parse("{{{}}}\\href{u}");
    }

    #[test]
    fn never_panics_on_multibyte_after_backslash() {
        // A backslash followed by a multibyte char must not slice mid-codepoint.
        let _ = parse("text \\é more");
        let _ = parse("\\textbf{\\é}");
        let _ = parse("$ \\é $");
        let _ = parse("\\begin{itemize}\\item \\é\\end{itemize}");
        let _ = parse("\\€ and \\𝕏");
        // \verb with a multibyte delimiter.
        let _ = parse("Type \\verb€x = 1€ now.");
        let _ = parse("\\verb…unclosed");
    }

    #[test]
    fn verb_multibyte_delimiter() {
        let inl = paragraph("Type \\verb€x = 1€ now.");
        assert!(inl
            .iter()
            .any(|i| matches!(i, Inline::Code(c) if c == "x = 1")));
    }

    #[test]
    fn unknown_env_keeps_all_blocks() {
        let src = "\\begin{abstract}\nFirst para.\n\nSecond para.\n\nThird para.\n\\end{abstract}";
        let paras: Vec<String> = blocks(src)
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph(inl) => Some(inlines_text(inl)),
                _ => None,
            })
            .collect();
        assert!(paras.iter().any(|p| p.contains("First")));
        assert!(
            paras.iter().any(|p| p.contains("Second")),
            "2nd para dropped"
        );
        assert!(
            paras.iter().any(|p| p.contains("Third")),
            "3rd para dropped"
        );
    }

    #[test]
    fn figure_multiple_images_and_caption() {
        let src = "\\begin{figure}\\includegraphics{a.png}\\hfill\\includegraphics{b.png}\\caption{Two panels}\\end{figure}";
        let b = blocks(src);
        let imgs: Vec<String> = b
            .iter()
            .filter_map(|bl| match bl {
                Block::Image { url, .. } => Some(url.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(imgs, vec!["a.png".to_string(), "b.png".to_string()]);
        let has_caption = b.iter().any(|bl| {
            matches!(bl, Block::Paragraph(inl)
            if inlines_text(inl).contains("Two panels"))
        });
        assert!(has_caption, "caption dropped");
    }

    #[test]
    fn verbatim_keeps_leading_bracket_line() {
        let (_, code) = code_block("\\begin{verbatim}\n[server]\nhost = 1\n\\end{verbatim}");
        assert!(code.contains("[server]"), "leading [ line lost: {code:?}");
        assert!(code.contains("host = 1"));
    }

    #[test]
    fn lstlisting_options_still_consumed() {
        let src = "\\begin{lstlisting}[language=Rust]\nfn main() {}\n\\end{lstlisting}";
        let (_, code) = code_block(src);
        assert!(code.contains("fn main"));
        assert!(!code.contains("language=Rust"), "options leaked: {code:?}");
    }

    #[test]
    fn cline_cmidrule_stripped_from_cells() {
        let src = "\\begin{tabular}{ll} a & b \\\\ \\cline{1-2} c & d \\\\ \\cmidrule(lr){1-2} e & f \\end{tabular}";
        let b = blocks(src);
        if let Block::Table { rows, .. } = &b[0] {
            for r in rows {
                for cell in r {
                    let t = inlines_text(cell);
                    assert!(!t.contains("1-2"), "rule span leaked into cell: {t:?}");
                    assert!(!t.contains("lr"), "cmidrule trim leaked: {t:?}");
                }
            }
        } else {
            panic!("expected table, got {:?}", b[0]);
        }
    }

    #[test]
    fn document_body_ignores_commented_marker() {
        let src = "\\documentclass{article}\n% see \\begin{document}\n\\begin{document}\n\\section{Real}\n\\end{document}";
        let b = blocks(src);
        // Only the real heading; the commented marker must not shift the body.
        assert!(matches!(b.first(), Some(Block::Heading { level: 1, .. })));
    }

    #[test]
    fn paragraph_command_strong() {
        let inl = paragraph("\\paragraph{Note} this matters.");
        assert!(matches!(inl.first(), Some(Inline::Strong(_))));
    }

    #[test]
    fn item_preserves_word_spaces() {
        let (_, items) = list("\\begin{itemize}\\item alpha beta\\item gamma delta\\end{itemize}");
        assert_eq!(items.len(), 2);
        assert_eq!(item_text(&items[0]), "alpha beta");
        assert_eq!(item_text(&items[1]), "gamma delta");
    }

    fn item_text(it: &ListItem) -> String {
        match it.blocks.first() {
            Some(Block::Paragraph(inl)) => inlines_text(inl),
            _ => String::new(),
        }
    }

    #[test]
    fn label_dropped_from_text() {
        let joined = inlines_text(&paragraph("\\label{foo} hello"));
        assert!(!joined.contains("foo"), "label key leaked: {joined:?}");
        assert_eq!(joined.trim(), "hello");
    }
}
