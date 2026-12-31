//! Images and files added to the WYSIWYG document by a paste, a drop or the
//! system's file dialog.
//!
//! An image becomes a paragraph of its own; any other file becomes an inline
//! link at the caret. A file in the document's folder is linked where it is;
//! one from elsewhere is copied into `assets/` off the UI thread first, and
//! linked where the caret was when the copy began.

use super::clipboard::ClipImage;
use super::*;

/// How long a drop waits for the rest of its files: the window reports each
/// file of a drop as an event of its own.
const DROP_GATHER: Duration = Duration::from_millis(50);

/// Copies larger than this say so while they run.
const SLOW_COPY_BYTES: u64 = 20 * 1024 * 1024;

/// What the file dialog offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertKind {
    Image,
    /// Any file; an image among them still goes in as an image.
    File,
}

/// Where added files go, taken before a copy starts.
#[derive(Clone, Debug)]
struct Anchor {
    target: Option<Target>,
    /// The text before a caret in a text row: while it is unchanged, the
    /// caret's byte still means the same place.
    before: Option<String>,
}

/// Files on their way into the document.
#[derive(Clone, Debug)]
pub struct AddFiles {
    /// The document they go to: its path and `RichDoc::epoch`.
    doc: PathBuf,
    epoch: u64,
    at: Anchor,
    placed: Vec<PlacedFile>,
    errors: Vec<String>,
    /// The files of the same drop to open once the others are in.
    open: Vec<PathBuf>,
}

/// A file ready to be linked.
#[derive(Clone, Debug)]
struct PlacedFile {
    source: PathBuf,
    url: String,
    /// The copy made for this document, if one was needed.
    copy: Option<PathBuf>,
    /// An image from the clipboard: its name says nothing about it.
    unnamed: bool,
}

impl PlacedFile {
    fn is_image(&self) -> bool {
        doc::is_supported_image_ext(&self.source)
    }

    /// The link text: the file's own name.
    fn label(&self) -> String {
        one_line(self.source.file_name())
    }

    /// An image's alternative text: its name without the extension.
    fn alt(&self) -> String {
        if self.unnamed {
            return String::new();
        }
        one_line(self.source.file_stem())
    }
}

fn one_line(name: Option<&std::ffi::OsStr>) -> String {
    name.map(|n| n.to_string_lossy().replace(char::is_control, " "))
        .unwrap_or_default()
}

/// The file as a path inside the document's folder when it is there by its
/// real location too (`/tmp` and `/private/tmp`), else as given.
fn beside_doc(doc_path: &Path, file: PathBuf) -> PathBuf {
    let Some(dir) = doc_path.parent() else {
        return file;
    };
    if file.starts_with(dir) {
        return file;
    }
    match std::fs::canonicalize(&file) {
        Ok(real) if real.starts_with(dir) => real,
        _ => file,
    }
}

/// Whether a dropped `path` opens in a tab rather than going into the
/// document: a folder, a file type rmdv lists, any other text file, and what
/// cannot be read (its open reports why).
pub(in crate::app) fn drop_opens(path: &Path) -> bool {
    if doc::is_supported_image_ext(path) {
        return false;
    }
    if !path.is_file() || link_opens_in_app(path) {
        return true;
    }
    use std::io::Read as _;
    let mut head = Vec::new();
    match std::fs::File::open(path).and_then(|f| f.take(8 * 1024).read_to_end(&mut head)) {
        Ok(_) => looks_like_text(&head),
        Err(_) => true,
    }
}

/// Text in an encoding rmdv knows; a character cut off at the end is fine.
fn looks_like_text(head: &[u8]) -> bool {
    let start = crate::encoding::decode_start(head.to_vec());
    start.exact && !start.text.contains('\0')
}

/// Copies `source` into the `assets` folder of the document at `doc_path`.
fn copy_file(
    doc_path: &Path,
    source: PathBuf,
    exists: fn(&Path) -> bool,
) -> Result<PlacedFile, String> {
    let name = one_line(source.file_name());
    let saved = save_new_asset(
        |taken| {
            doc::linked_file_asset(doc_path, &source, taken).and_then(|l| Some((l.copy_to?, l.url)))
        },
        exists,
        |f| {
            let mut from = std::fs::File::open(&source)?;
            if !from.metadata()?.is_file() {
                return Err(std::io::ErrorKind::InvalidInput.into());
            }
            std::io::copy(&mut from, f).map(|_| ())
        },
    );
    match saved {
        Ok(Some((copy, url))) => Ok(PlacedFile {
            source,
            url,
            copy: Some(copy),
            unnamed: false,
        }),
        Ok(None) => Err(format!("Could not name a copy of {name}")),
        Err(e) => Err(format!("Could not copy {name}: {e}")),
    }
}

/// Saves a pasted image in the `assets` folder of the document at `doc_path`,
/// named after the time.
fn save_image(
    doc_path: &Path,
    png: &[u8],
    now: doc::ImageTimestamp,
    exists: fn(&Path) -> bool,
) -> Result<PlacedFile, String> {
    let saved = save_new_asset(
        |taken| doc::pasted_image_asset(doc_path, now, taken),
        exists,
        |f| std::io::Write::write_all(f, png),
    );
    match saved {
        Ok(Some((copy, url))) => Ok(PlacedFile {
            source: copy.clone(),
            url,
            copy: Some(copy),
            unnamed: true,
        }),
        Ok(None) => Err("Could not name the image".into()),
        Err(e) => Err(format!("Could not save the image: {e}")),
    }
}

impl App {
    /// A file dropped on the surface waits for the others of its drop.
    pub(super) fn rich_file_dropped(&mut self, path: PathBuf) -> Task<Message> {
        self.drop_hover = false;
        self.rich.dropped.push(path);
        if self.rich.dropped.len() > 1 {
            return Task::none();
        }
        self.rich.dropped_on = self.rich_doc_identity();
        Task::perform(async { tokio::time::sleep(DROP_GATHER).await }, |_| {
            Message::RichDropGathered
        })
    }

    /// Every file of a drop arrived: what rmdv shows opens in tabs, the rest
    /// goes into the document as one edit.
    pub(super) fn rich_drop_gathered(&mut self) -> Task<Message> {
        let files = std::mem::take(&mut self.rich.dropped);
        let on = self.rich.dropped_on.take();
        let (open, add): (Vec<_>, Vec<_>) = files.into_iter().partition(|p| drop_opens(p));
        if add.is_empty() {
            return self.rich_open_dropped(open);
        }
        // Another document came up meanwhile: the drop was not for it.
        if on.is_none() || on != self.rich_doc_identity() || self.editor.is_some() {
            let toast = self.show_error_toast(
                "The document changed, so the dropped files were not added.".into(),
            );
            return Task::batch([toast, self.rich_open_dropped(open)]);
        }
        let target = self.rich.doc.as_ref().and_then(|rd| rd.view.target());
        self.rich_add_files(add, target, open)
    }

    /// The open document: a stale result names another one.
    fn rich_doc_identity(&self) -> Option<(PathBuf, u64)> {
        let rd = self.rich.doc.as_ref()?;
        Some((rd.path.clone(), rd.epoch))
    }

    fn rich_open_dropped(&mut self, open: Vec<PathBuf>) -> Task<Message> {
        Task::batch(
            open.into_iter()
                .map(|p| self.update(Message::OpenExternalPath(p)))
                .collect::<Vec<_>>(),
        )
    }

    /// The files on the clipboard, added at `target`. `None` when it holds
    /// none, or the caret is in code, where the names are pasted as text.
    pub(super) fn rich_paste_files(&mut self, target: Option<Target>) -> Option<Task<Message>> {
        let rd = self.rich.doc.as_ref()?;
        if target.as_ref().is_some_and(|t| target_in_code(&rd.doc, t)) {
            return None;
        }
        let files: Vec<PathBuf> = (self.rich.clipboard_files)()
            .into_iter()
            .filter(|p| p.is_file())
            .collect();
        (!files.is_empty()).then(|| self.rich_add_files(files, target, Vec::new()))
    }

    /// The target of a paste from a menu: what the menu opened on, else the
    /// selection.
    pub(super) fn rich_menu_target(&mut self) -> Option<Target> {
        let menu = self.rich.pending_menu.take();
        menu.and_then(|m| {
            m.target.or_else(|| {
                m.caret.map(|c| {
                    Target::Caret(TextPos {
                        key: c.node.get(),
                        byte: c.byte,
                    })
                })
            })
        })
        .or_else(|| self.rich.doc.as_ref()?.view.target())
    }

    fn rich_add_files(
        &mut self,
        files: Vec<PathBuf>,
        target: Option<Target>,
        open: Vec<PathBuf>,
    ) -> Task<Message> {
        match self.rich_add_at(target) {
            Ok(add) => self.rich_place_files(files, AddFiles { open, ..add }),
            Err(task) => task,
        }
    }

    /// An empty batch for `target` in the open document, or the task that
    /// says why files cannot go there.
    fn rich_add_at(&mut self, target: Option<Target>) -> Result<AddFiles, Task<Message>> {
        let Some(rd) = self.rich.doc.as_ref() else {
            return Err(Task::none());
        };
        if crate::app::is_scratch_path(&rd.path) || rd.path.file_name().is_none() {
            return Err(self.show_toast("Save the document before you add a file.".into()));
        }
        let before = match &target {
            Some(Target::Caret(p)) => rd.text_before(*p),
            _ => None,
        };
        Ok(AddFiles {
            doc: rd.path.clone(),
            epoch: rd.epoch,
            at: Anchor { target, before },
            placed: Vec::new(),
            errors: Vec::new(),
            open: Vec::new(),
        })
    }

    /// `/` Image or File: the typed `/` text goes, then the dialog opens.
    /// The row keeps its place in a list, and the picked files take it.
    pub(super) fn rich_slash_insert(&mut self, kind: InsertKind) -> Task<Message> {
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let Some(node) = rd.view.caret().map(|c| NodeId(c.key)) else {
            return Task::none();
        };
        let len = rd
            .doc
            .node(node)
            .and_then(|n| n.rich())
            .map_or(0, |r| r.len());
        rd.doc.set_selection(Some(Selection {
            anchor: Pos { node, byte: 0 },
            head: Pos { node, byte: len },
        }));
        let cleared = match rd.doc.delete(None) {
            Some(change) => self.rich_apply_change(change),
            None => Task::none(),
        };
        let target = self.rich.doc.as_ref().and_then(|rd| rd.view.target());
        Task::batch([cleared, self.rich_pick_files(kind, target)])
    }

    /// Opens the system's file dialog; what it returns goes to `target`.
    pub(super) fn rich_pick_files(
        &mut self,
        kind: InsertKind,
        target: Option<Target>,
    ) -> Task<Message> {
        match self.rich_add_at(target) {
            Ok(add) => (self.rich.pick_files)(kind)
                .map(move |files| Message::RichFilesPicked(Box::new(add.clone()), files)),
            Err(task) => task,
        }
    }

    /// The user picked `files` for the place `add` holds.
    pub(super) fn rich_files_picked(
        &mut self,
        add: AddFiles,
        files: Vec<PathBuf>,
    ) -> Task<Message> {
        if files.is_empty() {
            return Task::none();
        }
        if !self.rich_takes(&add) {
            return self
                .show_error_toast("The document changed, so the files were not added.".into());
        }
        self.rich_place_files(files, add)
    }

    /// Whether the document `add` was made for is still the one being edited.
    fn rich_takes(&self, add: &AddFiles) -> bool {
        self.rich
            .doc
            .as_ref()
            .is_some_and(|rd| rd.epoch == add.epoch && rd.path == add.doc)
            // The source view is open: the surface's document is out of date.
            && self.editor.is_none()
    }

    /// Copies what has to be copied into `assets/`, then links `files`.
    fn rich_place_files(&mut self, files: Vec<PathBuf>, mut add: AddFiles) -> Task<Message> {
        let exists = self.rich.asset_exists;
        let files: Vec<PathBuf> = files.into_iter().map(|f| beside_doc(&add.doc, f)).collect();
        let in_place: Vec<Option<String>> = files
            .iter()
            .map(|f| {
                doc::linked_file_asset(&add.doc, f, exists)
                    .filter(|l| l.copy_to.is_none())
                    .map(|l| l.url)
            })
            .collect();
        let copies: u64 = files
            .iter()
            .zip(&in_place)
            .filter(|(_, url)| url.is_none())
            .filter_map(|(f, _)| std::fs::metadata(f).ok())
            .map(|m| m.len())
            .sum();
        let all_in_place = in_place.iter().all(Option::is_some);
        let place = move || {
            for (source, url) in files.into_iter().zip(in_place) {
                let placed = match url {
                    Some(url) => Ok(PlacedFile {
                        source,
                        url,
                        copy: None,
                        unnamed: false,
                    }),
                    None => copy_file(&add.doc, source, exists),
                };
                match placed {
                    Ok(p) => add.placed.push(p),
                    Err(e) => add.errors.push(e),
                }
            }
            add
        };
        if all_in_place {
            return self.rich_files_placed(place());
        }
        let copy = Task::perform(
            async move { tokio::task::spawn_blocking(place).await },
            |done| Message::RichFilesPlaced(done.map(Box::new).map_err(|e| e.to_string())),
        );
        if copies > SLOW_COPY_BYTES {
            let toast = self.show_toast("Copying into assets…".into());
            return Task::batch([toast, copy]);
        }
        copy
    }

    /// The files are where they stay: link them, then open the others of
    /// the drop.
    pub(super) fn rich_files_placed(&mut self, add: AddFiles) -> Task<Message> {
        let mut tasks = Vec::new();
        if !self.rich_takes(&add) {
            // Made for a document that is gone; nothing links to them.
            for copy in add.placed.iter().filter_map(|p| p.copy.as_ref()) {
                let _ = std::fs::remove_file(copy);
            }
            tasks.push(self.show_error_toast(
                "The document closed before the files were copied, so they were not added.".into(),
            ));
        } else {
            self.made_here(add.placed.iter().filter_map(|p| p.copy.as_deref()));
            if !add.placed.is_empty() {
                tasks.push(self.rich_link_files(&add.placed, &add.at));
            }
            if !add.errors.is_empty() {
                tasks.push(self.show_error_toast(add.errors.join("\n")));
            }
        }
        tasks.push(self.rich_open_dropped(add.open));
        Task::batch(tasks)
    }

    /// Links `files` at `at` as one undo step: the links inline at the
    /// caret, then each image as a paragraph after it.
    fn rich_link_files(&mut self, files: &[PlacedFile], at: &Anchor) -> Task<Message> {
        let Some(rd) = self.rich.doc.as_mut() else {
            return Task::none();
        };
        let (images, links): (Vec<_>, Vec<_>) = files.iter().partition(|f| f.is_image());
        let links: Vec<(String, String)> =
            links.iter().map(|f| (f.label(), f.url.clone())).collect();
        let now = rd.view.target();
        // The user went on elsewhere during the copy: the caret stays there.
        let keep = (now != at.target).then_some(now).flatten();
        let target = rd.anchored(at);
        let change = one_entry(rd, |rd| {
            let mut last = None;
            let mut after = rd.block_of(target.as_ref());
            if !links.is_empty() {
                let inline = target
                    .as_ref()
                    .is_some_and(|t| rd.select_for_links(t, links.len()));
                let change = if inline {
                    rd.doc.insert_links(&links)
                } else {
                    None
                };
                last = change.or_else(|| rd.doc.insert_link_paragraph(after, &links));
                if !inline {
                    after = rd.doc.selection().map(|s| s.head);
                }
            }
            for f in images {
                if let Some(c) = rd.doc.insert_image(after, &f.url, &f.alt()) {
                    after = rd.doc.selection().map(|s| s.head);
                    last = Some(c);
                }
            }
            last
        });
        let Some(change) = change else {
            return Task::none();
        };
        let task = self.rich_apply_change(change);
        if let (Some(keep), Some(rd)) = (keep, self.rich.doc.as_mut()) {
            // The links went in at the anchor: what follows it in its row
            // moved by their length.
            let added =
                links.iter().map(|(t, _)| t.len()).sum::<usize>() + links.len().saturating_sub(1);
            let moved = |p: TextPos| match (&target, &at.target) {
                (Some(Target::Caret(a)), Some(Target::Caret(b)))
                    if a == b && a.key == p.key && a.byte <= p.byte =>
                {
                    TextPos {
                        byte: p.byte + added,
                        ..p
                    }
                }
                _ => p,
            };
            match keep {
                Target::Caret(p) => rd.view.set_caret(Some(moved(p))),
                Target::Range { start, end } => rd.view.set_selection(moved(start), moved(end)),
                Target::Block(_) => {}
            }
            rd.take_selection();
        }
        task
    }

    /// ⌘V with an image on the clipboard: saves it as
    /// `assets/image-YYYYMMDD-HHMMSS.png` beside the document and inserts
    /// it as its own paragraph (decision row 115). Pixels are made a PNG off
    /// the UI thread; the image then goes where the caret was.
    pub(super) fn rich_paste_image(&mut self, target: Option<Target>) -> Task<Message> {
        let Some(image) = (self.rich.clipboard_image)() else {
            return Task::none();
        };
        let mut add = match self.rich_add_at(target) {
            Ok(add) => add,
            Err(task) => return task,
        };
        let (now, exists) = ((self.rich.now)(), self.rich.asset_exists);
        match image {
            ClipImage::Png(png) => {
                match save_image(&add.doc, &png, now, exists) {
                    Ok(placed) => add.placed.push(placed),
                    Err(e) => add.errors.push(e),
                }
                self.rich_files_placed(add)
            }
            ClipImage::Pixels(pixels) => {
                let save = move || {
                    let saved = pixels
                        .into_png()
                        .map_err(|e| format!("Could not save the image: {e}"))
                        .and_then(|png| save_image(&add.doc, &png, now, exists));
                    match saved {
                        Ok(placed) => add.placed.push(placed),
                        Err(e) => add.errors.push(e),
                    }
                    add
                };
                Task::perform(
                    async move { tokio::task::spawn_blocking(save).await },
                    |done| Message::RichFilesPlaced(done.map(Box::new).map_err(|e| e.to_string())),
                )
            }
        }
    }
}

impl RichDoc {
    /// The text of a text row before `p`.
    fn text_before(&self, p: TextPos) -> Option<String> {
        let rich = self.doc.node(NodeId(p.key))?.rich()?;
        rich.text().get(..p.byte).map(str::to_string)
    }

    /// `at` in the document as it is now.
    fn anchored(&self, at: &Anchor) -> Option<Target> {
        if at.target == self.view.target() {
            return at.target.clone();
        }
        let key = match at.target.as_ref()? {
            Target::Caret(p) => {
                if at.before.is_some() && self.text_before(*p) == at.before {
                    return at.target.clone();
                }
                p.key
            }
            Target::Range { end, .. } => end.key,
            Target::Block(key) => *key,
        };
        self.doc.node(NodeId(key)).map(|_| Target::Block(key))
    }

    /// The position of the block new blocks go after.
    fn block_of(&self, target: Option<&Target>) -> Option<Pos> {
        match target {
            Some(Target::Caret(p)) => Some(pos(*p)),
            Some(Target::Range { end, .. }) => Some(pos(*end)),
            Some(Target::Block(key)) => Some(Pos {
                node: NodeId(*key),
                byte: 0,
            }),
            None => self.doc.nodes().last().map(|n| Pos {
                node: n.id(),
                byte: 0,
            }),
        }
    }

    /// Puts the document's selection at `target` for `count` inline links.
    /// One link takes a range as its text; several go after it. False where
    /// there is no text to put a link in.
    fn select_for_links(&mut self, target: &Target, count: usize) -> bool {
        let (start, end) = match target {
            Target::Caret(p) => (*p, *p),
            Target::Range { start, end } if count == 1 && start.key == end.key => (*start, *end),
            Target::Range { end, .. } => (*end, *end),
            Target::Block(_) => return false,
        };
        if let Some(cell) = self.table_sel(start, end) {
            self.doc.set_table_selection(Some(cell));
            return true;
        }
        if self
            .doc
            .node(NodeId(end.key))
            .is_none_or(|n| n.rich().is_none())
        {
            return false;
        }
        self.doc.set_selection(Some(Selection {
            anchor: pos(start),
            head: pos(end),
        }));
        true
    }
}

/// Asks for files in the system's dialog: a sheet of the window on macOS.
/// No message when the user cancels.
pub(super) fn pick_files(kind: InsertKind) -> Task<Vec<PathBuf>> {
    iced::window::latest()
        .and_then(move |id| {
            // Here because AppKit wants the panel made on the main thread.
            iced::window::run(id, move |window| {
                let dialog = rfd::AsyncFileDialog::new().set_parent(window);
                let dialog = match kind {
                    InsertKind::Image => dialog
                        .set_title("Insert Image")
                        .add_filter("Images", &image_filter()),
                    InsertKind::File => dialog.set_title("Insert File"),
                };
                dialog.pick_files()
            })
        })
        .then(Task::future)
        .then(|picked| match picked {
            Some(files) => Task::done(files.iter().map(|f| f.path().to_path_buf()).collect()),
            None => Task::none(),
        })
}

/// The extensions of the image dialog. The Linux dialogs match them by case,
/// so they get both.
fn image_filter() -> Vec<String> {
    let mut all: Vec<String> = doc::IMAGE_EXTS.map(str::to_string).to_vec();
    if cfg!(target_os = "linux") {
        all.extend(doc::IMAGE_EXTS.map(str::to_ascii_uppercase));
    }
    all
}
