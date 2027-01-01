//! The notes that `![[Note]]` on a line of its own shows. They are read,
//! parsed and highlighted on a worker, and kept by the address the link
//! resolved to, so that a result which arrives late still belongs to it.

use super::wiki::WikiFiles;
use super::*;
use crate::ast::{embed_url, EmbeddedNote};

/// The largest file that is read for an embed.
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Most blocks one embed shows, those inside lists and nested notes too: the
/// page lays an embed out as a whole.
const MAX_BLOCKS: usize = 80;
/// Most bytes of text one embed shows.
const MAX_TEXT: usize = 24 * 1024;
/// Notes shown inside each other, the outermost included.
const MAX_DEPTH: usize = 3;
/// Read notes kept for documents that are not open now.
const MAX_KEPT: usize = 256;

const GOES_ON: &str = "The note goes on. Open it to read the rest.";
const TOO_BIG: &str = "This note is too long to show here.";
const UNREADABLE: &str = "This note could not be read.";
const NO_PART: &str = "The note has no such part.";
const INSIDE_ITSELF: &str = "This note is being shown already.";
const TOO_DEEP: &str = "Open this note to read it.";

/// A note, or a part of one: the file and what follows the `#`.
type Key = (PathBuf, Option<String>);

/// What a worker read, and for which round of [`NoteEmbeds::recheck`].
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    round: u64,
    notes: Vec<(Key, Arc<EmbeddedNote>)>,
}

/// The notes read so far.
#[derive(Default)]
pub(super) struct NoteEmbeds {
    round: u64,
    /// Each note with the round it was last asked for in.
    known: HashMap<Key, (u64, Option<Arc<EmbeddedNote>>)>,
    wanted: Vec<Key>,
    /// The list of the workspace's files (`App::workspace_files_rev`) that
    /// notes were looked for in.
    files_rev: u64,
}

impl NoteEmbeds {
    /// The document was read again: so are its notes, which show as they
    /// were until then.
    pub(super) fn recheck(&mut self) {
        self.round += 1;
        if self.known.len() > MAX_KEPT {
            self.known.clear();
        }
    }

    /// The note at the resolved address `url`, if it was read; else it is
    /// asked for.
    pub(super) fn get(&mut self, url: &str, file: Option<&Path>) -> Option<Arc<EmbeddedNote>> {
        let key = key_of(url, file)?;
        let (round, note) = self.known.entry(key.clone()).or_default();
        if *round != self.round {
            *round = self.round;
            self.wanted.push(key);
        }
        note.clone()
    }
}

/// The note that `url` names, when it is one that an embed can show.
fn key_of(url: &str, file: Option<&Path>) -> Option<Key> {
    if url.starts_with(crate::compat::WIKI_SCHEME) {
        return None;
    }
    let (path, part) = match url.split_once('#') {
        Some((path, part)) => (path, Some(part.to_string())),
        None => (url, None),
    };
    let path = if path.is_empty() {
        file?.to_path_buf()
    } else {
        PathBuf::from(path)
    };
    let markdown = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"));
    markdown.then_some((path, part))
}

impl App {
    /// Reads the notes that the document asked for.
    pub(super) fn load_note_embeds(&mut self) -> Option<Task<Message>> {
        let read = self.note_reader()?;
        Some(Task::perform(
            async move { tokio::task::spawn_blocking(read).await.unwrap_or_default() },
            Message::NoteEmbedsLoaded,
        ))
    }

    /// The work of [`Self::load_note_embeds`].
    fn note_reader(&mut self) -> Option<impl FnOnce() -> Loaded + Send + 'static> {
        if self.note_embeds.files_rev != self.workspace_files_rev {
            self.note_embeds.files_rev = self.workspace_files_rev;
            self.find_missing_notes();
        }
        if self.note_embeds.wanted.is_empty() {
            return None;
        }
        let keys = std::mem::take(&mut self.note_embeds.wanted);
        let round = self.note_embeds.round;
        let mut from = Sources {
            workspace: self.workspace.clone(),
            files: self.workspace_files.clone(),
            images: HashMap::new(),
        };
        Some(move || {
            let note = |key: Key| {
                let mut room = Room {
                    blocks: MAX_BLOCKS,
                    text: MAX_TEXT,
                };
                let note = from.note(&key, &mut Vec::new(), &mut room);
                (key, Arc::new(note))
            };
            let notes = keys.into_iter().map(note).collect();
            Loaded { round, notes }
        })
    }

    /// The files of the workspace are listed now, or have changed: a note
    /// that was not found may be there.
    fn find_missing_notes(&mut self) {
        let mut ast = std::mem::take(&mut self.ast);
        let mut found = false;
        for (_, block) in &mut ast {
            let mut missing = false;
            each_embed(block, &mut |title, _| {
                missing |=
                    embed_url(title).is_some_and(|url| url.starts_with(crate::compat::WIKI_SCHEME));
            });
            if missing {
                wiki::wiki_files!(self).resolve_block(block);
                found = true;
            }
        }
        self.ast = ast;
        if found {
            self.rich_embeds_changed();
        }
    }

    /// Puts notes that were read where the document shows them.
    pub(super) fn show_note_embeds(&mut self, loaded: Loaded) -> Task<Message> {
        let mut new = false;
        for (key, note) in loaded.notes {
            let known = self.note_embeds.known.entry(key).or_default();
            // A later round has asked again, and its answer is newer.
            if known.0 > loaded.round && known.1.is_some() {
                continue;
            }
            if known.1.as_ref() != Some(&note) {
                known.1 = Some(note);
                new = true;
            }
        }
        if !new {
            return Task::none();
        }
        let (file, embeds) = (self.file.as_deref(), &mut self.note_embeds);
        let mut shown = Vec::new();
        for (id, block) in &mut self.ast {
            let mut changed = false;
            each_embed(block, &mut |title, note| {
                let now = embed_url(title).and_then(|url| embeds.get(url, file));
                if *note != now {
                    *note = now;
                    changed = true;
                }
            });
            if changed {
                shown.push(*id);
            }
        }
        if shown.is_empty() {
            return Task::none();
        }
        for id in shown {
            self.height_cache.remove(id);
        }
        self.rich_embeds_changed();
        self.rebuild_virt_here();
        let mut tasks = self.prime_document_images();
        tasks.push(self.prime_diagram_cache());
        Task::batch(tasks)
    }
}

/// Visits every embed in `block`, not those inside embedded notes.
fn each_embed(
    block: &mut Block,
    visit: &mut impl FnMut(&[Inline], &mut Option<Arc<EmbeddedNote>>),
) {
    match block {
        Block::Embed { title, note } => visit(title, note),
        Block::Blockquote(blocks) | Block::Callout { blocks, .. } => {
            blocks.iter_mut().for_each(|b| each_embed(b, visit))
        }
        Block::List { items, .. } => items
            .iter_mut()
            .flat_map(|i| &mut i.blocks)
            .for_each(|b| each_embed(b, visit)),
        _ => {}
    }
}

/// What is left of the blocks and the text one embed may show.
struct Room {
    blocks: usize,
    text: usize,
}

/// Where the notes come from.
struct Sources {
    workspace: Option<PathBuf>,
    files: Vec<PathBuf>,
    images: HashMap<(PathBuf, String), Option<PathBuf>>,
}

impl Sources {
    /// Reads the note of `key`. `inside`: the notes it is shown in.
    fn note(&mut self, key: &Key, inside: &mut Vec<Key>, room: &mut Room) -> EmbeddedNote {
        let only = |remark| EmbeddedNote {
            blocks: Vec::new(),
            remark: Some(remark),
        };
        if inside.contains(key) {
            return only(INSIDE_ITSELF);
        }
        if inside.len() >= MAX_DEPTH {
            return only(TOO_DEEP);
        }
        let (path, part) = key;
        // A pipe or a device never ends.
        match std::fs::metadata(path) {
            Ok(m) if !m.is_file() => return only(UNREADABLE),
            Ok(m) if m.len() > MAX_FILE_BYTES => return only(TOO_BIG),
            Ok(_) => {}
            Err(_) => return only(UNREADABLE),
        }
        let Ok(source) = crate::encoding::read_text(path) else {
            return only(UNREADABLE);
        };
        let (parsed, offsets) = parser::parse(&source);
        let range = match part {
            Some(part) => match part_of(&source, part, &parsed, &offsets) {
                Some(range) => range,
                None => return only(NO_PART),
            },
            None => 0..parsed.len(),
        };
        let mut remark = None;
        let mut blocks = Vec::new();
        for (_, block) in parsed.into_iter().skip(range.start).take(range.len()) {
            let (count, text) = (block_count(&block), block_text_bytes(&block));
            if count > room.blocks || text > room.text {
                remark = Some(GOES_ON);
                break;
            }
            room.blocks -= count;
            room.text -= text;
            blocks.push((BlockId(0), block));
        }
        let mut wiki = WikiFiles::new(
            Some(path),
            self.workspace.as_deref(),
            &self.files,
            &mut self.images,
            None,
        );
        wiki.resolve(&mut blocks);
        let mut blocks: Vec<Block> = blocks.into_iter().map(|(_, b)| b).collect();
        inside.push(key.clone());
        for block in &mut blocks {
            rebase(block, path);
            each_embed(block, &mut |title, note| {
                let key = embed_url(title).and_then(|url| key_of(url, Some(path)));
                *note = key.map(|key| Arc::new(self.note(&key, inside, room)));
            });
        }
        inside.pop();
        EmbeddedNote { blocks, remark }
    }
}

/// The blocks of the part of a note that `part` names: a heading with all
/// that is under it, or the block or footnote `^label`.
fn part_of(
    source: &str,
    part: &str,
    blocks: &[(BlockId, Block)],
    offsets: &[u32],
) -> Option<std::ops::Range<usize>> {
    // `Note#Chapter#Part`: the last one is the narrowest.
    let part = part.rsplit('#').next()?;
    let line = paths::line_for_fragment(source, part, false)?;
    let at = match line {
        0 | 1 => 0,
        n => memchr::memchr_iter(b'\n', source.as_bytes()).nth(n as usize - 2)? + 1,
    };
    // The last block that starts on that line or above it.
    let end = source[at..].find('\n').map_or(source.len(), |n| at + n);
    let first = offsets
        .partition_point(|&o| (o as usize) < end.max(at + 1))
        .checked_sub(1)?;
    let Block::Heading { level, .. } = &blocks.get(first)?.1 else {
        return Some(first..first + 1);
    };
    let under = blocks[first + 1..]
        .iter()
        .take_while(|(_, b)| !matches!(b, Block::Heading { level: l, .. } if l <= level))
        .count();
    Some(first..first + 1 + under)
}

/// The blocks that `block` is made of.
fn block_count(block: &Block) -> usize {
    let all = |blocks: &[Block]| blocks.iter().map(block_count).sum::<usize>();
    match block {
        Block::Blockquote(blocks) => all(blocks),
        Block::Callout { blocks, .. } => 1 + all(blocks),
        Block::List { items, .. } => items.iter().map(|i| all(&i.blocks).max(1)).sum(),
        Block::Table { rows, .. } => 1 + rows.len(),
        _ => 1,
    }
}

/// Makes what `block`, of the note at `path`, names mean the same in another
/// document, and colors its code.
fn rebase(block: &mut Block, path: &Path) {
    let inlines = |v: &mut Vec<Inline>| rebase_inlines(v, path);
    match block {
        Block::Heading { inlines: i, .. } | Block::Paragraph(i) => inlines(i),
        Block::CodeBlock {
            lang: Some(lang),
            code,
            spans,
        } if spans.is_empty() => *spans = crate::highlight::highlight(lang, code),
        Block::Blockquote(blocks) => blocks.iter_mut().for_each(|b| rebase(b, path)),
        Block::Callout { title, blocks, .. } => {
            inlines(title);
            blocks.iter_mut().for_each(|b| rebase(b, path));
        }
        Block::List { items, .. } => items
            .iter_mut()
            .flat_map(|i| &mut i.blocks)
            .for_each(|b| rebase(b, path)),
        Block::Table { headers, rows, .. } => headers
            .iter_mut()
            .chain(rows.iter_mut().flatten())
            .for_each(inlines),
        Block::Image { url, link, .. } => {
            rebase_url(url, path);
            if let Some(link) = link {
                rebase_url(link, path);
            }
        }
        Block::Embed { title, .. } => inlines(title),
        _ => {}
    }
}

fn rebase_inlines(v: &mut [Inline], path: &Path) {
    for i in v {
        match i {
            Inline::Link { url, children } => {
                rebase_url(url, path);
                rebase_inlines(children, path);
            }
            Inline::Image { url, .. } => rebase_url(url, path),
            Inline::Emph(c)
            | Inline::Strong(c)
            | Inline::Strike(c)
            | Inline::Highlight(c)
            | Inline::Tag { children: c, .. } => rebase_inlines(c, path),
            Inline::Text(_) | Inline::Code(_) | Inline::Math { .. } => {}
        }
    }
}

/// `other.md`, seen from the note at `path`, as a whole path.
fn rebase_url(url: &mut String, path: &Path) {
    // `https:`, `mailto:`, `wiki:`, `data:`; one letter is a Windows drive.
    let scheme = url
        .split_once(':')
        .is_some_and(|(s, _)| s.len() > 1 && s.chars().all(|c| c.is_ascii_alphanumeric()));
    if scheme || url.starts_with("//") || Path::new(url.as_str()).is_absolute() {
        return;
    }
    let (to, part) = match url.split_once('#') {
        Some((to, part)) => (to, Some(part)),
        None => (url.as_str(), None),
    };
    let to = match to {
        "" => Some(path.to_path_buf()),
        to => paths::resolve_image_path(to, Some(path)),
    };
    let Some(to) = to else { return };
    let mut whole = to.to_string_lossy().into_owned();
    if let Some(part) = part {
        whole.push('#');
        whole.push_str(part);
    }
    *url = whole;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn dir(name: &str, files: &[(&str, &str)]) -> Dir {
        let root = std::env::temp_dir().join(format!("rmdv-embeds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Dir(root)
    }

    fn read(dir: &Dir, name: &str, part: Option<&str>) -> EmbeddedNote {
        let mut from = Sources {
            workspace: Some(dir.0.clone()),
            files: Vec::new(),
            images: HashMap::new(),
        };
        let mut room = Room {
            blocks: MAX_BLOCKS,
            text: MAX_TEXT,
        };
        let key = (dir.0.join(name), part.map(str::to_string));
        from.note(&key, &mut Vec::new(), &mut room)
    }

    fn texts(note: &EmbeddedNote) -> Vec<String> {
        let text = |b: &Block| crate::plain_text::document(&[(BlockId(0), b.clone())]);
        note.blocks
            .iter()
            .map(|b| text(b).trim().to_string())
            .collect()
    }

    #[test]
    fn a_part_is_its_heading_and_what_is_under_it() {
        let note = "---\nt: 1\n---\n# A\n\none\n\n## B c\n\ntwo\n\n### D\n\nthree ^ref\n\n## E\n";
        let dir = dir("part", &[("n.md", note)]);
        let part = |p| texts(&read(&dir, "n.md", Some(p)));
        assert_eq!(part("B c"), ["B c", "two", "D", "three"]);
        assert_eq!(part("A#D"), ["D", "three"]);
        assert_eq!(part("^ref"), ["three"]);
        assert_eq!(read(&dir, "n.md", Some("X")).remark, Some(NO_PART));
        assert_eq!(texts(&read(&dir, "n.md", None))[0], "A");
        assert_eq!(read(&dir, "none.md", None).remark, Some(UNREADABLE));
    }

    #[test]
    fn notes_inside_each_other_end() {
        let dir = dir(
            "loop",
            &[
                ("a.md", "![[b]]\n"),
                ("b.md", "![[a]]\n"),
                ("1.md", "![[2]]\n"),
                ("2.md", "![[3]]\n"),
                ("3.md", "![[4]]\n"),
                ("4.md", "end\n"),
            ],
        );
        let inner = |note: &EmbeddedNote| match &note.blocks[0] {
            Block::Embed { note, .. } => note.clone().unwrap(),
            other => panic!("{other:?}"),
        };
        let a = read(&dir, "a.md", None);
        assert_eq!(inner(&inner(&a)).remark, Some(INSIDE_ITSELF));
        let one = read(&dir, "1.md", None);
        assert_eq!(inner(&inner(&inner(&one))).remark, Some(TOO_DEEP));
    }

    #[test]
    fn a_long_note_is_cut_and_a_huge_one_not_read() {
        let long = "word\n\n".repeat(MAX_BLOCKS + 5);
        let huge = "x".repeat(MAX_FILE_BYTES as usize + 1);
        let dir = dir("long", &[("long.md", &long), ("huge.md", &huge)]);
        let note = read(&dir, "long.md", None);
        assert_eq!(
            (note.blocks.len(), note.remark),
            (MAX_BLOCKS, Some(GOES_ON))
        );
        assert_eq!(read(&dir, "huge.md", None).remark, Some(TOO_BIG));
    }

    #[test]
    fn links_and_pictures_of_the_note_lead_from_the_note() {
        let text = "[a](x.md#h) [b](#top) [c](http://y) ![p](pic.png)\n";
        let dir = dir("links", &[("sub/n.md", text)]);
        let mut urls = Vec::new();
        for b in &read(&dir, "sub/n.md", None).blocks {
            match b {
                Block::Paragraph(i) => urls.extend(i.iter().filter_map(|i| match i {
                    Inline::Link { url, .. } | Inline::Image { url, .. } => Some(url.clone()),
                    _ => None,
                })),
                Block::Image { url, .. } => urls.push(url.clone()),
                other => panic!("{other:?}"),
            }
        }
        let sub = dir.0.join("sub");
        let at = |s: &str| sub.join(s).to_string_lossy().into_owned();
        let want = [
            at("x.md") + "#h",
            at("n.md") + "#top",
            "http://y".into(),
            at("pic.png"),
        ];
        assert_eq!(urls, want);
    }
    /// The remark and texts of the first embed the document has.
    fn shown(app: &App) -> Option<(Option<&'static str>, Vec<String>)> {
        let note = app.ast.iter().find_map(|(_, b)| match b {
            Block::Embed { note, .. } => Some(note.as_deref()),
            _ => None,
        })??;
        Some((note.remark, texts(note)))
    }

    #[test]
    fn the_page_shows_the_note_and_follows_it() {
        let dir = dir("page", &[("sub/Other.md", "one\n"), ("a.md", "")]);
        let mut app = App {
            workspace: Some(dir.0.clone()),
            ..App::default()
        };
        let open = |app: &mut App| {
            let source = "text\n\n![[Other]]\n".to_string();
            let _ = app.apply_loaded_file_now(dir.0.join("a.md"), source, None, None);
        };
        open(&mut app);
        // The files of the workspace are not listed yet.
        assert!(app.note_reader().is_none());
        app.workspace_files = vec![dir.0.join("sub/Other.md")];
        app.workspace_files_rev += 1;
        let loaded = app.note_reader().unwrap()();
        assert_eq!(shown(&app), None);
        let _ = app.show_note_embeds(loaded.clone());
        assert_eq!(shown(&app), Some((None, vec!["one".into()])));
        // Asked once.
        assert!(app.note_reader().is_none());
        // The note changed: the old text stays until the new one is read,
        // and an answer to the first question changes nothing then.
        std::fs::write(dir.0.join("sub/Other.md"), "two\n").unwrap();
        open(&mut app);
        assert_eq!(shown(&app), Some((None, vec!["one".into()])));
        let next = app.note_reader().unwrap()();
        let _ = app.show_note_embeds(next);
        let _ = app.show_note_embeds(loaded);
        assert_eq!(shown(&app), Some((None, vec!["two".into()])));
    }
}
