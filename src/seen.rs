//! What the reader has seen of each document: the store behind the dots in
//! the sidebar and the marks for what changed since the last reading.
//!
//! One JSON file per folder holds, for each document in it, the version last
//! read (one hash per line) and what the file held at the last look. For a
//! document that was opened in rmdv its text is kept too, so the old wording
//! can be shown. All of it stays on this computer, in the app's data folder,
//! readable only by its owner.
//!
//! The store is shared between the interface and its workers. Nothing holds
//! the lock while it reads a document.

use crate::changes::{self, LineHash, Lines, Version};
use crate::export_html::is_rmdv_export;
use crate::formats::Format;
use crate::tree::{Node, WorkspaceSnapshot};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A text longer than this is not kept: its changed lines are still marked,
/// only their old wording is missing.
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;
/// All kept texts together; the ones written longest ago go first.
const MAX_TEXTS_BYTES: u64 = 64 * 1024 * 1024;
/// A document with more lines has a dot, but no marks.
const MAX_LINES: usize = 50_000;
/// Files past this are told apart by size and time alone.
const MAX_READ_BYTES: u64 = 16 * 1024 * 1024;
/// Records of files that are gone are kept this long: a git branch that is
/// checked out again must not bring all its files back as new.
const GONE_KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// A file written this recently may be written again within the same time
/// stamp, so its size and time prove nothing yet.
const UNSETTLED: Duration = Duration::from_secs(3);
/// Raise this with every new file type in [`crate::picker::is_markdown_path`]:
/// files of a type rmdv did not list before are not new.
const FILE_TYPES: u32 = 2;
const FORMAT: u32 = 1;

/// The store's folder for this user: `<data dir>/rmdv/seen`.
pub fn default_root() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("rmdv").join("seen"))
}

/// How a document stands against the version last read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unseen {
    /// It appeared after its folder was listed, and was never read.
    New,
    Changed,
}

/// What was read of a document so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Known {
    /// Nothing is recorded: what it holds now counts as read.
    First,
    /// It is new since its folder was listed.
    New,
    Read(Version),
    /// Read once, but only its digest is recorded.
    Digest(u64),
}

/// The folders of one scan.
#[derive(Debug, Clone, Default)]
pub struct Listing {
    /// The folder open in the sidebar.
    pub root: PathBuf,
    /// The scan listed dot files too.
    pub hidden: bool,
    pub folders: Vec<ListedFolder>,
}

#[derive(Debug, Clone, Default)]
pub struct ListedFolder {
    pub path: PathBuf,
    pub files: Vec<PathBuf>,
    /// The scan read all of the folder itself.
    pub complete: bool,
    /// Subfolders the scan did not read, or not all of.
    pub partial: BTreeSet<String>,
}

impl Listing {
    /// The folders of `snapshot`, scanned for the workspace at `root`. Those
    /// for piped documents are left out: nothing is kept of them.
    pub fn of(root: &Path, snapshot: &WorkspaceSnapshot, hidden: bool) -> Self {
        fn walk(node: &Node, snapshot: &WorkspaceSnapshot, out: &mut Vec<ListedFolder>) {
            if crate::stdin_doc::is_spooled(&node.path) {
                return;
            }
            let cut = |node: &Node| snapshot.unlisted.contains(&node.path);
            out.push(ListedFolder {
                path: node.path.clone(),
                files: snapshot.sidebar_files.files_for(&node.path).to_vec(),
                complete: !cut(node),
                partial: node
                    .children
                    .iter()
                    .filter(|child| cut(child))
                    .map(|child| child.name.clone())
                    .collect(),
            });
            for child in &node.children {
                walk(child, snapshot, out);
            }
        }
        let mut folders = Vec::new();
        walk(&snapshot.root, snapshot, &mut folders);
        Self {
            root: root.to_path_buf(),
            hidden,
            folders,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Folder {
    #[serde(default)]
    format: u32,
    /// Whose records these are.
    #[serde(default)]
    path: PathBuf,
    /// Set once the folder was listed completely: a file without a record is
    /// new from then on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    listed: Option<Listed>,
    #[serde(default)]
    files: BTreeMap<String, Entry>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Listed {
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    types: u32,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    partial: BTreeSet<String>,
}

impl Listed {
    /// Whether an entry `name` without a record appeared after this listing.
    fn lacks(&self, name: &str) -> bool {
        self.types == FILE_TYPES
            && (self.hidden || !name.starts_with('.'))
            && !self.partial.contains(name)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Entry {
    /// The version last read; `None` for a new file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    read: Option<Read>,
    /// What the file held at the last look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    disk: Option<Disk>,
    /// Whatever the next look finds counts as read: the reader said so, or
    /// made the file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    adopt: bool,
    /// When the file was found gone, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gone: Option<u64>,
}

impl Entry {
    fn unseen(&self) -> Option<Unseen> {
        if self.adopt || self.gone.is_some() {
            return None;
        }
        match (&self.read, &self.disk) {
            (None, _) => Some(Unseen::New),
            (Some(read), Some(disk)) => (read.digest != disk.digest).then_some(Unseen::Changed),
            (Some(_), None) => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Read {
    #[serde(with = "hex")]
    digest: u64,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "hex_lines")]
    lines: Option<Vec<LineHash>>,
    /// Name of the file in `texts/` that holds the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
struct Disk {
    len: u64,
    /// Nanoseconds since 1970; 0 when it proves nothing (see [`UNSETTLED`]).
    time: u64,
    #[serde(with = "hex")]
    digest: u64,
}

/// JSON numbers past 2^53 do not survive every reader.
mod hex {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &u64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("{value:016x}"))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        let text = String::deserialize(d)?;
        u64::from_str_radix(&text, 16).map_err(serde::de::Error::custom)
    }
}

/// Line hashes as one string, eight digits each: a list of numbers would take
/// more room and time.
mod hex_lines {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::fmt::Write;

    pub fn serialize<S: Serializer>(value: &Option<Vec<u32>>, s: S) -> Result<S::Ok, S::Error> {
        let mut text = String::new();
        for line in value.iter().flatten() {
            let _ = write!(text, "{line:08x}");
        }
        s.serialize_str(&text)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u32>>, D::Error> {
        let text = String::deserialize(d)?;
        let bad = || serde::de::Error::custom("line hashes");
        if text.len() % 8 != 0 || !text.is_ascii() {
            return Err(bad());
        }
        (0..text.len() / 8)
            .map(|i| u32::from_str_radix(&text[i * 8..i * 8 + 8], 16).map_err(|_| bad()))
            .collect::<Result<_, _>>()
            .map(Some)
    }
}

#[derive(Debug, Default)]
struct Store {
    /// `None` keeps everything in memory.
    root: Option<PathBuf>,
    folders: HashMap<PathBuf, Folder>,
    /// Folders to write.
    unsaved: HashSet<PathBuf>,
    /// Texts to write, by their name in `texts/`.
    texts: HashMap<String, Arc<str>>,
    /// Texts no record names any more.
    unused: Vec<String>,
    /// See [`Seen::revision`].
    revision: Arc<AtomicU64>,
    swept: bool,
}

/// The shared store. A clone is another handle to the same one.
#[derive(Debug, Clone)]
pub struct Seen {
    store: Arc<Mutex<Store>>,
    revision: Arc<AtomicU64>,
    on_disk: bool,
    /// One writer at a time, so an older state never lands last.
    writing: Arc<Mutex<()>>,
}

impl Default for Seen {
    /// Kept in memory only.
    fn default() -> Self {
        Self::at(None)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Seen {
    /// The store in `root`. Folders load when they are first asked for.
    pub fn at(root: Option<PathBuf>) -> Self {
        let store = Store {
            root,
            ..Store::default()
        };
        Self {
            on_disk: store.root.is_some(),
            revision: store.revision.clone(),
            store: Arc::new(Mutex::new(store)),
            writing: Arc::default(),
        }
    }

    /// Whether there is anything to [`Seen::save`] to.
    pub fn on_disk(&self) -> bool {
        self.on_disk
    }

    /// Counts the changes to the store, for views that cache what they read
    /// here and for whoever saves it. Never waits for a worker.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    /// The documents among `files` with something unread.
    pub fn unseen<'a>(
        &self,
        files: impl IntoIterator<Item = &'a Path>,
    ) -> HashMap<PathBuf, Unseen> {
        let store = lock(&self.store);
        files
            .into_iter()
            .filter_map(|file| Some((file.to_path_buf(), store.entry(file)?.unseen()?)))
            .collect()
    }

    /// Whether what is known of `file` takes no reading of a folder's
    /// records, which may be long.
    pub fn has_at_hand(&self, file: &Path) -> bool {
        let store = lock(&self.store);
        store.root.is_none()
            || file
                .parent()
                .is_some_and(|dir| store.folders.contains_key(dir))
    }

    /// What was read of `file` before now. `root` is the folder open in the
    /// sidebar.
    pub fn known(&self, file: &Path, root: Option<&Path>) -> Known {
        let mut store = lock(&self.store);
        let Some((dir, name)) = split(file) else {
            return Known::First;
        };
        store.load(dir);
        if let Some(entry) = store.entry(file) {
            let Some(read) = entry.read.clone().filter(|_| !entry.adopt) else {
                return if entry.adopt {
                    Known::First
                } else {
                    Known::New
                };
            };
            let text = read
                .text
                .as_deref()
                .and_then(|name| store.text(name))
                // The text and its record are two files: they may be from
                // two moments after a crash.
                .filter(|text| changes::digest(Lines::of(text).hashes()) == read.digest);
            return match (read.lines, text) {
                (_, Some(text)) => Known::Read(Version::of(&text)),
                (Some(hashes), None) => Known::Read(Version { hashes, text: None }),
                (None, None) => Known::Digest(read.digest),
            };
        }
        if store.appeared(dir, name, root) {
            Known::New
        } else {
            Known::First
        }
    }

    /// `file` was read up to `version`; it holds text with the digest `now`.
    pub fn set_read(&self, file: &Path, version: &Version, now: u64) {
        let Some((dir, name)) = split(file) else {
            return;
        };
        let mut store = lock(&self.store);
        store.load(dir);
        let old = store.entry(file).cloned().unwrap_or_default();
        let digest = version.digest();
        let keep = version
            .text
            .as_deref()
            .filter(|text| text.len() <= MAX_TEXT_BYTES);
        let disk = match old.disk {
            Some(disk) if disk.digest == now => disk,
            // Its size and time are for the next look to find.
            _ => Disk {
                digest: now,
                ..Disk::default()
            },
        };
        let mut text = old.read.as_ref().and_then(|read| read.text.clone());
        let same = old.read.as_ref().is_some_and(|read| read.digest == digest);
        if same && text.is_some() == keep.is_some() && old.disk == Some(disk) && !old.adopt {
            return;
        }
        match keep {
            Some(keep) => {
                let name = text.get_or_insert_with(|| text_name(file));
                if !same || !store.texts.contains_key(name) {
                    store.texts.insert(name.clone(), Arc::from(keep));
                }
            }
            None => {
                if let Some(name) = text.take() {
                    store.drop_text(name);
                }
            }
        }
        let entry = Entry {
            read: Some(Read {
                digest,
                lines: (version.hashes.len() <= MAX_LINES).then(|| version.hashes.clone()),
                text,
            }),
            disk: Some(disk),
            ..Entry::default()
        };
        store.put(dir, name, entry);
    }

    /// Whatever `files` hold at the next look counts as read. Follow up with
    /// [`Seen::survey`].
    pub fn adopt<'a>(&self, files: impl IntoIterator<Item = &'a Path>) {
        let mut store = lock(&self.store);
        for file in files {
            let Some((dir, name)) = split(file) else {
                continue;
            };
            store.load(dir);
            let entry = Entry {
                adopt: true,
                ..store.entry(file).cloned().unwrap_or_default()
            };
            store.put(dir, name, entry);
        }
    }

    /// A file or folder was moved from `old` to `new` in rmdv: its records
    /// follow.
    pub fn rewire(&self, old: &Path, new: &Path) {
        let mut store = lock(&self.store);
        for path in [old, new] {
            if let Some((dir, _)) = split(path) {
                store.load(dir);
            }
        }
        if let (Some((from, name)), Some((to, renamed))) = (split(old), split(new)) {
            let entry = store
                .folders
                .get_mut(from)
                .and_then(|folder| folder.files.remove(name));
            if let Some(entry) = entry {
                store.touch(from);
                store.put(to, renamed, entry);
                return;
            }
        }
        store.load_below(old);
        let below: Vec<PathBuf> = store
            .folders
            .keys()
            .filter(|dir| dir.starts_with(old))
            .cloned()
            .collect();
        for dir in below {
            let Some(mut folder) = store.folders.remove(&dir) else {
                continue;
            };
            store.touch(&dir);
            let to = match dir.strip_prefix(old) {
                Ok(rest) if rest.as_os_str().is_empty() => new.to_path_buf(),
                Ok(rest) => new.join(rest),
                Err(_) => continue,
            };
            folder.path = to.clone();
            store.folders.insert(to.clone(), folder);
            store.touch(&to);
        }
    }

    /// Compare the documents of `listing` with what was last read. Blocking:
    /// it reads every document that is not known yet or was written since the
    /// last look.
    pub fn survey(&self, listing: &Listing) {
        for folder in &listing.folders {
            self.load_folder(&folder.path);
        }
        let mut looks: Vec<(PathBuf, Stat)> = listing
            .folders
            .iter()
            .flat_map(|folder| &folder.files)
            .filter_map(|file| Some((file.clone(), Stat::of(file)?)))
            .collect();
        {
            let store = lock(&self.store);
            looks.retain(|(file, stat)| {
                store.entry(file).is_none_or(|entry| {
                    let same = entry
                        .disk
                        .is_some_and(|disk| (disk.len, disk.time) == (stat.len, stat.time));
                    entry.adopt || !same || stat.time == 0 || entry.gone.is_some()
                })
            });
        }
        let looks: HashMap<PathBuf, Look> = looks
            .into_iter()
            .filter_map(|(file, stat)| {
                let look = stat.look(&file)?;
                Some((file, look))
            })
            .collect();
        // A page rmdv exported holds nothing its note does not.
        let exported: Vec<&Path> = looks
            .keys()
            .map(PathBuf::as_path)
            .filter(|file| Format::of(file) == Format::Html && is_rmdv_export(file))
            .collect();
        self.adopt(exported);
        lock(&self.store).apply(listing, looks);
        self.sweep();
    }

    /// Reads a folder's records without holding up other users of the store.
    fn load_folder(&self, dir: &Path) {
        let file = {
            let store = lock(&self.store);
            if store.folders.contains_key(dir) {
                return;
            }
            store.file_of(dir)
        };
        let folder = Folder::read(file.as_deref(), dir);
        lock(&self.store).add(folder);
    }

    /// Write what changed. Blocking.
    pub fn save(&self) {
        let _one = lock(&self.writing);
        let (root, folders, texts, unused) = {
            let mut store = lock(&self.store);
            let Some(root) = store.root.clone() else {
                return;
            };
            let folders: Vec<(String, Option<Folder>)> = std::mem::take(&mut store.unsaved)
                .into_iter()
                .map(|dir| (store.name_of(&dir), store.folders.get(&dir).cloned()))
                .collect();
            let texts: Vec<_> = store
                .texts
                .iter()
                .map(|(name, text)| (name.clone(), text.clone()))
                .collect();
            (root, folders, texts, std::mem::take(&mut store.unused))
        };
        let say = |what: &Path, error: std::io::Error| {
            eprintln!("rmdv: could not save {}: {error}", what.display());
        };
        // Texts first: a record never names a text that is not there.
        for (name, text) in &texts {
            let file = root.join(TEXTS).join(name);
            match crate::fs_atomic::write_private(&file, text.as_bytes()) {
                Ok(()) => {
                    let mut store = lock(&self.store);
                    if store.texts.get(name).is_some_and(|t| Arc::ptr_eq(t, text)) {
                        store.texts.remove(name);
                    }
                }
                Err(error) => say(&file, error),
            }
        }
        for (name, folder) in folders {
            let file = root.join(name);
            let done = match folder.filter(|folder| !folder.is_empty()) {
                Some(folder) => serde_json::to_vec(&folder)
                    .map_err(std::io::Error::other)
                    .and_then(|json| crate::fs_atomic::write_private(&file, &json)),
                None => remove(&file),
            };
            if let Err(error) = done {
                say(&file, error);
            }
        }
        for name in unused {
            let _ = remove(&root.join(TEXTS).join(name));
        }
    }

    /// Starts anew with nothing read, and returns the store so far. Workers
    /// that still have that one change nothing here.
    pub fn renew(&mut self) -> Self {
        let root = lock(&self.store).root.clone();
        std::mem::replace(self, Self::at(root))
    }

    /// Removes what the store wrote. It writes nothing from then on, also not
    /// what a worker still adds. Blocking.
    pub fn clear(&self) {
        let _one = lock(&self.writing);
        let store = std::mem::take(&mut *lock(&self.store));
        if let Some(root) = store.root {
            // Only what the store wrote: the folder may be shared one day.
            for entry in std::fs::read_dir(&root).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "json") {
                    let _ = remove(&path);
                }
            }
            let _ = std::fs::remove_dir_all(root.join(TEXTS));
            let _ = std::fs::remove_dir(&root);
        }
    }

    /// Once per run: drop the records of folders that are long gone, and the
    /// oldest texts past the limit.
    fn sweep(&self) {
        let root = {
            let mut store = lock(&self.store);
            if std::mem::replace(&mut store.swept, true) {
                return;
            }
            store.root.clone()
        };
        let Some(root) = root else {
            return;
        };
        let _one = lock(&self.writing);
        let files = |dir: &Path| -> Vec<(PathBuf, std::fs::Metadata)> {
            std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|entry| Some((entry.path(), entry.metadata().ok()?)))
                .filter(|(_, meta)| meta.is_file())
                .collect()
        };
        let old = |meta: &std::fs::Metadata| {
            meta.modified()
                .ok()
                .and_then(|at| at.elapsed().ok())
                .is_some_and(|age| age > GONE_KEPT)
        };
        for (file, meta) in files(&root) {
            let records = file.extension().is_some_and(|e| e == "json");
            if !records || !old(&meta) {
                continue;
            }
            let folder: Option<Folder> = std::fs::read(&file)
                .ok()
                .and_then(|json| serde_json::from_slice(&json).ok());
            if folder.as_ref().is_some_and(|folder| folder.path.is_dir()) {
                continue;
            }
            for name in folder.iter().flat_map(Folder::texts) {
                let _ = remove(&root.join(TEXTS).join(name));
            }
            let _ = remove(&file);
        }
        let mut texts = files(&root.join(TEXTS));
        texts.sort_by_key(|(_, meta)| std::cmp::Reverse(meta.modified().ok()));
        let mut total = 0;
        for (file, meta) in texts {
            total += meta.len();
            if total > MAX_TEXTS_BYTES {
                let _ = remove(&file);
            }
        }
    }
}

const TEXTS: &str = "texts";

fn remove(file: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(file) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The folder and name of a file. Names that are not text have no records.
fn split(file: &Path) -> Option<(&Path, &str)> {
    Some((file.parent()?, file.file_name()?.to_str()?))
}

fn text_name(file: &Path) -> String {
    let id = changes::digest_bytes(file.as_os_str().as_encoded_bytes());
    // Not the path alone: a file moved away keeps its text's name.
    format!("{id:016x}-{:x}.txt", nanos(SystemTime::now()))
}

fn nanos(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(0))
}

impl Folder {
    fn read(file: Option<&Path>, dir: &Path) -> Self {
        file.and_then(|file| std::fs::read(file).ok())
            .and_then(|json| serde_json::from_slice::<Self>(&json).ok())
            .filter(|folder| folder.format == FORMAT && folder.path == dir)
            .unwrap_or_else(|| Self {
                format: FORMAT,
                path: dir.to_path_buf(),
                ..Self::default()
            })
    }

    fn is_empty(&self) -> bool {
        self.listed.is_none() && self.files.is_empty()
    }

    fn texts(&self) -> impl Iterator<Item = &String> {
        self.files
            .values()
            .filter_map(|entry| entry.read.as_ref()?.text.as_ref())
    }
}

impl Store {
    fn entry(&self, file: &Path) -> Option<&Entry> {
        let (dir, name) = split(file)?;
        self.folders.get(dir)?.files.get(name)
    }

    fn name_of(&self, dir: &Path) -> String {
        let id = changes::digest_bytes(dir.as_os_str().as_encoded_bytes());
        format!("{id:016x}.json")
    }

    fn file_of(&self, dir: &Path) -> Option<PathBuf> {
        Some(self.root.as_ref()?.join(self.name_of(dir)))
    }

    fn load(&mut self, dir: &Path) {
        if !self.folders.contains_key(dir) {
            self.add(Folder::read(self.file_of(dir).as_deref(), dir));
        }
    }

    /// Takes in records from disk. They are news to a view, but nothing to
    /// save.
    fn add(&mut self, folder: Folder) {
        if self.folders.contains_key(&folder.path) {
            return;
        }
        if !folder.files.is_empty() {
            self.revision.fetch_add(1, Ordering::AcqRel);
        }
        self.folders.insert(folder.path.clone(), folder);
    }

    /// Loads the records of every folder inside `dir`.
    fn load_below(&mut self, dir: &Path) {
        let Some(root) = self.root.clone() else {
            return;
        };
        for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let file = entry.path();
            if file.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let folder: Option<Folder> = std::fs::read(file)
                .ok()
                .and_then(|json| serde_json::from_slice(&json).ok());
            if let Some(folder) = folder.filter(|f| f.format == FORMAT && f.path.starts_with(dir)) {
                self.add(folder);
            }
        }
    }

    fn touch(&mut self, dir: &Path) {
        self.unsaved.insert(dir.to_path_buf());
        self.revision.fetch_add(1, Ordering::AcqRel);
    }

    fn put(&mut self, dir: &Path, name: &str, entry: Entry) {
        self.load(dir);
        if let Some(folder) = self.folders.get_mut(dir) {
            folder.files.insert(name.to_string(), entry);
        }
        self.touch(dir);
    }

    fn text(&self, name: &str) -> Option<String> {
        if let Some(text) = self.texts.get(name) {
            return Some(text.to_string());
        }
        std::fs::read_to_string(self.root.as_ref()?.join(TEXTS).join(name)).ok()
    }

    fn drop_text(&mut self, name: String) {
        self.texts.remove(&name);
        self.unused.push(name);
    }

    /// Whether `name` in `dir`, which has no record, came after the last
    /// listing, as far as the listings tell.
    fn appeared(&mut self, dir: &Path, name: &str, root: Option<&Path>) -> bool {
        self.load(dir);
        if let Some(listed) = self.folders.get(dir).and_then(|f| f.listed.as_ref()) {
            return listed.lacks(name);
        }
        // The folder was never listed: is it new itself?
        let Some((parent, name)) = split(dir).filter(|_| root.is_some_and(|root| dir != root))
        else {
            return false;
        };
        root.is_some_and(|root| parent.starts_with(root)) && self.appeared(parent, name, root)
    }

    fn apply(&mut self, listing: &Listing, mut looks: HashMap<PathBuf, Look>) {
        // Judged against the listings before this one.
        let new: HashSet<PathBuf> = looks
            .keys()
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .filter(|file| {
                self.entry(file).is_none()
                    && split(file)
                        .is_some_and(|(dir, name)| self.appeared(dir, name, Some(&listing.root)))
            })
            .collect();
        let now = nanos(SystemTime::now()) / 1_000_000_000;
        let mut unused = Vec::new();
        for listed in &listing.folders {
            self.load(&listed.path);
            let Some(folder) = self.folders.get_mut(&listed.path) else {
                continue;
            };
            let mut changed = false;
            let mut here = HashSet::new();
            for file in &listed.files {
                let Some((_, name)) = split(file) else {
                    continue;
                };
                here.insert(name);
                let Some(look) = looks.remove(file) else {
                    continue;
                };
                let entry = folder.files.entry(name.to_string());
                let entry = match entry {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        changed = true;
                        entry.insert(Entry {
                            adopt: !new.contains(file),
                            ..Entry::default()
                        })
                    }
                };
                if entry.adopt {
                    let same = entry
                        .read
                        .as_ref()
                        .is_some_and(|read| read.digest == look.disk.digest);
                    if !same {
                        // The old text is another version's now.
                        let text = entry.read.take().and_then(|read| read.text);
                        unused.extend(text);
                        entry.read = Some(Read {
                            digest: look.disk.digest,
                            lines: look.lines,
                            text: None,
                        });
                    }
                    entry.adopt = false;
                    changed = true;
                }
                if entry.disk != Some(look.disk) || entry.gone.is_some() {
                    entry.disk = Some(look.disk);
                    entry.gone = None;
                    changed = true;
                }
            }
            if listed.complete {
                folder.files.retain(|name, entry| {
                    if here.contains(name.as_str()) || (name.starts_with('.') && !listing.hidden) {
                        return true;
                    }
                    let gone = *entry.gone.get_or_insert_with(|| {
                        changed = true;
                        now
                    });
                    let keep = now.saturating_sub(gone) < GONE_KEPT.as_secs();
                    if !keep {
                        changed = true;
                        unused.extend(entry.read.take().and_then(|read| read.text));
                    }
                    keep
                });
                let before = folder.listed.clone().unwrap_or_default();
                let listed = Listed {
                    hidden: listing.hidden || (before.types == FILE_TYPES && before.hidden),
                    types: FILE_TYPES,
                    partial: listed.partial.clone(),
                };
                if folder.listed.as_ref() != Some(&listed) {
                    folder.listed = Some(listed);
                    changed = true;
                }
            }
            if changed {
                self.touch(&listed.path);
            }
        }
        for name in unused {
            self.drop_text(name);
        }
    }
}

/// Size and time of a file.
#[derive(Debug, Clone, Copy)]
struct Stat {
    len: u64,
    /// When it was written, in nanoseconds since 1970.
    written: u64,
    /// The same as [`Disk::time`]: 0 when it proves nothing yet.
    time: u64,
    /// The bytes are on this computer: reading a file that lives in iCloud
    /// Drive or OneDrive would download it.
    local: bool,
}

struct Look {
    disk: Disk,
    lines: Option<Vec<LineHash>>,
}

impl Stat {
    fn of(file: &Path) -> Option<Self> {
        Self::at(file, SystemTime::now())
    }

    fn at(file: &Path, now: SystemTime) -> Option<Self> {
        let meta = std::fs::metadata(file).ok().filter(|meta| meta.is_file())?;
        let at = meta.modified().ok()?;
        let settled = now.duration_since(at).is_ok_and(|age| age > UNSETTLED);
        Some(Self {
            len: meta.len(),
            written: nanos(at),
            time: if settled { nanos(at) } else { 0 },
            local: is_local(&meta),
        })
    }

    fn look(self, file: &Path) -> Option<Look> {
        let disk = |digest| Disk {
            len: self.len,
            time: self.time,
            digest,
        };
        if !self.local || self.len > MAX_READ_BYTES {
            let stamp = [self.len.to_le_bytes(), self.written.to_le_bytes()].concat();
            return Some(Look {
                disk: disk(changes::digest_bytes(&stamp)),
                lines: None,
            });
        }
        let bytes = std::fs::read(file).ok()?;
        if !is_text(file) {
            return Some(Look {
                disk: disk(changes::digest_bytes(&bytes)),
                lines: None,
            });
        }
        let lines = Lines::of(&crate::encoding::text_of(file, bytes));
        Some(Look {
            disk: disk(changes::digest(lines.hashes())),
            lines: (lines.len() <= MAX_LINES).then(|| lines.hashes().to_vec()),
        })
    }
}

/// Whether a document is compared by lines.
fn is_text(file: &Path) -> bool {
    !file
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}

#[cfg(target_os = "macos")]
fn is_local(meta: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    // SF_DATALESS (sys/stat.h): the content is in the cloud.
    meta.st_flags() & 0x4000_0000 == 0
}

#[cfg(windows)]
fn is_local(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // FILE_ATTRIBUTE_OFFLINE, _RECALL_ON_OPEN and _RECALL_ON_DATA_ACCESS.
    meta.file_attributes() & (0x1000 | 0x4_0000 | 0x40_0000) == 0
}

#[cfg(not(any(target_os = "macos", windows)))]
fn is_local(_: &std::fs::Metadata) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    /// A folder with documents and a store beside it, removed at the end.
    struct Bench {
        dir: PathBuf,
        docs: PathBuf,
        seen: Seen,
    }

    impl Bench {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("rmdv-seen-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let docs = dir.join("docs");
            std::fs::create_dir_all(&docs).unwrap();
            let seen = Seen::at(Some(dir.join("store")));
            Self { dir, docs, seen }
        }

        fn file(&self, name: &str) -> PathBuf {
            self.docs.join(name)
        }

        fn write(&self, name: &str, text: &str) {
            let file = self.file(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
        }

        fn survey_with(&self, hidden: bool) -> Vec<(String, Unseen)> {
            let snapshot = crate::tree::build_workspace(&self.docs, hidden).unwrap();
            self.seen
                .survey(&Listing::of(&self.docs, &snapshot, hidden));
            let files: Vec<PathBuf> = snapshot
                .sidebar_files
                .folders()
                .flat_map(|(_, files)| files.to_vec())
                .collect();
            let mut unseen: Vec<_> = self
                .seen
                .unseen(files.iter().map(PathBuf::as_path))
                .into_iter()
                .map(|(file, state)| {
                    let name = file.strip_prefix(&self.docs).unwrap();
                    (name.to_string_lossy().replace('\\', "/"), state)
                })
                .collect();
            unseen.sort_by(|a, b| a.0.cmp(&b.0));
            unseen
        }

        fn survey(&self) -> Vec<(String, Unseen)> {
            self.survey_with(false)
        }

        /// Write to disk, and start again from there.
        fn restart(&mut self) {
            self.seen.save();
            self.seen = Seen::at(Some(self.dir.join("store")));
        }

        fn known(&self, name: &str) -> Known {
            self.seen.known(&self.file(name), Some(&self.docs))
        }

        fn read(&self, name: &str) {
            let text = std::fs::read_to_string(self.file(name)).unwrap();
            let version = Version::of(&text);
            self.seen
                .set_read(&self.file(name), &version, version.digest());
        }

        fn stored(&self) -> Vec<PathBuf> {
            let mut out = Vec::new();
            for dir in [self.dir.join("store"), self.dir.join("store").join(TEXTS)] {
                out.extend(
                    std::fs::read_dir(dir)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.is_file()),
                );
            }
            out
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn new(name: &str) -> (String, Unseen) {
        (name.into(), Unseen::New)
    }

    fn changed(name: &str) -> (String, Unseen) {
        (name.into(), Unseen::Changed)
    }

    #[test]
    fn a_folder_seen_for_the_first_time_is_read() {
        let mut bench = Bench::new();
        bench.write("a.md", "one");
        bench.write("sub/b.md", "two");
        assert_eq!(bench.survey(), []);
        bench.restart();
        assert_eq!(bench.survey(), []);
    }

    #[test]
    fn files_that_appear_or_change_later_are_unseen() {
        let mut bench = Bench::new();
        bench.write("a.md", "one");
        bench.write("sub/b.md", "two");
        bench.survey();
        // rmdv is closed while an agent works.
        bench.restart();
        bench.write("a.md", "one, changed");
        bench.write("c.md", "new");
        bench.write("sub/deep/d.md", "new folder");
        let unseen = [changed("a.md"), new("c.md"), new("sub/deep/d.md")];
        assert_eq!(bench.survey(), unseen);
        // They stay unseen until they are read.
        bench.restart();
        assert_eq!(bench.survey(), unseen);
        bench.read("a.md");
        bench.read("c.md");
        assert_eq!(bench.survey(), [new("sub/deep/d.md")]);
        bench.restart();
        assert_eq!(bench.survey(), [new("sub/deep/d.md")]);
    }

    #[test]
    fn a_page_rmdv_exported_is_never_new() {
        let bench = Bench::new();
        bench.write("a.md", "one");
        bench.survey();
        let export = |text: &str| crate::export_html::to_html(text, &Default::default());
        bench.write("a.html", &export("one"));
        bench.write("b.html", "<p>one</p>");
        assert_eq!(bench.survey(), [new("b.html")]);
        // Exported again after an edit.
        bench.write("a.html", &export("one and more"));
        assert_eq!(bench.survey(), [new("b.html")]);
    }

    #[test]
    fn the_same_text_again_is_nothing_new() {
        let bench = Bench::new();
        bench.write("a.md", "one\n");
        bench.write("b.md", "two\n");
        bench.survey();
        // Another branch, and back.
        bench.write("a.md", "other\n");
        std::fs::remove_file(bench.file("b.md")).unwrap();
        assert_eq!(bench.survey(), [changed("a.md")]);
        bench.write("a.md", "one\n");
        bench.write("b.md", "two\n");
        assert_eq!(bench.survey(), []);
        // Line endings and blank lines are no change.
        bench.write("a.md", "\r\none\r\n");
        assert_eq!(bench.survey(), []);
    }

    #[test]
    fn hidden_files_shown_for_the_first_time_are_not_new() {
        let bench = Bench::new();
        bench.write("a.md", "one");
        bench.write(".notes/b.md", "two");
        bench.write(".c.md", "three");
        assert_eq!(bench.survey_with(false), []);
        assert_eq!(bench.survey_with(true), []);
        bench.write(".d.md", "later");
        assert_eq!(bench.survey_with(true), [new(".d.md")]);
        // Hidden again: nothing is taken for deleted.
        assert_eq!(bench.survey_with(false), []);
        assert_eq!(bench.survey_with(true), [new(".d.md")]);
    }

    #[test]
    fn files_the_scan_did_not_reach_are_not_new() {
        let bench = Bench::new();
        bench.write("a/1.md", "one");
        bench.write("b/2.md", "two");
        let listing = |entries: usize| {
            let snapshot =
                crate::tree::build_workspace_with_limits(&bench.docs, false, 12, 8, 5_000, entries)
                    .unwrap();
            Listing::of(&bench.docs, &snapshot, false)
        };
        // The scan stops before it looks into `b`.
        let cut = listing(3);
        assert!(cut.folders[0].partial.contains("b"), "{cut:?}");
        bench.seen.survey(&cut);
        assert_eq!(bench.survey(), []);
        bench.write("b/3.md", "three");
        assert_eq!(bench.survey(), [new("b/3.md")]);
    }

    #[test]
    fn what_was_read_comes_back_with_its_text_once_opened() {
        let mut bench = Bench::new();
        bench.write("a.md", "one\n\ntwo\n");
        bench.survey();
        let hashes = Lines::of("one\n\ntwo\n").hashes().to_vec();
        // Listed only: lines, no text.
        let listed = Known::Read(Version { hashes, text: None });
        assert_eq!(bench.known("a.md"), listed);
        bench.restart();
        assert_eq!(bench.known("a.md"), listed);
        bench.read("a.md");
        let read = Known::Read(Version::of("one\n\ntwo\n"));
        assert_eq!(bench.known("a.md"), read);
        bench.restart();
        assert_eq!(bench.known("a.md"), read);
        // A later version on disk does not change what was read.
        bench.write("a.md", "one\n\nthree\n");
        bench.survey();
        assert_eq!(bench.known("a.md"), read);
    }

    #[test]
    fn a_new_file_is_known_before_the_folder_is_scanned_again() {
        let mut bench = Bench::new();
        bench.write("a.md", "one");
        assert_eq!(bench.known("a.md"), Known::First, "nothing listed yet");
        bench.survey();
        bench.restart();
        bench.write("sub/b.md", "two");
        assert_eq!(bench.known("sub/b.md"), Known::New);
        assert_eq!(bench.known("b.md"), Known::New);
        let outside = bench.dir.join("elsewhere.md");
        assert_eq!(
            bench.seen.known(&outside, Some(&bench.docs)),
            Known::First,
            "not in the open folder"
        );
    }

    #[test]
    fn marked_as_read_without_opening() {
        let bench = Bench::new();
        bench.write("a.md", "one");
        bench.survey();
        bench.write("a.md", "two");
        bench.write("b.md", "new");
        assert_eq!(bench.survey(), [changed("a.md"), new("b.md")]);
        let files = [bench.file("a.md"), bench.file("b.md")];
        bench.seen.adopt(files.iter().map(PathBuf::as_path));
        assert!(bench
            .seen
            .unseen(files.iter().map(PathBuf::as_path))
            .is_empty());
        assert_eq!(bench.survey(), []);
        bench.write("b.md", "newer");
        assert_eq!(bench.survey(), [changed("b.md")]);
    }

    #[test]
    fn records_follow_a_rename() {
        let mut bench = Bench::new();
        bench.write("a.md", "one");
        bench.write("sub/b.md", "two");
        bench.survey();
        bench.read("a.md");
        bench.read("sub/b.md");
        bench.restart();
        let rename = |bench: &Bench, old: &str, new: &str| {
            std::fs::rename(bench.file(old), bench.file(new)).unwrap();
            bench.seen.rewire(&bench.file(old), &bench.file(new));
        };
        rename(&bench, "a.md", "sub/c.md");
        rename(&bench, "sub", "moved");
        bench.restart();
        assert_eq!(bench.survey(), []);
        assert_eq!(bench.known("moved/c.md"), Known::Read(Version::of("one")));
        assert_eq!(bench.known("moved/b.md"), Known::Read(Version::of("two")));
    }

    #[test]
    fn long_texts_keep_their_lines_only() {
        let bench = Bench::new();
        let text = "a long line of text\n".repeat(MAX_TEXT_BYTES / 20 + 1);
        bench.write("a.md", &text[..text.len()]);
        bench.read("a.md");
        assert!(matches!(
            bench.known("a.md"),
            Known::Digest(_) | Known::Read(Version { text: None, .. })
        ));
    }

    #[test]
    fn a_very_large_file_goes_by_its_size_and_time() {
        let b = Bench::new();
        let file = b.file("big.md");
        std::fs::create_dir_all(&b.docs).unwrap();
        let handle = std::fs::File::create(&file).unwrap();
        handle.set_len(MAX_READ_BYTES + 1).unwrap();
        let written = handle.metadata().unwrap().modified().unwrap();
        let look = |after: u64| {
            let now = written + Duration::from_secs(after);
            Stat::at(&file, now).unwrap().look(&file).unwrap().disk
        };
        // Its time proves nothing at first, but it is the same file.
        assert_eq!(look(1).time, 0);
        assert_eq!(look(60).time, nanos(written));
        assert_eq!(look(1).digest, look(60).digest);
        // Written again, it is another one.
        let was = look(60).digest;
        handle
            .set_modified(written - Duration::from_secs(90))
            .unwrap();
        assert_ne!(look(60).digest, was);
    }

    #[test]
    fn a_torn_text_file_is_not_trusted() {
        let mut bench = Bench::new();
        bench.write("a.md", "one\ntwo\n");
        bench.read("a.md");
        bench.restart();
        let text = bench
            .stored()
            .into_iter()
            .find(|p| p.extension().is_some_and(|e| e == "txt"))
            .unwrap();
        std::fs::write(text, "one\n").unwrap();
        let hashes = Lines::of("one\ntwo\n").hashes().to_vec();
        assert_eq!(
            bench.known("a.md"),
            Known::Read(Version { hashes, text: None })
        );
    }

    #[test]
    fn broken_records_count_as_none() {
        let mut bench = Bench::new();
        bench.write("a.md", "one");
        bench.survey();
        bench.restart();
        for file in bench.stored() {
            std::fs::write(file, "{\"format\":1,\"files\":[").unwrap();
        }
        assert_eq!(bench.known("a.md"), Known::First);
        assert_eq!(bench.survey(), []);
    }

    #[test]
    fn records_of_files_long_gone_are_dropped() {
        let bench = Bench::new();
        bench.write("a.md", "one");
        bench.write("b.md", "two");
        bench.survey();
        bench.read("b.md");
        bench.seen.save();
        assert_eq!(bench.stored().len(), 2);
        std::fs::remove_file(bench.file("b.md")).unwrap();
        bench.survey();
        {
            let mut store = lock(&bench.seen.store);
            let folder = store.folders.get_mut(&bench.docs).unwrap();
            let entry = folder.files.get_mut("b.md").unwrap();
            *entry.gone.as_mut().unwrap() -= GONE_KEPT.as_secs() + 1;
        }
        bench.survey();
        bench.seen.save();
        assert_eq!(bench.stored().len(), 1, "the text went too");
        bench.write("b.md", "two");
        assert_eq!(bench.survey(), [new("b.md")]);
    }

    #[test]
    fn clearing_leaves_nothing_behind() {
        let bench = Bench::new();
        bench.write("a.md", "one");
        bench.survey();
        bench.read("a.md");
        bench.seen.save();
        bench.seen.clear();
        assert!(bench.stored().is_empty());
        assert_eq!(bench.known("a.md"), Known::First);
        // A worker that was not done yet.
        bench.survey();
        bench.seen.save();
        assert!(bench.stored().is_empty());
    }

    #[test]
    fn records_from_disk_are_news() {
        let mut bench = Bench::new();
        bench.write("a.md", "one");
        bench.survey();
        bench.restart();
        let before = bench.seen.revision();
        bench.known("a.md");
        let loaded = bench.seen.revision();
        assert_ne!(loaded, before);
        bench.known("a.md");
        assert_eq!(bench.seen.revision(), loaded, "only the first time");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_the_store() {
        use std::os::unix::fs::PermissionsExt;
        let bench = Bench::new();
        bench.write("a.md", "one");
        bench.survey();
        bench.read("a.md");
        bench.seen.save();
        let files = bench.stored();
        assert_eq!(files.len(), 2);
        for file in files {
            let mode = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{}", file.display());
        }
    }
}
