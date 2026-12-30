//! The WYSIWYG document in the app (MDV-051 M1 WP3, spec §4.2–§4.3, §6–§8).
//!
//! Every Markdown file rmdv can write back opens here. `.tex` and data files
//! and [`ViewOnly`] documents have no [`Document`]: they show in the
//! read-only reader ([`crate::render`]).
//!
//! The app owns a [`Document`] and an [`edit::View`] for the open Markdown
//! file. The surface reports [`edit::Action`]s; this module turns them into
//! document transactions, then updates only what the change touched: the
//! rows of the view and the `ast` entries of the touched top-level blocks.
//! `source`, `block_lines`, the outline, search matches and the mind map
//! are rebuilt [`SETTLE`] after the last edit, not per key.
//!
//! `ast` entries carry block ids made from the node id of the block's first
//! leaf, so they survive edits, inserts elsewhere and reloads (spec 4.2).

use super::*;
use crate::app::message::{RichBlockOp, RichSelectionOp, TableOp};
use crate::doc::{
    self, CellPos, Change, Container, Document, EditKind, Kind, MarkKind, Markdown, NodeId, Pos,
    Role, Selection, TableSelection,
};
use crate::edit::{
    self, Action, Edit, HeldAt, HeldSpot, InlineStyle, Lead, Level, Marker, Request, RowContent,
    RowKey, RowSpec, SurfaceStyle, Target, TextPos, TextRole, View,
};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

mod files;
#[cfg(test)]
pub(super) use files::drop_opens;
pub use files::{AddFiles, InsertKind};

/// Debounce of the derived views after the last edit (spec 4.3).
pub(crate) const SETTLE: Duration = Duration::from_millis(150);
/// Debounce before showing the selection toolbar after keyboard selection.
const SEL_TOOLBAR_DELAY: Duration = Duration::from_millis(300);
/// Space below the top line the scroll spy looks at (as the reader's).
const SPY_SLACK: f32 = 8.0;

static EPOCH: AtomicU64 = AtomicU64::new(1);
/// Source editor edits, across editors: a timer of an editor that closed
/// never matches the next one.
static SRC_GEN: AtomicU64 = AtomicU64::new(1);

/// WYSIWYG state of the app.
pub(crate) struct Rich {
    /// `None` for a document the surface does not edit.
    pub doc: Option<RichDoc>,
    /// The text changed in the source view: the document takes it, as one
    /// undo entry, once that view has ended, however it ended.
    pub(super) source_stale: bool,
    /// The reader's virtual window lags `ast`: the surface was shown when
    /// it changed. Rebuilt once the reader shows again.
    pub(super) virt_stale: bool,
    /// Bumped per disk read for the conflict bar and per write of ours: a
    /// read from before a write would offer text the file no longer has.
    disk_reads: u64,
    /// Last fragment copied/cut inside this window for internal rich paste (decisions #94).
    pub(super) copied_fragment: Option<doc::Fragment>,
    /// Markdown captured before opening Command Palette (whose overlay clears selection).
    pending_markdown: Option<String>,
    /// Selection/unit captured before opening a WYSIWYG context or block menu.
    pending_menu: Option<RichPendingMenu>,
    /// Floating `/` block-insert menu state when open in editing mode.
    slash: Option<SlashMenu>,
    /// The language menu of a code block, when open.
    pub(super) lang: Option<LangMenu>,
    /// The source editor of a diagram, math or opaque block, when open.
    pub(super) src: Option<SrcEditor>,
    /// Reads a PNG from the clipboard (tests swap it).
    pub(super) clipboard_image: fn() -> Option<Vec<u8>>,
    /// Reads the files on the clipboard (tests swap it).
    pub(super) clipboard_files: fn() -> Vec<PathBuf>,
    /// Asks for files in the system's dialog (tests swap it); no message
    /// when the user cancels.
    pub(super) pick_files: fn(InsertKind) -> Task<Vec<PathBuf>>,
    /// The files of a drop, until all have arrived.
    dropped: Vec<PathBuf>,
    /// The document they were dropped on: its path and `RichDoc::epoch`.
    dropped_on: Option<(PathBuf, u64)>,
    /// The time an image paste is named after (tests swap it).
    pub(super) now: fn() -> doc::ImageTimestamp,
    /// Whether an asset name is taken (tests swap it to stand for a file
    /// that appears after the check).
    pub(super) asset_exists: fn(&Path) -> bool,
    /// Floating selection toolbar state when open above a non-empty selection.
    sel_bar: Option<SelectionToolbar>,
    /// Generation counter for the 300 ms keyboard-selection debounce timer.
    sel_bar_gen: u64,
    /// Bumped per edit: only the last edit's autosave timer saves (M5).
    pub(super) autosave_gen: u64,
    /// The text of the autosave in flight: its success shows no toast.
    pub(super) autosave_text: Option<String>,
    /// Saves dispatched and not yet answered: the file and the text. An
    /// answer for a file that is no longer open changes nothing.
    pub(super) saves_in_flight: Vec<(u64, PathBuf)>,
    /// Saves started so far: the number of the newest one.
    pub(super) saves_begun: u64,
    /// The last text this window wrote to the open file: a read that finds
    /// it is our own write, not an external change.
    pub(super) last_written: Option<String>,
}

/// The source editor of a diagram, math or opaque block (decision row
/// 114), below the block's preview.
pub(super) struct SrcEditor {
    pub(super) node: NodeId,
    content: iced::widget::text_editor::Content,
    /// The source the document has; a flush writes the field's text when
    /// it differs.
    applied: String,
    /// Bumped per edit: only the last edit's timer flushes.
    gen: u64,
    /// An opaque block: written back (and parsed again) on close only.
    opaque: bool,
    /// The newlines before and after the source the field leaves out
    /// (`$$` math keeps its source on its own lines).
    pad: (String, String),
    pub(super) error: Option<String>,
    /// The blocks of the last preview that drew: shown while a newer
    /// source renders, and when it fails.
    good: Option<Vec<(BlockId, Block)>>,
    caret: Option<TextPos>,
    /// The document the editor belongs to (`RichDoc::epoch`).
    epoch: u64,
    /// A close found a draft the document would not take and kept it; the
    /// next close gives it up (decision row 141).
    held: bool,
}

impl SrcEditor {
    /// The field's text with the newlines it leaves out.
    fn source(&self) -> String {
        format!("{}{}{}", self.pad.0, self.content.text(), self.pad.1)
    }
}

/// Time from the last key in a source editor to the preview's redraw.
const SRC_PREVIEW_DELAY: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ActiveMarks {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: bool,
}

#[derive(Clone, Debug)]
struct SelectionToolbar {
    anchor: iced::Rectangle,
    inline_enabled: bool,
    turn_into_open: bool,
    active: ActiveMarks,
    block_kind: Option<edit::BlockKind>,
}

#[derive(Clone, Debug)]
struct SlashMenu {
    row: RowKey,
    query: String,
    selected: usize,
    anchor: iced::Rectangle,
}

impl SlashMenu {
    fn filtered(&self) -> Vec<edit::BlockKind> {
        edit::BlockKind::ALL_SLASH
            .iter()
            .copied()
            .filter(|k| k.matches(&self.query))
            .collect()
    }
}

/// The language menu of a code block (decisions row 112): a filter field
/// and the languages, the current one highlighted.
#[derive(Clone, Debug)]
pub(super) struct LangMenu {
    node: NodeId,
    query: String,
    selected: usize,
    /// The code box, in surface coordinates.
    anchor: iced::Rectangle,
    /// The caret, which leaves while the menu has the keys (spec 6.1) and
    /// comes back when it closes.
    caret: TextPos,
}

/// The languages of the menu: label, fence info string, filter aliases.
/// "Plain text" writes no info string.
const CODE_LANGS: &[(&str, &str, &[&str])] = &[
    (
        "Plain text",
        "",
        &["text", "plain", "txt", "純文字", "文字"],
    ),
    ("Bash", "bash", &["sh", "shell", "zsh"]),
    ("C", "c", &["h"]),
    ("C++", "cpp", &["c++", "cc", "cxx", "hpp"]),
    ("Go", "go", &["golang"]),
    ("HTML", "html", &["htm"]),
    ("Java", "java", &[]),
    ("JavaScript", "javascript", &["js", "jsx", "mjs", "cjs"]),
    ("JSON", "json", &[]),
    ("Markdown", "markdown", &["md"]),
    ("Python", "python", &["py"]),
    ("Rust", "rust", &["rs"]),
    ("SQL", "sql", &[]),
    ("TOML", "toml", &[]),
    ("TypeScript", "typescript", &["ts", "tsx"]),
    ("YAML", "yaml", &["yml"]),
];

/// The menu items for `query`: (label, info string). A typed language
/// that is no item's name is offered last, as typed.
fn lang_items(query: &str) -> Vec<(String, String)> {
    let q = query.trim().to_lowercase();
    let mut out: Vec<(String, String)> = CODE_LANGS
        .iter()
        .filter(|(label, info, aliases)| {
            q.is_empty()
                || label.to_lowercase().contains(&q)
                || info.starts_with(q.as_str())
                || aliases.iter().any(|a| a.starts_with(q.as_str()))
        })
        .map(|(label, info, _)| (label.to_string(), info.to_string()))
        .collect();
    let named = CODE_LANGS.iter().any(|(label, info, aliases)| {
        label.to_lowercase() == q || *info == q || aliases.contains(&q.as_str())
    });
    let typed = query.trim();
    if !typed.is_empty() && !named && !typed.contains(char::is_whitespace) && !typed.contains('`') {
        out.push((typed.to_string(), typed.to_string()));
    }
    out
}

/// The item of info string `info` (its first word), if it has one.
fn lang_item_of(info: &str) -> Option<usize> {
    let word = code_lang(info).to_lowercase();
    CODE_LANGS
        .iter()
        .position(|(_, i, aliases)| *i == word || aliases.contains(&word.as_str()))
}

/// The label of the language button for info string `info`.
fn lang_label(info: &str) -> String {
    match lang_item_of(info) {
        Some(k) => CODE_LANGS[k].0.to_string(),
        None => code_lang(info).to_string(),
    }
}

#[derive(Clone, Debug)]
struct RichPendingMenu {
    fragment: Option<doc::Fragment>,
    plain: Option<String>,
    target: Option<Target>,
    caret: Option<Pos>,
}

impl Default for Rich {
    fn default() -> Self {
        Self {
            doc: None,
            source_stale: false,
            virt_stale: false,
            disk_reads: 0,
            copied_fragment: None,
            pending_markdown: None,
            pending_menu: None,
            slash: None,
            lang: None,
            src: None,
            clipboard_image: clipboard_png,
            clipboard_files: files::clipboard_files,
            pick_files: files::pick_files,
            dropped: Vec::new(),
            dropped_on: None,
            now: local_timestamp,
            asset_exists: |p| p.exists(),
            sel_bar: None,
            sel_bar_gen: 0,
            autosave_gen: 0,
            autosave_text: None,
            saves_in_flight: Vec::new(),
            saves_begun: 0,
            last_written: None,
        }
    }
}

/// The `ast` entries of one top-level block of the document.
#[derive(Clone, Copy, Debug)]
struct Group {
    first: NodeId,
    /// Index of the block's first node, and its node count.
    start: usize,
    nodes: usize,
    /// How many `ast` entries the block gave.
    entries: usize,
}

#[derive(Clone)]
pub(super) enum EmbedAst {
    Top(usize, usize),
    /// `(top_ast_idx, prior_leaf_blocks_in_outer, unwrapped_blocks)`
    Inner(usize, usize, Vec<(BlockId, Block)>),
}

fn leaf_count(b: &Block) -> usize {
    match b {
        // The title is one more.
        Block::Callout { blocks, .. } => 1 + blocks.iter().map(leaf_count).sum::<usize>(),
        Block::Blockquote(inner) => inner.iter().map(leaf_count).sum(),
        Block::List { items, .. } => items.iter().flat_map(|it| &it.blocks).map(leaf_count).sum(),
        _ => 1,
    }
}

fn count_prefix_leaves(block: &Block, remaining: &mut usize, lowered: &str) -> usize {
    if *remaining == 0 {
        return 0;
    }
    match block {
        Block::Blockquote(inner) => inner
            .iter()
            .map(|b| count_prefix_leaves(b, remaining, lowered))
            .sum(),
        Block::Callout { title, blocks, .. } => {
            *remaining -= 1;
            let title = Block::Paragraph(title.clone());
            crate::search::block_match_count(&title, lowered)
                + (blocks.iter())
                    .map(|b| count_prefix_leaves(b, remaining, lowered))
                    .sum::<usize>()
        }
        Block::List { items, .. } => items
            .iter()
            .flat_map(|it| &it.blocks)
            .map(|b| count_prefix_leaves(b, remaining, lowered))
            .sum(),
        _ => {
            *remaining -= 1;
            crate::search::block_match_count(block, lowered)
        }
    }
}

fn embed_highlight(ast: &[(BlockId, Block)], embed: &EmbedAst, hl: &Highlight) -> Highlight {
    match embed {
        EmbedAst::Top(start, count) => {
            let top_range = *start..*start + *count;
            Highlight {
                query: hl.query.clone(),
                current_block: hl
                    .current_block
                    .filter(|b| top_range.contains(b))
                    .map(|b| b - top_range.start),
                current_in_block: hl.current_in_block,
            }
        }
        EmbedAst::Inner(top_idx, prior_leaves, blocks) => {
            if hl.current_block == Some(*top_idx) && !hl.query.is_empty() {
                if let Some((_, outer)) = ast.get(*top_idx) {
                    let lowered = hl.query.to_lowercase();
                    let mut rem_leaves = *prior_leaves;
                    let before = count_prefix_leaves(outer, &mut rem_leaves, &lowered);
                    if let Some(mut rem) = hl.current_in_block.checked_sub(before) {
                        for (k, (_, b)) in blocks.iter().enumerate() {
                            let n = crate::search::block_match_count(b, &lowered);
                            if rem < n {
                                return Highlight {
                                    query: hl.query.clone(),
                                    current_block: Some(k),
                                    current_in_block: rem,
                                };
                            }
                            rem -= n;
                        }
                    }
                }
            }
            Highlight {
                query: hl.query.clone(),
                current_block: None,
                current_in_block: 0,
            }
        }
    }
}

fn is_container_block(block: &Block) -> bool {
    matches!(
        block,
        Block::Blockquote(_) | Block::Callout { .. } | Block::List { .. }
    )
}

/// Extracts `(prior_leaves, unwrapped_blocks)` for `nodes[target]` inside an
/// outer container block (`Block::Blockquote` or `Block::List`), aligning
/// nodes and parsed blocks by byte offset in the group's markdown source.
#[allow(clippy::too_many_arguments)]
fn inner_blocks_at(
    nodes: &[doc::Node],
    spans: &[Range<usize>],
    target: usize,
    blocks: &[Block],
    locs: &[parser::BlockLoc],
    top_id: BlockId,
    depth: usize,
    mut prior: usize,
) -> (usize, Vec<(BlockId, Block)>) {
    let mut ni = 0;
    let mut bi = 0;
    while ni < nodes.len() {
        if nodes[ni].path().len() > depth {
            let key = nodes[ni].path()[depth].key();
            let mut end = ni + 1;
            while end < nodes.len() && nodes[end].path().get(depth).map(Container::key) == Some(key)
            {
                end += 1;
            }
            let contains = (ni..end).contains(&target);
            match &nodes[ni].path()[depth] {
                Container::Quote { .. } => {
                    while let (Some(b), Some(loc)) = (blocks.get(bi), locs.get(bi)) {
                        if let (
                            Block::Blockquote(inner) | Block::Callout { blocks: inner, .. },
                            parser::BlockLoc::Quote(_, inner_locs),
                        ) = (b, loc)
                        {
                            // A callout's title is a leaf before them.
                            let titled = matches!(b, Block::Callout { .. });
                            if contains {
                                // What follows the title in its paragraph
                                // is a node of its own, but is located at
                                // the paragraph.
                                let mut inner_locs = inner_locs.clone();
                                if let (true, Some(body)) = (titled, spans[ni..end].get(1)) {
                                    for l in &mut inner_locs {
                                        let at = l.offset() as usize;
                                        if at < spans[ni].end {
                                            l.shift(body.start as i64 - at as i64);
                                        }
                                    }
                                }
                                return inner_blocks_at(
                                    &nodes[ni..end],
                                    &spans[ni..end],
                                    target - ni,
                                    inner,
                                    &inner_locs,
                                    top_id,
                                    depth + 1,
                                    prior + usize::from(titled),
                                );
                            }
                            prior += leaf_count(b);
                            bi += 1;
                            break;
                        }
                        prior += leaf_count(b);
                        bi += 1;
                    }
                }
                Container::List { .. } => {
                    while let (Some(b), Some(loc)) = (blocks.get(bi), locs.get(bi)) {
                        if let (Block::List { items, .. }, parser::BlockLoc::List(_, item_locs)) =
                            (b, loc)
                        {
                            if contains {
                                let mut s = ni;
                                let mut item_idx = 0;
                                while s < end {
                                    let ikey = nodes[s].path().get(depth + 1).map(Container::key);
                                    let mut e = s + 1;
                                    while e < end
                                        && nodes[e].path().get(depth + 1).map(Container::key)
                                            == ikey
                                    {
                                        e += 1;
                                    }
                                    if (s..e).contains(&target) {
                                        let item_blocks = items
                                            .get(item_idx)
                                            .map(|it| it.blocks.as_slice())
                                            .unwrap_or(&[]);
                                        let item_l = item_locs
                                            .get(item_idx)
                                            .map(Vec::as_slice)
                                            .unwrap_or(&[]);
                                        return inner_blocks_at(
                                            &nodes[s..e],
                                            &spans[s..e],
                                            target - s,
                                            item_blocks,
                                            item_l,
                                            top_id,
                                            depth + 2,
                                            prior,
                                        );
                                    }
                                    if let Some(it) = items.get(item_idx) {
                                        prior += it.blocks.iter().map(leaf_count).sum::<usize>();
                                    }
                                    item_idx += 1;
                                    s = e;
                                }
                            }
                            prior += leaf_count(b);
                            bi += 1;
                            break;
                        }
                        prior += leaf_count(b);
                        bi += 1;
                    }
                }
                Container::Item { .. } => {}
            }
            ni = end;
        } else {
            let mut end = ni + 1;
            while end < nodes.len() && nodes[end].path().len() == depth {
                end += 1;
            }
            // A container the document keeps as one node is a leaf here.
            let whole = |k: usize| {
                let at = locs.get(k).map(|l| l.offset() as usize);
                (ni..end).any(|n| !nodes[n].is_text() && at.is_some_and(|o| spans[n].contains(&o)))
            };
            let blk_end = (bi..blocks.len())
                .find(|&k| is_container_block(&blocks[k]) && !whole(k))
                .unwrap_or(blocks.len());
            if (ni..end).contains(&target) {
                let span = &spans[target];
                let leaf_blocks = &blocks[bi..blk_end];
                let leaf_locs = locs.get(bi..blk_end).unwrap_or(&[]);
                let mut first = None;
                let mut out = Vec::new();
                for (k, (b, loc)) in leaf_blocks.iter().zip(leaf_locs).enumerate() {
                    if span.contains(&(loc.offset() as usize)) {
                        first.get_or_insert(k);
                        out.push((top_id, b.clone()));
                    }
                }
                let before = &leaf_blocks[..first.unwrap_or(0)];
                return (prior + before.iter().map(leaf_count).sum::<usize>(), out);
            }
            prior += blocks[bi..blk_end].iter().map(leaf_count).sum::<usize>();
            bi = blk_end;
            ni = end;
        }
    }
    (prior, Vec::new())
}

/// The document, its state, and the place a paste was asked for.
#[derive(Clone, Debug, Default)]
pub struct PastePlace {
    /// `RichDoc::epoch` and `RichDoc::generation`.
    doc: Option<(u64, u64)>,
    target: Option<Target>,
}

pub(crate) struct RichDoc {
    pub path: PathBuf,
    pub doc: Document,
    pub view: View,
    /// Mixed into block ids so two documents never share one.
    epoch: u64,
    /// Parallel to `doc.top_level_blocks()`.
    groups: Vec<Group>,
    /// Per `ast` entry: its byte offset from the start of its block.
    rel: Vec<usize>,
    /// Embedded row key → its `ast` entry (or unwrapped inner slice).
    pub(super) embeds: HashMap<RowKey, EmbedAst>,
    /// Bumped per edit; a settle of an older edit does nothing.
    generation: u64,
    /// The derived views lag the document.
    pub(super) unsettled: bool,
    /// The folds the rows reflect.
    folded: HashSet<BlockId>,
    /// Style the view was laid out with (Debug text; Typography has no Eq).
    style_key: String,
    /// The search state the highlights reflect.
    hl_key: Option<(String, usize, usize, bool)>,
    /// The file changed on disk while the document had unsaved edits: the
    /// disk text, until "Keep mine" or "Load the version on disk" (D9).
    pub disk: Option<String>,
    /// Line starts of `App::source` as of the last parse or settle; a
    /// settle updates only the part that changed.
    lines: crate::ipc::lines::ByteToLine,
    /// Length of the source `lines` describes; another length: rebuild.
    lines_len: usize,
    /// The open ⌘K link field.
    pub link: Option<LinkEdit>,
    /// The highlight of each code block edited since the document opened;
    /// the others take their spans from the reader's parse.
    pub(super) code_hl: std::cell::RefCell<HashMap<NodeId, crate::highlight::Incremental>>,
    /// Whole rows selected in a table (⇧↑/⇧↓ in a cell, a row grip, ⇧-click
    /// on a row grip): the table, the anchor row and the head row. Kept only
    /// while the view's selection is still those rows (Min, 2026-12-13).
    pub(super) table_rows: Option<(NodeId, usize, usize)>,
    /// The caret or selection a right-click menu took away; it comes back
    /// when the menu closes without changing the document (Min,
    /// 2026-12-13: a menu opened from the keyboard must not lose the
    /// caret on Esc).
    parked: Option<Target>,
    /// The document changed under the source view; the rows did not.
    pub(super) rows_stale: bool,
}

/// The ⌘K link field: what it edits and what is typed in it.
#[derive(Clone, Debug)]
pub(crate) struct LinkEdit {
    pub target: Target,
    pub url: String,
    /// The target was a link already (an empty URL then removes it).
    pub had: bool,
    /// The field holds the TeX of the formula there, not a URL.
    pub formula: bool,
    /// Where the field sits: below this rectangle, in surface coordinates.
    pub anchor: iced::Rectangle,
}

fn block_id(epoch: u64, node: NodeId, k: usize) -> BlockId {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (0x5749_5359u32, epoch, node.get(), k).hash(&mut h);
    BlockId(h.finish())
}

fn written(doc: &Document, node: &doc::Node) -> String {
    if node.dirty() {
        doc.format().write_node(node)
    } else {
        node.raw().to_string()
    }
}

/// The source of nodes `r` without the gap after the last one, and each
/// node's byte range within it.
fn block_text_with_spans(doc: &Document, r: Range<usize>) -> (String, Vec<Range<usize>>) {
    let nodes = &doc.nodes()[r];
    let mut out = String::new();
    let mut spans = Vec::with_capacity(nodes.len());
    for (k, n) in nodes.iter().enumerate() {
        let start = out.len();
        out.push_str(&written(doc, n));
        spans.push(start..out.len());
        if k + 1 < nodes.len() {
            out.push_str(n.gap());
        }
    }
    (out, spans)
}

/// The source of nodes `r` without the gap after the last one.
fn block_text(doc: &Document, r: Range<usize>) -> String {
    block_text_with_spans(doc, r).0
}

/// Visits `block` and every block inside it, in document order.
fn walk_blocks_mut(block: &mut Block, visit: &mut impl FnMut(&mut Block)) {
    visit(block);
    match block {
        Block::Blockquote(inner) | Block::Callout { blocks: inner, .. } => {
            inner.iter_mut().for_each(|b| walk_blocks_mut(b, visit))
        }
        Block::List { items, .. } => items
            .iter_mut()
            .flat_map(|it| it.blocks.iter_mut())
            .for_each(|b| walk_blocks_mut(b, visit)),
        _ => {}
    }
}

/// The highlight language of a fence info string, as the reader reads it.
fn code_lang(info: &str) -> &str {
    info.split_whitespace().next().unwrap_or("")
}

/// The runs of a code row: the reader's cursor walk over the spans (an
/// overlapping span loses to the one before it).
fn code_runs(text: &str, spans: &[crate::ast::HlSpan]) -> Vec<(usize, InlineStyle)> {
    let mut out = Vec::new();
    let mut cursor = 0;
    let mut push = |len: usize, syntax| {
        if len > 0 {
            out.push((
                len,
                InlineStyle {
                    syntax,
                    ..InlineStyle::default()
                },
            ));
        }
    };
    for s in spans {
        if s.range.start < cursor
            || s.range.end > text.len()
            || !text.is_char_boundary(s.range.start)
            || !text.is_char_boundary(s.range.end)
        {
            continue;
        }
        push(s.range.start - cursor, None);
        push(s.range.len(), Some(s.style));
        cursor = s.range.end;
    }
    push(text.len() - cursor, None);
    out
}

fn inline_style(m: &doc::Marks) -> InlineStyle {
    InlineStyle {
        bold: m.bold,
        italic: m.italic,
        strike: m.strike,
        code: m.code,
        highlight: m.highlight,
        link: m.link.clone(),
        math: m.math.as_deref().map(|source| {
            let tex = doc::Format::formula_tex(&doc::Markdown, source);
            Arc::new(edit::Formula {
                tex: tex.to_string(),
                shown: crate::tex_unicode::to_math_text(tex),
            })
        }),
        syntax: None,
    }
}

/// The document's block kind for `kind`; `None` for the rich blocks the
/// `/` menu inserts from Markdown source.
fn to_doc_block_kind(kind: edit::BlockKind) -> Option<doc::BlockKind> {
    Some(match kind {
        edit::BlockKind::Paragraph => doc::BlockKind::Paragraph,
        edit::BlockKind::Heading(l) => doc::BlockKind::Heading(l),
        edit::BlockKind::BulletList => doc::BlockKind::Bullet,
        edit::BlockKind::OrderedList => doc::BlockKind::Ordered,
        edit::BlockKind::TaskList => doc::BlockKind::Task,
        edit::BlockKind::Quote => doc::BlockKind::Quote,
        edit::BlockKind::Code => doc::BlockKind::Code,
        edit::BlockKind::Divider => doc::BlockKind::Rule,
        edit::BlockKind::Table
        | edit::BlockKind::Math
        | edit::BlockKind::Mermaid
        | edit::BlockKind::Image
        | edit::BlockKind::File => return None,
    })
}

fn mark_kind(m: edit::Mark) -> MarkKind {
    match m {
        edit::Mark::Bold => MarkKind::Bold,
        edit::Mark::Italic => MarkKind::Italic,
        edit::Mark::Code => MarkKind::Code,
        edit::Mark::Strike => MarkKind::Strike,
    }
}

fn pos(p: TextPos) -> Pos {
    Pos {
        node: NodeId(p.key),
        byte: p.byte,
    }
}

fn text_pos(p: Pos) -> TextPos {
    TextPos {
        key: p.node.get(),
        byte: p.byte,
    }
}

/// The surface's label of an item: a task box wins over the bullet or
/// number, as in the reader. `1)` and `1.` both show `1.`, as the reader
/// and CommonMark's HTML do.
fn row_marker(m: doc::ItemMarker) -> Marker {
    match (m.task, m.marker) {
        (Some(checked), _) => Marker::Task(checked),
        (None, doc::Marker::Bullet) => Marker::Bullet,
        (None, doc::Marker::Number(n)) => Marker::Number(n),
    }
}

impl RichDoc {
    /// Tells this document apart from another one, and from itself after an
    /// edit.
    pub(super) fn edits(&self) -> (u64, u64) {
        (self.epoch, self.generation)
    }

    /// The `ast` entry that holds row `key`.
    pub(super) fn entry_of_row(&self, key: RowKey) -> Option<usize> {
        let i = self.doc.index_of(NodeId(key))?;
        Some(self.entry_start(self.group_of(i)))
    }

    fn key_of(&self, i: usize) -> RowKey {
        self.doc.nodes()[i].id().get()
    }

    /// Block index of node `i`.
    fn group_of(&self, i: usize) -> usize {
        self.groups
            .partition_point(|g| g.start <= i)
            .saturating_sub(1)
    }

    fn entry_start(&self, b: usize) -> usize {
        self.groups[..b].iter().map(|g| g.entries).sum()
    }

    /// Block index and first `ast` entry of an `ast` index.
    fn group_of_entry(&self, entry: usize) -> Option<usize> {
        let mut at = 0;
        for (b, g) in self.groups.iter().enumerate() {
            if entry < at + g.entries {
                return Some(b);
            }
            at += g.entries;
        }
        None
    }

    /// The node of block `g` that holds source line `line`, and how many
    /// lines into it.
    fn node_of_line(&self, g: Group, line: u32) -> (usize, usize) {
        let offsets = self.doc.offsets();
        let first_line = |i: usize| self.lines.line_for_byte(offsets[i]);
        let i = (g.start..g.start + g.nodes)
            .rev()
            .find(|i| first_line(*i) <= line)
            .unwrap_or(g.start);
        (i, line.saturating_sub(first_line(i)) as usize)
    }

    fn rebuild_embeds(&mut self, ast: &[(BlockId, Block)]) {
        self.embeds.clear();
        let nodes = self.doc.nodes();
        let defs = collect_defs(&self.doc);
        let mut at = 0;
        for g in &self.groups {
            let group_nodes = &nodes[g.start..g.start + g.nodes];
            let group_ast = &ast[at..at + g.entries];
            let needs_inner = group_nodes
                .iter()
                .any(|n| !n.is_text() && !n.path().is_empty());
            let inner_info = if needs_inner {
                let (text, spans) = block_text_with_spans(&self.doc, g.start..g.start + g.nodes);
                let (_, _, locs) = parse_group_source(&defs, &text, true);
                Some((spans, locs))
            } else {
                None
            };
            for (local, n) in group_nodes.iter().enumerate() {
                if n.is_text() {
                    continue;
                }
                let entry = if n.path().is_empty() {
                    EmbedAst::Top(at, g.entries)
                } else if let (Some(&(top_id, ref root_block)), Some((spans, locs))) =
                    (group_ast.first(), inner_info.as_ref())
                {
                    let (prior_leaves, unwrapped) = inner_blocks_at(
                        group_nodes,
                        spans,
                        local,
                        std::slice::from_ref(root_block),
                        locs.get(..1).unwrap_or(&[]),
                        top_id,
                        0,
                        0,
                    );
                    EmbedAst::Inner(at, prior_leaves, unwrapped)
                } else {
                    EmbedAst::Top(at, g.entries)
                };
                self.embeds.insert(n.id().get(), entry);
            }
            at += g.entries;
        }
    }

    /// Block indexes hidden by a folded heading, as the reader's
    /// `virt::display_list` decides it.
    fn hidden_blocks(&self, ast: &[(BlockId, Block)], folded: &HashSet<BlockId>) -> Vec<bool> {
        let mut out = vec![false; self.groups.len()];
        if folded.is_empty() {
            return out;
        }
        let mut at = 0;
        let mut fold_until: Option<u8> = None;
        for (b, g) in self.groups.iter().enumerate() {
            let head = (g.entries > 0).then(|| &ast[at]);
            at += g.entries;
            if let Some((id, Block::Heading { level, .. })) = head {
                let lvl = *level;
                if let Some(t) = fold_until {
                    if lvl > t {
                        out[b] = true;
                        continue;
                    }
                    fold_until = None;
                }
                if folded.contains(id) {
                    fold_until = Some(lvl);
                }
                continue;
            }
            out[b] = fold_until.is_some();
        }
        out
    }

    /// Visible node indexes.
    fn visible(&self, ast: &[(BlockId, Block)], folded: &HashSet<BlockId>) -> Vec<usize> {
        let hidden = self.hidden_blocks(ast, folded);
        let mut out = Vec::with_capacity(self.doc.nodes().len());
        for (b, g) in self.groups.iter().enumerate() {
            if !hidden[b] {
                out.extend(g.start..g.start + g.nodes);
            }
        }
        out
    }

    /// The kind of the callout that container `depth` of node `i` is.
    fn callout_of(&self, i: usize, depth: usize) -> Option<&str> {
        let nodes = self.doc.nodes();
        let key = nodes[i].path()[depth].key();
        let inside = |n: &doc::Node| n.path().get(depth).map(Container::key) == Some(key);
        let first = nodes[..=i].iter().rposition(|n| !inside(n));
        let head = &nodes[first.map_or(0, |k| k + 1)];
        head.callout().filter(|_| head.path().len() == depth + 1)
    }

    /// How node `i` is nested, with its list labels: one marker entry per
    /// item level, outermost first, `Some` on the item's first leaf (WP5
    /// `Document::item_markers`).
    fn levels_of(&self, i: usize) -> Vec<Level> {
        let mut markers = self.doc.item_markers(i).into_iter();
        self.doc.nodes()[i]
            .path()
            .iter()
            .enumerate()
            .filter_map(|(d, c)| match c {
                Container::Quote { .. } => Some(match self.callout_of(i, d) {
                    Some(kind) => Level::Callout {
                        icon: crate::render::callout_glyph(kind),
                    },
                    None => Level::Quote,
                }),
                Container::Item { .. } => Some(Level::Item {
                    marker: markers.next().flatten().map(row_marker),
                    digits: self.doc.list_digits(i, d),
                }),
                Container::List { .. } => None,
            })
            .collect()
    }

    /// The highlight of code node `i`: its incremental highlight once it
    /// was edited, else the reader's spans for it (no second highlight).
    fn code_spans(&self, i: usize, ast: &[(BlockId, Block)]) -> Vec<crate::ast::HlSpan> {
        let n = &self.doc.nodes()[i];
        let Kind::Code { lang, text } = n.kind() else {
            return Vec::new();
        };
        if let Some(inc) = self.code_hl.borrow_mut().get_mut(&n.id()) {
            return inc.update(code_lang(lang), text).to_vec();
        }
        let blocks: &[(BlockId, Block)] = match self.embeds.get(&n.id().get()) {
            Some(EmbedAst::Top(s, c)) => &ast[*s..*s + *c],
            Some(EmbedAst::Inner(_, _, blocks)) => blocks,
            None => &[],
        };
        match blocks {
            // The parsed code ends with the fence's newline; the node's
            // text does not.
            [(_, Block::CodeBlock { code, spans, .. })]
                if code.strip_suffix('\n').unwrap_or(code) == text.as_str() =>
            {
                spans.clone()
            }
            _ => self
                .code_hl
                .borrow_mut()
                .entry(n.id())
                .or_default()
                .update(code_lang(lang), text)
                .to_vec(),
        }
    }

    /// The row of node `i`.
    fn spec(&self, i: usize, ast: &[(BlockId, Block)]) -> RowSpec {
        let nodes = self.doc.nodes();
        let n = &nodes[i];
        let key = n.id().get();
        let prev = i.checked_sub(1).map(|k| &nodes[k]);
        let shared = prev.map_or(0, |p| {
            p.path()
                .iter()
                .zip(n.path())
                .take_while(|(a, b)| a.key() == b.key())
                .count()
        });
        let lead = match shared.checked_sub(1).map(|idx| &n.path()[idx]) {
            None => Lead::Block,
            Some(Container::List { .. }) => Lead::Item,
            Some(Container::Quote { .. }) => Lead::Quote,
            Some(Container::Item { .. }) => Lead::Inner,
        };
        let levels = self.levels_of(i);
        let content = match n.kind() {
            Kind::Text { role, rich } => RowContent::Text {
                role: match role {
                    Role::Paragraph => TextRole::Paragraph,
                    Role::Heading(l) => TextRole::Heading(*l),
                },
                text: rich.text().to_string(),
                runs: rich
                    .runs()
                    .map(|(r, m)| (r.len(), inline_style(m)))
                    .collect(),
                breaks: rich.breaks().to_vec(),
                aligns: Vec::new(),
            },
            Kind::Code { text, .. } => RowContent::Text {
                role: TextRole::Code,
                text: text.clone(),
                runs: code_runs(text, &self.code_spans(i, ast)),
                breaks: Vec::new(),
                aligns: Vec::new(),
            },
            Kind::Table(t) => table_content(t),
            // Temporary compatibility arm for M4 rich block kinds until WP10 surface/app wires dedicated rows.
            Kind::Opaque | Kind::Image { .. } | Kind::Diagram { .. } | Kind::Rule => {
                let plain = match self.embeds.get(&key) {
                    Some(EmbedAst::Top(s, c)) if *c > 0 => {
                        crate::plain_text::document(&ast[*s..*s + *c])
                    }
                    Some(EmbedAst::Inner(_, _, blocks)) if !blocks.is_empty() => {
                        crate::plain_text::document(blocks)
                    }
                    _ => n.raw().trim_end().to_string(),
                };
                RowContent::Embed {
                    plain: plain.trim_end().to_string(),
                }
            }
        };
        RowSpec {
            key,
            levels,
            lead,
            title: n.callout().map(crate::compat::callout_default_title),
            content,
        }
    }

    /// The node range whose rows must be rebuilt after `change`. A list
    /// label depends on the items before it (the number) and around it
    /// (first leaf of an item), so a change of structure rebuilds the
    /// whole top-level blocks around it. Typing changes no structure and
    /// rebuilds only its own row.
    fn labels_touched(&self, change: &Change, touched: Range<usize>) -> Range<usize> {
        let nodes = self.doc.nodes();
        let structural = !change.removed.is_empty()
            || touched.clone().any(|i| {
                let key = nodes[i].id().get();
                match self.view.index_of(key).and_then(|r| self.view.spec(r)) {
                    // A new row.
                    None => true,
                    // Another depth or label (Tab, a list type change).
                    Some(old) => old.levels != self.levels_of(i),
                }
            });
        if !structural {
            return touched;
        }
        let blocks = self.doc.top_level_blocks();
        let lo = touched.start.saturating_sub(1);
        let hi = (touched.end + 1).min(nodes.len());
        let start = blocks
            .iter()
            .find(|r| r.end > lo)
            .map_or(touched.start, |r| r.start.min(touched.start));
        let end = blocks
            .iter()
            .rev()
            .find(|r| r.start < hi)
            .map_or(touched.end, |r| r.end.max(touched.end));
        start..end
    }

    /// Brings the view's rows to the visible nodes. Rows of nodes in
    fn folded_row_keys(
        &self,
        ast: &[(BlockId, Block)],
        folded: &HashSet<BlockId>,
    ) -> HashSet<RowKey> {
        let mut keys = HashSet::new();
        if folded.is_empty() {
            return keys;
        }
        for (b, g) in self.groups.iter().enumerate() {
            let entry = self.entry_start(b);
            if let Some((id, Block::Heading { .. })) = ast.get(entry) {
                if folded.contains(id) {
                    keys.insert(self.key_of(g.start));
                }
            }
        }
        keys
    }

    /// Rebuilds the view rows whose group is inside `touched`, when what
    /// `touched` (and their neighbours, whose lead may change) are rebuilt
    /// even when their key is unchanged.
    fn sync_rows(
        &mut self,
        touched: Range<usize>,
        ast: &[(BlockId, Block)],
        folded: &HashSet<BlockId>,
    ) {
        let want = self.visible(ast, folded);
        let have = self.view.keys();
        let lo = touched.start.saturating_sub(1);
        let hi = touched.end + 1;
        let fresh = |i: usize| i < lo || i >= hi;
        let min = want.len().min(have.len());
        let mut p = 0;
        while p < min && have[p] == self.key_of(want[p]) && fresh(want[p]) {
            p += 1;
        }
        let mut s = 0;
        while s < min - p
            && have[have.len() - 1 - s] == self.key_of(want[want.len() - 1 - s])
            && fresh(want[want.len() - 1 - s])
        {
            s += 1;
        }
        let specs: Vec<RowSpec> = want[p..want.len() - s]
            .iter()
            .map(|&i| self.spec(i, ast))
            .collect();
        self.folded = folded.clone();
        self.view.set_folded_rows(self.folded_row_keys(ast, folded));
        if specs.is_empty() && p == have.len() - s {
            return;
        }
        self.view.splice(p..have.len() - s, specs);
    }

    /// The view's caret and selection from the document's.
    pub(super) fn show_selection(&self) {
        if let Some(ts) = self.doc.table_selection() {
            let at = |b: usize| TextPos {
                key: ts.node.get(),
                byte: self.table_flat(ts.node, ts.cell, b),
            };
            if ts.anchor == ts.head {
                self.view.set_caret(Some(at(ts.head)));
            } else {
                self.view.set_selection(at(ts.anchor), at(ts.head));
            }
            return;
        }
        match self.doc.selection() {
            None => self.view.set_caret(None),
            Some(sel) if sel.is_collapsed() => {
                self.view.set_caret(Some(text_pos(sel.head)));
                self.show_code_side();
            }
            Some(sel) => self
                .view
                .set_selection(text_pos(sel.anchor), text_pos(sel.head)),
        }
    }

    /// Row byte of byte `byte` of cell `cell` of table `id`.
    pub(super) fn table_flat(&self, id: NodeId, cell: CellPos, byte: usize) -> usize {
        let Some(Kind::Table(t)) = self.doc.node(id).map(|n| n.kind()) else {
            return 0;
        };
        let cols = t.cols().max(1);
        table_starts(t)
            .get(cell.row * cols + cell.col)
            .map_or(0, |&(s, l)| s + byte.min(l))
    }

    /// The table selection of row range `a`..`b` when it is in a table;
    /// `b` is kept in `a`'s cell.
    fn table_sel(&self, a: TextPos, b: TextPos) -> Option<TableSelection> {
        if a.key != b.key {
            return None;
        }
        let Kind::Table(t) = self.doc.node(NodeId(a.key))?.kind() else {
            return None;
        };
        let (k, s, l) = table_cell_of(t, a.byte)?;
        let cols = t.cols().max(1);
        Some(TableSelection {
            node: NodeId(a.key),
            cell: CellPos {
                row: k / cols,
                col: k % cols,
            },
            anchor: a.byte - s,
            head: b.byte.clamp(s, s + l) - s,
        })
    }

    /// The caret is drawn inside or outside the code at a code edge, as
    /// the document has it (M1 trial, 2026-11-13).
    fn show_code_side(&self) {
        self.view.set_caret_inside(self.doc.caret_in_code());
    }

    /// The document's selection from the view's (after a caret move).
    /// The byte span of table row `row` in the table row's text: from the
    /// start of its first cell to the end of its last.
    fn table_row_span(t: &doc::Table, row: usize) -> Option<(usize, usize)> {
        let cols = t.cols().max(1);
        let starts = table_starts(t);
        let (s, _) = *starts.get(row * cols)?;
        let (ls, ll) = *starts.get(row * cols + cols - 1)?;
        Some((s, ls + ll))
    }

    /// Selects whole rows `anchor..=head` of table `id` (Min, 2026-12-13).
    pub(super) fn select_table_rows(&mut self, id: NodeId, anchor: usize, head: usize) {
        let Some(Kind::Table(t)) = self.doc.node(id).map(|n| n.kind()) else {
            return;
        };
        let (Some((a0, a1)), Some((h0, h1))) = (
            Self::table_row_span(t, anchor),
            Self::table_row_span(t, head),
        ) else {
            return;
        };
        let (from, to) = if head >= anchor { (a0, h1) } else { (a1, h0) };
        let key = id.get();
        self.view
            .set_selection(TextPos { key, byte: from }, TextPos { key, byte: to });
        self.table_rows = Some((id, anchor, head));
    }

    /// The selected table rows `(table, lo, hi)`, while the view's selection
    /// is still exactly those rows.
    pub(super) fn selected_table_rows(&self) -> Option<(NodeId, usize, usize)> {
        let (id, a, h) = self.table_rows?;
        let (lo, hi) = (a.min(h), a.max(h));
        let Kind::Table(t) = self.doc.node(id)?.kind() else {
            return None;
        };
        let (s, _) = Self::table_row_span(t, lo)?;
        let (_, e) = Self::table_row_span(t, hi)?;
        let key = id.get();
        let want = Target::Range {
            start: TextPos { key, byte: s },
            end: TextPos { key, byte: e },
        };
        (self.view.target() == Some(want)).then_some((id, lo, hi))
    }

    /// The table row the caret is in, when it is in table `key`.
    fn caret_table_row(&self, key: RowKey) -> Option<usize> {
        let c = self.view.caret().filter(|c| c.key == key)?;
        let Kind::Table(t) = self.doc.node(NodeId(key))?.kind() else {
            return None;
        };
        let cols = t.cols().max(1);
        table_cell_of(t, c.byte).map(|(k, _, _)| k / cols)
    }

    fn take_selection(&mut self) {
        // In a table: the caret's cell, the range kept inside it.
        let in_table = match self.view.target() {
            Some(Target::Caret(p)) => self.table_sel(p, p),
            Some(Target::Range { start, end }) => self.table_sel(start, end),
            _ => None,
        };
        if let Some(ts) = in_table {
            if self.doc.table_selection() != Some(ts) {
                self.doc.set_table_selection(Some(ts));
            }
            // A range stays in one cell: the view shows it kept there.
            if let Some(Target::Range { .. }) = self.view.target() {
                let shown = self.view.selection_text().unwrap_or_default();
                if shown.contains([edit::rows::TABLE_SEP as char, '\n']) {
                    self.show_selection();
                }
            }
            return;
        }
        if self.doc.table_selection().is_some() {
            self.doc.set_table_selection(None);
        }
        let sel = match self.view.target() {
            Some(Target::Caret(p)) => Some(Selection::caret(pos(p))),
            Some(Target::Range { start, end }) => Some(Selection {
                anchor: pos(start),
                head: pos(end),
            }),
            Some(Target::Block(_)) | None => None,
        };
        // The same selection keeps the document's side of a code edge,
        // which setting it again would reset (M1 trial, 2026-11-13).
        if self.doc.selection() != sel {
            self.doc.set_selection(sel);
        }
    }
}

impl App {
    /// The WYSIWYG surface is what the reader area shows.
    pub(super) fn rich_shown(&self) -> bool {
        self.rich.doc.as_ref().is_some_and(|rd| {
            self.file.as_deref() == Some(rd.path.as_path()) && self.reader_shows_document()
        })
    }

    /// A caret or block selection exists and no layer has the keys: the
    /// surface owns the keyboard.
    pub(super) fn rich_editing(&self) -> bool {
        self.rich_shown()
            && !self.key_context_base().layer_owns_keys()
            && self.rich.doc.as_ref().is_some_and(|rd| rd.view.editing())
    }

    pub(super) fn rich_reading(&self) -> bool {
        self.rich_shown() && self.rich.doc.as_ref().is_some_and(|rd| !rd.view.editing())
    }

    pub(super) fn rich_selection_or_caret(&self) -> bool {
        self.rich_shown()
            && self
                .rich
                .doc
                .as_ref()
                .is_some_and(|rd| rd.view.editing() || rd.doc.selection().is_some())
    }

    fn rich_style(&self) -> SurfaceStyle {
        SurfaceStyle::of(&self.palette, &self.typography)
    }

    fn rich_column(&self) -> Padding {
        Padding {
            top: self.body_top_pad(),
            right: 32.0,
            bottom: BODY_BOTTOM_PAD,
            left: 32.0,
        }
    }

    /// Called by `load_ast_from_source` after a whole-document parse of a
    /// Markdown file, with the parser's block offsets. Makes or reloads the
    /// document, keys `ast` by node ids, and fixes `block_lines` and the
    /// outline for frontmatter (spec 4.3).
    pub(super) fn rich_after_parse(&mut self, offsets: &[u32]) {
        // The document takes the source view's text when that view ends.
        if self.editor.is_some() {
            self.rich.source_stale = true;
            return;
        }
        let from_source = std::mem::take(&mut self.rich.source_stale);
        let Some(path) = self.file.clone().filter(|_| {
            self.view_only.is_none() && !is_tex_path(self.file.as_deref()) && !self.is_data_doc
        }) else {
            self.rich.doc = None;
            self.rich_dismiss_popups();
            return;
        };
        let style = self.rich_style();
        let style_key = format!("{style:?}");
        let same = self.rich.doc.as_ref().is_some_and(|rd| rd.path == path);
        let mut fresh_rows = true;
        if same {
            let rd = self.rich.doc.as_mut().unwrap();
            let rows_stale = std::mem::take(&mut rd.rows_stale);
            if from_source {
                // Our own edits: ⌘Z takes them back.
                fresh_rows = rd.doc.take_source(&self.source).is_some() || rows_stale;
                rd.code_hl.borrow_mut().clear();
            } else if rd.doc.markdown() != self.source {
                // Watcher reload, "Load the version on disk": matched nodes
                // keep their ids; the history starts over.
                rd.doc.reload(&self.source);
                rd.disk = None;
                // The file holds another text now: an old write of ours
                // is no longer ours to recognise (review r2 a).
                self.rich.last_written = None;
                // The file changed under the editor: its draft goes.
                self.rich.src = None;
                self.rich_dismiss_popups();
            } else {
                fresh_rows = false;
            }
        } else {
            // Another document: an editor of the old one goes with it.
            self.rich.src = None;
            self.rich.last_written = None;
            self.rich_dismiss_popups();
            let doc = Document::parse(&self.source, Arc::new(Markdown));
            let view = View::new(Vec::new(), style)
                .with_column(self.reading_max_width(), self.rich_column());
            self.rich.doc = Some(RichDoc {
                path,
                doc,
                view,
                epoch: EPOCH.fetch_add(1, Ordering::Relaxed),
                groups: Vec::new(),
                rel: Vec::new(),
                embeds: HashMap::new(),
                generation: 0,
                unsettled: false,
                folded: HashSet::new(),
                style_key,
                hl_key: None,
                disk: None,
                lines: Default::default(),
                lines_len: usize::MAX,
                link: None,
                code_hl: Default::default(),
                table_rows: None,
                parked: None,
                rows_stale: false,
            });
        }
        let rd = self.rich.doc.as_mut().unwrap();
        // A reload or file switch moves the text the link field pointed at;
        // an in-place reparse of unchanged text (autosave / ⌘S) keeps it open.
        if fresh_rows {
            rd.link = None;
        }
        // Align the reader's parse with the document's blocks by offset.
        // `offsets` from `parser::parse` already include YAML frontmatter bytes.
        let node_offsets = rd.doc.offsets();
        let blocks = rd.doc.top_level_blocks();
        let starts: Vec<usize> = blocks.iter().map(|r| node_offsets[r.start]).collect();
        let mut counts = vec![0usize; blocks.len()];
        let mut rel = Vec::with_capacity(offsets.len());
        let mut abs = Vec::with_capacity(offsets.len());
        for (k, &o) in offsets.iter().enumerate() {
            let at = o as usize;
            let b = starts.partition_point(|&s| s <= at).saturating_sub(1);
            counts[b] += 1;
            rel.push(at.saturating_sub(starts[b]));
            abs.push(at as u32);
            let _ = k;
        }
        let mut k = 0;
        for (b, r) in blocks.iter().enumerate() {
            let first = rd.doc.nodes()[r.start].id();
            for j in 0..counts[b] {
                self.ast[k].0 = block_id(rd.epoch, first, j);
                k += 1;
            }
        }
        rd.groups = blocks
            .iter()
            .zip(&counts)
            .map(|(r, &entries)| Group {
                first: rd.doc.nodes()[r.start].id(),
                start: r.start,
                nodes: r.len(),
                entries,
            })
            .collect();
        rd.rel = rel;
        rd.rebuild_embeds(&self.ast);
        rd.unsettled = false;
        // Lines and outline from absolute offsets: right with frontmatter.
        let table = crate::ipc::lines::build_byte_to_line(&self.source);
        self.block_lines = abs
            .iter()
            .map(|&b| table.line_for_byte(b as usize))
            .collect();
        self.outline_sections =
            crate::ipc::sections::list_sections_from_ast(&self.ast, &abs, &table);
        rd.lines = table;
        rd.lines_len = self.source.len();
        let n = rd.view.row_count();
        if fresh_rows || n == 0 {
            let want = rd.visible(&self.ast, &self.folded);
            let specs: Vec<RowSpec> = want.iter().map(|&i| rd.spec(i, &self.ast)).collect();
            rd.view.splice(0..n, specs);
            rd.folded = self.folded.clone();
            rd.view
                .set_folded_rows(rd.folded_row_keys(&self.ast, &self.folded));
            rd.show_selection();
        }
        rd.hl_key = None;
    }

    /// The reader area while the surface is shown.
    pub(super) fn rich_body(
        &self,
        hl: &Highlight,
        recently_scrolled: bool,
    ) -> Option<Element<'_, Message>> {
        if !self.rich_shown() {
            return None;
        }
        let rd = self.rich.doc.as_ref()?;
        rd.view
            .set_column(self.reading_max_width(), self.rich_column());
        let pal = self.palette;
        let mut surface = edit::Surface::new(&rd.view, Message::Rich)
            .scroll_bar_at_rest_hidden(recently_scrolled);
        for key in rd.view.band() {
            let Some(embed) = rd.embeds.get(&key) else {
                surface = surface.embed(key, Space::new().height(0));
                continue;
            };
            let mut slice = match embed {
                EmbedAst::Top(start, count) => &self.ast[*start..*start + *count],
                EmbedAst::Inner(_, _, blocks) => blocks.as_slice(),
            };
            let src = self.rich.src.as_ref().filter(|s| s.node.get() == key);
            if let Some(s) = src {
                slice = self.rich_src_preview(s).unwrap_or(slice);
            }
            let local = embed_highlight(&self.ast, embed, hl);
            let el = crate::render::render(
                slice,
                &pal,
                &self.typography,
                &local,
                None,
                &self.image_cache,
                self.file.as_deref(),
                &self.folded,
                None,
                &self.diagram_cache,
                self.diagram_theme_id,
                true,
                (0, 0),
                recently_scrolled,
                crate::render::ReadingWidth::Fill,
                self.copy_flash.map(|(_, key)| key),
                Some(&self.broken_links),
            );
            let el = match src {
                Some(s) => {
                    let label = match rd.doc.node(s.node).map(|n| n.kind()) {
                        Some(Kind::Diagram { kind, .. }) => match kind {
                            doc::DiagramKind::Math => "LaTeX",
                            doc::DiagramKind::Mermaid => "Mermaid",
                            doc::DiagramKind::Dot => "DOT",
                        },
                        _ => "Markdown",
                    };
                    src_editor(el, s, label, &pal, &self.typography)
                }
                None => el,
            };
            // A click on a drawn diagram edits this row's block: equal
            // diagrams share a hash, so the row says which one.
            let el = el.map(move |m| match m {
                Message::DiagramZoom(_) => Message::RichSrcOpen(key),
                m => m,
            });
            surface = surface.embed(key, el);
        }
        if let Some(link) = &rd.link {
            if let edit::Target::Range { start, end } = link.target {
                surface = surface.pinned_selection(start, end);
            }
        }
        // The gate arms a two-finger swipe (macOS), as on the reader.
        let gate = view::Gate::Reader {
            swipe: self.reader_swipe_probe(),
        };
        let mut surface: Element<'_, Message> = view::WheelGate::new(
            container(surface).width(Length::Fill).height(Length::Fill),
            gate,
        )
        .into();
        if let Some(link) = &rd.link {
            surface = iced::widget::stack![surface, link_field(link, pal)].into();
        } else if let Some(menu) = &self.rich.lang {
            let height = rd.view.size().height;
            surface = iced::widget::stack![surface, lang_menu_overlay(menu, height, pal)].into();
        } else if let Some(slash) = &self.rich.slash {
            surface = iced::widget::stack![surface, slash_menu_overlay(slash, pal)].into();
        } else if let Some(sel_bar) = &self.rich.sel_bar {
            surface = iced::widget::stack![surface, selection_toolbar_overlay(sel_bar, pal)].into();
        }
        // The action bar (Copy + Language) of the code block with the caret.
        if self.rich.lang.is_none() && rd.link.is_none() {
            if let Some((node, bx)) = self.rich_caret_code() {
                let info = match rd.doc.node(node).map(|n| n.kind()) {
                    Some(Kind::Code { lang, .. }) => lang.as_str(),
                    _ => "",
                };
                let copied = self
                    .copy_flash
                    .is_some_and(|(_, key)| key == node.get() as usize);
                surface = iced::widget::stack![
                    surface,
                    code_action_bar(lang_label(info), copied, bx, rd.view.size().height, pal)
                ]
                .into();
            }
        }
        if let Some(card) = self.before_card() {
            surface = iced::widget::stack![surface, card].into();
        }
        if rd.disk.is_none() {
            return Some(surface);
        }
        let bar = container(
            irow![
                text("This file changed on disk. You have unsaved edits.")
                    .size(13)
                    .color(pal.fg),
                Space::new().width(Length::Fill),
                primary_button("Keep mine", pal).on_press(Message::RichKeepMine),
                primary_button("Load the version on disk", pal).on_press(Message::RichLoadDisk),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
        )
        .padding(Padding::from([8, 16]))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(pal.selection.into()),
            ..Default::default()
        });
        Some(iced::widget::column![bar, surface].into())
    }

    /// Messages the WYSIWYG document handles. `None`: not handled here.
    pub(super) fn rich_dispatch(&mut self, msg: &Message) -> Option<Task<Message>> {
        match msg {
            Message::Rich(action) => Some(self.rich_action(action.clone())),
            Message::RichLinkInput(url) => {
                if let Some(link) = self.rich.doc.as_mut().and_then(|rd| rd.link.as_mut()) {
                    link.url = url.clone();
                }
                Some(Task::none())
            }
            Message::RichLinkSubmit => Some(self.rich_submit_link()),
            Message::RichLinkOpen => {
                let url = self.rich_close_link().map(|l| l.url.trim().to_string());
                if let Some(url) = url.filter(|u| !u.is_empty()) {
                    self.rich_settle_now();
                    Some(Task::done(Message::OpenLink(url)))
                } else {
                    Some(Task::none())
                }
            }
            Message::RichLinkRemove => {
                let Some(link) = self.rich_close_link() else {
                    return Some(Task::none());
                };
                let edit = if link.formula {
                    Edit::SetFormula(String::new())
                } else {
                    Edit::SetLink(None)
                };
                Some(self.rich_edit(edit, link.target))
            }
            Message::RichCodeCopy => {
                let Some((node, _)) = self.rich_caret_code() else {
                    return Some(Task::none());
                };
                let code = self
                    .rich
                    .doc
                    .as_ref()
                    .and_then(|rd| match rd.doc.node(node)?.kind() {
                        Kind::Code { text, .. } => Some(text.clone()),
                        _ => None,
                    });
                let Some(source) = code else {
                    return Some(Task::none());
                };
                Some(Task::done(Message::CopyBlockSource(
                    source,
                    node.get() as usize,
                )))
            }
            Message::RichLangOpen => Some(self.rich_open_lang()),
            Message::RichSrcAction(a) => Some(self.rich_src_action(a.clone())),
            Message::RichSrcFlush(g) => {
                if self.rich.src.as_ref().is_some_and(|s| s.gen == *g) {
                    return Some(self.rich_src_apply());
                }
                Some(Task::none())
            }
            Message::RichSrcClose => Some(self.rich_close_src()),
            Message::RichSrcOpen(key) => {
                let node = NodeId(*key);
                if self.rich.src.as_ref().is_some_and(|s| s.node == node) {
                    return Some(Task::none());
                }
                Some(self.rich_open_src(node))
            }
            // Files dropped on the surface: images and files rmdv cannot
            // show go into the document, the others open.
            Message::FileDropped(path) if self.rich_shown() => {
                Some(self.rich_file_dropped(path.clone()))
            }
            Message::RichDropGathered => Some(self.rich_drop_gathered()),
            Message::RichContextInsert(kind) => {
                let target = self.rich_menu_target();
                Some(self.rich_pick_files(*kind, target))
            }
            // Edit › Insert: no menu opened on the document, so at the
            // selection.
            Message::RichMenuInsert(kind) => {
                self.rich.pending_menu = None;
                Some(self.update(Message::RichContextInsert(*kind)))
            }
            Message::RichFilesPicked(add, files) => {
                Some(self.rich_files_picked((**add).clone(), files.clone()))
            }
            Message::RichFilesPlaced(Ok(add)) => Some(self.rich_files_placed((**add).clone())),
            Message::RichFilesPlaced(Err(e)) => {
                Some(self.show_error_toast(format!("Could not copy the files: {e}")))
            }
            Message::RichSrcUndo(redo) => Some(self.rich_src_undo(*redo)),
            // A click on a drawn diagram edits its source (decision row
            // 114) instead of zooming.
            Message::DiagramZoom(hash) if self.rich_shown() => {
                let node = self.rich_diagram_node(*hash)?;
                Some(self.rich_open_src(node))
            }
            // Seen, not taken: the preview follows the renders that worked.
            Message::DiagramRendered { hash, result, .. } => {
                self.rich_src_rendered(*hash, result.as_ref().err().cloned());
                None
            }
            Message::RichLangInput(q) => {
                if let Some(m) = self.rich.lang.as_mut() {
                    m.query = q.clone();
                    m.selected = 0;
                }
                Some(Task::none())
            }
            Message::RichLangMove(d) => {
                if let Some(m) = self.rich.lang.as_mut() {
                    let n = lang_items(&m.query).len() as i64;
                    if n > 0 {
                        m.selected = (m.selected as i64 + *d as i64).rem_euclid(n) as usize;
                    }
                }
                Some(Task::none())
            }
            Message::RichLangHover(k) => {
                if let Some(m) = self.rich.lang.as_mut() {
                    m.selected = *k;
                }
                Some(Task::none())
            }
            Message::RichLangPick(k) => Some(self.rich_pick_lang(*k)),
            Message::RichLangSubmit => {
                let k = self.rich.lang.as_ref().map_or(0, |m| m.selected);
                Some(self.rich_pick_lang(k))
            }
            Message::RichLangCancel => {
                if let (Some(m), Some(rd)) = (self.rich.lang.take(), self.rich.doc.as_ref()) {
                    rd.view.set_caret(Some(m.caret));
                }
                Some(Task::none())
            }
            Message::RichLinkCancel => {
                self.rich_close_link();
                Some(Task::none())
            }
            Message::RichSettle(generation) => {
                if self
                    .rich
                    .doc
                    .as_ref()
                    .is_some_and(|rd| rd.unsettled && rd.generation == *generation)
                {
                    self.rich_settle();
                }
                Some(Task::none())
            }
            Message::RichEnter => Some(self.rich_enter()),
            Message::RichKeepMine => {
                // The disk holds their version now: mine is unsaved against
                // it, and autosave may replace it (M5).
                if let Some(theirs) = self.rich.doc.as_mut().and_then(|rd| rd.disk.take()) {
                    self.saved_source = theirs;
                    self.rich.last_written = None;
                }
                // Mine is the version to keep: autosave writes it (M5).
                Some(self.rich_schedule_autosave())
            }
            Message::RichAutosave(generation) => Some(self.rich_autosave_fired(*generation)),
            Message::RichLoadDisk => {
                let text = self.rich.doc.as_mut().and_then(|rd| rd.disk.take())?;
                let path = self.file.clone()?;
                self.dirty = false;
                Some(self.apply_loaded_file(path, text))
            }
            Message::RichDiskLoaded(Ok((path, text))) => {
                let Some(rd) = self.rich.doc.as_mut() else {
                    return Some(Task::none());
                };
                if self.file.as_ref() != Some(path) {
                    return Some(Task::none());
                }
                // Our own write, or the text we hold: nothing to decide.
                if *text == self.saved_source
                    || *text == rd.doc.markdown()
                    || self.rich.last_written.as_deref() == Some(text.as_str())
                {
                    crate::encoding::accept(path, text);
                    return Some(Task::none());
                }
                if !self.dirty {
                    return Some(self.apply_loaded_file(path.clone(), text.clone()));
                }
                rd.disk = Some(text.clone());
                Some(Task::none())
            }
            Message::RichDiskLoaded(Err(_)) => Some(Task::none()),
            Message::RichDiskRead(read, result) => {
                // A write of ours or a newer read came after: stale.
                if *read != self.rich.disk_reads {
                    return Some(Task::none());
                }
                Some(self.update(Message::RichDiskLoaded(result.clone())))
            }
            Message::ScrollToTop | Message::ScrollToBottom if self.rich_shown() => {
                let top = matches!(msg, Message::ScrollToTop);
                self.smooth_scroll.stop();
                crate::native_swipe::cut_momentum();
                Some(self.rich_scroll(|_| if top { 0.0 } else { f32::MAX }))
            }
            Message::RichCopyAsMarkdown => Some(self.rich_copy_as_markdown()),
            Message::RichBlockOp(op) => Some(self.rich_block_op(*op)),
            Message::RichContextCopy => Some(self.rich_context_copy()),
            Message::RichContextCut => Some(self.rich_context_cut()),
            // Edit › Paste: no menu opened on the document, so at the
            // selection.
            Message::RichMenuPaste => {
                self.rich.pending_menu = None;
                Some(self.update(Message::RichContextPaste))
            }
            Message::RichContextPaste => {
                let menu = self.rich.pending_menu.clone();
                let target = self.rich_menu_target();
                if let Some(task) = self.rich_paste_files(target) {
                    return Some(task);
                }
                self.rich.pending_menu = menu;
                let place = self.rich_paste_place();
                Some(
                    iced::clipboard::read()
                        .map(move |t| Message::RichPasteText(place.clone(), t.unwrap_or_default())),
                )
            }
            Message::RichPasteText(place, text) => {
                Some(self.rich_paste_from_menu(place, text.clone()))
            }
            Message::RichContextSelectAll => Some(self.rich_context_select_all()),
            Message::RichSlashSelect(kind) => {
                self.rich.slash = None;
                Some(self.rich_apply_slash(*kind))
            }
            Message::RichSlashHover(idx) => {
                if let Some(sm) = self.rich.slash.as_mut() {
                    let count = sm.filtered().len();
                    if *idx < count {
                        sm.selected = *idx;
                    }
                }
                Some(Task::none())
            }
            Message::RichSelectionToolbarShow(gen) => {
                if *gen == self.rich.sel_bar_gen {
                    self.rich_open_sel_toolbar_now();
                }
                Some(Task::none())
            }
            Message::RichSelectionOp(op) => Some(self.rich_selection_op(*op)),
            _ => None,
        }
    }

    pub(super) fn rich_dismiss_popups(&mut self) {
        self.rich.slash = None;
        self.rich.lang = None;
        self.rich.sel_bar = None;
        self.rich.sel_bar_gen = self.rich.sel_bar_gen.wrapping_add(1);
    }

    pub(super) fn rich_clear_pending_menu(&mut self) {
        self.rich.pending_menu = None;
    }

    fn rich_open_sel_toolbar_now(&mut self) {
        let Some(rd) = self.rich.doc.as_ref() else {
            self.rich.sel_bar = None;
            return;
        };
        if rd.link.is_some()
            || self.rich.slash.is_some()
            || self.context_menu.is_some()
            || self.overlay != Overlay::None
            || !rd.view.editing()
        {
            self.rich.sel_bar = None;
            return;
        }
        let has_range = matches!(rd.view.target(), Some(Target::Range { .. }))
            && rd.view.selection_text().is_some_and(|s| !s.is_empty());
        if !has_range {
            self.rich.sel_bar = None;
            return;
        }
        let Some(anchor) = rd.view.selection_rect() else {
            self.rich.sel_bar = None;
            return;
        };
        let inline_enabled = !rd.view.selection_crosses_embed();
        let (active, block_kind) = match rd.view.target() {
            Some(Target::Range { start, end }) => (
                if inline_enabled {
                    selection_active_marks(&rd.doc, start, end)
                } else {
                    ActiveMarks::default()
                },
                selection_block_kind(&rd.doc, start, end),
            ),
            _ => (ActiveMarks::default(), None),
        };
        self.rich.sel_bar = Some(SelectionToolbar {
            anchor,
            inline_enabled,
            turn_into_open: false,
            active,
            block_kind,
        });
    }

    fn rich_selection_op(&mut self, op: RichSelectionOp) -> Task<Message> {
        let Some(rd) = self.rich.doc.as_ref() else {
            self.rich.sel_bar = None;
            return Task::none();
        };
        let inline_allowed = !rd.view.selection_crosses_embed();
        let Some(target) = rd.view.target() else {
            self.rich.sel_bar = None;
            return Task::none();
        };
        match op {
            RichSelectionOp::Bold => {
                if !inline_allowed {
                    return Task::none();
                }
                let t = self.rich_edit(Edit::ToggleMark(edit::Mark::Bold), target);
                self.rich_open_sel_toolbar_now();
                t
            }
            RichSelectionOp::Italic => {
                if !inline_allowed {
                    return Task::none();
                }
                let t = self.rich_edit(Edit::ToggleMark(edit::Mark::Italic), target);
                self.rich_open_sel_toolbar_now();
                t
            }
            RichSelectionOp::Strike => {
                if !inline_allowed {
                    return Task::none();
                }
                let t = self.rich_edit(Edit::ToggleMark(edit::Mark::Strike), target);
                self.rich_open_sel_toolbar_now();
                t
            }
            RichSelectionOp::Code => {
                if !inline_allowed {
                    return Task::none();
                }
                let t = self.rich_edit(Edit::ToggleMark(edit::Mark::Code), target);
                self.rich_open_sel_toolbar_now();
                t
            }
            RichSelectionOp::Link => {
                if !inline_allowed {
                    return Task::none();
                }
                self.rich.sel_bar = None;
                self.rich.sel_bar_gen = self.rich.sel_bar_gen.wrapping_add(1);
                let url = rd.view.apply(Action::EditLink).and_then(|req| match req {
                    Request::EditLink { url, .. } => url,
                    _ => None,
                });
                self.rich_open_link(target, url)
            }
            RichSelectionOp::ToggleTurnInto => {
                if let Some(sb) = self.rich.sel_bar.as_mut() {
                    sb.turn_into_open = !sb.turn_into_open;
                }
                Task::none()
            }
            RichSelectionOp::TurnInto(kind) => {
                self.rich.sel_bar = None;
                self.rich.sel_bar_gen = self.rich.sel_bar_gen.wrapping_add(1);
                self.rich_edit(Edit::Convert(kind), target)
            }
        }
    }

    pub(super) fn rich_capture_palette_markdown(&mut self) {
        self.rich_dismiss_popups();
        self.rich.pending_menu = None;
        let md = self.rich.doc.as_mut().map(|rd| {
            if matches!(
                rd.view.target(),
                Some(Target::Range { .. } | Target::Caret(_))
            ) {
                rd.take_selection();
            }
            rd.doc
                .copy_fragment()
                .or_else(|| {
                    rd.doc
                        .selection()
                        .and_then(|s| rd.doc.copy_unit_fragment(s.head.node))
                })
                .map(|f| f.to_markdown())
                .unwrap_or_else(|| rd.doc.markdown())
        });
        self.rich.pending_markdown = md.or_else(|| Some(self.source.clone()));
    }

    fn rich_copy_as_markdown(&mut self) -> Task<Message> {
        let md = self
            .rich
            .pending_menu
            .take()
            .and_then(|m| m.fragment.map(|f| f.to_markdown()))
            .or_else(|| self.rich.pending_markdown.take())
            .or_else(|| {
                self.rich.doc.as_ref().map(|rd| {
                    rd.doc
                        .copy_fragment()
                        .or_else(|| {
                            rd.doc
                                .selection()
                                .and_then(|s| rd.doc.copy_unit_fragment(s.head.node))
                        })
                        .map(|f| f.to_markdown())
                        .unwrap_or_else(|| rd.doc.markdown())
                })
            })
            .unwrap_or_else(|| self.source.clone());
        if self.overlay != Overlay::None {
            self.overlay = Overlay::None;
        }
        iced::clipboard::write(md)
    }

    /// Multi-row selection in a table (Min, 2026-12-13): ⇧↑/⇧↓ in a cell
    /// selects whole rows, ⇧-click on a row grip extends them, and ⌫, ⌦ or
    /// ⌘X deletes them in one step. Other actions drop the row selection.
    fn rich_table_rows_action(&mut self, action: &Action) -> Option<Task<Message>> {
        let rd = self.rich.doc.as_mut()?;
        match action {
            Action::TableRowGripShift { key, row } => {
                let id = NodeId(*key);
                let anchor = match rd.selected_table_rows() {
                    Some((n, _, _)) if n == id => rd.table_rows.map_or(*row, |(_, a, _)| a),
                    _ => rd.caret_table_row(*key).unwrap_or(*row),
                };
                rd.select_table_rows(id, anchor, *row);
                Some(Task::none())
            }
            Action::Move {
                motion: motion @ (edit::Motion::Up | edit::Motion::Down),
                select: true,
            } => {
                let key = rd.view.caret()?.key;
                let id = NodeId(key);
                let count = match rd.doc.node(id)?.kind() {
                    Kind::Table(t) => t.row_count(),
                    _ => return None,
                };
                let (anchor, head) = match (rd.selected_table_rows(), rd.table_rows) {
                    (Some((n, _, _)), Some((_, a, h))) if n == id => (a, h),
                    _ => {
                        let r = rd.caret_table_row(key)?;
                        (r, r)
                    }
                };
                let head = match motion {
                    edit::Motion::Up => head.saturating_sub(1),
                    _ => (head + 1).min(count.saturating_sub(1)),
                };
                rd.select_table_rows(id, anchor, head);
                Some(Task::none())
            }
            Action::Edit(
                Edit::Backspace
                | Edit::Delete
                | Edit::DeleteWordBack
                | Edit::DeleteWordForward
                | Edit::DeleteLineBack
                | Edit::DeleteLineForward
                | Edit::Cut,
            ) => {
                let (id, lo, hi) = rd.selected_table_rows()?;
                rd.table_rows = None;
                let change = rd.doc.delete_rows(id, lo, hi);
                Some(match change {
                    Some(c) => self.rich_apply_change(c),
                    None => Task::none(),
                })
            }
            Action::Copy
            | Action::RightPress { .. }
            | Action::KeyMenu
            | Action::Release
            | Action::HoverLink(_)
            | Action::Scroll(_)
            | Action::ScrollTo(_)
            | Action::ScrollTable { .. } => None,
            _ => {
                rd.table_rows = None;
                None
            }
        }
    }

    fn rich_open_table_grip_menu(&mut self, key: RowKey, grip: edit::TableGrip) -> Task<Message> {
        self.rich_dismiss_popups();
        // A row grip selects its row, unless it is in the rows already
        // selected: ⌫ then deletes them (Min, 2026-12-13).
        if let (edit::TableGrip::Row(row), Some(rd)) = (grip, self.rich.doc.as_mut()) {
            let inside = rd
                .selected_table_rows()
                .is_some_and(|(n, lo, hi)| n == NodeId(key) && (lo..=hi).contains(&row));
            if !inside {
                rd.select_table_rows(NodeId(key), row, row);
            }
        }
        let Some(rd) = self.rich.doc.as_ref() else {
            return Task::none();
        };
        let Some(r) = rd.view.row_table_grip_rect(key, grip) else {
            return Task::none();
        };
        let col_align = match grip {
            edit::TableGrip::Col(col) => rd
                .doc
                .node(NodeId(key))
                .and_then(|n| n.table())
                .and_then(|t| t.align.get(col).copied()),
            edit::TableGrip::Row(_) => None,
        };
        let o = rd.view.surface_origin();
        let menu_at = iced::Point::new(o.x + r.x, o.y + r.y + r.height + 4.0);
        let mut entries = Vec::new();
        match grip {
            edit::TableGrip::Row(row) => {
                let at = (row, 0);
                let rows = self
                    .rich
                    .doc
                    .as_ref()
                    .and_then(|rd| rd.selected_table_rows())
                    .filter(|&(n, lo, hi)| n == NodeId(key) && lo < hi && (lo..=hi).contains(&row));
                let item = |op: TableOp, hint: Option<&'static str>| {
                    context_menu::MenuEntry::item(
                        op.label(),
                        Message::RichBlockOp(RichBlockOp::Table(key, at, op)),
                    )
                    .shortcut(hint)
                };
                entries.push(item(TableOp::RowAbove, None));
                entries.push(item(TableOp::RowBelow, None));
                entries.push(item(TableOp::DuplicateRow, Some("⌘D")));
                entries.push(item(TableOp::ClearRow, None));
                entries.push(context_menu::MenuEntry::Separator);
                match rows {
                    Some((_, lo, hi)) => entries.push(
                        context_menu::MenuEntry::item(
                            format!("Delete {} rows", hi - lo + 1),
                            Message::RichBlockOp(RichBlockOp::DeleteRows(key, lo, hi)),
                        )
                        .shortcut(Some("⌫")),
                    ),
                    None => entries.push(item(TableOp::DeleteRow, Some("⌫"))),
                }
            }
            edit::TableGrip::Col(col) => {
                let at = (0, col);
                let item = |op: TableOp| {
                    context_menu::MenuEntry::item(
                        op.label(),
                        Message::RichBlockOp(RichBlockOp::Table(key, at, op)),
                    )
                };
                let align_item = |op: TableOp, active: bool| {
                    let label = if active {
                        format!("✓ {}", op.label())
                    } else {
                        op.label().to_string()
                    };
                    context_menu::MenuEntry::item(
                        label,
                        Message::RichBlockOp(RichBlockOp::Table(key, at, op)),
                    )
                };
                entries.push(item(TableOp::ColumnLeft));
                entries.push(item(TableOp::ColumnRight));
                entries.push(item(TableOp::DuplicateColumn));
                entries.push(item(TableOp::ClearColumn));
                entries.push(context_menu::MenuEntry::Separator);
                entries.push(align_item(
                    TableOp::AlignLeft,
                    matches!(col_align, Some(doc::Alignment::Left)),
                ));
                entries.push(align_item(
                    TableOp::AlignCenter,
                    matches!(col_align, Some(doc::Alignment::Center)),
                ));
                entries.push(align_item(
                    TableOp::AlignRight,
                    matches!(col_align, Some(doc::Alignment::Right)),
                ));
                entries.push(context_menu::MenuEntry::Separator);
                entries.push(item(TableOp::CopyTsv));
                entries.push(item(TableOp::DeleteColumn));
            }
        }
        self.open_context_menu_at(menu_at, entries, None);
        Task::none()
    }

    fn rich_open_block_menu(&mut self, key: RowKey) -> Task<Message> {
        self.rich_dismiss_popups();
        let Some(rd) = self.rich.doc.as_ref() else {
            return Task::none();
        };
        let at = rd
            .view
            .row_handle_rect(key)
            .map(|r| {
                let o = rd.view.surface_origin();
                iced::Point::new(o.x + r.x + r.width + 4.0, o.y + r.y)
            })
            .unwrap_or_else(|| self.right_press_at.unwrap_or(iced::Point::ORIGIN));
        let fragment = rd.doc.copy_unit_fragment(NodeId(key));
        self.rich.pending_menu = Some(RichPendingMenu {
            fragment,
            plain: None,
            target: Some(Target::Block(key)),
            caret: Some(Pos {
                node: NodeId(key),
                byte: 0,
            }),
        });
        let turn_into: Vec<context_menu::MenuEntry> = edit::BlockKind::CONVERTIBLE
            .iter()
            .map(|&k| {
                context_menu::MenuEntry::item(
                    k.label(),
                    Message::RichBlockOp(RichBlockOp::Convert(key, k)),
                )
            })
            .collect();
        let entries = vec![
            context_menu::MenuEntry::submenu("Turn into", turn_into),
            context_menu::MenuEntry::Separator,
            context_menu::MenuEntry::item(
                "Duplicate",
                Message::RichBlockOp(RichBlockOp::Duplicate(key)),
            ),
            context_menu::MenuEntry::item(
                "Copy as Markdown",
                Message::RichBlockOp(RichBlockOp::CopyMarkdown(key)),
            ),
            context_menu::MenuEntry::Separator,
            context_menu::MenuEntry::item("Delete", Message::RichBlockOp(RichBlockOp::Delete(key))),
        ];
        self.open_context_menu_at(at, entries, None);
        Task::none()
    }

    fn rich_open_context_menu(&mut self, row_key: Option<RowKey>) -> Task<Message> {
        self.rich_dismiss_popups();
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let rows = rd
            .selected_table_rows()
            .filter(|&(n, lo, hi)| row_key == Some(n.get()) && lo < hi);
        if matches!(
            rd.view.target(),
            Some(Target::Range { .. } | Target::Caret(_))
        ) {
            rd.take_selection();
        }
        let plain = rd.view.selection_text().filter(|s| !s.is_empty());
        let target = rd.view.target();
        let fragment = rd.doc.copy_fragment().or_else(|| {
            row_key
                .or_else(|| rd.view.caret().map(|c| c.key))
                .and_then(|k| rd.doc.copy_unit_fragment(NodeId(k)))
        });
        let caret = rd.view.caret().map(pos).or_else(|| {
            row_key.map(|k| Pos {
                node: NodeId(k),
                byte: 0,
            })
        });
        let has_sel = plain.is_some();
        // Table commands only for a press on the table (review r2 #4): the
        // press moved the caret to the cell under it.
        let table = rd
            .doc
            .table_selection()
            .filter(|ts| row_key == Some(ts.node.get()));
        self.rich.pending_menu = Some(RichPendingMenu {
            fragment,
            plain,
            target,
            caret,
        });
        let entries = vec![
            context_menu::menu_item("Copy", has_sel.then_some(Message::RichContextCopy))
                .shortcut(Some("⌘C")),
            context_menu::menu_item("Cut", has_sel.then_some(Message::RichContextCut))
                .shortcut(Some("⌘X")),
            context_menu::MenuEntry::item("Copy as Markdown", Message::RichCopyAsMarkdown),
            context_menu::MenuEntry::item("Paste", Message::RichContextPaste).shortcut(Some("⌘V")),
            context_menu::MenuEntry::Separator,
            context_menu::MenuEntry::item("Select All", Message::RichContextSelectAll)
                .shortcut(Some("⌘A")),
            context_menu::MenuEntry::Separator,
            context_menu::MenuEntry::item(
                "Insert Image…",
                Message::RichContextInsert(InsertKind::Image),
            ),
            context_menu::MenuEntry::item(
                "Insert File…",
                Message::RichContextInsert(InsertKind::File),
            ),
        ];
        let mut entries = entries;
        if let Some((n, lo, hi)) = rows {
            entries.push(context_menu::MenuEntry::Separator);
            entries.push(
                context_menu::MenuEntry::item(
                    format!("Delete {} rows", hi - lo + 1),
                    Message::RichBlockOp(RichBlockOp::DeleteRows(n.get(), lo, hi)),
                )
                .shortcut(Some("⌫")),
            );
        }
        if let Some(ts) = table {
            let at = (ts.cell.row, ts.cell.col);
            for (k, op) in TableOp::ALL.into_iter().enumerate() {
                if k == 0 || op == TableOp::DeleteRow {
                    entries.push(context_menu::MenuEntry::Separator);
                }
                entries.push(context_menu::MenuEntry::item(
                    op.label(),
                    Message::RichBlockOp(RichBlockOp::Table(ts.node.get(), at, op)),
                ));
            }
        }
        self.open_context_menu(entries, None);
        Task::none()
    }

    fn rich_block_op(&mut self, op: RichBlockOp) -> Task<Message> {
        let menu = self.rich.pending_menu.take();
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        rd.parked = None;
        rd.table_rows = None;
        match op {
            RichBlockOp::CopyMarkdown(key) => {
                let md = menu
                    .filter(|m| m.target == Some(Target::Block(key)))
                    .and_then(|m| m.fragment)
                    .or_else(|| rd.doc.copy_unit_fragment(NodeId(key)))
                    .map(|f| f.to_markdown())
                    .or_else(|| {
                        rd.doc
                            .node(NodeId(key))
                            .map(|n| n.raw().trim_end().to_string())
                    })
                    .unwrap_or_default();
                iced::clipboard::write(md)
            }
            RichBlockOp::Convert(key, kind) => {
                rd.doc.set_selection(Some(Selection::caret(Pos {
                    node: NodeId(key),
                    byte: 0,
                })));
                match to_doc_block_kind(kind).and_then(|k| rd.doc.convert(k)) {
                    Some(change) => self.rich_apply_change(change),
                    None => {
                        rd.show_selection();
                        Task::none()
                    }
                }
            }
            RichBlockOp::Duplicate(key) => {
                rd.doc.set_selection(Some(Selection::caret(Pos {
                    node: NodeId(key),
                    byte: 0,
                })));
                match rd.doc.duplicate_unit() {
                    Some(change) => self.rich_apply_change(change),
                    None => {
                        rd.show_selection();
                        Task::none()
                    }
                }
            }
            RichBlockOp::DeleteRows(key, lo, hi) => {
                rd.table_rows = None;
                match rd.doc.delete_rows(NodeId(key), lo, hi) {
                    Some(change) => self.rich_apply_change(change),
                    None => {
                        rd.show_selection();
                        Task::none()
                    }
                }
            }
            RichBlockOp::Table(key, (row, col), op) => {
                let id = NodeId(key);
                if matches!(op, TableOp::CopyTsv) {
                    if let Some(tsv) = rd.doc.table_to_tsv(id) {
                        let toast = self.show_toast("Copied table as TSV".to_string());
                        return Task::batch([toast, iced::clipboard::write(tsv)]);
                    }
                    return Task::none();
                }
                let change = match op {
                    TableOp::RowAbove => rd.doc.insert_row(id, row),
                    TableOp::RowBelow => rd.doc.insert_row(id, row + 1),
                    TableOp::DuplicateRow => rd.doc.duplicate_row(id, row),
                    TableOp::ClearRow => rd.doc.clear_row(id, row),
                    TableOp::ColumnLeft => rd.doc.insert_col(id, col),
                    TableOp::ColumnRight => rd.doc.insert_col(id, col + 1),
                    TableOp::DuplicateColumn => rd.doc.duplicate_col(id, col),
                    TableOp::ClearColumn => rd.doc.clear_col(id, col),
                    TableOp::AlignLeft => rd.doc.set_col_align(id, col, doc::Alignment::Left),
                    TableOp::AlignCenter => rd.doc.set_col_align(id, col, doc::Alignment::Center),
                    TableOp::AlignRight => rd.doc.set_col_align(id, col, doc::Alignment::Right),
                    TableOp::CopyTsv => None,
                    TableOp::DeleteRow => rd.doc.delete_row(id, row),
                    TableOp::DeleteColumn => rd.doc.delete_col(id, col),
                    TableOp::DeleteTable => rd.doc.delete_table(id),
                };
                let Some(change) = change else {
                    rd.show_selection();
                    return Task::none();
                };
                // The caret: in the new row or column, else where it was.
                let (row, col) = match op {
                    TableOp::RowBelow | TableOp::DuplicateRow => (row + 1, col),
                    TableOp::ColumnRight | TableOp::DuplicateColumn => (row, col + 1),
                    _ => (row, col),
                };
                if let Some(Kind::Table(t)) = rd.doc.node(id).map(|n| n.kind()) {
                    let cell = CellPos {
                        row: row.min(t.row_count().saturating_sub(1)),
                        col: col.min(t.cols().saturating_sub(1)),
                    };
                    rd.doc
                        .set_table_selection(Some(TableSelection::caret(id, cell, 0)));
                }
                self.rich_apply_change(change)
            }
            RichBlockOp::Delete(key) => {
                rd.doc.set_selection(Some(Selection::caret(Pos {
                    node: NodeId(key),
                    byte: 0,
                })));
                match rd.doc.delete_unit() {
                    Some(change) => self.rich_apply_change(change),
                    None => {
                        rd.show_selection();
                        Task::none()
                    }
                }
            }
        }
    }

    fn rich_context_copy(&mut self) -> Task<Message> {
        let Some(menu) = self.rich.pending_menu.take() else {
            return Task::none();
        };
        if let Some(frag) = menu.fragment {
            self.rich.copied_fragment = Some(frag);
        }
        if let (Some(rd), Some(target)) = (self.rich.doc.as_mut(), menu.target) {
            match target {
                Target::Range { start, end } => rd.view.set_selection(start, end),
                Target::Caret(p) => rd.view.set_caret(Some(p)),
                Target::Block(_) => {}
            }
            rd.take_selection();
        }
        menu.plain
            .map(iced::clipboard::write)
            .unwrap_or_else(Task::none)
    }

    fn rich_context_cut(&mut self) -> Task<Message> {
        let Some(menu) = self.rich.pending_menu.take() else {
            return Task::none();
        };
        if let Some(frag) = menu.fragment {
            self.rich.copied_fragment = Some(frag);
        }
        let clip_task = menu
            .plain
            .map(iced::clipboard::write)
            .unwrap_or_else(Task::none);
        let edit_task = match menu.target {
            Some(target) => self.rich_edit(Edit::Cut, target),
            None => Task::none(),
        };
        Task::batch([clip_task, edit_task])
    }

    /// Where a paste asked for now goes. It leaves the menu's place behind.
    pub(super) fn rich_paste_place(&mut self) -> PastePlace {
        let target = self.rich_menu_target();
        PastePlace {
            doc: self.rich.doc.as_ref().map(RichDoc::edits),
            target,
        }
    }

    /// The clipboard's text arrived. It goes where the paste was asked for,
    /// or nowhere: the document may have changed since.
    fn rich_paste_from_menu(&mut self, place: &PastePlace, text: String) -> Task<Message> {
        let now = self.rich.doc.as_ref().map(RichDoc::edits);
        if now != place.doc || self.editor.is_some() {
            return self.show_error_toast("The document changed, so nothing was pasted.".into());
        }
        let target = place.target.clone();
        if text.is_empty() {
            return self.rich_paste_image(target);
        }
        match target {
            Some(t) => self.rich_edit(Edit::Paste(text), t),
            None => Task::none(),
        }
    }

    fn rich_context_select_all(&mut self) -> Task<Message> {
        self.rich.pending_menu = None;
        if let Some(rd) = self.rich.doc.as_mut() {
            let _ = rd.view.apply(Action::SelectAll);
            rd.take_selection();
        }
        Task::none()
    }

    pub(super) fn rich_scroll(&mut self, to: impl Fn(&View) -> f32) -> Task<Message> {
        if let Some(rd) = self.rich.doc.as_ref() {
            let y = to(&rd.view);
            rd.view.scroll_to(y);
        }
        self.rich_scrolled()
    }

    /// The reader scrolled the surface: its scroll bar shows for a while,
    /// and the tab remembers the place.
    fn rich_scrolled(&mut self) -> Task<Message> {
        self.last_scroll_at = Some(std::time::Instant::now());
        self.history.arriving = None;
        Task::batch([self.checkpoint_active_tab(), self.update_outline_spy(false)])
    }

    /// An external change while the document has unsaved edits: read the
    /// file and offer the bar (D9) instead of ignoring it.
    pub(super) fn rich_external_change(&mut self, path: &Path) -> Option<Task<Message>> {
        // The source view, or another view: the bar is not on screen, so the usual
        // path tells the user.
        if !self.rich_shown() {
            return None;
        }
        let rd = self.rich.doc.as_ref()?;
        let canonical = canonicalize_existing_path(path.to_path_buf());
        if canonical != rd.path {
            return None;
        }
        self.rich.disk_reads += 1;
        let read = self.rich.disk_reads;
        Some(Task::perform(load_file(canonical), move |result| {
            Message::RichDiskRead(read, result)
        }))
    }

    /// Enter in the reading state: the caret goes to the start of the first
    /// text row on screen (spec 6.1).
    fn rich_enter(&mut self) -> Task<Message> {
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let top = rd.view.scroll();
        let Some(first) = rd.view.row_at(top) else {
            return Task::none();
        };
        let Some(start) = rd.view.index_of(first) else {
            return Task::none();
        };
        let n = rd.view.row_count();
        let key = (start..n)
            .chain(0..start)
            .filter_map(|i| rd.view.spec(i))
            // Not into a code block: Enter starts editing the prose.
            .find(|s| s.is_text() && !s.is_code())
            .map(|s| s.key);
        if let Some(key) = key {
            rd.view.set_caret(Some(TextPos { key, byte: 0 }));
            rd.take_selection();
        }
        Task::none()
    }

    /// One action from the surface.
    fn rich_action(&mut self, action: Action) -> Task<Message> {
        if self.change_action(&action) {
            return Task::none();
        }
        if let Action::HoverLink(hover) = action {
            const SURFACE_LINK_SOURCE: u64 = u64::MAX;
            return match hover {
                Some((u, at)) => {
                    let u = self.resolved_link(&u);
                    let mut label =
                        link_destination_label(&u, self.file.as_deref(), self.workspace.as_deref());
                    if self.broken_links.contains(&u) {
                        label = format!("Not found: {label}");
                    }
                    view::store_reader_pointer(Some(at));
                    let preview = self.begin_link_preview(&u);
                    self.link_preview_at = Some(at);
                    self.hovered_link = Some(HoveredLink {
                        url: u,
                        label,
                        source: SURFACE_LINK_SOURCE,
                        at_offset: self.body_offset(),
                    });
                    preview
                }
                None => {
                    if self
                        .hovered_link
                        .as_ref()
                        .is_some_and(|h| h.source == SURFACE_LINK_SOURCE)
                    {
                        self.hovered_link = None;
                    }
                    Task::none()
                }
            };
        }
        // ⌘V: files first (Finder also writes their names as text), then
        // text, then an image (a spreadsheet also writes its cells as one).
        if matches!(action, Action::PasteImage | Action::Edit(Edit::Paste(_))) {
            let target = self.rich.doc.as_ref().and_then(|rd| rd.view.target());
            if let Some(task) = self.rich_paste_files(target.clone()) {
                return task;
            }
            if matches!(action, Action::PasteImage) {
                return self.rich_paste_image(target);
            }
        }
        // The menu key: the right-click menu opens below the caret.
        if matches!(action, Action::KeyMenu) {
            if let Some(rd) = self.rich.doc.as_ref() {
                if let Some(c) = rd.view.caret_rect() {
                    let o = rd.view.surface_origin();
                    self.right_press_at =
                        Some(iced::Point::new(o.x + c.x, o.y + c.y + c.height + 4.0));
                }
            }
        }
        if let Some(task) = self.rich_table_rows_action(&action) {
            return task;
        }
        // A dragged row grip: the row moves (Min, 2026-12-05).
        if let Action::TableMoveRow { key, from, before } = action {
            let Some(rd) = self.rich.doc.as_mut() else {
                return Task::none();
            };
            return match rd.doc.move_row(NodeId(key), from, before) {
                Some(change) => self.rich_apply_change(change),
                None => Task::none(),
            };
        }
        // A dragged column grip: the column moves.
        if let Action::TableMoveCol { key, from, before } = action {
            let Some(rd) = self.rich.doc.as_mut() else {
                return Task::none();
            };
            return match rd.doc.move_col(NodeId(key), from, before) {
                Some(change) => self.rich_apply_change(change),
                None => Task::none(),
            };
        }
        // A table's row or column grip: that row's or column's menu, beside
        // the grip (Min, 2026-12-05).
        if let Action::TableGrip { key, grip } = action {
            return self.rich_open_table_grip_menu(key, grip);
        }
        // A table's add-column bar: a column after the last, the caret in
        // its header cell (Min, 2026-12-05).
        if let Action::TableAddColumn(key) = action {
            let cols =
                self.rich
                    .doc
                    .as_ref()
                    .and_then(|rd| match rd.doc.node(NodeId(key))?.kind() {
                        Kind::Table(t) => Some(t.cols()),
                        _ => None,
                    });
            let Some(cols) = cols else {
                return Task::none();
            };
            return self.rich_block_op(RichBlockOp::Table(
                key,
                (0, cols.saturating_sub(1)),
                TableOp::ColumnRight,
            ));
        }
        // A table's bottom add-row bar: appends a body row and focuses col 0.
        if let Action::TableAddRow(key) = action {
            let rows =
                self.rich
                    .doc
                    .as_ref()
                    .and_then(|rd| match rd.doc.node(NodeId(key))?.kind() {
                        Kind::Table(t) => Some(t.row_count()),
                        _ => None,
                    });
            let Some(rows) = rows else {
                return Task::none();
            };
            return self.rich_block_op(RichBlockOp::Table(
                key,
                (rows.saturating_sub(1), 0),
                TableOp::RowBelow,
            ));
        }
        // Clicking the surface or receiving a text edit cancels an open ⌘K
        // link field before the view moves the caret or edits the text.
        if self.rich.doc.as_ref().is_some_and(|rd| rd.link.is_some())
            && matches!(action, Action::Press { .. } | Action::Edit(_))
        {
            let _ = self.rich_close_link();
        }
        // A press, a scroll or a menu elsewhere closes the language menu.
        if self.rich.lang.is_some()
            && matches!(
                action,
                Action::Press { .. }
                    | Action::RightPress { .. }
                    | Action::OpenBlockMenu { .. }
                    | Action::Scroll(_)
                    | Action::ScrollTo(_)
                    | Action::ScrollTable { .. }
            )
        {
            self.rich.lang = None;
        }
        // A press in the page gives it the keys the open file tree has.
        if matches!(action, Action::Press { .. }) {
            self.reader_keys = true;
        }
        // A press on a diagram or math block (on an opaque block: a double
        // press) opens its source editor; a press elsewhere commits and
        // closes it (decision row 114).
        if let Action::Press { at, clicks, .. } = action {
            let open = self.rich.src.as_ref().map(|s| s.node);
            let embed_node = self
                .rich
                .doc
                .as_ref()
                .and_then(|rd| rd.view.embed_at(at).map(NodeId));
            if open.is_some() && embed_node == open {
                return Task::none();
            }
            let hit = self.rich.doc.as_ref().and_then(|rd| {
                let node = embed_node?;
                match rd.doc.node(node)?.kind() {
                    Kind::Diagram { .. } if clicks == 1 => Some(node),
                    Kind::Opaque if clicks == 2 => Some(node),
                    _ => None,
                }
            });
            if let Some(node) = hit {
                return self.rich_open_src(node);
            }
            if open.is_some() {
                let close = self.rich_close_src();
                if self.rich.src.is_some() {
                    // A draft the document would not take: this press
                    // shows why; the next one gives the draft up.
                    return close;
                }
                return Task::batch([close, self.rich_action(action)]);
            }
        }
        // Intercept `/` menu keys (↑↓, Enter, Tab, Esc) before `View::apply`.
        if let Some(sm) = self.rich.slash.as_mut() {
            match &action {
                Action::Escape => {
                    self.rich.slash = None;
                    return Task::none();
                }
                Action::Move {
                    motion: edit::Motion::Up,
                    select: false,
                } => {
                    let n = sm.filtered().len();
                    if n > 0 {
                        sm.selected = (sm.selected + n - 1) % n;
                    }
                    return Task::none();
                }
                Action::Move {
                    motion: edit::Motion::Down,
                    select: false,
                } => {
                    let n = sm.filtered().len();
                    if n > 0 {
                        sm.selected = (sm.selected + 1) % n;
                    }
                    return Task::none();
                }
                Action::Edit(Edit::Enter | Edit::Indent) => {
                    let sm = self.rich.slash.take().unwrap();
                    let matches = sm.filtered();
                    if let Some(&kind) = matches.get(sm.selected) {
                        return self.rich_apply_slash(kind);
                    }
                }
                Action::Press { .. }
                | Action::RightPress { .. }
                | Action::OpenBlockMenu { .. }
                | Action::Scroll(_)
                | Action::ScrollTo(_)
                | Action::ScrollTable { .. } => {
                    self.rich.slash = None;
                }
                _ => {}
            }
        }
        // Typing `$$`, `` ```mermaid ``, or `` ```dot ``/`` ```graphviz `` + Enter
        // turns the paragraph into a live-preview math/diagram block and opens its editor.
        if matches!(action, Action::Edit(Edit::Enter)) {
            let rich_block_src: Option<String> = self.rich.doc.as_ref().and_then(|rd| {
                let Target::Caret(c) = rd.view.target()? else {
                    return None;
                };
                let n = rd.doc.node(NodeId(c.key))?;
                if n.role() != Some(Role::Paragraph) {
                    return None;
                }
                let rich = n.rich()?;
                if c.byte != rich.len() || rich.is_empty() || !rich.all(0..rich.len(), |m| !m.code)
                {
                    return None;
                }
                let t = rich.text();
                if doc::is_math_opener(t) {
                    return Some("$$\nE = mc^2\n$$".to_string());
                }
                if let Some(lang) = doc::parse_fence_opener(t) {
                    let lower = lang.to_ascii_lowercase();
                    if matches!(lower.as_str(), "mermaid" | "dot" | "graphviz") {
                        return Some(format!("```{lower}\n```"));
                    }
                }
                None
            });
            if let Some(source) = rich_block_src {
                return self.rich_replace_with_src_block(&source);
            }
        }
        let kbd_selecting = matches!(
            action,
            Action::Move { select: true, .. } | Action::SelectAll
        );
        if kbd_selecting
            || matches!(
                action,
                Action::Escape
                    | Action::Edit(_)
                    | Action::Move { select: false, .. }
                    | Action::Press { .. }
                    | Action::RightPress { .. }
                    | Action::OpenBlockMenu { .. }
                    | Action::Scroll(_)
                    | Action::ScrollTo(_)
                    | Action::ScrollTable { .. }
            )
        {
            self.rich.sel_bar = None;
            self.rich.sel_bar_gen = self.rich.sel_bar_gen.wrapping_add(1);
        }
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let trigger_slash_row = if self.rich.slash.is_none()
            && matches!(&action, Action::Edit(Edit::Insert(s)) if s == "/" || s == "／")
        {
            rd.view.caret().and_then(|c| {
                (c.byte == 0
                    && rd
                        .doc
                        .node(NodeId(c.key))
                        .is_some_and(|n| n.is_text() && n.rich().is_some_and(|r| r.is_empty())))
                .then_some(c.key)
            })
        } else {
            None
        };
        let scrolls = matches!(
            action,
            Action::Scroll(_) | Action::ScrollTo(_) | Action::Move { .. } | Action::Press { .. }
        );
        // The scroll bar shows for a while, as the reader's does.
        if matches!(action, Action::Scroll(_) | Action::ScrollTo(_)) {
            // The wheel takes over from a key's glide.
            self.smooth_scroll.stop();
            self.last_scroll_at = Some(std::time::Instant::now());
        }
        // ← and → at a code edge first switch between inside and outside
        // the code; the document says whether this key did (M1 trial).
        let step = match action {
            Action::Move {
                motion: edit::Motion::Left,
                select: false,
            } => Some(crate::doc::Dir::Left),
            Action::Move {
                motion: edit::Motion::Right,
                select: false,
            } => Some(crate::doc::Dir::Right),
            _ => None,
        };
        if let Some(dir) = step {
            if rd.doc.step_code_boundary(dir) {
                rd.show_code_side();
                return Task::none();
            }
        }
        let click = matches!(action, Action::Press { clicks: 1, .. });
        // Unfold adjacent folded sections before arrow navigation so the caret
        // enters hidden rows cleanly instead of skipping over them (decisions #95).
        if let Action::Move { motion, .. } = &action {
            if !self.folded.is_empty() {
                if let Some(caret) = rd.view.caret() {
                    let forward = match motion {
                        edit::Motion::Right => Some(rd.view.caret_at_end_of_row()),
                        edit::Motion::Down | edit::Motion::PageDown => {
                            Some(rd.view.caret_at_last_line())
                        }
                        edit::Motion::Left => Some(caret.byte == 0),
                        edit::Motion::Up | edit::Motion::PageUp => {
                            Some(rd.view.caret_at_first_line())
                        }
                        _ => None,
                    };
                    if forward == Some(true) {
                        if let Some(node_idx) = rd.doc.index_of(NodeId(caret.key)) {
                            let b = rd.group_of(node_idx);
                            let hidden = rd.hidden_blocks(&self.ast, &self.folded);
                            let target_entry = match motion {
                                edit::Motion::Right
                                | edit::Motion::Down
                                | edit::Motion::PageDown => {
                                    let is_last_in_group =
                                        node_idx + 1 >= rd.groups[b].start + rd.groups[b].nodes;
                                    is_last_in_group
                                        .then(|| b + 1)
                                        .filter(|&nb| nb < rd.groups.len())
                                        .and_then(|nb| {
                                            (nb..rd.groups.len())
                                                .find(|&g| rd.groups[g].entries > 0)
                                                .map(|g| rd.entry_start(g))
                                        })
                                }
                                edit::Motion::Left | edit::Motion::Up | edit::Motion::PageUp => {
                                    let is_first_in_group = node_idx == rd.groups[b].start;
                                    (is_first_in_group && b > 0)
                                        .then(|| {
                                            (0..b)
                                                .rev()
                                                .find(|&g| rd.groups[g].entries > 0)
                                                .map(|g| rd.entry_start(g))
                                        })
                                        .flatten()
                                }
                                _ => None,
                            };
                            if let Some(entry) =
                                target_entry.filter(|&e| hidden.get(e) == Some(&true))
                            {
                                Self::unfold_to_reveal_in(&self.ast, &mut self.folded, entry);
                                rd.sync_rows(0..0, &self.ast, &self.folded);
                            }
                        }
                    }
                }
            }
        }
        if matches!(action, Action::EditLink) && !rd.view.editing() && rd.doc.selection().is_some()
        {
            rd.show_selection();
        }
        let req = rd.view.apply(action);
        let task = match req {
            None => {
                rd.take_selection();
                if let Some(dir) = step {
                    rd.doc.arrive_by_step(dir);
                } else if click {
                    // The surface knows whether the box or the gap was hit.
                    rd.doc.set_code_side(rd.view.caret_inside());
                }
                rd.show_code_side();
                Task::none()
            }
            Some(Request::OpenLink(url)) => {
                self.rich_settle_now();
                // A link opens as in the reader (D12); the caret stays out.
                Task::done(Message::OpenLink(self.resolved_link(&url)))
            }
            Some(Request::ToggleTask(key)) => {
                // One edit (spec 6.1); in the reading state no caret comes.
                match rd.doc.toggle_task(Some(NodeId(key))) {
                    Some(change) => self.rich_apply_change(change),
                    None => Task::none(),
                }
            }
            // No links in code: ⌘K does nothing there.
            Some(Request::EditLink { target, .. }) if target_in_code(&rd.doc, &target) => {
                Task::none()
            }
            Some(Request::EditLink { target, url }) => self.rich_open_link(target, url),
            Some(Request::EditFormula { target, tex }) => self.rich_open_formula(target, tex),
            Some(Request::Edit { edit, target }) => self.rich_edit(edit, target),
            Some(Request::ToggleFold(key)) => {
                let id = rd
                    .doc
                    .index_of(NodeId(key))
                    .map(|i| rd.group_of(i))
                    .map(|b| rd.entry_start(b))
                    .and_then(|e| self.ast.get(e))
                    .map(|(id, _)| *id);
                if let Some(id) = id {
                    let task = self.toggle_fold_id(id);
                    if let Some(rd) = self.rich.doc.as_mut() {
                        rd.sync_rows(0..0, &self.ast, &self.folded);
                        if !rd.view.editing() && rd.doc.selection().is_some() {
                            rd.take_selection();
                        }
                    }
                    return task;
                }
                Task::none()
            }
            Some(Request::Copy(target)) => {
                self.rich.copied_fragment = match target {
                    Target::Block(key) => rd.doc.copy_unit_fragment(NodeId(key)),
                    Target::Range { start, end } => {
                        rd.doc.set_selection(Some(Selection {
                            anchor: pos(start),
                            head: pos(end),
                        }));
                        rd.doc.copy_fragment()
                    }
                    Target::Caret(_) => None,
                };
                Task::none()
            }
            Some(Request::NewRow { key, after }) => {
                match rd.doc.insert_paragraph(NodeId(key), after, false) {
                    Some(change) => self.rich_apply_change(change),
                    None => Task::none(),
                }
            }
            Some(Request::RightPress(row_key)) => self.rich_open_context_menu(row_key),
            Some(Request::OpenBlockMenu(key)) => self.rich_open_block_menu(key),
            Some(Request::Release) => {
                self.rich.sel_bar_gen = self.rich.sel_bar_gen.wrapping_add(1);
                self.rich_open_sel_toolbar_now();
                Task::none()
            }
        };
        self.rich_sync_slash_after_action(trigger_slash_row);
        let sel_timer = if kbd_selecting {
            let has_range = self.rich.doc.as_ref().is_some_and(|rd| {
                matches!(rd.view.target(), Some(Target::Range { .. }))
                    && rd.view.selection_text().is_some_and(|s| !s.is_empty())
            });
            if has_range {
                let gen = self.rich.sel_bar_gen;
                Some(Task::perform(
                    async { tokio::time::sleep(SEL_TOOLBAR_DELAY).await },
                    move |_| Message::RichSelectionToolbarShow(gen),
                ))
            } else {
                None
            }
        } else {
            None
        };
        let mut tasks = Vec::new();
        tasks.push(task);
        if scrolls {
            self.history.arriving = None;
            tasks.push(self.checkpoint_active_tab());
            tasks.push(self.update_outline_spy(false));
        }
        if let Some(t) = sel_timer {
            tasks.push(t);
        }
        if tasks.len() == 1 {
            tasks.pop().unwrap()
        } else {
            Task::batch(tasks)
        }
    }

    fn rich_sync_slash_after_action(&mut self, trigger_row: Option<RowKey>) {
        let Some(rd) = self.rich.doc.as_ref() else {
            self.rich.slash = None;
            return;
        };
        if let Some(row) = trigger_row {
            let text = rd.view.row_text(row);
            if rd.view.caret().is_some_and(|c| c.key == row)
                && (text == "/" || text == "／")
                && !is_code(&rd.doc, row)
                && !is_table(&rd.doc, row)
            {
                self.rich.slash = Some(SlashMenu {
                    row,
                    query: String::new(),
                    selected: 0,
                    anchor: rd.view.caret_rect().unwrap_or_default(),
                });
            }
            return;
        }
        if let Some(mut sm) = self.rich.slash.take() {
            if let Some(c) = rd.view.caret().filter(|c| c.key == sm.row) {
                let text = rd.view.row_text(c.key);
                if let Some(query) = text.strip_prefix('/').or_else(|| text.strip_prefix('／')) {
                    sm.query = query.to_string();
                    let matches = sm.filtered();
                    if !matches.is_empty() {
                        sm.selected = sm.selected.min(matches.len() - 1);
                        sm.anchor = rd.view.caret_rect().unwrap_or(sm.anchor);
                        self.rich.slash = Some(sm);
                    }
                }
            }
        }
    }

    fn rich_apply_slash(&mut self, kind: edit::BlockKind) -> Task<Message> {
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        if let Some(caret) = rd.view.caret() {
            rd.doc.set_selection(Some(Selection::caret(pos(caret))));
        }
        match kind {
            edit::BlockKind::Image => return self.rich_slash_insert(InsertKind::Image),
            edit::BlockKind::File => return self.rich_slash_insert(InsertKind::File),
            _ => {}
        }
        let Some(kind_doc) = to_doc_block_kind(kind) else {
            return self.rich_slash_rich_block(kind);
        };
        match rd.doc.insert_block(kind_doc) {
            Some(change) => self.rich_apply_change(change),
            None => {
                rd.show_selection();
                Task::none()
            }
        }
    }

    /// `/` Table, Math or Mermaid: the `/` paragraph becomes the block,
    /// one transaction. The caret goes into the table's first cell; math
    /// and diagrams open their source editor.
    fn rich_slash_rich_block(&mut self, kind: edit::BlockKind) -> Task<Message> {
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let Some(caret) = rd.view.caret() else {
            return Task::none();
        };
        let source = match kind {
            edit::BlockKind::Table => "|  |  |\n| --- | --- |\n|  |  |",
            // Empty `$$ $$` is not read as math: a sample, selected.
            edit::BlockKind::Math => "$$\nE = mc^2\n$$",
            edit::BlockKind::Mermaid => "```mermaid\n```",
            _ => return Task::none(),
        };
        let node = NodeId(caret.key);
        let Some(i) = rd.doc.nodes().iter().position(|n| n.id() == node) else {
            return Task::none();
        };
        let Some(change) = rd.doc.replace_with_source(node, source) else {
            rd.show_selection();
            return Task::none();
        };
        let Some(new) = rd.doc.nodes().get(i).map(|n| n.id()) else {
            return Task::none();
        };
        let task = self.rich_apply_change(change);
        let next = if kind == edit::BlockKind::Table {
            if let Some(rd) = self.rich.doc.as_mut() {
                rd.doc.set_table_selection(Some(TableSelection::caret(
                    new,
                    CellPos { row: 0, col: 0 },
                    0,
                )));
                rd.show_selection();
            }
            Task::none()
        } else {
            let prime = self.prime_diagram_cache();
            let open = self.rich_open_src(new);
            if let Some(src) = self.rich.src.as_mut() {
                src.content
                    .perform(iced::widget::text_editor::Action::SelectAll);
            }
            Task::batch([prime, open])
        };
        Task::batch([task, next])
    }

    /// Replaces the caret's paragraph with `source` (math or diagram) and
    /// opens its live source editor with the sample text selected.
    fn rich_replace_with_src_block(&mut self, source: &str) -> Task<Message> {
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let Some(caret) = rd.view.caret() else {
            return Task::none();
        };
        let node = NodeId(caret.key);
        let Some(i) = rd.doc.nodes().iter().position(|n| n.id() == node) else {
            return Task::none();
        };
        let Some(change) = rd.doc.replace_with_source(node, source) else {
            rd.show_selection();
            return Task::none();
        };
        let Some(new) = rd.doc.nodes().get(i).map(|n| n.id()) else {
            return Task::none();
        };
        let task = self.rich_apply_change(change);
        let prime = self.prime_diagram_cache();
        let open = self.rich_open_src(new);
        if let Some(src) = self.rich.src.as_mut() {
            src.content
                .perform(iced::widget::text_editor::Action::SelectAll);
        }
        Task::batch([task, prime, open])
    }

    /// The code row with the caret: its node and its code box (surface
    /// coordinates).
    fn rich_caret_code(&self) -> Option<(NodeId, iced::Rectangle)> {
        let rd = self.rich.doc.as_ref()?;
        let key = rd.view.caret()?.key;
        let b = rd.view.code_box_on_screen(key)?;
        Some((NodeId(key), b))
    }

    /// Opens the language menu of the code block with the caret; the
    /// caret stays.
    /// The AST blocks drawn for embedded row `key`.
    fn rich_embed_slice(&self, key: u64) -> Option<&[(BlockId, Block)]> {
        let rd = self.rich.doc.as_ref()?;
        match rd.embeds.get(&key)? {
            EmbedAst::Top(start, count) => Some(&self.ast[*start..*start + *count]),
            EmbedAst::Inner(_, _, blocks) => Some(blocks.as_slice()),
        }
    }

    /// ⌘V with an image on the clipboard: saves it as
    /// `assets/image-YYYYMMDD-HHMMSS.png` beside the document and inserts
    /// it as its own paragraph (decision row 115).
    fn rich_paste_image(&mut self, target: Option<Target>) -> Task<Message> {
        let Some(png) = (self.rich.clipboard_image)() else {
            return Task::none();
        };
        let Some(rd) = self.rich.doc.as_ref() else {
            return Task::none();
        };
        let (path, now, exists) = (rd.path.clone(), (self.rich.now)(), self.rich.asset_exists);
        let saved = save_new_asset(
            |taken| crate::doc::pasted_image_asset(&path, now, taken),
            exists,
            |f| std::io::Write::write_all(f, &png),
        );
        match saved {
            Ok(Some((_, url))) => self.rich_insert_image(&url, target),
            Ok(None) => self.show_toast("Save the document before you paste an image.".into()),
            Err(e) => self.show_toast(format!("Could not save the image: {e}")),
        }
    }

    pub(super) fn rich_src_input_id() -> iced::widget::Id {
        iced::widget::Id::new("rich-src-input")
    }

    /// The node of the diagram drawn with hash `hash`.
    fn rich_diagram_node(&self, hash: u64) -> Option<NodeId> {
        let rd = self.rich.doc.as_ref()?;
        rd.embeds.keys().copied().find_map(|key| {
            let blocks = self.rich_embed_slice(key)?;
            (diagram_hash(blocks) == Some(hash)).then_some(NodeId(key))
        })
    }

    /// Opens the source editor of block `node` (a diagram or math block,
    /// or an opaque one).
    pub(super) fn rich_open_src(&mut self, node: NodeId) -> Task<Message> {
        let close = self.rich_close_src();
        if self.rich.src.is_some() {
            return close;
        }
        let Some(rd) = self.rich.doc.as_ref() else {
            return close;
        };
        let epoch = rd.epoch;
        let Some(n) = rd.doc.node(node) else {
            return close;
        };
        let (source, opaque) = match n.kind() {
            Kind::Diagram { source, .. } => (source.clone(), false),
            Kind::Opaque => (rd.doc.block_source(n.id()).unwrap_or_default(), true),
            _ => return close,
        };
        let caret = rd.view.caret();
        self.rich_dismiss_popups();
        let good = self.rich_embed_slice(node.get()).map(<[_]>::to_vec);
        let (field, pad) = split_pad(&source);
        self.rich.src = Some(SrcEditor {
            node,
            content: iced::widget::text_editor::Content::with_text(field),
            pad,
            applied: source,
            gen: 0,
            opaque,
            error: None,
            good,
            caret,
            epoch,
            held: false,
        });
        Task::batch([
            close,
            iced::widget::operation::focus(App::rich_src_input_id()),
        ])
    }

    fn rich_src_action(&mut self, action: iced::widget::text_editor::Action) -> Task<Message> {
        let Some(src) = self.rich.src.as_mut() else {
            return Task::none();
        };
        let edit = action.is_edit();
        src.content.perform(action);
        if edit {
            src.held = false;
        }
        if !edit || src.opaque {
            return Task::none();
        }
        src.gen = SRC_GEN.fetch_add(1, Ordering::Relaxed);
        let g = src.gen;
        Task::perform(
            async { tokio::time::sleep(SRC_PREVIEW_DELAY).await },
            move |_| Message::RichSrcFlush(g),
        )
    }

    /// Writes the source editor's text to its block when it changed: one
    /// transaction. Math the parser would not read back stays in the
    /// field only (decision row 122).
    fn rich_src_apply(&mut self) -> Task<Message> {
        let epoch = self.rich.doc.as_ref().map(|rd| rd.epoch);
        let Some(src) = self.rich.src.as_mut() else {
            return Task::none();
        };
        if epoch != Some(src.epoch) {
            // Another document: the draft is not this one's.
            self.rich.src = None;
            return Task::none();
        }
        let text = src.source();
        if text == src.applied {
            return Task::none();
        }
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let same =
            |a: &str, b: &str| a.trim_end_matches(['\r', '\n']) == b.trim_end_matches(['\r', '\n']);
        if src.opaque
            && rd
                .doc
                .block_source(src.node)
                .is_some_and(|s| same(&s, &text))
        {
            // The block already has this source.
            src.applied = text;
            src.error = None;
            return Task::none();
        }
        let change = if src.opaque {
            rd.doc.replace_with_source(src.node, &text)
        } else {
            let len = match rd.doc.node(src.node).map(|n| n.kind()) {
                Some(Kind::Diagram { source, .. }) => source.len(),
                _ => return Task::none(),
            };
            rd.doc.edit_block_text(src.node, 0..len, &text)
        };
        let Some(change) = change else {
            src.error = Some("Not a whole block yet: the source stays in the editor.".into());
            return Task::none();
        };
        src.applied = text;
        src.error = None;
        let task = self.rich_apply_change(change);
        let prime = self.prime_diagram_cache();
        self.rich_src_follow();
        Task::batch([task, prime])
    }

    /// The preview shows the block when its diagram drew.
    fn rich_src_follow(&mut self) {
        let Some(src) = self.rich.src.as_ref() else {
            return;
        };
        let Some(blocks) = self.rich_embed_slice(src.node.get()) else {
            return;
        };
        let ready = diagram_hash(blocks).is_some_and(|h| {
            matches!(
                self.diagram_cache.peek(&(h, self.diagram_theme_id)),
                Some(crate::diagram::DiagramState::Ready { .. })
            )
        });
        if ready {
            let blocks = blocks.to_vec();
            if let Some(src) = self.rich.src.as_mut() {
                src.good = Some(blocks);
            }
        }
    }

    /// A render finished: the editor's block keeps its last good preview
    /// and shows the error, or follows the new drawing.
    fn rich_src_rendered(&mut self, hash: u64, error: Option<String>) {
        let Some(src) = self.rich.src.as_ref() else {
            return;
        };
        let current = self.rich_embed_slice(src.node.get()).and_then(diagram_hash);
        if current != Some(hash) {
            return;
        }
        match error {
            Some(e) => {
                if let Some(src) = self.rich.src.as_mut() {
                    src.error = Some(e);
                }
            }
            None => {
                // The cache has it once the app stored the result.
                let blocks = self.rich_embed_slice(src.node.get()).map(<[_]>::to_vec);
                if let Some(src) = self.rich.src.as_mut() {
                    src.good = blocks;
                    src.error = None;
                }
            }
        }
    }

    /// Commits the source editor and closes it. A draft the document would
    /// not take stays open once, with the hint; the next close gives it up
    /// (decision row 141).
    /// Before the document is left (another file, a reload, the window
    /// closes): the source editor's draft goes into the document, so the
    /// unsaved-edits guards see it (review r2 #1). `Some`: a draft the
    /// document would not take stays open, and the caller stops.
    ///
    /// `Ok`: no draft is left; the caller goes on and batches the task
    /// (the commit's render and settle tasks, review r3 new 1). `Err`: the
    /// draft stays, and the caller stops with the task. `by_user`: the
    /// user's own action; a second one gives a rejected draft up. Anything
    /// else (a watcher event, a read that lands) never does (review r3
    /// new 2).
    pub(super) fn rich_resolve_src(
        &mut self,
        by_user: bool,
    ) -> Result<Task<Message>, Task<Message>> {
        if self.rich.src.is_none() {
            return Ok(Task::none());
        }
        let commit = self.rich_close_src_by(by_user);
        if self.rich.src.is_some() {
            Err(commit)
        } else {
            Ok(commit)
        }
    }

    pub(super) fn rich_close_src(&mut self) -> Task<Message> {
        self.rich_close_src_by(true)
    }

    fn rich_close_src_by(&mut self, by_user: bool) -> Task<Message> {
        let Some(caret) = self.rich.src.as_ref().map(|s| s.caret) else {
            return Task::none();
        };
        let task = self.rich_src_apply();
        if let Some(src) = self.rich.src.as_mut() {
            if src.source() != src.applied && (!src.held || !by_user) {
                if by_user {
                    src.held = true;
                }
                return task;
            }
        }
        self.rich.src = None;
        if let (Some(rd), Some(c)) = (self.rich.doc.as_ref(), caret) {
            if rd.doc.node(NodeId(c.key)).is_some() {
                rd.view.set_caret(Some(c));
            }
        }
        task
    }

    /// Closes the source editor without writing when its block is gone,
    /// belongs to another document or is no longer a block it edits (an
    /// undo took it away).
    fn rich_src_check(&mut self) {
        let Some(src) = self.rich.src.as_ref() else {
            return;
        };
        let ok = self
            .rich
            .doc
            .as_ref()
            .filter(|rd| rd.epoch == src.epoch)
            .and_then(|rd| rd.doc.node(src.node))
            .is_some_and(|n| match n.kind() {
                Kind::Diagram { .. } => !src.opaque,
                Kind::Opaque => src.opaque,
                _ => false,
            });
        if !ok {
            self.rich.src = None;
        }
    }

    /// ⌘Z or ⇧⌘Z in the source editor: the document's undo, and the field
    /// shows the block's source again.
    fn rich_src_undo(&mut self, redo: bool) -> Task<Message> {
        let flush = self.rich_src_apply();
        let Some(rd) = self.rich.doc.as_mut() else {
            return flush;
        };
        let change = if redo { rd.doc.redo() } else { rd.doc.undo() };
        let Some(change) = change else {
            return flush;
        };
        let task = self.rich_apply_change(change);
        let prime = self.prime_diagram_cache();
        let source = self.rich.src.as_ref().and_then(|s| {
            let n = self.rich.doc.as_ref()?.doc.node(s.node)?;
            match n.kind() {
                Kind::Diagram { source, .. } => Some(source.clone()),
                Kind::Opaque => self.rich.doc.as_ref()?.doc.block_source(n.id()),
                _ => None,
            }
        });
        if let (Some(src), Some(source)) = (self.rich.src.as_mut(), source) {
            let (field, pad) = split_pad(&source);
            src.content = iced::widget::text_editor::Content::with_text(field);
            src.pad = pad;
            src.applied = source;
            src.error = None;
        }
        self.rich_src_follow();
        Task::batch([flush, task, prime])
    }

    /// Test access: the open source editor's node, text and error.
    #[cfg(test)]
    pub(super) fn rich_src_state(&self) -> Option<(u64, String, Option<String>, u64)> {
        let s = self.rich.src.as_ref()?;
        Some((s.node.get(), s.content.text(), s.error.clone(), s.gen))
    }

    /// Test access: the Markdown of the last copied or cut fragment.
    #[cfg(test)]
    pub(super) fn rich_copied_markdown(&self) -> Option<String> {
        self.rich.copied_fragment.as_ref().map(|f| f.to_markdown())
    }

    /// Test access: the hash of the diagram the source editor's preview
    /// draws.
    #[cfg(test)]
    pub(super) fn rich_src_preview_hash(&self) -> Option<u64> {
        let s = self.rich.src.as_ref()?;
        self.rich_src_preview(s).and_then(diagram_hash)
    }

    /// The blocks the source editor's preview draws: the block's own when
    /// its diagram drew (or has no last good one), else the last good.
    fn rich_src_preview<'a>(&'a self, s: &'a SrcEditor) -> Option<&'a [(BlockId, Block)]> {
        let now = self.rich_embed_slice(s.node.get())?;
        let drew = diagram_hash(now).is_none_or(|h| {
            matches!(
                self.diagram_cache.peek(&(h, self.diagram_theme_id)),
                Some(crate::diagram::DiagramState::Ready { .. })
            )
        });
        match &s.good {
            Some(good) if !drew => Some(good.as_slice()),
            _ => Some(now),
        }
    }

    fn rich_open_lang(&mut self) -> Task<Message> {
        let Some((node, anchor)) = self.rich_caret_code() else {
            return Task::none();
        };
        let Some(caret) = self.rich.doc.as_ref().and_then(|rd| rd.view.caret()) else {
            return Task::none();
        };
        self.rich_dismiss_popups();
        let info = self
            .rich
            .doc
            .as_ref()
            .and_then(|rd| match rd.doc.node(node)?.kind() {
                Kind::Code { lang, .. } => Some(lang.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let selected = lang_item_of(&info).unwrap_or(0);
        self.rich.lang = Some(LangMenu {
            node,
            query: String::new(),
            selected,
            anchor,
            caret,
        });
        iced::widget::operation::focus(App::rich_lang_input_id())
    }

    /// Writes item `k` of the language menu as the block's fence info
    /// string (the words after the language stay) and closes the menu.
    fn rich_pick_lang(&mut self, k: usize) -> Task<Message> {
        let Some(menu) = self.rich.lang.take() else {
            return Task::none();
        };
        let Some((_, info)) = lang_items(&menu.query).into_iter().nth(k) else {
            if let Some(rd) = self.rich.doc.as_ref() {
                rd.view.set_caret(Some(menu.caret));
            }
            return Task::none();
        };
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let old = match rd.doc.node(menu.node).map(|n| n.kind()) {
            Some(Kind::Code { lang, .. }) => lang.clone(),
            _ => return Task::none(),
        };
        let rest = old.trim_start();
        let rest = rest[code_lang(rest).len()..].trim();
        let new = if info.is_empty() || rest.is_empty() {
            info
        } else {
            format!("{info} {rest}")
        };
        rd.doc
            .set_selection(Some(Selection::caret(pos(menu.caret))));
        match rd.doc.set_code_lang(menu.node, &new) {
            Some(change) => self.rich_apply_change(change),
            None => {
                rd.view.set_caret(Some(menu.caret));
                Task::none()
            }
        }
    }

    pub(super) fn rich_lang_input_id() -> iced::widget::Id {
        iced::widget::Id::new("rich-lang-input")
    }

    /// The open language menu: its filter, item labels and highlight.
    #[cfg(test)]
    pub(super) fn rich_lang_menu(&self) -> Option<(String, Vec<String>, usize)> {
        let m = self.rich.lang.as_ref()?;
        let items = lang_items(&m.query).into_iter().map(|(l, _)| l).collect();
        Some((m.query.clone(), items, m.selected))
    }

    /// ⌘K: opens the link field below the caret. The caret leaves while the
    /// field has the keys and comes back when it closes.
    fn rich_open_link(&mut self, target: Target, url: Option<Arc<str>>) -> Task<Message> {
        self.rich_dismiss_popups();
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let anchor = rd.view.caret_rect().unwrap_or_default();
        rd.view.set_caret(None);
        rd.doc.set_selection(None);
        rd.link = Some(LinkEdit {
            target,
            had: url.is_some(),
            formula: false,
            url: url.map(|u| u.to_string()).unwrap_or_default(),
            anchor,
        });
        iced::widget::operation::focus(App::rich_link_input_id())
    }

    /// A double click on a formula: its TeX in the field ⌘K opens.
    fn rich_open_formula(&mut self, target: Target, tex: String) -> Task<Message> {
        let task = self.rich_open_link(target, Some(tex.into()));
        if let Some(link) = self.rich.doc.as_mut().and_then(|rd| rd.link.as_mut()) {
            link.formula = true;
        }
        task
    }

    /// The field holds TeX that a line of text cannot hold.
    fn rich_formula_refused(&self) -> bool {
        let Some(rd) = self.rich.doc.as_ref() else {
            return false;
        };
        let Some(link) = rd.link.as_ref().filter(|l| l.formula) else {
            return false;
        };
        let in_table = match &link.target {
            Target::Range { start, .. } => rd
                .doc
                .node(NodeId(start.key))
                .is_some_and(|n| n.table().is_some()),
            _ => false,
        };
        refused_formula(&link.url, in_table)
    }

    pub(super) fn rich_link_input_id() -> iced::widget::Id {
        iced::widget::Id::new("rich-link-input")
    }

    /// The text of the open ⌘K link field.
    #[cfg(test)]
    pub(super) fn rich_link_field(&self) -> Option<&str> {
        self.rich
            .doc
            .as_ref()?
            .link
            .as_ref()
            .map(|l| l.url.as_str())
    }

    /// Closes the link field and gives the caret back to the target.
    fn rich_close_link(&mut self) -> Option<LinkEdit> {
        let rd = self.rich.doc.as_mut()?;
        let link = rd.link.take()?;
        match &link.target {
            Target::Range { start, end } => rd.view.set_selection(*start, *end),
            Target::Caret(p) => rd.view.set_caret(Some(*p)),
            Target::Block(_) => {}
        }
        rd.take_selection();
        Some(link)
    }

    fn rich_submit_link(&mut self) -> Task<Message> {
        if self.rich_formula_refused() {
            return Task::none(); // The field says so.
        }
        let Some(link) = self.rich_close_link() else {
            return Task::none();
        };
        let url = link.url.trim().to_string();
        if link.formula {
            return self.rich_edit(Edit::SetFormula(url), link.target);
        }
        match (&link.target, url.is_empty()) {
            (_, true) if !link.had => Task::none(),
            (_, true) => self.rich_edit(Edit::SetLink(None), link.target),
            (Target::Caret(p), false) if !link.had => {
                // No text to link: the URL becomes the text, in one
                // transaction (one undo).
                let p = *p;
                let Some(rd) = self.rich.doc.as_mut() else {
                    return Task::none();
                };
                // In a table cell the cell selection stays: the document
                // links in the cell (review r1 #10).
                if rd.doc.table_selection().is_none() {
                    rd.doc.set_selection(Some(Selection::caret(pos(p))));
                }
                let Some(change) = rd.doc.insert_link(&url, &url) else {
                    rd.show_selection();
                    return Task::none();
                };
                let task = self.rich_apply_change(change);
                if let Some(rd) = self.rich.doc.as_mut() {
                    rd.view.set_caret(Some(TextPos {
                        key: p.key,
                        byte: p.byte + url.len(),
                    }));
                    rd.take_selection();
                }
                task
            }
            (_, false) => self.rich_edit(Edit::SetLink(Some(url)), link.target),
        }
    }

    fn rich_edit(&mut self, edit: Edit, target: Target) -> Task<Message> {
        let cut_frag = if matches!(edit, Edit::Cut) {
            self.rich.doc.as_mut().and_then(|rd| match &target {
                Target::Block(key) => rd.doc.copy_unit_fragment(NodeId(*key)),
                Target::Range { start, end } => {
                    rd.doc.set_selection(Some(Selection {
                        anchor: pos(*start),
                        head: pos(*end),
                    }));
                    rd.doc.copy_fragment()
                }
                Target::Caret(_) => None,
            })
        } else {
            None
        };
        if let Some(frag) = cut_frag {
            self.rich.copied_fragment = Some(frag);
        }
        if matches!(edit, Edit::Enter) {
            if let Target::Block(key) = target {
                if let Some(kind) = self
                    .rich
                    .doc
                    .as_ref()
                    .and_then(|rd| rd.doc.node(NodeId(key)))
                    .map(|n| n.kind())
                {
                    if matches!(kind, Kind::Diagram { .. } | Kind::Opaque) {
                        return self.rich_open_src(NodeId(key));
                    }
                    if matches!(kind, Kind::Code { .. }) {
                        if let Some(rd) = self.rich.doc.as_mut() {
                            rd.doc.set_selection(Some(Selection::caret(Pos {
                                node: NodeId(key),
                                byte: 0,
                            })));
                            rd.show_selection();
                        }
                        return Task::none();
                    }
                    if matches!(kind, Kind::Table(_)) {
                        if let Some(rd) = self.rich.doc.as_mut() {
                            rd.doc.set_table_selection(Some(TableSelection::caret(
                                NodeId(key),
                                CellPos { row: 0, col: 0 },
                                0,
                            )));
                            rd.show_selection();
                        }
                        return Task::none();
                    }
                }
            }
        }
        let copied = self.rich.copied_fragment.as_ref();
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let sync_target = |doc: &mut Document, target: &Target| {
            let sel = match target {
                Target::Caret(p) => Selection::caret(pos(*p)),
                Target::Block(key) => Selection::caret(Pos {
                    node: NodeId(*key),
                    byte: 0,
                }),
                Target::Range { start, end } => Selection {
                    anchor: pos(*start),
                    head: pos(*end),
                },
            };
            if doc.selection() != Some(sel) {
                doc.set_selection(Some(sel));
            }
        };
        let table_caret_cell =
            |doc: &Document, target: &Target| -> Option<(NodeId, CellPos, usize)> {
                let p = match target {
                    Target::Caret(p) => *p,
                    Target::Range { start, end } if start.key == end.key => *start,
                    _ => return None,
                };
                let id = NodeId(p.key);
                let Kind::Table(t) = doc.node(id)?.kind() else {
                    return None;
                };
                let cols = t.cols().max(1);
                let (k, _, _) = table_cell_of(t, p.byte)?;
                Some((
                    id,
                    CellPos {
                        row: k / cols,
                        col: k % cols,
                    },
                    t.row_count(),
                ))
            };
        let reveal_after_move = matches!(edit, Edit::MoveUnitUp | Edit::MoveUnitDown);
        let change = match (&edit, &target) {
            (Edit::Undo, _) => rd.doc.undo(),
            (Edit::Redo, _) => rd.doc.redo(),
            (Edit::MoveUnitUp, _) => {
                if let Some((id, cell, _)) = table_caret_cell(&rd.doc, &target) {
                    rd.doc
                        .set_table_selection(Some(TableSelection::caret(id, cell, 0)));
                    if cell.row >= 2 {
                        rd.doc.move_row(id, cell.row, cell.row - 1)
                    } else {
                        None
                    }
                } else {
                    sync_target(&mut rd.doc, &target);
                    rd.doc.move_unit(-1)
                }
            }
            (Edit::MoveUnitDown, _) => {
                if let Some((id, cell, rows)) = table_caret_cell(&rd.doc, &target) {
                    rd.doc
                        .set_table_selection(Some(TableSelection::caret(id, cell, 0)));
                    if cell.row >= 1 && cell.row + 1 < rows {
                        rd.doc.move_row(id, cell.row, cell.row + 2)
                    } else {
                        None
                    }
                } else {
                    sync_target(&mut rd.doc, &target);
                    rd.doc.move_unit(1)
                }
            }
            (
                Edit::MoveUnitTo {
                    source,
                    before,
                    depth,
                },
                _,
            ) => drop_target_for(&rd.doc, NodeId(*source), *before, *depth)
                .and_then(|dt| rd.doc.move_unit_to(NodeId(*source), dt)),
            (Edit::Convert(kind), _) => {
                sync_target(&mut rd.doc, &target);
                to_doc_block_kind(*kind).and_then(|k| rd.doc.convert(k))
            }
            (Edit::InsertBlock(kind), _) => {
                sync_target(&mut rd.doc, &target);
                to_doc_block_kind(*kind).and_then(|k| rd.doc.insert_block(k))
            }
            (Edit::DuplicateUnit, _) => {
                if let Some((id, cell, _)) = table_caret_cell(&rd.doc, &target) {
                    rd.doc
                        .set_table_selection(Some(TableSelection::caret(id, cell, 0)));
                    rd.doc.duplicate_row(id, cell.row)
                } else {
                    sync_target(&mut rd.doc, &target);
                    rd.doc.duplicate_unit()
                }
            }
            (Edit::DeleteUnit, _) => {
                sync_target(&mut rd.doc, &target);
                rd.doc.delete_unit()
            }
            // Inside one table cell (M4 lead decision row 113).
            (_, Target::Caret(p)) if is_table(&rd.doc, p.key) => {
                table_edit(rd, &edit, NodeId(p.key), p.byte..p.byte, Some(*p))
            }
            (_, Target::Range { start, end })
                if start.key == end.key && is_table(&rd.doc, start.key) =>
            {
                let r = start.byte.min(end.byte)..start.byte.max(end.byte);
                table_edit(rd, &edit, NodeId(start.key), r, None)
            }
            // Inside one code block: the code block's own edits, no input
            // rules or Markdown escaping (M4 lead decision 2026-11-17).
            (_, Target::Caret(p)) if is_code(&rd.doc, p.key) => {
                code_edit(rd, &edit, NodeId(p.key), p.byte..p.byte, Some(*p))
            }
            (_, Target::Range { start, end })
                if start.key == end.key && is_code(&rd.doc, start.key) =>
            {
                let r = start.byte.min(end.byte)..start.byte.max(end.byte);
                code_edit(rd, &edit, NodeId(start.key), r, None)
            }
            (Edit::Paste(s), Target::Caret(p)) => {
                let caret = Some(Selection::caret(pos(*p)));
                if rd.doc.selection() != caret {
                    rd.doc.set_selection(caret);
                }
                rd.doc.paste(s, copied)
            }
            (Edit::Paste(s), Target::Range { start, end }) => {
                let opaque = |p: &TextPos| rd.doc.node(NodeId(p.key)).is_none_or(|n| !n.is_text());
                let is_opaque = opaque(start) || opaque(end);
                rd.doc.set_selection(Some(Selection {
                    anchor: pos(*start),
                    head: pos(*end),
                }));
                if is_opaque {
                    // The endpoint-aware delete first, then the paste at
                    // its caret (review r2 #3).
                    one_entry(rd, |rd| range_with_embeds(rd, *start, *end, &edit, copied))
                } else {
                    rd.doc.paste(s, copied)
                }
            }
            (Edit::Paste(s), Target::Block(key)) => {
                sync_target(&mut rd.doc, &target);
                rd.doc
                    .paste(s, copied)
                    .or_else(|| block_edit(rd, *key, &edit))
            }
            (_, Target::Block(key)) => block_edit(rd, *key, &edit),
            (_, Target::Range { start, end }) => {
                let opaque = |p: &TextPos| rd.doc.node(NodeId(p.key)).is_none_or(|n| !n.is_text());
                if opaque(start) || opaque(end) {
                    one_entry(rd, |rd| range_with_embeds(rd, *start, *end, &edit, None))
                } else {
                    rd.doc.set_selection(Some(Selection {
                        anchor: pos(*start),
                        head: pos(*end),
                    }));
                    if start.key == end.key {
                        // In one node: the document's own edit, its input
                        // rules kept as their own undo step (review r2 #8,
                        // spec 6.4).
                        text_edit(rd, &edit, None)
                    } else {
                        one_entry(rd, |rd| text_edit(rd, &edit, None))
                    }
                }
            }
            (_, Target::Caret(p)) => {
                let caret = Some(Selection::caret(pos(*p)));
                if rd.doc.selection() != caret {
                    rd.doc.set_selection(caret);
                }
                text_edit(rd, &edit, Some(*p))
            }
        };
        let Some(change) = change else {
            if !(matches!(rd.view.target(), Some(Target::Block(_)))
                && rd.view.target() != Some(target))
            {
                rd.show_selection();
            }
            return Task::none();
        };
        let task = self.rich_apply_change(change);
        if reveal_after_move {
            if let Some(rd) = self.rich.doc.as_ref() {
                if let Some(sel) = rd.doc.selection() {
                    reveal_row_in_view(&rd.view, sel.head.node.0);
                }
            }
            return Task::batch([task, self.update_outline_spy(true)]);
        }
        task
    }

    /// Blocks of `ast` that show other notes changed, the document did not.
    pub(super) fn rich_embeds_changed(&mut self) {
        if let Some(rd) = self.rich.doc.as_mut() {
            rd.rebuild_embeds(&self.ast);
        }
    }

    /// Updates the rows and `ast` entries a change touched, and schedules
    /// the derived views.
    fn rich_apply_change(&mut self, change: Change) -> Task<Message> {
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let mut wiki = super::wiki::wiki_files!(self);
        let blocks = rd.doc.top_level_blocks();
        let touched = change.range.clone();
        let same_shape = blocks.len() == rd.groups.len()
            && blocks.iter().zip(&rd.groups).all(|(r, g)| {
                r.start == g.start && r.len() == g.nodes && rd.doc.nodes()[r.start].id() == g.first
            });
        if same_shape {
            let lo = rd.group_of(touched.start.min(rd.doc.nodes().len().saturating_sub(1)));
            let hi = rd.group_of(touched.end.saturating_sub(1).max(touched.start));
            // The embed map holds entry offsets, and copies of the blocks
            // inside a container: it changes only when a touched group's
            // entry count changes, a node becomes or stops being embedded,
            // or the group has such an inner embed.
            let mut embeds_stale = false;
            for b in lo..=hi.min(blocks.len().saturating_sub(1)) {
                let at = rd.entry_start(b);
                let old = rd.groups[b].entries;
                let mut hl = crate::prepare::lock(&self.hl_cache);
                let (entries, rels) = derive_block(rd, b, &mut hl, &mut wiki);
                drop(hl);
                let g = rd.groups[b];
                embeds_stale |= entries.len() != old
                    || rd.doc.nodes()[g.start..g.start + g.nodes].iter().any(|n| {
                        n.is_text() == rd.embeds.contains_key(&n.id().get())
                            || (!n.is_text() && !n.path().is_empty())
                    });
                rd.groups[b].entries = entries.len();
                self.ast.splice(at..at + old, entries);
                rd.rel.splice(at..at + old, rels);
            }
            if embeds_stale {
                rd.rebuild_embeds(&self.ast);
            }
        } else {
            // Structure changed: keep the entries of untouched blocks (by
            // the id of their first node), derive the others.
            #[allow(clippy::type_complexity)]
            let mut old: HashMap<NodeId, (Vec<(BlockId, Block)>, Vec<usize>)> = HashMap::new();
            let mut ast = std::mem::take(&mut self.ast).into_iter();
            let mut rels = std::mem::take(&mut rd.rel).into_iter();
            for g in &rd.groups {
                let e: Vec<_> = ast.by_ref().take(g.entries).collect();
                let r: Vec<_> = rels.by_ref().take(g.entries).collect();
                old.insert(g.first, (e, r));
            }
            let lo = touched.start.saturating_sub(1);
            let hi = touched.end + 1;
            rd.groups = blocks
                .iter()
                .map(|r| Group {
                    first: rd.doc.nodes()[r.start].id(),
                    start: r.start,
                    nodes: r.len(),
                    entries: 0,
                })
                .collect();
            let mut new_ast = Vec::with_capacity(self.ast.capacity());
            let mut new_rel = Vec::new();
            for (b, r) in blocks.iter().enumerate() {
                let hit = r.start < hi && r.end > lo;
                let kept = (!hit).then(|| old.remove(&rd.groups[b].first)).flatten();
                let (e, rl) = match kept {
                    Some(x) => x,
                    None => {
                        let mut hl = crate::prepare::lock(&self.hl_cache);
                        derive_block(rd, b, &mut hl, &mut wiki)
                    }
                };
                rd.groups[b].entries = e.len();
                new_ast.extend(e);
                new_rel.extend(rl);
            }
            self.ast = new_ast;
            rd.rel = new_rel;
            rd.rebuild_embeds(&self.ast);
        }
        let touched = rd.labels_touched(&change, touched);
        if !self.folded.is_empty() {
            if let Some(sel) = rd.doc.selection() {
                if let Some(i) = rd.doc.index_of(sel.head.node) {
                    let entry = rd.entry_start(rd.group_of(i));
                    Self::unfold_to_reveal_in(&self.ast, &mut self.folded, entry);
                }
            }
        }
        rd.sync_rows(touched, &self.ast, &self.folded);
        rd.show_selection();
        rd.unsettled = true;
        rd.generation += 1;
        rd.hl_key = None;
        let generation = rd.generation;
        self.dirty = true;
        self.bump_file_refresh_generation();
        self.rich_src_check();
        let settle = Task::perform(async { tokio::time::sleep(SETTLE).await }, move |_| {
            Message::RichSettle(generation)
        });
        Task::batch([settle, self.rich_schedule_autosave()])
    }

    /// The derived views from the document: `source`, lines, outline,
    /// search matches, the mind map, the dirty flag (spec 4.3).
    pub(crate) fn rich_settle(&mut self) {
        let Some(rd) = self.rich.doc.as_mut() else {
            return;
        };
        rd.unsettled = false;
        // Counts and line starts change only where the text did (gate 3:
        // a key settles in under a millisecond in a 9,468-line file).
        let new = rd.doc.markdown();
        let old = std::mem::replace(&mut self.source, new);
        let (start, old_end, new_end) = changed_span(&old, &self.source);
        let (was, now) = (&old[start..old_end], &self.source[start..new_end]);
        self.source_words =
            self.source_words + crate::word_count::count(now) - crate::word_count::count(was);
        self.source_chars =
            (self.source_chars + now.chars().count()).saturating_sub(was.chars().count());
        if rd.lines_len == old.len() {
            rd.lines.splice(start, old_end, now);
        } else {
            rd.lines = crate::ipc::lines::build_byte_to_line(&self.source);
        }
        rd.lines_len = self.source.len();
        drop(old);
        let node_offsets = rd.doc.offsets();
        let mut abs: Vec<u32> = Vec::with_capacity(self.ast.len());
        let mut k = 0;
        for g in &rd.groups {
            let base = node_offsets[g.start];
            for _ in 0..g.entries {
                abs.push((base + rd.rel[k]) as u32);
                k += 1;
            }
        }
        let table = &rd.lines;
        self.block_lines = abs
            .iter()
            .map(|&b| table.line_for_byte(b as usize))
            .collect();
        self.outline_sections =
            crate::ipc::sections::list_sections_from_ast(&self.ast, &abs, table);
        self.dirty = self.source != self.saved_source;
        rd.hl_key = None;
        self.invalidate_mindmap_layout();
        self.rebuild_matches();
        // The surface draws the document; the reader's window waits.
        if self.rich_shown() {
            self.rich.virt_stale = true;
        } else {
            self.rebuild_virt_here();
        }
    }

    /// Settles now when an edit is still pending (save, the source view, a
    /// link).
    pub(crate) fn rich_settle_now(&mut self) {
        if self.rich.doc.as_ref().is_some_and(|rd| rd.unsettled) {
            self.rich_settle();
        }
    }

    /// After any successful write: the disk text the bar held is stale.
    pub(super) fn rich_wrote(&mut self) {
        self.rich.disk_reads += 1;
        if let Some(rd) = self.rich.doc.as_mut() {
            rd.disk = None;
        }
    }

    /// After a successful write of `saved_source`.
    pub(super) fn rich_saved(&mut self) {
        if let Some(rd) = self.rich.doc.as_mut() {
            if rd.doc.markdown() == self.saved_source {
                rd.doc.mark_saved();
            }
            // Edits made while the write ran are still unsaved.
            if rd.unsettled {
                self.dirty = true;
            }
        }
        self.document_saved();
    }

    /// The one sync point for every way out of the source view (Esc, ⌘M,
    /// IPC, another file): the document takes the text edited there.
    pub(super) fn rich_sync_after_source(&mut self) {
        if self.rich.source_stale && self.editor.is_none() {
            self.reparse_source();
        }
    }

    /// Runs after every update: folds, style, search highlights, and the
    /// caret leaving with the surface.
    pub(super) fn rich_after_update(&mut self) {
        self.rich_sync_after_source();
        if self.rich.virt_stale && !self.rich_shown() {
            self.rich.virt_stale = false;
            self.rebuild_virt_here();
        }
        if self.rich.doc.is_none() {
            return;
        }
        let shown = self.rich_shown();
        let keys_taken = self.key_context_base().layer_owns_keys();
        let menu_open = self.context_menu.is_some();
        // A caret takes the digits: a pending ⌘K fold chord ends.
        if shown && !keys_taken && self.rich.doc.as_ref().is_some_and(|rd| rd.view.editing()) {
            self.fold_chord_pending = false;
        }
        let style = self.rich_style();
        let style_key = format!("{style:?}");
        let current = if self.search_pending {
            None
        } else {
            self.matches.get(self.match_idx)
        };
        let hl_key = Some((
            self.query.clone(),
            self.match_idx,
            self.matches.len(),
            current.is_some(),
        ));
        if shown {
            if let Some(position) = self.body_restore.take() {
                self.rich_restore(position);
            }
        }
        let Some(rd) = self.rich.doc.as_mut() else {
            return;
        };
        // Not shown, or a layer took the keys: the caret goes,
        // so no key is stranded on the surface (spec 6.1).
        if shown && keys_taken && menu_open && rd.parked.is_none() {
            rd.parked = rd.view.target();
        }
        if shown && !keys_taken {
            // The menu closed: its item set a caret of its own, or the
            // caret and the rows it took come back.
            if let Some(t) = rd.parked.take() {
                if !rd.view.editing() {
                    match t {
                        Target::Caret(p) => rd.view.set_caret(Some(p)),
                        Target::Range { start, end } => rd.view.set_selection(start, end),
                        Target::Block(_) => {}
                    }
                    rd.take_selection();
                    if let Some((id, a, h)) = rd.table_rows {
                        rd.select_table_rows(id, a, h);
                    }
                }
            }
        }
        if !shown || keys_taken {
            if rd.view.editing() {
                rd.view.set_caret(None);
                rd.doc.set_selection(None);
            }
            if !shown {
                rd.link = None;
                return;
            }
        }
        if rd.style_key != style_key {
            rd.style_key = style_key;
            rd.view.set_style(style);
        }
        if rd.folded != self.folded {
            rd.sync_rows(0..0, &self.ast, &self.folded);
            if !rd.view.editing() && rd.doc.selection().is_some() {
                rd.take_selection();
            }
        }
        if rd.hl_key != hl_key {
            rd.hl_key = hl_key;
            rd.view
                .set_highlights(rich_highlights(rd, &self.ast, &self.query, current));
        }
    }

    /// Opens the folds that hide the row of `node`.
    pub(super) fn rich_unfold(&mut self, node: NodeId) {
        let entry = self.rich.doc.as_ref().and_then(|rd| {
            let b = rd.group_of(rd.doc.index_of(node)?);
            (rd.groups[b].entries > 0).then(|| rd.entry_start(b))
        });
        if let Some(entry) = entry {
            self.unfold_to_reveal(entry);
            let Some(rd) = self.rich.doc.as_mut() else {
                return;
            };
            if rd.folded != self.folded {
                rd.sync_rows(0..0, &self.ast, &self.folded);
            }
        }
    }

    /// Puts the surface where a tab, the reading log or a history stop
    /// remembers it.
    fn rich_restore(&mut self, position: crate::reading_log::Position) {
        self.history.arriving = None;
        match position.place {
            // The surface is moved at once; what the jump returns only
            // follows the outline.
            Some(place) => drop(self.go_to_place(place)),
            None => {
                if let Some(rd) = self.rich.doc.as_ref() {
                    rd.view.scroll_to(position.fraction * rd.view.max_scroll());
                }
            }
        }
    }

    /// The `ast` index of the block at the top of the surface (scroll spy).
    pub(super) fn rich_top_entry(&self) -> Option<usize> {
        let rd = self.rich.doc.as_ref()?;
        let key = rd.view.row_at(rd.view.rest_scroll() + SPY_SLACK)?;
        let i = rd.doc.index_of(NodeId(key))?;
        let mut b = rd.group_of(i);
        // A block without entries (an empty paragraph): the one before.
        while rd.groups[b].entries == 0 {
            b = b.checked_sub(1)?;
        }
        Some(rd.entry_start(b))
    }

    /// [`App::jump_to`] on the surface: `ast` entry `entry`, or the spot in
    /// it, goes to where `landing` says and stays there while rows around
    /// it are laid out.
    pub(super) fn rich_jump(
        &mut self,
        entry: usize,
        spot: Spot,
        landing: Landing,
    ) -> Task<Message> {
        // A fold opened for the target must be in the rows first.
        self.rich_after_update();
        self.smooth_scroll.stop();
        crate::native_swipe::cut_momentum();
        let into = match (spot, self.ast.get(entry)) {
            (Spot::Line(at), Some((_, block))) => {
                let source = self.block_source(entry);
                crate::spot::source_line(block, source, None, at.text, at.line)
            }
            _ => 0,
        };
        let Some(rd) = self.rich.doc.as_ref() else {
            return Task::none();
        };
        let Some(b) = rd.group_of_entry(entry) else {
            self.end_slide();
            return Task::none();
        };
        let g = rd.groups[b];
        let nodes = &rd.doc.nodes()[g.start..g.start + g.nodes];
        let first = nodes[0].id().get();
        let (key, held) = match spot {
            Spot::Start => (first, HeldSpot::Start),
            Spot::Part { row, within } => {
                let node = &nodes[row.unwrap_or(0).min(nodes.len() - 1)];
                (node.id().get(), HeldSpot::Part(within))
            }
            Spot::Line(_) if into == 0 => (first, HeldSpot::Start),
            Spot::Line(_) => {
                let line = self
                    .block_lines
                    .get(entry)
                    .map_or(1, |line| line + into as u32);
                let (i, into) = rd.node_of_line(g, line);
                let node = &rd.doc.nodes()[i];
                (node.id().get(), node_line_spot(node, into))
            }
            Spot::Match { .. } => {
                let current = self.matches.get(self.match_idx);
                let marks = rich_highlights(rd, &self.ast, &self.query, current);
                match marks.into_iter().find(|(_, _, current)| *current) {
                    Some((key, range, _)) => (key, HeldSpot::Byte(range.start)),
                    // In a drawn block (a table, a callout): the block.
                    None => (first, HeldSpot::Start),
                }
            }
        };
        let jump = scroll_tasks::Jump {
            block: self.ast[entry].0,
            spot,
            landing,
        };
        let landing = match landing {
            Landing::Top => HeldAt::Top,
            Landing::Center => HeldAt::Center,
        };
        self.rich_slide_to(key, held, landing, jump);
        Task::batch([self.checkpoint_active_tab(), self.update_outline_spy(true)])
    }

    /// Slides the surface to a spot of row `key` for `jump`: the last
    /// stretch, after a cut close to a far target. It goes there at once
    /// when jumps do not glide, and for a remembered place.
    pub(super) fn rich_slide_to(
        &mut self,
        key: RowKey,
        spot: HeldSpot,
        landing: HeldAt,
        jump: scroll_tasks::Jump,
    ) {
        let Some(rd) = self.rich.doc.as_ref() else {
            return;
        };
        if !self.glides() || matches!(jump.spot, Spot::Part { .. }) {
            rd.view.hold(key, spot, landing);
            return;
        }
        let view_h = rd.view.viewport_height();
        let reach = view_h * smooth_scroll::GLIDE_MAX_VIEWS;
        if let Some(distance) = rd.view.slide_to(key, spot, landing, reach) {
            self.smooth_scroll.slide(distance, view_h, jump);
        }
    }

    /// One frame of a jump's slide on the surface.
    pub(super) fn rich_slide_frame(
        &mut self,
        jump: scroll_tasks::Jump,
        now: std::time::Instant,
    ) -> Task<Message> {
        let dy = self.smooth_scroll.step(now);
        let left = (self.rich.doc.as_ref()).and_then(|rd| rd.view.slide_by(dy));
        let Some(left) = left else {
            // The reader scrolled, or the page was laid out anew.
            self.smooth_scroll.stop();
            return Task::none();
        };
        self.last_scroll_at = Some(std::time::Instant::now());
        let _ = self.smooth_scroll.aim(jump, left);
        if !self.smooth_scroll.is_active() {
            self.end_slide();
        }
        Task::none()
    }

    /// Ends a glide; a jump under way on the surface lands at once.
    pub(super) fn end_slide(&mut self) {
        self.smooth_scroll.stop();
        if let Some(rd) = self.rich.doc.as_ref() {
            rd.view.land();
        }
    }

    /// The place at the surface's top line, for [`App::place_now`].
    pub(super) fn rich_place(&self) -> Option<crate::reading_log::Place> {
        let rd = self.rich.doc.as_ref()?;
        if rd.view.rest_scroll() <= 0.0 {
            return None;
        }
        let (key, within) = rd.view.top_spot()?;
        let i = rd.doc.index_of(NodeId(key))?;
        let b = rd.group_of(i);
        let g = rd.groups[b];
        let entry = rd.entry_start(b).min(self.ast.len().checked_sub(1)?);
        Some(crate::reading_log::Place {
            block: self.block_key(entry),
            line: *self.block_lines.get(entry)?,
            row: (g.nodes > 1).then_some((i - g.start) as u32),
            within,
        })
    }

    /// How far down the surface is, as a share of what it can scroll.
    pub(super) fn rich_fraction(&self) -> f32 {
        let Some(rd) = self.rich.doc.as_ref() else {
            return 0.0;
        };
        let max = rd.view.max_scroll();
        if max <= 0.0 {
            return 0.0;
        }
        crate::tabs::normalize_position(rd.view.rest_scroll() / max)
    }

    /// The source line at the top of the surface.
    pub(super) fn rich_top_line(&self) -> Option<u32> {
        let rd = self.rich.doc.as_ref()?;
        let below = SPY_SLACK + 1.0;
        let key = rd.view.row_at(rd.view.rest_scroll() + below)?;
        let i = rd.doc.index_of(NodeId(key))?;
        let node = &rd.doc.nodes()[i];
        let into = match (node_text(node), rd.view.byte_at_top(key, below)) {
            (Some(text), Some(byte)) => {
                let breaks = text[..byte.min(text.len())].matches('\n').count();
                breaks + usize::from(breaks > 0 && is_fenced(node))
            }
            _ => {
                let (top, height) = rd.view.row_extent(key)?;
                let share = (rd.view.rest_scroll() + below - top) / height.max(1.0);
                (share.clamp(0.0, 0.99) * node_lines(node) as f32) as usize
            }
        };
        let start = rd.doc.offsets()[i];
        Some(rd.lines.line_for_byte(start) + into as u32)
    }

    /// Search hits in `entry` above the surface's top row, so a search
    /// starts at the first one from the line being read.
    pub(super) fn rich_hits_above(&self, entry: usize, row: usize) -> usize {
        let Some(rd) = self.rich.doc.as_ref() else {
            return 0;
        };
        let Some(b) = rd.group_of_entry(entry) else {
            return 0;
        };
        let g = rd.groups[b];
        rd.doc.nodes()[g.start..g.start + row.min(g.nodes)]
            .iter()
            .filter_map(node_text)
            .map(|text| crate::search::find_all(text, &self.query).len())
            .sum()
    }

    /// Whether the first row of `ast` entry `entry` is in the viewport.
    pub(super) fn rich_entry_on_screen(&self, entry: usize) -> bool {
        let Some(rd) = self.rich.doc.as_ref() else {
            return false;
        };
        rd.group_of_entry(entry)
            .and_then(|b| rd.view.row_extent(rd.key_of(rd.groups[b].start)))
            .is_some_and(|(top, _)| {
                let scroll = rd.view.scroll();
                top >= scroll - 1.0 && top < scroll + rd.view.viewport_height()
            })
    }

    /// Scroll offset, furthest offset and height of the surface.
    pub(super) fn rich_extent(&self) -> Option<(f32, f32, f32)> {
        let view = &self.rich.doc.as_ref()?.view;
        Some((view.scroll(), view.max_scroll(), view.viewport_height()))
    }
}

/// The text a node shows as rows of its own.
fn node_text(node: &doc::Node) -> Option<&str> {
    match (node.kind(), node.rich()) {
        (Kind::Code { text, .. }, _) => Some(text),
        (_, Some(rich)) => Some(rich.text()),
        _ => None,
    }
}

/// The line of ``` before a code block's text.
pub(super) fn is_fenced(node: &doc::Node) -> bool {
    matches!(node.kind(), Kind::Code { .. }) && node.raw().trim_start().starts_with(['`', '~'])
}

fn node_lines(node: &doc::Node) -> usize {
    node.raw().trim_end().lines().count().max(1)
}

/// The spot of a node that shows line `into` of its source.
fn node_line_spot(node: &doc::Node, into: usize) -> HeldSpot {
    let Some(text) = node_text(node) else {
        return HeldSpot::Part(into as f32 / node_lines(node) as f32);
    };
    match into.saturating_sub(usize::from(is_fenced(node))) {
        0 => HeldSpot::Start,
        breaks => match text.match_indices('\n').nth(breaks - 1) {
            Some((at, _)) => HeldSpot::Byte(at + 1),
            None => HeldSpot::Part(into as f32 / node_lines(node) as f32),
        },
    }
}

/// The bytes where `old` and `new` differ, widened to whitespace (or the
/// ends) so word counts over the span add up: (start, end in `old`, end in
/// `new`). Text outside the span is the same in both.
fn changed_span(old: &str, new: &str) -> (usize, usize, usize) {
    let (a, b) = (old.as_bytes(), new.as_bytes());
    let n = a.len().min(b.len());
    let mut p = 0;
    while p + 64 <= n && a[p..p + 64] == b[p..p + 64] {
        p += 64;
    }
    while p < n && a[p] == b[p] {
        p += 1;
    }
    let room = n - p;
    let mut s = 0;
    while s + 64 <= room && a[a.len() - s - 64..a.len() - s] == b[b.len() - s - 64..b.len() - s] {
        s += 64;
    }
    while s < room && a[a.len() - s - 1] == b[b.len() - s - 1] {
        s += 1;
    }
    // Back to a character boundary, then to just after whitespace.
    while !(old.is_char_boundary(p) && new.is_char_boundary(p)) {
        p -= 1;
    }
    let start = old[..p]
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    let (mut oe, mut ne) = (old.len() - s, new.len() - s);
    while !(old.is_char_boundary(oe) && new.is_char_boundary(ne)) {
        oe += 1;
        ne += 1;
    }
    let more = old[oe..]
        .char_indices()
        .find(|(_, c)| c.is_whitespace())
        .map_or(old.len() - oe, |(i, _)| i);
    (start, oe + more, ne + more)
}

/// Edits of text with a caret or a text-to-text range (the document's
/// selection is set).
fn target_in_code(doc: &Document, target: &Target) -> bool {
    match target {
        Target::Caret(p) => is_code(doc, p.key),
        Target::Range { start, end } => is_code(doc, start.key) || is_code(doc, end.key),
        Target::Block(key) => is_code(doc, *key),
    }
}

fn is_code(doc: &Document, key: RowKey) -> bool {
    doc.node(NodeId(key))
        .is_some_and(|n| matches!(n.kind(), Kind::Code { .. }))
}

/// The PNG on the macOS clipboard (a TIFF one converted), if any.
#[cfg(target_os = "macos")]
fn clipboard_png() -> Option<Vec<u8>> {
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardTypePNG,
        NSPasteboardTypeTIFF,
    };
    let board = NSPasteboard::generalPasteboard();
    // SAFETY: AppKit's pasteboard type constants are immutable statics.
    let (png, tiff) = unsafe { (NSPasteboardTypePNG, NSPasteboardTypeTIFF) };
    if let Some(data) = board.dataForType(png) {
        return Some(data.to_vec());
    }
    let data = board.dataForType(tiff)?;
    let rep = NSBitmapImageRep::imageRepWithData(&data)?;
    // SAFETY: an empty property dictionary is valid for PNG output.
    let out = unsafe {
        rep.representationUsingType_properties(
            NSBitmapImageFileType::PNG,
            &objc2_foundation::NSDictionary::new(),
        )
    }?;
    Some(out.to_vec())
}

/// Reading clipboard images is macOS-only for now.
#[cfg(not(target_os = "macos"))]
fn clipboard_png() -> Option<Vec<u8>> {
    None
}

/// The local wall-clock time, for pasted image names (UTC off Unix).
fn local_timestamp() -> doc::ImageTimestamp {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    #[cfg(unix)]
    {
        let t = secs as libc::time_t;
        // SAFETY: `localtime_r` writes only into `tm`.
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        if !unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
            return doc::ImageTimestamp {
                year: tm.tm_year + 1900,
                month: (tm.tm_mon + 1) as u8,
                day: tm.tm_mday as u8,
                hour: tm.tm_hour as u8,
                minute: tm.tm_min as u8,
                second: tm.tm_sec as u8,
            };
        }
    }
    // Civil date from days (Howard Hinnant's algorithm), in UTC.
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    doc::ImageTimestamp {
        year,
        month,
        day,
        hour: (rem / 3600) as u8,
        minute: (rem / 60 % 60) as u8,
        second: (rem % 60) as u8,
    }
}

/// A block source without the newlines before and after it, and those.
fn split_pad(source: &str) -> (&str, (String, String)) {
    let body = source.trim_matches('\n');
    if body.is_empty() {
        return ("", (String::new(), String::new()));
    }
    let lead = source.len() - source.trim_start_matches('\n').len();
    let trail = source.len() - source.trim_end_matches('\n').len();
    (
        body,
        (
            source[..lead].to_string(),
            source[source.len() - trail..].to_string(),
        ),
    )
}

/// The hash of the first diagram among `blocks`.
fn diagram_hash(blocks: &[(BlockId, Block)]) -> Option<u64> {
    blocks.iter().find_map(|(_, b)| match b {
        Block::Diagram { hash, .. } => Some(*hash),
        _ => None,
    })
}

/// A diagram block's preview with its source editor below, and the
/// error of the last render under that.
fn src_editor<'a>(
    preview: Element<'a, Message>,
    s: &'a SrcEditor,
    label: &'static str,
    pal: &Palette,
    typ: &crate::theme::Typography,
) -> Element<'a, Message> {
    // One card (Min's design A, 2026-12-05): the preview on top, a hairline,
    // then the source on a darker strip (the page's surface) with its language and how to leave.
    let pal = *pal;
    let field = iced::widget::text_editor(&s.content)
        .id(App::rich_src_input_id())
        .on_action(Message::RichSrcAction)
        .font(iced::Font::MONOSPACE)
        .size(typ.code_size)
        .padding(Padding::from([4, 0]))
        .height(Length::Shrink)
        .style(move |_, _| iced::widget::text_editor::Style {
            background: iced::Color::TRANSPARENT.into(),
            border: iced::Border::default(),
            placeholder: pal.subtle,
            value: pal.fg,
            selection: pal.selection,
        });
    let hint = iced::widget::text(format!("{label} · Esc"))
        .size(11)
        .color(pal.subtle);
    let src_row = iced::widget::row![field, hint]
        .spacing(12)
        .align_y(iced::Alignment::Center);
    let mut src_col = iced::widget::column![src_row].spacing(4);
    if let Some(e) = &s.error {
        src_col = src_col.push(
            iced::widget::text(format!("⚠ {e}"))
                .size(12)
                .color(pal.muted),
        );
    }
    let strip = container(src_col)
        .padding(Padding::from([8, 14]))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(pal.surface.into()),
            border: iced::Border {
                radius: iced::border::Radius {
                    top_left: 0.0,
                    top_right: 0.0,
                    bottom_right: 9.0,
                    bottom_left: 9.0,
                },
                ..Default::default()
            },
            ..Default::default()
        });
    let hairline = container(Space::new().height(1))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(pal.code_border.into()),
            ..Default::default()
        });
    container(iced::widget::column![
        container(preview).padding(Padding::from([10, 12])),
        hairline,
        strip
    ])
    .width(Length::Fill)
    .clip(true)
    .style(move |_| container::Style {
        background: Some(pal.code_bg.into()),
        border: iced::Border {
            color: pal.code_border,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    })
    .into()
}

fn is_table(doc: &Document, key: RowKey) -> bool {
    doc.node(NodeId(key))
        .is_some_and(|n| matches!(n.kind(), Kind::Table(_)))
}

/// Each cell of table `t` in reading order (the header first), `cols`
/// a row; a short row gets empty cells, as the reader draws it.
fn table_cells(t: &doc::Table) -> impl Iterator<Item = Option<&doc::Rich>> + '_ {
    let cols = t.cols().max(1);
    (0..t.row_count()).flat_map(move |row| (0..cols).map(move |col| t.cell(CellPos { row, col })))
}

/// The start and length of each cell in a table row's text.
pub(super) fn table_starts(t: &doc::Table) -> Vec<(usize, usize)> {
    let mut at = 0;
    table_cells(t)
        .map(|c| {
            let len = c.map_or(0, |c| c.len());
            let out = (at, len);
            at += len + 1;
            out
        })
        .collect()
}

/// The cell holding row byte `byte`: its index, start and length.
fn table_cell_of(t: &doc::Table, byte: usize) -> Option<(usize, usize, usize)> {
    table_starts(t)
        .into_iter()
        .enumerate()
        .find(|(_, (s, l))| byte >= *s && byte <= s + l)
        .map(|(k, (s, l))| (k, s, l))
}

/// The surface row of a table: its cells joined by `TABLE_SEP` (a tab in a
/// cell shows as a space), the header bold.
fn table_content(t: &doc::Table) -> RowContent {
    let cols = t.cols().max(1);
    let mut text = String::new();
    let mut runs = Vec::new();
    for (k, cell) in table_cells(t).enumerate() {
        if k > 0 {
            text.push(edit::rows::TABLE_SEP as char);
            runs.push((1, InlineStyle::default()));
        }
        let Some(cell) = cell else { continue };
        for (r, m) in cell.runs() {
            let mut st = inline_style(m);
            st.bold |= k < cols;
            text.push_str(&cell.text()[r.clone()].replace('\t', " "));
            runs.push((r.len(), st));
        }
    }
    RowContent::Text {
        role: TextRole::Table {
            cols: cols.min(u16::MAX as usize) as u16,
        },
        text,
        runs,
        breaks: Vec::new(),
        aligns: t
            .align
            .iter()
            .map(|a| match a {
                doc::Alignment::None => crate::ast::Align::None,
                doc::Alignment::Left => crate::ast::Align::Left,
                doc::Alignment::Center => crate::ast::Align::Center,
                doc::Alignment::Right => crate::ast::Align::Right,
            })
            .collect(),
    }
}

/// An edit of `range` (row bytes) inside table `id` (`caret`: the range
/// is a caret there). Tab, ⇧Tab and Enter move between cells; Tab in the
/// last cell and Enter in the last row add a row (decision row 113).
fn table_edit(
    rd: &mut RichDoc,
    edit: &Edit,
    id: NodeId,
    range: Range<usize>,
    caret: Option<TextPos>,
) -> Option<Change> {
    let t = match rd.doc.node(id)?.kind() {
        Kind::Table(t) => t.clone(),
        _ => return None,
    };
    let cols = t.cols().max(1);
    let rows = t.row_count();
    let starts = table_starts(&t);
    let (k, start, len) = table_cell_of(&t, range.start)?;
    if range.end > start + len {
        return None;
    }
    let cell = CellPos {
        row: k / cols,
        col: k % cols,
    };
    let local = range.start - start..range.end - start;
    let target = TableSelection {
        node: id,
        cell,
        anchor: local.start,
        head: local.end,
    };
    if rd.doc.table_selection() != Some(target) {
        rd.doc.set_table_selection(Some(target));
    }
    let to_cell = |doc: &mut Document, k: usize, at_end: bool| {
        let cell = CellPos {
            row: k / cols,
            col: k % cols,
        };
        let byte = if at_end {
            starts.get(k).map_or(0, |c| c.1)
        } else {
            0
        };
        doc.set_table_selection(Some(TableSelection::caret(id, cell, byte)));
    };
    let add_row = |doc: &mut Document, col: usize| {
        let change = doc.insert_row(id, rows)?;
        let cell = CellPos { row: rows, col };
        doc.set_table_selection(Some(TableSelection::caret(id, cell, 0)));
        Some(change)
    };
    let row_empty =
        |row: usize| (0..cols).all(|col| t.cell(CellPos { row, col }).is_none_or(|c| c.is_empty()));
    let table_empty = || (0..rows).all(row_empty);
    let doc = &mut rd.doc;
    match edit {
        Edit::Paste(s) if !local.is_empty() && doc::is_pasteable_url(s) => doc.set_link(s.trim()),
        Edit::Paste(s) if parse_table_grid(s).is_some() => {
            let grid = parse_table_grid(s).unwrap_or_default();
            doc.paste_table_grid(id, cell, &grid)
        }
        Edit::Insert(s) | Edit::Paste(s) => {
            doc.edit_cell(id, cell, local, &s.replace(['\t', '\n', '\r'], " "))
        }
        Edit::Backspace
        | Edit::Delete
        | Edit::DeleteWordBack
        | Edit::DeleteWordForward
        | Edit::DeleteLineBack
        | Edit::DeleteLineForward
        | Edit::Cut => {
            if !local.is_empty() {
                return doc.edit_cell(id, cell, local, "");
            }
            let p = caret?;
            if matches!(edit, Edit::Cut) {
                return None;
            }
            // ⌫ at (0, 0) of an all-empty table deletes the empty table.
            if matches!(
                edit,
                Edit::Backspace | Edit::DeleteWordBack | Edit::DeleteLineBack
            ) && cell.row == 0
                && cell.col == 0
                && local.start == 0
                && table_empty()
            {
                return rd.doc.delete_table(id);
            }
            // ⌫ at the start of an empty body row deletes the row, as ⌫
            // removes an empty list item; the caret goes to the end of
            // the row above (Min, 2026-12-05).
            if matches!(
                edit,
                Edit::Backspace | Edit::DeleteWordBack | Edit::DeleteLineBack
            ) && cell.row >= 1
                && cell.col == 0
                && local.start == 0
                && row_empty(cell.row)
            {
                let up = CellPos {
                    row: cell.row - 1,
                    col: cols - 1,
                };
                let end = t.cell(up).map_or(0, |c| c.len());
                return rd.doc.delete_row_then(id, cell.row, Some((up, end)));
            }
            let to = delete_target(&rd.view, p, edit)?;
            if to.key != p.key || to.byte < start || to.byte > start + len {
                return None;
            }
            let (a, b) = (to.byte.min(p.byte), to.byte.max(p.byte));
            rd.doc.edit_cell(id, cell, a - start..b - start, "")
        }
        Edit::Indent if k + 1 < starts.len() => {
            to_cell(doc, k + 1, true);
            None
        }
        Edit::Indent => add_row(doc, 0),
        Edit::Outdent => {
            if k > 0 {
                to_cell(doc, k - 1, true);
            }
            None
        }
        Edit::CmdEnter => doc.exit_table(id),
        // Shift+Enter moves up one row in the same column (symmetric with Enter).
        Edit::LineBreak if cell.row > 0 => {
            to_cell(doc, k - cols, true);
            None
        }
        Edit::Enter if cell.row + 1 < rows => {
            to_cell(doc, k + cols, true);
            None
        }
        // Enter on an empty last row drops it and leaves the table, as a
        // second Enter leaves a list or a code block (Min, 2026-12-05).
        Edit::Enter if cell.row >= 1 && row_empty(cell.row) => {
            doc.exit_table_dropping_row(id, cell.row)
        }
        Edit::Enter => add_row(doc, cell.col),
        Edit::ToggleMark(_) | Edit::SetLink(_) | Edit::SetFormula(_) => text_edit(rd, edit, None),
        _ => None,
    }
}

/// Parses clipboard text containing tabs or multiple lines (e.g. copied from
/// Excel, Google Sheets, or Notion) into a 2D cell grid; single-cell text
/// returns `None` so normal inline cell paste applies.
fn parse_table_grid(raw: &str) -> Option<Vec<Vec<String>>> {
    let trimmed = raw.trim_end_matches(&['\r', '\n'][..]);
    if !trimmed.contains('\t') && !trimmed.contains('\n') && !trimmed.contains('\r') {
        return None;
    }
    let normalized = trimmed.replace("\r\n", "\n").replace('\r', "\n");
    let rows: Vec<Vec<String>> = normalized
        .split('\n')
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect();
    let multi = rows.len() > 1 || rows.iter().any(|r| r.len() > 1);
    multi.then_some(rows)
}

fn delete_target(view: &View, p: TextPos, edit: &Edit) -> Option<TextPos> {
    match edit {
        Edit::Backspace => view.grapheme_step(p, false),
        Edit::Delete => view.grapheme_step(p, true),
        Edit::DeleteWordBack => view.motion_step(p, edit::Motion::WordLeft),
        Edit::DeleteWordForward => view.motion_step(p, edit::Motion::WordRight),
        Edit::DeleteLineBack => view.motion_step(p, edit::Motion::LineStart),
        Edit::DeleteLineForward => view.motion_step(p, edit::Motion::LineEnd),
        _ => None,
    }
}

fn is_forward_delete(edit: &Edit) -> bool {
    matches!(
        edit,
        Edit::Delete | Edit::DeleteWordForward | Edit::DeleteLineForward
    )
}

/// An edit of `range` inside code node `id` (`caret`: the range is a
/// caret there). Marks, links and the `/` menu do nothing in code.
fn code_edit(
    rd: &mut RichDoc,
    edit: &Edit,
    id: NodeId,
    range: Range<usize>,
    caret: Option<TextPos>,
) -> Option<Change> {
    let text = match rd.doc.node(id)?.kind() {
        Kind::Code { text, .. } => text.clone(),
        _ => return None,
    };
    let range = range.start.min(text.len())..range.end.min(text.len());
    let doc = &mut rd.doc;
    match edit {
        Edit::Insert(s) | Edit::Paste(s) => doc.edit_block_text(id, range, s),
        Edit::CmdEnter => doc.exit_code_block(id, false),
        Edit::Enter | Edit::LineBreak => {
            // A second Enter on the empty last line leaves the block and
            // drops that line.
            let on_empty_last = range.is_empty()
                && range.start == text.len()
                && text.ends_with('\n')
                && matches!(edit, Edit::Enter);
            if on_empty_last {
                doc.exit_code_block(id, true)
            } else {
                doc.edit_block_text(id, range, "\n")
            }
        }
        Edit::Backspace
        | Edit::Delete
        | Edit::DeleteWordBack
        | Edit::DeleteWordForward
        | Edit::DeleteLineBack
        | Edit::DeleteLineForward
        | Edit::Cut => {
            if !range.is_empty() {
                return doc.edit_block_text(id, range, "");
            }
            let p = caret?;
            if matches!(edit, Edit::Cut) {
                return None;
            }
            match delete_target(&rd.view, p, edit) {
                Some(to) => {
                    let (a, b) = (to.byte.min(p.byte), to.byte.max(p.byte));
                    rd.doc.edit_block_text(id, a..b, "")
                }
                // Backspace or Delete in an empty code block turns it into an
                // empty paragraph so another Backspace/Delete removes it; at
                // the edge of a non-empty code block it does nothing.
                None if text.is_empty() => rd.doc.unwrap_code_to_paragraph(id),
                None => None,
            }
        }
        Edit::Indent => doc.indent_code_lines(id, range, doc::Dir::Right),
        Edit::Outdent => doc.indent_code_lines(id, range, doc::Dir::Left),
        _ => None,
    }
}

fn text_edit(rd: &mut RichDoc, edit: &Edit, caret: Option<TextPos>) -> Option<Change> {
    match edit {
        Edit::Insert(s) => rd.doc.insert_text(s),
        Edit::Paste(s) => paste(rd, s),
        Edit::Enter => rd.doc.split(),
        Edit::CmdEnter => {
            let id = caret
                .map(|c| NodeId(c.key))
                .or_else(|| rd.doc.selection().map(|s| s.head.node))?;
            if rd.doc.node(id).is_some_and(|n| n.syntax.task.is_some()) {
                rd.doc.toggle_task(Some(id))
            } else {
                None
            }
        }
        Edit::Backspace
        | Edit::Delete
        | Edit::DeleteWordBack
        | Edit::DeleteWordForward
        | Edit::DeleteLineBack
        | Edit::DeleteLineForward
        | Edit::Cut => {
            let Some(p) = caret else {
                return rd.doc.delete(None);
            };
            if matches!(edit, Edit::Cut) {
                return None;
            }
            let forward = is_forward_delete(edit);
            match delete_target(&rd.view, p, edit) {
                Some(to) => rd.doc.delete(Some(pos(to))),
                None if forward => rd.doc.join_forward().or_else(|| {
                    select_adjacent_embed(rd, p.key, true);
                    None
                }),
                None => rd.doc.join_backward().or_else(|| {
                    select_adjacent_embed(rd, p.key, false);
                    None
                }),
            }
        }
        Edit::ToggleMark(m) => rd.doc.toggle_mark(mark_kind(*m)),
        Edit::Undo | Edit::Redo => None,
        Edit::Indent => rd.doc.indent(),
        Edit::Outdent => rd.doc.outdent(),
        Edit::LineBreak => rd.doc.insert_line_break(),
        Edit::SetLink(Some(url)) => rd.doc.set_link(url),
        Edit::SetLink(None) => rd.doc.remove_link(),
        Edit::SetFormula(tex) => rd.doc.set_formula(tex),
        Edit::MoveUnitUp
        | Edit::MoveUnitDown
        | Edit::Convert(_)
        | Edit::InsertBlock(_)
        | Edit::DuplicateUnit
        | Edit::DeleteUnit
        | Edit::MoveUnitTo { .. } => None,
    }
}

/// When Backspace/Delete at the boundary of a text row hits a non-text embed
/// (`Diagram`/Math, `Image`, `Opaque`), a non-empty `Code` block, or a
/// non-empty `Table`, select that block as `Target::Block` so a second
/// Backspace/Delete removes it cleanly with the keyboard.
fn select_adjacent_embed(rd: &mut RichDoc, key: RowKey, forward: bool) {
    let Some(i) = rd.doc.index_of(NodeId(key)) else {
        return;
    };
    let adj = if forward {
        i.checked_add(1).filter(|&j| j < rd.doc.nodes().len())
    } else {
        i.checked_sub(1)
    };
    let Some(adj) = adj else {
        return;
    };
    let node = &rd.doc.nodes()[adj];
    if matches!(
        node.kind(),
        Kind::Diagram { .. }
            | Kind::Image { .. }
            | Kind::Opaque
            | Kind::Code { .. }
            | Kind::Table(_)
    ) {
        let id = node.id();
        rd.doc
            .set_selection(Some(Selection::caret(Pos { node: id, byte: 0 })));
        rd.view.set_block(id.0);
    }
}

/// Plain text pasted line by line: a line end splits the node (M1; a
/// Markdown paste is M2, spec 6.7).
fn paste(rd: &mut RichDoc, text: &str) -> Option<Change> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut change: Option<Change> = None;
    let join = |a: Option<Change>, b: Option<Change>| match (a, b) {
        (Some(a), Some(b)) => Some(union(a, b)),
        (a, b) => a.or(b),
    };
    for (k, line) in text.split('\n').enumerate() {
        if k > 0 {
            let c = rd.doc.split();
            change = join(change, c);
        }
        if !line.is_empty() {
            let c = rd.doc.insert_text(line);
            change = join(change, c);
        }
    }
    if change.is_none() && !text.is_empty() {
        change = rd.doc.delete(None);
    }
    change
}

fn union(a: Change, b: Change) -> Change {
    let mut removed = a.removed;
    removed.extend(b.removed);
    Change {
        range: a.range.start.min(b.range.start)..a.range.end.max(b.range.end),
        removed,
        inserted: b.inserted,
    }
}

fn source_unit_contains(doc: &Document, source: NodeId, candidate: NodeId) -> bool {
    if candidate == source {
        return true;
    }
    let Some(src_idx) = doc.index_of(source) else {
        return false;
    };
    let Some(cand_idx) = doc.index_of(candidate) else {
        return false;
    };
    if cand_idx < src_idx {
        return false;
    }
    let src_path = doc.nodes()[src_idx].path();
    let prev_path = src_idx
        .checked_sub(1)
        .and_then(|i| doc.nodes().get(i))
        .map(|n| n.path());
    let Some(d) = (0..src_path.len()).rev().find(|&d| {
        matches!(src_path[d], Container::Item { .. })
            && prev_path.and_then(|p| p.get(d)) != Some(&src_path[d])
    }) else {
        return false;
    };
    doc.nodes()[src_idx..=cand_idx]
        .iter()
        .all(|n| n.path().get(d) == Some(&src_path[d]))
}

fn container_path_at_level_depth(
    path: &[Container],
    next_path: Option<&[Container]>,
    depth: usize,
) -> Vec<Container> {
    if depth == 0 {
        return Vec::new();
    }
    let mut seen = 0usize;
    for (idx, c) in path.iter().enumerate() {
        match c {
            Container::Quote { .. } => {
                seen += 1;
                if seen == depth {
                    return path[..=idx].to_vec();
                }
            }
            Container::Item { .. } => {
                seen += 1;
                if seen == depth {
                    // If the following block is still inside this same Item
                    // (e.g. a continuation paragraph), stay inside the Item.
                    let same_item =
                        next_path.is_some_and(|np| np.get(..=idx) == Some(&path[..=idx]));
                    return if same_item {
                        path[..=idx].to_vec()
                    } else {
                        path[..idx].to_vec()
                    };
                }
            }
            Container::List { .. } => {}
        }
    }
    Vec::new()
}

fn drop_target_for(
    doc: &Document,
    source: NodeId,
    before: Option<RowKey>,
    depth: Option<usize>,
) -> Option<doc::DropTarget> {
    if let Some(d) = depth {
        if d == 0 {
            return match before {
                Some(key) => {
                    let next_node = doc.node(NodeId(key))?;
                    let prev_node = doc
                        .index_of(NodeId(key))
                        .and_then(|i| i.checked_sub(1))
                        .and_then(|i| doc.nodes().get(i));
                    if source_unit_contains(doc, source, next_node.id()) {
                        if let Some(prev) =
                            prev_node.filter(|p| !source_unit_contains(doc, source, p.id()))
                        {
                            return Some(doc::DropTarget {
                                node: prev.id(),
                                before: false,
                                path: Vec::new(),
                            });
                        }
                    }
                    Some(doc::DropTarget {
                        node: NodeId(key),
                        before: true,
                        path: Vec::new(),
                    })
                }
                None => doc.nodes().last().map(|last| doc::DropTarget {
                    node: last.id(),
                    before: false,
                    path: Vec::new(),
                }),
            };
        }
        let prev = match before {
            Some(key) => {
                let next_idx = doc.index_of(NodeId(key))?;
                next_idx.checked_sub(1).and_then(|i| doc.nodes().get(i))?
            }
            None => doc.nodes().last()?,
        };
        let next_node = before.and_then(|key| doc.node(NodeId(key)));
        let path = container_path_at_level_depth(prev.path(), next_node.map(|n| n.path()), d);
        if matches!(
            doc.node(source).and_then(|s| s.path().last()),
            Some(c @ Container::Item { .. }) if path.contains(c)
        ) {
            return None;
        }
        if let Some(key) = before {
            if source_unit_contains(doc, source, prev.id())
                && next_node.is_some_and(|n| !source_unit_contains(doc, source, n.id()))
            {
                return Some(doc::DropTarget {
                    node: NodeId(key),
                    before: true,
                    path,
                });
            }
        }
        return Some(doc::DropTarget {
            node: prev.id(),
            before: false,
            path,
        });
    }
    if let Some(key) = before {
        let node = doc.node(NodeId(key))?;
        let path = if matches!(node.path().last(), Some(Container::Item { .. })) {
            node.path()[..node.path().len() - 1].to_vec()
        } else {
            node.path().to_vec()
        };
        Some(doc::DropTarget {
            node: NodeId(key),
            before: true,
            path,
        })
    } else {
        let last = doc.nodes().last()?;
        Some(doc::DropTarget {
            node: last.id(),
            before: false,
            path: Vec::new(),
        })
    }
}

fn reveal_row_in_view(view: &edit::View, key: RowKey) {
    let vh = view.viewport_height();
    if vh <= 0.0 {
        return;
    }
    if let Some((top, h)) = view.row_extent(key) {
        let scroll = view.scroll();
        let margin = 16.0_f32.min(vh * 0.25);
        if top < scroll + margin {
            view.scroll_to((top - margin).max(0.0));
        } else if h <= vh && top + h > scroll + vh - margin {
            view.scroll_to(top + h - vh + margin);
        }
    }
}

fn empty_paragraph(rd: &mut RichDoc, text: &str) -> doc::Node {
    let id = rd.doc.new_id();
    doc::Node {
        id,
        path: Vec::new(),
        kind: Kind::Text {
            role: Role::Paragraph,
            rich: doc::Rich::plain(text),
        },
        raw: String::new(),
        gap: String::new(),
        dirty: true,
        syntax: doc::Syntax::default(),
    }
}

/// An edit on an embedded row selected as a whole (spec 4.5): Backspace,
/// Delete and Cut remove it; typing and paste replace it with a paragraph; Enter
/// adds a row after it.
fn block_edit(rd: &mut RichDoc, key: RowKey, edit: &Edit) -> Option<Change> {
    let i = rd.doc.index_of(NodeId(key))?;
    let gap = rd.doc.nodes()[i].gap().to_string();
    match edit {
        Edit::Backspace
        | Edit::Delete
        | Edit::DeleteWordBack
        | Edit::DeleteWordForward
        | Edit::DeleteLineBack
        | Edit::DeleteLineForward
        | Edit::Cut => {
            // The caret goes to the end of the text before, else the start
            // of the text after.
            let nodes = rd.doc.nodes();
            let before = nodes[..i].iter().rev().find(|n| n.is_text()).map(|n| Pos {
                node: n.id(),
                byte: n.rich().map_or(0, |r| r.len()),
            });
            let after = nodes[i + 1..].iter().find(|n| n.is_text()).map(|n| Pos {
                node: n.id(),
                byte: 0,
            });
            let caret = if is_forward_delete(edit) {
                after.or(before)
            } else {
                before.or(after)
            };
            let kept: Vec<doc::Node> = if gap.trim().is_empty() {
                Vec::new()
            } else {
                // Text the format keeps in the gap (definitions) stays.
                let mut p = empty_paragraph(rd, "");
                p.gap = gap;
                vec![p]
            };
            let c = rd.doc.replace(
                i..i + 1,
                kept,
                caret.map(Selection::caret),
                EditKind::Delete,
            );
            if rd.doc.selection().is_none() {
                // Nothing else was text: the paragraph `replace` added.
                if let Some(n) = rd.doc.nodes().iter().find(|n| n.is_text()) {
                    let id = n.id();
                    rd.doc
                        .set_selection(Some(Selection::caret(Pos { node: id, byte: 0 })));
                }
            }
            Some(c)
        }
        Edit::Insert(s) | Edit::Paste(s) => {
            let first = s.replace("\r\n", "\n");
            let (line, rest) = first.split_once('\n').unwrap_or((first.as_str(), ""));
            let mut p = empty_paragraph(rd, line);
            p.gap = gap;
            let id = p.id;
            let caret = Selection::caret(Pos {
                node: id,
                byte: line.len(),
            });
            let c = rd
                .doc
                .replace(i..i + 1, vec![p], Some(caret), EditKind::Typing);
            if rest.is_empty() {
                return Some(c);
            }
            let more = paste(rd, &format!("\n{rest}"));
            Some(match more {
                Some(m) => union(c, m),
                None => c,
            })
        }
        // An image or a rule: Enter goes on below it. The others have an
        // editor to open (`rich_edit`).
        Edit::Enter => rd.doc.insert_paragraph(NodeId(key), true, true),
        _ => None,
    }
}

/// A range with an end on an embedded row (`Target::Range` may end on an
/// embed, byte 0): the embeds and the selected text go; the text outside
/// the selection stays in its nodes.
fn range_with_embeds(
    rd: &mut RichDoc,
    start: TextPos,
    end: TextPos,
    edit: &Edit,
    copied: Option<&doc::Fragment>,
) -> Option<Change> {
    if !matches!(
        edit,
        Edit::Backspace
            | Edit::Delete
            | Edit::DeleteWordBack
            | Edit::DeleteWordForward
            | Edit::DeleteLineBack
            | Edit::DeleteLineForward
            | Edit::Cut
            | Edit::Insert(_)
            | Edit::Paste(_)
    ) {
        return None;
    }
    let ia = rd.doc.index_of(NodeId(start.key))?;
    let ib = rd.doc.index_of(NodeId(end.key))?;
    let (ia, ib, start, end) = if ia <= ib {
        (ia, ib, start, end)
    } else {
        (ib, ia, end, start)
    };
    let nodes = rd.doc.nodes();
    let mut keep: Vec<doc::Node> = Vec::new();
    let mut caret: Option<Pos> = None;
    let head = &nodes[ia];
    // The code before the start of the range stays (review r1 #3).
    if let Kind::Code { lang, text } = head.kind() {
        let at = floor_char(text, start.byte);
        if at > 0 {
            let mut n = head.clone();
            // All of it kept: as it is written (review r3 #3).
            if at < text.len() {
                n.kind = Kind::Code {
                    lang: lang.clone(),
                    text: text[..at].to_string(),
                };
                n.dirty = true;
            }
            caret = Some(Pos {
                node: n.id,
                byte: at,
            });
            keep.push(n);
        }
    }
    if let Some(rich) = head.rich() {
        let mut rich = rich.clone();
        let at = start.byte.min(rich.len());
        let _ = rich.split_off(at);
        let mut n = head.clone();
        n.kind = Kind::Text {
            role: head.role().unwrap_or(Role::Paragraph),
            rich,
        };
        n.dirty = true;
        caret = Some(Pos {
            node: n.id,
            byte: at,
        });
        keep.push(n);
    }
    let tail = &nodes[ib];
    if ib != ia {
        // The code after the end of the range stays.
        if let Kind::Code { lang, text } = tail.kind() {
            let at = floor_char(text, end.byte);
            if at < text.len() {
                let mut n = tail.clone();
                // None of it selected: kept as it is written (review r3
                // #3), its fences too.
                if at > 0 {
                    n.kind = Kind::Code {
                        lang: lang.clone(),
                        text: text[at..].to_string(),
                    };
                    n.dirty = true;
                }
                caret = caret.or(Some(Pos {
                    node: n.id,
                    byte: 0,
                }));
                keep.push(n);
            }
        }
        if let Some(rich) = tail.rich() {
            let mut rich = rich.clone();
            let at = end.byte.min(rich.len());
            let rest = rich.split_off(at);
            let mut n = tail.clone();
            n.kind = Kind::Text {
                role: tail.role().unwrap_or(Role::Paragraph),
                rich: rest,
            };
            n.dirty = true;
            caret = caret.or(Some(Pos {
                node: n.id,
                byte: 0,
            }));
            keep.push(n);
        }
    }
    // Text kept in the gaps of the removed nodes (definitions).
    let kept_gap: String = nodes[ia..=ib]
        .iter()
        .filter(|n| !n.gap().trim().is_empty())
        .map(|n| n.gap().to_string())
        .collect();
    // The range's last node gone: the node kept before it takes the gap
    // after the range, not its own blank line to the removed node.
    let tail_kept = keep.last().is_some_and(|n| n.id == nodes[ib].id);
    if let Some(last) = keep.last_mut() {
        if !kept_gap.is_empty() && last.gap.trim().is_empty() {
            last.gap = kept_gap;
        } else if last.gap.is_empty() || (!tail_kept && last.gap.trim().is_empty()) {
            last.gap = nodes[ib].gap().to_string();
        }
    }
    let mut typed = match edit {
        Edit::Insert(s) | Edit::Paste(s) => Some(s.clone()),
        _ => None,
    };
    // The caret in kept code: the text goes into the code, as plain text,
    // in the same transaction (review r2 #3).
    if let (Some(s), Some(c)) = (typed.as_ref(), caret) {
        if let Some(n) = keep.iter_mut().find(|n| n.id == c.node) {
            if let Kind::Code { lang, text } = &n.kind {
                let s = s.replace("\r\n", "\n").replace('\r', "\n");
                let mut t = text.clone();
                t.insert_str(c.byte, &s);
                n.kind = Kind::Code {
                    lang: lang.clone(),
                    text: t,
                };
                // Written from its text, not its old raw (review r4 #3).
                n.dirty = true;
                caret = Some(Pos {
                    node: c.node,
                    byte: c.byte + s.len(),
                });
                typed = None;
            }
        }
    }
    if keep.is_empty() {
        let mut p = empty_paragraph(rd, "");
        p.gap = rd.doc.nodes()[ib].gap().to_string();
        caret = Some(Pos {
            node: p.id,
            byte: 0,
        });
        keep.push(p);
    }
    let c = rd.doc.replace(
        ia..ib + 1,
        keep,
        caret.map(Selection::caret),
        EditKind::Delete,
    );
    let more = match (typed, edit) {
        (None, _) => None,
        // A paste is the document's paste at the caret (Markdown blocks).
        (Some(s), Edit::Paste(_)) => rd.doc.paste(&s, copied).or_else(|| paste(rd, &s)),
        (Some(s), _) => paste(rd, &s),
    };
    Some(match more {
        Some(m) => union(c, m),
        None => c,
    })
}

/// Runs `f` and keeps what it did as one history entry (review r1/r2
/// #8, lead decision A): the document holds its transactions and makes
/// one entry of them before it records it; a last input rule stays its
/// own entry (spec 6.4). Returns all that `f`'s transactions changed.
fn one_entry(rd: &mut RichDoc, f: impl FnOnce(&mut RichDoc) -> Option<Change>) -> Option<Change> {
    rd.doc.begin_one_entry();
    let change = f(rd);
    rd.doc.end_one_entry().or(change)
}

/// Saves a new file in the document's `assets` folder (review r1/r2/r3
/// #2): `pick` names it, with a test for names already taken, and `fill`
/// writes it. `Ok(None)`: `pick` found no name.
///
/// Unix: the bytes go to a file of the app's own under a random temporary
/// name in `assets`, made exclusively; the file then takes the picked name
/// without overwriting (macOS `renameatx_np(RENAME_EXCL)`, else `linkat`).
/// A name taken meanwhile moves to the next one; a failed write removes
/// only the temporary file. Off Unix: the picked name is made exclusively
/// and written in place (known limit, decisions.md).
pub(super) fn save_new_asset(
    mut pick: impl FnMut(&mut dyn FnMut(&Path) -> bool) -> Option<(PathBuf, String)>,
    exists: fn(&Path) -> bool,
    mut fill: impl FnMut(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<Option<(PathBuf, String)>> {
    let mut taken: Vec<PathBuf> = Vec::new();
    #[cfg(unix)]
    {
        let Some(mut cur) = pick(&mut |p: &Path| exists(p)) else {
            return Ok(None);
        };
        let folder = cur.0.parent().map(Path::to_path_buf);
        let mut tmp = TempAsset::create(&cur.0)?;
        if let Err(e) = fill(&mut tmp.file) {
            tmp.remove();
            return Err(e);
        }
        for _ in 0..100 {
            let name = match cur.0.file_name() {
                Some(n) if cur.0.parent().map(Path::to_path_buf) == folder => n.to_owned(),
                _ => {
                    tmp.remove();
                    return Err(std::io::ErrorKind::InvalidInput.into());
                }
            };
            match tmp.publish(&name) {
                Ok(()) => return Ok(Some(cur)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    taken.push(cur.0.clone());
                    match pick(&mut |p: &Path| exists(p) || taken.iter().any(|t| t == p)) {
                        Some(next) => cur = next,
                        None => {
                            tmp.remove();
                            return Ok(None);
                        }
                    }
                }
                Err(e) => {
                    tmp.remove();
                    return Err(e);
                }
            }
        }
        tmp.remove();
        Err(std::io::ErrorKind::AlreadyExists.into())
    }
    #[cfg(not(unix))]
    {
        for _ in 0..100 {
            let Some((dest, url)) = pick(&mut |p: &Path| exists(p) || taken.iter().any(|t| t == p))
            else {
                return Ok(None);
            };
            match NewAsset::create(&dest) {
                Ok(mut asset) => {
                    if let Err(e) = fill(&mut asset.file) {
                        asset.remove();
                        return Err(e);
                    }
                    return Ok(Some((dest, url)));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => taken.push(dest),
                Err(e) => return Err(e),
            }
        }
        Err(std::io::ErrorKind::AlreadyExists.into())
    }
}

/// A temporary file of the app's own in a document's `assets` folder.
#[cfg(unix)]
struct TempAsset {
    file: std::fs::File,
    /// The `assets` folder it was made in, and its name there.
    dir: std::os::fd::OwnedFd,
    name: std::ffi::CString,
    /// It has taken its final name: nothing to remove.
    published: bool,
}

#[cfg(target_os = "macos")]
extern "C" {
    fn renameatx_np(
        fromfd: libc::c_int,
        from: *const libc::c_char,
        tofd: libc::c_int,
        to: *const libc::c_char,
        flags: libc::c_uint,
    ) -> libc::c_int;
}
/// `<stdio.h>`: fail when the destination exists.
#[cfg(target_os = "macos")]
const RENAME_EXCL: libc::c_uint = 0x0000_0004;

#[cfg(unix)]
impl TempAsset {
    /// Opens `<doc folder>/assets` (made when missing, not followed when
    /// it is a symlink) and creates a new file there under a random
    /// temporary name.
    fn create(dest: &Path) -> std::io::Result<Self> {
        use std::ffi::CString;
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        use std::os::unix::ffi::OsStrExt;
        let bad = || std::io::Error::from(std::io::ErrorKind::InvalidInput);
        let dir = dest.parent().ok_or_else(bad)?;
        let (doc_dir, sub) = (
            dir.parent().ok_or_else(bad)?,
            dir.file_name().ok_or_else(bad)?,
        );
        let c = |s: &std::ffi::OsStr| CString::new(s.as_bytes()).map_err(|_| bad());
        let (doc_c, sub_c) = (c(doc_dir.as_os_str())?, c(sub)?);
        let open = |fd: libc::c_int| {
            if fd < 0 {
                Err(std::io::Error::last_os_error())
            } else {
                // SAFETY: a new descriptor this function owns.
                Ok(unsafe { OwnedFd::from_raw_fd(fd) })
            }
        };
        // SAFETY (this block): valid C strings and descriptors; each
        // result is checked.
        let doc_fd = open(unsafe {
            libc::open(
                doc_c.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
            )
        })?;
        if unsafe { libc::mkdirat(doc_fd.as_raw_fd(), sub_c.as_ptr(), 0o755) } < 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(e);
            }
        }
        let dir_fd = open(unsafe {
            libc::openat(
                doc_fd.as_raw_fd(),
                sub_c.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        })?;
        for attempt in 0u32..100 {
            let name = c(std::ffi::OsStr::new(&temp_name(attempt)))?;
            let fd = unsafe {
                libc::openat(
                    dir_fd.as_raw_fd(),
                    name.as_ptr(),
                    libc::O_WRONLY
                        | libc::O_CREAT
                        | libc::O_EXCL
                        | libc::O_NOFOLLOW
                        | libc::O_CLOEXEC,
                    0o644 as libc::c_uint,
                )
            };
            match open(fd) {
                Ok(fd) => {
                    return Ok(TempAsset {
                        file: std::fs::File::from(fd),
                        dir: dir_fd,
                        name,
                        published: false,
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(std::io::ErrorKind::AlreadyExists.into())
    }

    /// Gives the file the name `to` in the same folder, never over an
    /// existing entry (`AlreadyExists` then).
    fn publish(&mut self, to: &std::ffi::OsStr) -> std::io::Result<()> {
        use std::os::fd::AsRawFd;
        use std::os::unix::ffi::OsStrExt;
        let to = std::ffi::CString::new(to.as_bytes())
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        let dir = self.dir.as_raw_fd();
        // SAFETY: valid descriptor and C strings; the result is checked.
        #[cfg(target_os = "macos")]
        let done =
            match unsafe { renameatx_np(dir, self.name.as_ptr(), dir, to.as_ptr(), RENAME_EXCL) } {
                0 => Ok(()),
                _ => Err(std::io::Error::last_os_error()),
            };
        // Linux with glibc (review r4/r5 #2): `renameat2(RENAME_NOREPLACE)`;
        // a file system without it (EINVAL, ENOSYS) falls back to a link.
        // Other Linux (musl) and other Unix go straight to the link.
        // SAFETY: as above.
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        let done = match unsafe {
            libc::renameat2(
                dir,
                self.name.as_ptr(),
                dir,
                to.as_ptr(),
                libc::RENAME_NOREPLACE as libc::c_uint,
            )
        } {
            0 => Ok(()),
            _ => {
                let e = std::io::Error::last_os_error();
                if matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS)) {
                    self.link_publish(dir, &to)
                } else {
                    Err(e)
                }
            }
        };
        #[cfg(not(any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
        let done = self.link_publish(dir, &to);
        done?;
        self.published = true;
        Ok(())
    }

    /// No-overwrite publish by a hard link (fails when `to` exists), the
    /// temporary name removed after it. A file system without hard links
    /// (exFAT) falls back to `copy_publish`.
    #[cfg(not(target_os = "macos"))]
    fn link_publish(&self, dir: libc::c_int, to: &std::ffi::CStr) -> std::io::Result<()> {
        // SAFETY: valid descriptor and C strings; the result is checked.
        if unsafe { libc::linkat(dir, self.name.as_ptr(), dir, to.as_ptr(), 0) } == 0 {
            unsafe { libc::unlinkat(dir, self.name.as_ptr(), 0) };
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        if matches!(
            e.raw_os_error(),
            Some(libc::EPERM | libc::EOPNOTSUPP | libc::EXDEV | libc::EMLINK)
        ) {
            self.copy_publish(dir, to)
        } else {
            Err(e)
        }
    }

    /// The last fallback: `to` made exclusively (O_EXCL) and the bytes
    /// copied into it, then the temporary file removed. A failed copy
    /// removes `to` by name, which this call just made (known limit,
    /// decisions.md).
    #[cfg(not(target_os = "macos"))]
    fn copy_publish(&self, dir: libc::c_int, to: &std::ffi::CStr) -> std::io::Result<()> {
        use std::os::fd::{FromRawFd, OwnedFd};
        let open = |fd: libc::c_int| {
            if fd < 0 {
                Err(std::io::Error::last_os_error())
            } else {
                // SAFETY: a new descriptor this function owns.
                Ok(std::fs::File::from(unsafe { OwnedFd::from_raw_fd(fd) }))
            }
        };
        // SAFETY (this function): valid descriptor and C strings; each
        // result is checked.
        let mut src = open(unsafe {
            libc::openat(
                dir,
                self.name.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        })?;
        let mut dst = open(unsafe {
            libc::openat(
                dir,
                to.as_ptr(),
                libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o644 as libc::c_uint,
            )
        })?;
        if let Err(e) = std::io::copy(&mut src, &mut dst).and_then(|_| dst.sync_all()) {
            drop(dst);
            unsafe { libc::unlinkat(dir, to.as_ptr(), 0) };
            return Err(e);
        }
        unsafe { libc::unlinkat(dir, self.name.as_ptr(), 0) };
        Ok(())
    }

    /// Removes the temporary file by its name in the folder it was made in.
    /// Known limit (decisions.md): another program could put a file under
    /// that random name between the failure and the removal.
    fn remove(self) {
        use std::os::fd::AsRawFd;
        if self.published {
            return;
        }
        // SAFETY: valid descriptor and C string.
        unsafe {
            libc::unlinkat(self.dir.as_raw_fd(), self.name.as_ptr(), 0);
        }
    }
}

/// A temporary file name that no other writer is likely to use.
#[cfg(unix)]
fn temp_name(attempt: u32) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or_default();
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    format!(".rmdv-{}-{nanos:x}-{n}-{attempt}.tmp", std::process::id())
}

/// Off Unix: a file just made in a document's `assets` folder.
#[cfg(not(unix))]
struct NewAsset {
    file: std::fs::File,
    path: PathBuf,
}

#[cfg(not(unix))]
impl NewAsset {
    /// Off Unix: the folder is checked by path, then the file is created
    /// exclusively (`create_new`). Known limit (decisions.md): the folder
    /// can be replaced between the check and the create.
    #[cfg(not(unix))]
    fn create(dest: &Path) -> std::io::Result<Self> {
        let dir = dest
            .parent()
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        if std::fs::symlink_metadata(dir).is_err() {
            std::fs::create_dir(dir)?;
        }
        if std::fs::symlink_metadata(dir)?.file_type().is_symlink() {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)?;
        Ok(NewAsset {
            file,
            path: dest.to_path_buf(),
        })
    }

    /// Off Unix: removes the path it made while the folder is still no
    /// symlink. Known limit: no check that the entry is still this file.
    #[cfg(not(unix))]
    fn remove(self) {
        let dir_ok = self
            .path
            .parent()
            .and_then(|d| std::fs::symlink_metadata(d).ok())
            .is_some_and(|m| !m.file_type().is_symlink());
        drop(self.file);
        if dir_ok {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// `byte` moved back to a char boundary of `s`.
fn floor_char(s: &str, byte: usize) -> usize {
    let mut b = byte.min(s.len());
    while !s.is_char_boundary(b) {
        b -= 1;
    }
    b
}

fn collect_defs(doc: &Document) -> Vec<&str> {
    doc.nodes()
        .iter()
        .map(|n| n.gap())
        .filter(|gap| !gap.trim().is_empty())
        .collect()
}

fn parse_group_source(
    defs: &[&str],
    text: &str,
    with_locs: bool,
) -> (Vec<(BlockId, Block)>, Vec<u32>, Vec<parser::BlockLoc>) {
    // A group alone cannot see the document's link reference definitions,
    // which live in node gaps. Parse them before it, where no open fence or
    // HTML block of the group can take them, and keep only the group's own
    // entries.
    if defs.is_empty() {
        return if with_locs {
            parser::parse_with_locs(text)
        } else {
            let (b, o) = parser::parse(text);
            (b, o, Vec::new())
        };
    }
    let head = format!("{}\n\n", defs.concat().trim());
    let combined = format!("{head}{text}");
    let (parsed, offsets, locs) = if with_locs {
        parser::parse_with_locs(&combined)
    } else {
        let (b, o) = parser::parse(&combined);
        (b, o, Vec::new())
    };
    let own = offsets.partition_point(|&o| (o as usize) < head.len());
    let shift = head.len() as i64;
    let own_locs = if with_locs {
        locs.into_iter()
            .skip(own)
            .map(|mut loc| {
                loc.shift(-shift);
                loc
            })
            .collect()
    } else {
        Vec::new()
    };
    (
        parsed.into_iter().skip(own).collect(),
        offsets[own..]
            .iter()
            .map(|&o| o - head.len() as u32)
            .collect(),
        own_locs,
    )
}

/// `ast` entries and their offsets for block `b`, by a parse of its text.
fn derive_block(
    rd: &RichDoc,
    b: usize,
    hl: &mut crate::highlight::HlCache,
    wiki: &mut super::wiki::WikiFiles,
) -> (Vec<(BlockId, Block)>, Vec<usize>) {
    let g = rd.groups[b];
    let text = block_text(&rd.doc, g.start..g.start + g.nodes);
    let defs = collect_defs(&rd.doc);
    let (mut parsed, offsets, _) = parse_group_source(&defs, &text, false);
    wiki.resolve(&mut parsed);
    // A code block of the document keeps one incremental highlight, which
    // its row uses too (gate 3: no full highlight per key).
    let mut codes = rd.doc.nodes()[g.start..g.start + g.nodes]
        .iter()
        .filter_map(|n| match n.kind() {
            Kind::Code { text, .. } => Some((n.id(), text.as_str())),
            _ => None,
        })
        .peekable();
    let mut store = rd.code_hl.borrow_mut();
    let mut visit = |block: &mut Block| {
        if let Block::CodeBlock { lang, code, spans } = block {
            // The parsed code ends with the fence's newline; the node's
            // text does not. The node's text is highlighted, so the row
            // and this block share one update per key.
            let body = code.strip_suffix('\n').unwrap_or(code);
            let node = codes.next_if(|(_, t)| *t == body);
            match (lang.as_deref(), node) {
                // The row's language token, so the row and this block
                // share one highlighter (review r1 #9).
                (Some(l), Some((id, t))) => {
                    *spans = store
                        .entry(id)
                        .or_default()
                        .update(code_lang(l), t)
                        .to_vec()
                }
                (Some(l), None) if spans.is_empty() => *spans = hl.highlight(l, code),
                _ => {}
            }
        }
    };
    for (_, block) in parsed.iter_mut() {
        walk_blocks_mut(block, &mut visit);
    }
    let first = rd.doc.nodes()[g.start].id();
    let entries = parsed
        .into_iter()
        .enumerate()
        .map(|(k, (_, block))| (block_id(rd.epoch, first, k), block))
        .collect();
    (entries, offsets.into_iter().map(|o| o as usize).collect())
}

/// Search highlights in text rows: every hit of `query`, the current one
/// marked (spec 8). Embedded rows draw their own through the reader.
fn rich_highlights(
    rd: &RichDoc,
    ast: &[(BlockId, Block)],
    query: &str,
    current: Option<crate::search::MatchPos>,
) -> Vec<(RowKey, Range<usize>, bool)> {
    let mut out = Vec::new();
    if query.is_empty() {
        return out;
    }
    let _ = ast;
    let current_group = current.and_then(|m| rd.group_of_entry(m.block).map(|b| (b, m.in_block)));
    for (b, g) in rd.groups.iter().enumerate() {
        let mut nth = 0;
        for n in &rd.doc.nodes()[g.start..g.start + g.nodes] {
            // Code rows are text rows too; the search counts their hits in
            // document order like the reader does.
            let text = match (n.kind(), n.rich()) {
                (Kind::Code { text, .. }, _) => text.as_str(),
                (_, Some(rich)) => rich.text(),
                _ => continue,
            };
            for at in crate::search::find_all(text, query) {
                let end = (at + query.len()).min(text.len());
                let mut end = end;
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                let is_current = current_group == Some((b, nth));
                out.push((n.id().get(), at..end, is_current));
                nth += 1;
            }
        }
    }
    out
}

#[cfg(test)]
impl App {
    /// The disk-read generation, for tests of stale reads.
    pub(crate) fn rich_disk_read(&self) -> u64 {
        self.rich.disk_reads
    }

    /// The edit generation, for tests of stale settle timers.
    pub(crate) fn rich_generation(&self) -> u64 {
        self.rich.doc.as_ref().map_or(0, |rd| rd.generation)
    }

    /// An app with `source` open as `/tmp/rich-test.md`,
    /// in the reading state.
    pub(crate) fn rich_for_test(source: &str) -> App {
        let mut app = App::default();
        let _ = app.apply_loaded_file_now(
            PathBuf::from("/tmp/rich-test.md"),
            source.to_string(),
            None,
            None,
        );
        app
    }

    /// An app that opens every document read-only, as it does the text of a
    /// PDF: Markdown then shows in the reader, not on the surface.
    pub(crate) fn reader_for_test() -> App {
        App {
            view_only_for_test: Some(ViewOnly::Pdf),
            ..App::default()
        }
    }

    /// Where `ast` entry `entry` is drawn, from the top of the surface.
    pub(super) fn rich_entry_y(&self, entry: usize) -> Option<(f32, f32)> {
        let rd = self.rich.doc.as_ref()?;
        let b = rd.group_of_entry(entry)?;
        let (top, height) = rd.view.row_extent(rd.key_of(rd.groups[b].start))?;
        Some((top - rd.view.scroll(), height))
    }

    /// Pins One Dark. `App::default` follows the system appearance, so a
    /// pixel test that reads theme colors would pass on a dark desktop and
    /// fail on a light one (CI runners). No prefs are written.
    pub(crate) fn pin_dark_theme_for_test(&mut self) {
        let t = theme::ThemePreset::OneDark;
        self.theme_preset = t;
        self.theme_id = theme::ThemeId::Preset(t);
        self.apply_palette(theme::palette_for(t));
        let _ = self.update(Message::Noop);
    }

    /// Unwrapped AST slice attached to embedded row `key`.
    pub(super) fn rich_embed_blocks(&self, key: u64) -> Option<&[(BlockId, Block)]> {
        let rd = self.rich.doc.as_ref()?;
        match rd.embeds.get(&key)? {
            EmbedAst::Top(start, count) => Some(&self.ast[*start..*start + *count]),
            EmbedAst::Inner(_, _, blocks) => Some(blocks.as_slice()),
        }
    }

    /// Open `/` menu state `(filtered items, selected index)`, for tests.
    pub(super) fn rich_slash_items(&self) -> Option<(Vec<edit::BlockKind>, usize)> {
        self.rich
            .slash
            .as_ref()
            .map(|sm| (sm.filtered(), sm.selected))
    }

    /// Open floating selection toolbar `(anchor, inline_enabled, turn_into_open)`.
    pub(super) fn rich_selection_toolbar(&self) -> Option<(iced::Rectangle, bool, bool)> {
        self.rich
            .sel_bar
            .as_ref()
            .map(|sb| (sb.anchor, sb.inline_enabled, sb.turn_into_open))
    }

    pub(super) fn rich_sel_bar_gen(&self) -> u64 {
        self.rich.sel_bar_gen
    }

    /// Active marks & block kind reported by the open selection toolbar, for tests.
    #[cfg(test)]
    pub(super) fn rich_selection_toolbar_state(
        &self,
    ) -> Option<(bool, bool, bool, bool, bool, Option<edit::BlockKind>)> {
        self.rich.sel_bar.as_ref().map(|sb| {
            (
                sb.active.bold,
                sb.active.italic,
                sb.active.strike,
                sb.active.code,
                sb.active.link,
                sb.block_kind,
            )
        })
    }
}

/// Computes which inline marks are uniformly active across the selection.
fn selection_active_marks(doc: &Document, start: TextPos, end: TextPos) -> ActiveMarks {
    let Some(ia) = doc.index_of(NodeId(start.key)) else {
        return ActiveMarks::default();
    };
    let Some(ib) = doc.index_of(NodeId(end.key)) else {
        return ActiveMarks::default();
    };
    let (ia, ib, start, end) = if ia <= ib {
        (ia, ib, start, end)
    } else {
        (ib, ia, end, start)
    };
    let mut seen = false;
    let mut acc = ActiveMarks {
        bold: true,
        italic: true,
        strike: true,
        code: true,
        link: true,
    };
    let check_rich =
        |rich: &doc::Rich, from: usize, to: usize, seen: &mut bool, acc: &mut ActiveMarks| {
            let len = rich.len();
            let a = rich.text().floor_char_boundary(from.min(len));
            let b = rich.text().floor_char_boundary(to.min(len));
            if a >= b {
                return;
            }
            *seen = true;
            acc.bold &= rich.all(a..b, |m| m.bold);
            acc.italic &= rich.all(a..b, |m| m.italic);
            acc.strike &= rich.all(a..b, |m| m.strike);
            acc.code &= rich.all(a..b, |m| m.code);
            acc.link &= rich.all(a..b, |m| m.link.is_some());
        };
    if ia == ib {
        let node = &doc.nodes()[ia];
        let lo = start.byte.min(end.byte);
        let hi = start.byte.max(end.byte);
        match node.kind() {
            Kind::Text { rich, .. } => check_rich(rich, lo, hi, &mut seen, &mut acc),
            Kind::Table(t) => {
                if let Some((k, c_start, c_len)) = table_cell_of(t, lo) {
                    if hi <= c_start + c_len {
                        let cols = t.cols().max(1);
                        let cell = CellPos {
                            row: k / cols,
                            col: k % cols,
                        };
                        if let Some(rich) = t.cell(cell) {
                            check_rich(rich, lo - c_start, hi - c_start, &mut seen, &mut acc);
                        }
                    }
                }
            }
            _ => {}
        }
    } else {
        for i in ia..=ib {
            let Some(rich) = doc.nodes()[i].rich() else {
                continue;
            };
            let from = if i == ia { start.byte } else { 0 };
            let to = if i == ib { end.byte } else { rich.len() };
            check_rich(rich, from, to, &mut seen, &mut acc);
        }
    }
    if seen {
        acc
    } else {
        ActiveMarks::default()
    }
}

/// Convertible block kind of node `n`, if it maps cleanly to one.
fn node_block_kind(n: &doc::Node) -> Option<edit::BlockKind> {
    match n.kind() {
        Kind::Code { .. } => Some(edit::BlockKind::Code),
        Kind::Text { role, .. } => {
            if n.syntax.task.is_some() {
                return Some(edit::BlockKind::TaskList);
            }
            match n.path().last() {
                Some(Container::Item { .. }) => {
                    let ordered = n
                        .path()
                        .iter()
                        .rev()
                        .find_map(|c| match c {
                            Container::List { ordered, .. } => Some(*ordered),
                            _ => None,
                        })
                        .unwrap_or(false);
                    Some(if ordered {
                        edit::BlockKind::OrderedList
                    } else {
                        edit::BlockKind::BulletList
                    })
                }
                Some(Container::Quote { .. }) => Some(edit::BlockKind::Quote),
                _ => match role {
                    Role::Paragraph => Some(edit::BlockKind::Paragraph),
                    Role::Heading(l) => Some(edit::BlockKind::Heading(*l)),
                },
            }
        }
        _ => None,
    }
}

/// Uniform block kind across a selection, or `None` when spanning mixed kinds.
fn selection_block_kind(doc: &Document, start: TextPos, end: TextPos) -> Option<edit::BlockKind> {
    let ia = doc.index_of(NodeId(start.key))?;
    let ib = doc.index_of(NodeId(end.key))?;
    let (lo, hi) = (ia.min(ib), ia.max(ib));
    let first = node_block_kind(&doc.nodes()[lo])?;
    if (lo + 1..=hi).all(|i| node_block_kind(&doc.nodes()[i]) == Some(first)) {
        Some(first)
    } else {
        None
    }
}

/// Floating selection toolbar dimensions.
pub(super) const SEL_TOOLBAR_H: f32 = context_menu::MENU_ITEM_H + 2.0 * context_menu::MENU_PAD;
pub(super) const SEL_TURN_INTO_W: f32 = 216.0;

fn selection_toolbar_overlay(sb: &SelectionToolbar, pal: Palette) -> Element<'_, Message> {
    use iced::widget::button;
    let anchor = sb.anchor;
    let inline_enabled = sb.inline_enabled;
    let turn_into_open = sb.turn_into_open;
    let active = sb.active;
    let block_kind = sb.block_kind;
    let bold_font = iced::Font {
        weight: iced::font::Weight::Bold,
        ..iced::Font::DEFAULT
    };
    let italic_font = iced::Font {
        style: iced::font::Style::Italic,
        ..iced::Font::DEFAULT
    };
    iced::widget::responsive(move |window| {
        let mut row = iced::widget::row![]
            .spacing(2)
            .align_y(iced::Alignment::Center);
        for (label, op, is_active, font) in [
            ("B", RichSelectionOp::Bold, active.bold, bold_font),
            ("I", RichSelectionOp::Italic, active.italic, italic_font),
            (
                "S",
                RichSelectionOp::Strike,
                active.strike,
                iced::Font::DEFAULT,
            ),
            (
                "</>",
                RichSelectionOp::Code,
                active.code,
                iced::Font::MONOSPACE,
            ),
            (
                "Link",
                RichSelectionOp::Link,
                active.link,
                iced::Font::DEFAULT,
            ),
        ] {
            let cell = button(
                text(label)
                    .size(view::MENU_LABEL_SIZE)
                    .font(font)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding(Padding::from([3, 8]))
            .height(Length::Fixed(context_menu::MENU_ITEM_H))
            .style(move |_, status| {
                view::floating_menu_hover_button_style(inline_enabled, is_active, status, pal)
            })
            .on_press_maybe(inline_enabled.then_some(Message::RichSelectionOp(op)));
            row = row.push(cell);
        }
        let divider = container(iced::widget::Space::new().width(1).height(16)).style(move |_| {
            container::Style {
                background: Some(pal.border().into()),
                ..Default::default()
            }
        });
        let turn_label = match block_kind {
            Some(k) => format!("{} ▾", k.label()),
            None => "Turn into ▾".to_string(),
        };
        let turn_btn = button(
            text(turn_label)
                .size(view::MENU_LABEL_SIZE)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .padding(Padding::from([3, 8]))
        .height(Length::Fixed(context_menu::MENU_ITEM_H))
        .style(move |_, status| {
            view::floating_menu_hover_button_style(true, turn_into_open, status, pal)
        })
        .on_press(Message::RichSelectionOp(RichSelectionOp::ToggleTurnInto));
        row = row.push(divider).push(turn_btn);
        let bar = iced::widget::opaque(
            container(row)
                .padding(context_menu::MENU_PAD)
                .style(move |_| view::floating_menu_panel_style(pal)),
        );
        let above = anchor.y - SEL_TOOLBAR_H - 6.0;
        let top = if above >= 8.0 {
            above
        } else {
            (anchor.y + anchor.height + 6.0)
                .clamp(8.0, (window.height - SEL_TOOLBAR_H - 8.0).max(8.0))
        };
        if turn_into_open {
            let mut drop_col = iced::widget::column![].width(Length::Fill);
            for &kind in &edit::BlockKind::CONVERTIBLE {
                let is_current = block_kind == Some(kind);
                let badge: Element<'_, Message> = if is_current {
                    container(crate::icon::glyph(crate::icon::ic::CHECK, 12.0, pal.accent))
                        .width(Length::Fixed(24.0))
                        .align_x(iced::Alignment::Center)
                        .into()
                } else {
                    container(
                        text(kind.badge())
                            .size(11)
                            .font(iced::Font::MONOSPACE)
                            .color(pal.floating_menu_muted()),
                    )
                    .width(Length::Fixed(24.0))
                    .align_x(iced::Alignment::Center)
                    .into()
                };
                let label = text(kind.label())
                    .size(view::MENU_LABEL_SIZE)
                    .wrapping(iced::widget::text::Wrapping::None);
                let mut item_row = iced::widget::row![badge, label]
                    .spacing(6)
                    .align_y(iced::Alignment::Center)
                    .width(Length::Fill);
                if !kind.md_hint().is_empty() {
                    item_row = item_row.push(Space::new().width(Length::Fill)).push(
                        text(kind.md_hint())
                            .size(11)
                            .font(iced::Font::MONOSPACE)
                            .color(pal.floating_menu_muted()),
                    );
                }
                let item = button(item_row)
                    .padding(view::MENU_ITEM_PADDING)
                    .width(Length::Fill)
                    .height(Length::Fixed(context_menu::MENU_ITEM_H))
                    .style(move |_, status| {
                        view::floating_menu_hover_button_style(true, false, status, pal)
                    })
                    .on_press(Message::RichSelectionOp(RichSelectionOp::TurnInto(kind)));
                drop_col = drop_col.push(item);
            }
            let drop_card = iced::widget::opaque(
                container(drop_col)
                    .padding(context_menu::MENU_PAD)
                    .width(Length::Fixed(SEL_TURN_INTO_W))
                    .style(move |_| view::floating_menu_panel_style(pal)),
            );
            let drop_est_h = (edit::BlockKind::CONVERTIBLE.len() as f32)
                * context_menu::MENU_ITEM_H
                + 2.0 * context_menu::MENU_PAD;
            let drop_below = top + SEL_TOOLBAR_H + 4.0;
            let flip_above =
                drop_below + drop_est_h > window.height - 8.0 && top - drop_est_h - 4.0 >= 8.0;
            let (stacked, pin_y) = if flip_above {
                (
                    iced::widget::column![drop_card, bar],
                    top - drop_est_h - 4.0,
                )
            } else {
                (iced::widget::column![bar, drop_card], top)
            };
            clamped_pin(
                stacked.spacing(4).align_x(iced::Alignment::End),
                anchor.x,
                pin_y,
                8.0,
            )
        } else {
            clamped_pin(bar, anchor.x, top, 8.0)
        }
    })
    .into()
}

/// Positions `content` at `(anchor_x, y)` clamped inside `[margin, max - size - margin]`
/// using the child's actual laid-out dimensions rather than a hardcoded width.
fn clamped_pin<'a>(
    content: impl Into<Element<'a, Message>>,
    anchor_x: f32,
    y: f32,
    margin: f32,
) -> Element<'a, Message> {
    use iced::advanced::{
        layout, mouse, overlay, renderer, widget, Clipboard, Layout, Shell, Widget,
    };
    use iced::{Event, Point, Rectangle, Size, Vector};

    struct ClampedPin<'a, Message> {
        content: Element<'a, Message>,
        anchor_x: f32,
        y: f32,
        margin: f32,
    }

    impl<Message> Widget<Message, iced::Theme, iced::Renderer> for ClampedPin<'_, Message> {
        fn tag(&self) -> widget::tree::Tag {
            self.content.as_widget().tag()
        }

        fn state(&self) -> widget::tree::State {
            self.content.as_widget().state()
        }

        fn children(&self) -> Vec<widget::Tree> {
            self.content.as_widget().children()
        }

        fn diff(&self, tree: &mut widget::Tree) {
            self.content.as_widget().diff(tree);
        }

        fn size(&self) -> Size<Length> {
            Size::new(Length::Fill, Length::Fill)
        }

        fn layout(
            &mut self,
            tree: &mut widget::Tree,
            renderer: &iced::Renderer,
            limits: &layout::Limits,
        ) -> layout::Node {
            let max = limits.max();
            let avail = Size::new((max.width - 2.0 * self.margin).max(0.0), max.height);
            let child = self.content.as_widget_mut().layout(
                tree,
                renderer,
                &layout::Limits::new(Size::ZERO, avail),
            );
            let size = child.size();
            let x = self
                .anchor_x
                .clamp(
                    self.margin,
                    (max.width - size.width - self.margin)
                        .floor()
                        .max(self.margin),
                )
                .round();
            let y = self
                .y
                .clamp(
                    self.margin,
                    (max.height - size.height - self.margin)
                        .floor()
                        .max(self.margin),
                )
                .round();
            layout::Node::with_children(max, vec![child.move_to(Point::new(x, y))])
        }

        fn operate(
            &mut self,
            tree: &mut widget::Tree,
            layout: Layout<'_>,
            renderer: &iced::Renderer,
            operation: &mut dyn widget::Operation,
        ) {
            self.content.as_widget_mut().operate(
                tree,
                layout.children().next().unwrap(),
                renderer,
                operation,
            );
        }

        fn update(
            &mut self,
            tree: &mut widget::Tree,
            event: &Event,
            layout: Layout<'_>,
            cursor: mouse::Cursor,
            renderer: &iced::Renderer,
            clipboard: &mut dyn Clipboard,
            shell: &mut Shell<'_, Message>,
            viewport: &Rectangle,
        ) {
            self.content.as_widget_mut().update(
                tree,
                event,
                layout.children().next().unwrap(),
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }

        fn mouse_interaction(
            &self,
            tree: &widget::Tree,
            layout: Layout<'_>,
            cursor: mouse::Cursor,
            viewport: &Rectangle,
            renderer: &iced::Renderer,
        ) -> mouse::Interaction {
            self.content.as_widget().mouse_interaction(
                tree,
                layout.children().next().unwrap(),
                cursor,
                viewport,
                renderer,
            )
        }

        fn draw(
            &self,
            tree: &widget::Tree,
            renderer: &mut iced::Renderer,
            theme: &iced::Theme,
            style: &renderer::Style,
            layout: Layout<'_>,
            cursor: mouse::Cursor,
            viewport: &Rectangle,
        ) {
            if let Some(clipped) = layout.bounds().intersection(viewport) {
                self.content.as_widget().draw(
                    tree,
                    renderer,
                    theme,
                    style,
                    layout.children().next().unwrap(),
                    cursor,
                    &clipped,
                );
            }
        }

        fn overlay<'b>(
            &'b mut self,
            tree: &'b mut widget::Tree,
            layout: Layout<'b>,
            renderer: &iced::Renderer,
            viewport: &Rectangle,
            translation: Vector,
        ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
            self.content.as_widget_mut().overlay(
                tree,
                layout.children().next().unwrap(),
                renderer,
                viewport,
                translation,
            )
        }
    }

    Element::new(ClampedPin {
        content: content.into(),
        anchor_x,
        y,
        margin,
    })
}

/// The Copy + Language action bar at the top right of the code box `bx`.
fn code_action_bar(
    label: String,
    copied: bool,
    bx: iced::Rectangle,
    height: f32,
    pal: Palette,
) -> Element<'static, Message> {
    use iced::widget::button;
    let copy_icon = if copied {
        crate::icon::ic::CHECK
    } else {
        crate::icon::ic::COPY
    };
    let copy_label = if copied { "Copied" } else { "Copy" };
    let copy_btn = button(
        iced::widget::row![
            crate::icon::glyph(
                copy_icon,
                12.0,
                if copied {
                    pal.accent
                } else {
                    pal.floating_menu_muted()
                }
            ),
            text(copy_label)
                .size(12)
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center),
    )
    .padding(Padding::from([2, 7]))
    .style(move |_, status| {
        view::floating_menu_item_style(true, matches!(status, button::Status::Hovered), pal)
    })
    .on_press(Message::RichCodeCopy);
    let lang_btn = button(
        text(label)
            .size(view::MENU_LABEL_SIZE)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding(Padding::from([2, 8]))
    .style(move |_, status| {
        view::floating_menu_item_style(true, matches!(status, button::Status::Hovered), pal)
    })
    .on_press(Message::RichLangOpen);
    let controls = iced::widget::row![
        iced::widget::opaque(copy_btn),
        iced::widget::opaque(lang_btn),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center);
    let row = container(controls)
        .width(Length::Fixed((bx.width - 8.0).max(0.0)))
        .align_x(iced::Alignment::End);
    iced::widget::pin(row)
        .x(bx.x + 4.0)
        .y(lang_button_y(bx, height))
        .into()
}

/// Height of the language button.
const LANG_BUTTON_H: f32 = 24.0;

/// Top of the language button of code box `bx` in a surface `height`
/// tall: the box's top right, kept in view while the box is (a long block
/// scrolled past its top keeps the button at the surface's top).
pub(super) fn lang_button_y(bx: iced::Rectangle, height: f32) -> f32 {
    let lo = 4.0_f32;
    let hi = (bx.y + bx.height - LANG_BUTTON_H - 4.0).min(height - LANG_BUTTON_H - 4.0);
    (bx.y + 4.0).max(lo).min(hi.max(lo))
}

/// The language menu below the language button, right-aligned to the
/// code box: a filter field, then the items.
fn lang_menu_overlay(menu: &LangMenu, height: f32, pal: Palette) -> Element<'_, Message> {
    use iced::widget::{button, text_input};
    let input = text_input("Filter languages", &menu.query)
        .id(App::rich_lang_input_id())
        .on_input(Message::RichLangInput)
        .padding(Padding::from([6, 10]))
        .size(view::MENU_LABEL_SIZE)
        .style(move |_, _| text_input::Style {
            background: pal.field().into(),
            border: iced::Border {
                color: pal.border(),
                width: 1.0,
                radius: crate::theme::radius::XS.into(),
            },
            icon: pal.muted,
            placeholder: pal.subtle,
            value: pal.floating_menu_fg(),
            selection: pal.selection,
        });
    let items = lang_items(&menu.query);
    let n = items.len();
    let mut list = iced::widget::column![].width(Length::Fill);
    for (idx, (label, _)) in items.into_iter().enumerate() {
        let selected = idx == menu.selected;
        let item = button(
            text(label)
                .size(view::MENU_LABEL_SIZE)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .padding(view::MENU_ITEM_PADDING)
        .width(Length::Fill)
        .height(Length::Fixed(context_menu::MENU_ITEM_H))
        .style(move |_, _| view::floating_menu_item_style(true, selected, pal))
        .on_press(Message::RichLangPick(idx));
        list = list.push(iced::widget::mouse_area(item).on_enter(Message::RichLangHover(idx)));
    }
    let list_h = (n.min(8) as f32) * context_menu::MENU_ITEM_H;
    let list_body: Element<'_, Message> = if n > 8 {
        iced::widget::scrollable(container(list).padding(Padding {
            right: 10.0,
            ..Padding::ZERO
        }))
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(4)
                .scroller_width(4),
        ))
        .style(move |_, status| view::sleek_scrollable_style(status, pal, true))
        .height(Length::Fixed(list_h))
        .into()
    } else {
        list.into()
    };
    let card = container(iced::widget::column![input, list_body].spacing(4))
        .padding(context_menu::MENU_PAD)
        .width(Length::Fixed(context_menu::MENU_WIDTH))
        .style(move |_| view::floating_menu_panel_style(pal));
    let a = menu.anchor;
    let left = (a.x + a.width - 4.0 - context_menu::MENU_WIDTH).max(8.0);
    // Below the button; above it when there is no room below.
    let est_h = 2.0 * context_menu::MENU_PAD + 34.0 + 4.0 + list_h;
    let button = lang_button_y(a, height);
    let below = button + LANG_BUTTON_H + 4.0;
    let top = if below + est_h > height - 8.0 && button - est_h - 4.0 >= 8.0 {
        button - est_h - 4.0
    } else {
        below.min((height - est_h - 8.0).max(8.0))
    };
    iced::widget::pin(iced::widget::opaque(card))
        .x(left)
        .y(top)
        .into()
}

const SLASH_MENU_W: f32 = 256.0;

fn slash_menu_overlay(slash: &SlashMenu, pal: Palette) -> Element<'_, Message> {
    use iced::widget::button;
    let items = slash.filtered();
    let selected_idx = slash.selected;
    let anchor = slash.anchor;
    let full_list_h = (items.len() as f32) * context_menu::MENU_ITEM_H;
    let full_est_h = full_list_h + 2.0 * context_menu::MENU_PAD;
    iced::widget::responsive(move |window| {
        let max_card_h = (window.height - 16.0).max(context_menu::MENU_ITEM_H * 4.0);
        let needs_scroll = full_est_h > max_card_h;
        let est_h = full_est_h.min(max_card_h);
        let list_h = (est_h - 2.0 * context_menu::MENU_PAD).max(context_menu::MENU_ITEM_H);
        let mut col = iced::widget::column![].width(Length::Fill);
        for (idx, &kind) in items.iter().enumerate() {
            let selected = idx == selected_idx;
            let badge_color = if selected {
                pal.accent_fg
            } else {
                pal.floating_menu_muted()
            };
            let hint_color = if selected {
                iced::Color {
                    a: 0.78,
                    ..pal.accent_fg
                }
            } else {
                pal.floating_menu_muted()
            };
            let badge = container(
                text(kind.badge())
                    .size(11)
                    .font(iced::Font::MONOSPACE)
                    .color(badge_color),
            )
            .width(Length::Fixed(24.0))
            .align_x(iced::Alignment::Center);
            let label = text(kind.label())
                .size(view::MENU_LABEL_SIZE)
                .wrapping(iced::widget::text::Wrapping::None);
            let mut item_row = iced::widget::row![badge, label]
                .spacing(6)
                .align_y(iced::Alignment::Center)
                .width(Length::Fill);
            if !kind.md_hint().is_empty() {
                item_row = item_row.push(Space::new().width(Length::Fill)).push(
                    text(kind.md_hint())
                        .size(11)
                        .font(iced::Font::MONOSPACE)
                        .color(hint_color),
                );
            }
            let item = button(item_row)
                .padding(view::MENU_ITEM_PADDING)
                .width(Length::Fill)
                .height(Length::Fixed(context_menu::MENU_ITEM_H))
                .style(move |_, _| view::floating_menu_item_style(true, selected, pal))
                .on_press(Message::RichSlashSelect(kind));
            col = col.push(iced::widget::mouse_area(item).on_enter(Message::RichSlashHover(idx)));
        }
        let body: Element<'_, Message> = if needs_scroll {
            iced::widget::scrollable(container(col).padding(Padding {
                right: 10.0,
                ..Padding::ZERO
            }))
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::new()
                    .width(4)
                    .scroller_width(4),
            ))
            .style(move |_, status| view::sleek_scrollable_style(status, pal, true))
            .height(Length::Fixed(list_h))
            .into()
        } else {
            col.into()
        };
        let card = container(body)
            .padding(context_menu::MENU_PAD)
            .width(Length::Fixed(SLASH_MENU_W))
            .style(move |_| view::floating_menu_panel_style(pal));
        let left = (anchor.x - 4.0).clamp(8.0, (window.width - SLASH_MENU_W - 8.0).max(8.0));
        let below = anchor.y + anchor.height + 4.0;
        let top = if below + est_h > window.height - 8.0 && anchor.y - est_h - 4.0 >= 8.0 {
            anchor.y - est_h - 4.0
        } else {
            below.clamp(8.0, (window.height - est_h - 8.0).max(8.0))
        };
        iced::widget::pin(iced::widget::opaque(card))
            .x(left)
            .y(top)
            .into()
    })
    .into()
}

/// Width of the ⌘K link field.
const LINK_FIELD_W: f32 = 380.0;
const LINK_FIELD_EST_H: f32 = 72.0;

/// The ⌘K link field, clamped to the viewport and flipping above the caret
/// near the bottom edge. Enter applies, Esc cancels; existing links also
/// offer one-click Open and Remove buttons.
/// `tex` is not empty and cannot be a formula in a line, or in a table cell.
fn refused_formula(tex: &str, in_table: bool) -> bool {
    let empty = tex.trim().is_empty();
    !empty
        && (in_table && tex.contains('|')
            || doc::Format::formula_with(&doc::Markdown, "$", tex).is_none())
}

fn link_field(link: &LinkEdit, pal: Palette) -> Element<'_, Message> {
    use iced::widget::{button, text_input};
    let formula = link.formula;
    let refused = formula && refused_formula(&link.url, false);
    let anchor = link.anchor;
    let url = link.url.clone();
    let had = link.had;
    iced::widget::responsive(move |window| {
        let can_open = !url.trim().is_empty();
        let input = text_input(
            if formula {
                "Type a formula in TeX"
            } else {
                "Paste or type a link"
            },
            &url,
        )
        .id(App::rich_link_input_id())
        .on_input(Message::RichLinkInput)
        .on_submit(Message::RichLinkSubmit)
        .padding(Padding::from([6, 10]))
        .size(view::MENU_LABEL_SIZE)
        .width(Length::Fill)
        .style(move |_, _| text_input::Style {
            background: pal.field().into(),
            border: iced::Border {
                color: pal.border(),
                width: 1.0,
                radius: crate::theme::radius::XS.into(),
            },
            icon: pal.muted,
            placeholder: pal.subtle,
            value: pal.floating_menu_fg(),
            selection: pal.selection,
        });
        let mut input_row = iced::widget::row![input]
            .spacing(4)
            .align_y(iced::Alignment::Center);
        if had {
            let open_btn = button(
                text("Open")
                    .size(12)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding(Padding::from([4, 8]))
            .style(move |_, status| {
                view::floating_menu_hover_button_style(can_open, false, status, pal)
            })
            .on_press_maybe(can_open.then_some(Message::RichLinkOpen));
            let remove_btn = button(
                text("Remove")
                    .size(12)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding(Padding::from([4, 8]))
            .style(move |_, status| {
                view::floating_menu_hover_button_style(true, false, status, pal)
            })
            .on_press(Message::RichLinkRemove);
            if !formula {
                input_row = input_row.push(open_btn);
            }
            input_row = input_row.push(remove_btn);
        }
        let hint = if refused {
            "This does not fit in a line of text"
        } else if had {
            "Enter to apply · empty to remove · Esc to cancel"
        } else {
            "Enter to apply · Esc to cancel"
        };
        let card = iced::widget::opaque(
            container(
                iced::widget::column![
                    input_row,
                    text(hint)
                        .size(view::MENU_HINT_SIZE)
                        .color(pal.floating_menu_muted())
                ]
                .spacing(6),
            )
            .padding(8)
            .width(Length::Fixed(LINK_FIELD_W))
            .style(move |_| view::floating_menu_panel_style(pal)),
        );
        let below = anchor.y + anchor.height + 6.0;
        let top = if below + LINK_FIELD_EST_H > window.height - 8.0
            && anchor.y - LINK_FIELD_EST_H - 6.0 >= 8.0
        {
            anchor.y - LINK_FIELD_EST_H - 6.0
        } else {
            below
        };
        clamped_pin(card, (anchor.x - 8.0).max(8.0), top, 8.0)
    })
    .into()
}
