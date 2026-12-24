//! Text files that are not UTF-8: Big5, GB18030 (GBK, GB2312), UTF-16 and
//! the other encodings browsers know.
//!
//! A file is decoded for the screen and written back in its own encoding, so
//! the program that made it can still read it. That is only safe when the
//! decoded text gives the file's bytes again, which every decode checks:
//! [`Decoded::exact`]. A file that fails it (a Word document, an image, a
//! damaged file) can be shown but must never be saved.
//!
//! UTF-8 always wins, then a UTF-16 byte order mark. Nothing in the file
//! names the other encodings, so they are guessed. A wrong guess shows the
//! wrong characters, but the check above still keeps the file's bytes.
//!
//! The text of a document travels through the app as a plain `String`. So
//! [`read_document`] remembers how it read each path, [`accept`] makes the
//! read whose text the app shows the one that counts, and the save
//! ([`crate::doc_save`]) looks the encoding up here.

use encoding_rs::{Encoding as Legacy, BIG5, GB18030, GBK};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// A byte order mark stays in the text, as U+FEFF.
    Utf8,
    /// `mark`: the file starts with a byte order mark, which is not in the
    /// text.
    Utf16 {
        big_endian: bool,
        mark: bool,
    },
    Legacy(&'static Legacy),
}

/// A file's bytes as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    pub encoding: Encoding,
    /// Whether encoding `text` again gives the file's bytes.
    pub exact: bool,
}

impl Encoding {
    pub fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf16 { .. } => "UTF-16",
            Self::Legacy(legacy) => legacy.name(),
        }
    }

    /// `text` in this encoding, or the first character it has no code for.
    pub fn encode(self, text: &str) -> Result<Vec<u8>, char> {
        match self {
            Self::Utf8 => Ok(text.as_bytes().to_vec()),
            Self::Utf16 { big_endian, mark } => {
                let bytes = |unit: u16| match big_endian {
                    true => unit.to_be_bytes(),
                    false => unit.to_le_bytes(),
                };
                Ok(mark
                    .then_some(0xFEFF)
                    .into_iter()
                    .chain(text.encode_utf16())
                    .flat_map(bytes)
                    .collect())
            }
            Self::Legacy(legacy) => {
                let (bytes, _, failed) = legacy.encode(text);
                if !failed {
                    return Ok(bytes.into_owned());
                }
                let mut one = [0; 4];
                let missing = |c: &char| legacy.encode(c.encode_utf8(&mut one)).2;
                Err(text
                    .chars()
                    .find(missing)
                    .unwrap_or(char::REPLACEMENT_CHARACTER))
            }
        }
    }

    /// `bytes` as text, if all of them are text in this encoding.
    fn decode(self, bytes: &[u8]) -> Option<String> {
        match self {
            Self::Utf8 => std::str::from_utf8(bytes).ok().map(str::to_owned),
            Self::Utf16 { big_endian, mark } => {
                let bytes = if mark { bytes.get(2..)? } else { bytes };
                let units = bytes.chunks_exact(2);
                if !units.remainder().is_empty() {
                    return None;
                }
                let units = units.map(|pair| match big_endian {
                    true => u16::from_be_bytes([pair[0], pair[1]]),
                    false => u16::from_le_bytes([pair[0], pair[1]]),
                });
                char::decode_utf16(units).collect::<Result<_, _>>().ok()
            }
            Self::Legacy(legacy) => legacy
                .decode_without_bom_handling_and_without_replacement(bytes)
                .map(|text| text.into_owned()),
        }
        .filter(|text| !text.chars().any(is_binary))
    }
}

/// Control characters that text files do not hold.
fn is_binary(c: char) -> bool {
    matches!(c, '\0'..='\x08' | '\x0E'..='\x1A' | '\x1C'..='\x1F')
}

/// The text of a file.
pub fn decode(bytes: Vec<u8>) -> Decoded {
    decode_as(bytes, None, 0)
}

/// [`decode`] for the first part of a file, for a preview. It may stop in the
/// middle of a character, which is left out.
pub fn decode_start(bytes: Vec<u8>) -> Decoded {
    /// All but the last byte of the longest character.
    const CUT: usize = 3;
    let whole = match std::str::from_utf8(&bytes) {
        Err(error) if error.error_len().is_none() => error.valid_up_to(),
        _ => bytes.len(),
    };
    // After nothing but ASCII, the last bytes can be in any encoding.
    if whole < bytes.len() && !std::str::from_utf8(&bytes[..whole]).is_ok_and(str::is_ascii) {
        return decode(bytes[..whole].to_vec());
    }
    decode_as(bytes, None, CUT)
}

/// `known`: what the file was in when it was last read. A guess from new
/// text could come out differently, so it is kept while it still fits.
/// `cut`: how many bytes at the end may belong to a character cut off there.
fn decode_as(bytes: Vec<u8>, known: Option<Encoding>, cut: usize) -> Decoded {
    let known = known.filter(|known| matches!(known, Encoding::Legacy(_)));
    if let Some(decoded) = decode_utf16(&bytes, cut) {
        return decoded;
    }
    let bytes = match String::from_utf8(bytes) {
        Ok(text) => {
            // Nothing in plain ASCII says that the file changed encoding.
            let encoding = known.filter(|_| text.is_ascii()).unwrap_or(Encoding::Utf8);
            return Decoded {
                text,
                encoding,
                exact: true,
            };
        }
        Err(error) => error.into_bytes(),
    };
    let legacy = if is_damaged_utf8(&bytes) {
        None
    } else {
        known
            .and_then(|known| decode_exact(&bytes, known, cut))
            .or_else(|| {
                let guess = Encoding::Legacy(guess(&bytes, cut == 0));
                decode_exact(&bytes, guess, cut)
            })
    };
    legacy.unwrap_or_else(|| Decoded {
        text: String::from_utf8_lossy(&bytes).into_owned(),
        encoding: Encoding::Utf8,
        exact: false,
    })
}

fn decode_utf16(bytes: &[u8], cut: usize) -> Option<Decoded> {
    let utf16 = |big_endian, mark| decode_exact(bytes, Encoding::Utf16 { big_endian, mark }, cut);
    match bytes {
        [0xFF, 0xFE, ..] => return utf16(false, true),
        [0xFE, 0xFF, ..] => return utf16(true, true),
        _ => {}
    }
    // Without a mark: line ends, spaces and Latin letters have a zero byte,
    // the first or the second of their two.
    let mut zeros = [0usize; 2];
    for (at, _) in bytes.iter().enumerate().filter(|(_, byte)| **byte == 0) {
        zeros[at % 2] += 1;
    }
    let [first, second] = zeros;
    // A stray zero byte in UTF-8 is not enough.
    let likely = (first + second) * 4 >= bytes.len() || std::str::from_utf8(bytes).is_err();
    if first == second || !likely {
        return None;
    }
    utf16(first > second, false).filter(|decoded| is_plausible(&decoded.text))
}

/// Whether nearly all of `text` is in the scripts people write in. Two bytes
/// of anything make some character, but not such a one each time.
fn is_plausible(text: &str) -> bool {
    let odd = text.chars().filter(|c| {
        !matches!(c, '\0'..='\u{6FF}' | '\u{E00}'..='\u{E7F}' | '\u{1E00}'..='\u{22FF}'
            | '\u{2460}'..='\u{27BF}' | '\u{3000}'..='\u{33FF}' | '\u{4E00}'..='\u{9FFF}'
            | '\u{AC00}'..='\u{D7A3}' | '\u{FE00}'..='\u{FFEF}' | '\u{1F000}'..='\u{1FAFF}')
    });
    odd.count() * 10 <= text.chars().count()
}

/// `bytes` in `encoding`, if they are text that can be written back.
/// Up to `cut` bytes at the end may be left out for that.
fn decode_exact(bytes: &[u8], encoding: Encoding, cut: usize) -> Option<Decoded> {
    let (bytes, text) = (0..=cut.min(bytes.len())).find_map(|cut| {
        let bytes = &bytes[..bytes.len() - cut];
        Some((bytes, encoding.decode(bytes)?))
    })?;
    let same = encoding.encode(&text).is_ok_and(|again| again == bytes);
    same.then_some(Decoded {
        text,
        encoding,
        exact: true,
    })
}

/// Whether `bytes` are UTF-8 with a few bad ones among them. In a text of
/// another encoding few characters happen to be valid UTF-8, and the longer
/// ones hardly ever.
fn is_damaged_utf8(bytes: &[u8]) -> bool {
    let (mut good, mut bad) = (0usize, 0usize);
    for chunk in bytes.utf8_chunks() {
        good += chunk
            .valid()
            .chars()
            .map(|c| c.len_utf8() - 1)
            .sum::<usize>();
        match chunk.invalid().len() {
            0 => {}
            // All but the last byte of an emoji.
            3 => good += 3,
            _ => bad += 1,
        }
    }
    good > bad * 2
}

/// The likeliest encoding of a text that is neither UTF-8 nor UTF-16.
/// `whole`: `bytes` do not stop in the middle of a character.
fn guess(bytes: &[u8], whole: bool) -> &'static Legacy {
    /// More than enough to tell, and quick to read.
    const SAMPLE: usize = 1024 * 1024;
    let start = bytes.iter().position(|b| !b.is_ascii()).unwrap_or(0);
    let sample = &bytes[start..];
    let sample = &sample[..sample.len().min(SAMPLE)];
    let mut detector = chardetng::EncodingDetector::new();
    detector.feed(sample, whole && start + sample.len() == bytes.len());
    let guess = detector.guess(None, false);
    // GB18030 is GBK with a code for every character. Codes GBK leaves to
    // private use are ordinary hanzi in Big5, whose short texts (a small CSV
    // file) the detector often takes for GBK.
    if guess == GBK {
        let private = |text: &str| text.contains(|c| matches!(c, '\u{E000}'..='\u{F8FF}'));
        let big5 = || {
            let (text, _) = BIG5.decode_without_bom_handling(sample);
            // The sample may end in the middle of a character.
            let end = text.trim_end_matches(char::REPLACEMENT_CHARACTER);
            !end.contains(char::REPLACEMENT_CHARACTER) && !private(end)
        };
        if private(&GB18030.decode_without_bom_handling(sample).0) && big5() {
            BIG5
        } else {
            GB18030
        }
    } else {
        guess
    }
}

/// How a document's file was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Known {
    encoding: Encoding,
    exact: bool,
}

impl Default for Known {
    /// Of a document that has no entry.
    fn default() -> Self {
        Self {
            encoding: Encoding::Utf8,
            exact: true,
        }
    }
}

/// What rmdv knows of one path: only when a file there was not plain UTF-8.
#[derive(Debug, Default)]
struct Document {
    /// How the text the app took from this file was read.
    taken: Known,
    /// The latest reads, taken or not, by [`hash`] of their text. A read can
    /// finish late and be dropped, so none counts before [`accept`].
    reads: Vec<(u64, Known)>,
}

/// Reads kept for each path: more than are ever under way at once.
const READS: usize = 8;

static KNOWN: LazyLock<Mutex<HashMap<PathBuf, Document>>> = LazyLock::new(Default::default);

fn hash(text: &str) -> u64 {
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
    BuildHasherDefault::<DefaultHasher>::default().hash_one(text)
}

/// How the document at `path` was read: the read that gave `text`, else the
/// one the app took.
fn known(path: &Path, text: Option<&str>) -> Known {
    let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if known.is_empty() {
        return Known::default();
    }
    let real = || known.get(&std::fs::canonicalize(path).ok()?);
    let Some(document) = known.get(path).or_else(real) else {
        return Known::default();
    };
    text.and_then(|text| document.read_of(text))
        .unwrap_or(document.taken)
}

impl Document {
    fn read_of(&self, text: &str) -> Option<Known> {
        if self.reads.is_empty() {
            return None;
        }
        let hash = hash(text);
        let read = self.reads.iter().rev().find(|(of, _)| *of == hash)?;
        Some(read.1)
    }
}

/// The text of the document at `path`, which was just read as `bytes`. Saves
/// use the encoding found here once the app shows the text and calls
/// [`accept`].
pub fn read_document(path: &Path, bytes: Vec<u8>) -> String {
    let decoded = decode_as(bytes, Some(of_document(path)), 0);
    let read = Known {
        encoding: decoded.encoding,
        exact: decoded.exact,
    };
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    // Nearly every file is UTF-8, and needs no entry.
    if read != Known::default() || known.contains_key(path) {
        let document = known.entry(path.to_path_buf()).or_default();
        if document.reads.len() == READS {
            document.reads.remove(0);
        }
        document.reads.push((hash(&decoded.text), read));
    }
    decoded.text
}

/// The text of the file at `path`, read as `bytes` to compare it with the
/// document there. The next save goes by neither.
pub fn text_of(path: &Path, bytes: Vec<u8>) -> String {
    decode_as(bytes, Some(of_document(path)), 0).text
}

/// The app now shows `text`, read from the document at `path`: its saves use
/// the encoding of that read. A text that is not the file's own, such as a
/// table made from a CSV file, changes nothing.
pub fn accept(path: &Path, text: &str) {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(document) = known.get_mut(path) {
        if let Some(read) = document.read_of(text) {
            document.taken = read;
        }
    }
}

/// Whether `text`, read from the document at `path`, can be written back.
pub fn is_exact(path: &Path, text: &str) -> bool {
    known(path, Some(text)).exact
}

/// The bytes `text` was read from, if it was read exactly.
pub fn bytes_read(path: &Path, text: &str) -> Vec<u8> {
    let encoding = known(path, Some(text)).encoding;
    encoding
        .encode(text)
        .unwrap_or_else(|_| text.as_bytes().to_vec())
}

/// The document's encoding: UTF-8 unless its file was read as another.
pub fn of_document(path: &Path) -> Encoding {
    known(path, None).encoding
}

/// Makes room for `text` in the document at `path`: when its encoding has no
/// code for a character, the file is UTF-8 from its next save on. Returns
/// what it was in, and the character.
pub fn widen(path: &Path, text: &str) -> Option<(Encoding, char)> {
    let before = of_document(path);
    if !matches!(before, Encoding::Legacy(_)) {
        return None;
    }
    let missing = before.encode(text).err()?;
    KNOWN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|known, _| known != path);
    Some((before, missing))
}

/// The bytes that saving `text` as the document at `path` writes. Characters
/// its encoding lacks make the whole file UTF-8, as [`widen`] does.
pub fn document_bytes(path: &Path, text: &str) -> Vec<u8> {
    of_document(path)
        .encode(text)
        .unwrap_or_else(|_| text.as_bytes().to_vec())
}

/// A renamed document, or one in a renamed folder, keeps its encoding.
pub fn renamed(old: &Path, new: &Path) {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let moved: Vec<PathBuf> = known
        .keys()
        .filter(|path| path.starts_with(old))
        .cloned()
        .collect();
    for path in moved {
        if let (Some(entry), Ok(rest)) = (known.remove(&path), path.strip_prefix(old)) {
            let path = match rest.as_os_str().is_empty() {
                true => new.to_path_buf(),
                false => new.join(rest),
            };
            known.insert(path, entry);
        }
    }
}

/// The text of the file at `path`, for the command line.
pub fn read_text(path: &Path) -> std::io::Result<String> {
    let decoded = decode(std::fs::read(path)?);
    if decoded.exact {
        Ok(decoded.text)
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "the file is not text in an encoding rmdv knows",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRADITIONAL: &str = "# 中文標題\n\n這是一份用舊編碼存的筆記，內容有「引號」。\n";
    const SIMPLIFIED: &str = "# 中文标题\r\n\r\n这是一份用旧编码保存的笔记，内容有“引号”。\r\n";

    fn legacy(encoding: &'static Legacy, text: &str) -> Vec<u8> {
        let (bytes, _, failed) = encoding.encode(text);
        assert!(!failed);
        bytes.into_owned()
    }

    fn utf16(big_endian: bool, mark: bool, text: &str) -> Vec<u8> {
        Encoding::Utf16 { big_endian, mark }.encode(text).unwrap()
    }

    fn check(bytes: Vec<u8>, encoding: Encoding, text: &str) {
        let decoded = decode(bytes.clone());
        assert_eq!(decoded.text, text);
        assert_eq!((decoded.encoding, decoded.exact), (encoding, true));
        assert_eq!(decoded.encoding.encode(&decoded.text).unwrap(), bytes);
    }

    /// Reads the document and shows it.
    fn open(path: &Path, bytes: Vec<u8>) -> String {
        let text = read_document(path, bytes);
        accept(path, &text);
        text
    }

    #[test]
    fn a_read_the_app_drops_changes_nothing() {
        let path = Path::new("/encoding-tests/dropped.md");
        let old = read_document(path, legacy(BIG5, TRADITIONAL));
        // Converted by another program, read again and shown; the first read
        // comes late and is dropped.
        open(path, SIMPLIFIED.into());
        read_document(path, legacy(BIG5, TRADITIONAL));
        assert_eq!(of_document(path), Encoding::Utf8);
        assert_eq!(document_bytes(path, SIMPLIFIED), SIMPLIFIED.as_bytes());
        // Taken after all.
        accept(path, &old);
        assert_eq!(of_document(path), Encoding::Legacy(BIG5));
        // A damaged file read later says nothing about the text shown.
        let damaged = read_document(path, b"\xa4\xa4\xa4\xe5\n\x01".to_vec());
        assert!(!is_exact(path, &damaged));
        assert!(is_exact(path, &old));
        // The same text in another encoding, taken.
        open(path, TRADITIONAL.into());
        assert_eq!(of_document(path), Encoding::Utf8);
    }

    #[test]
    fn older_chinese_files_are_read() {
        check(
            legacy(BIG5, TRADITIONAL),
            Encoding::Legacy(BIG5),
            TRADITIONAL,
        );
        for text in [SIMPLIFIED, TRADITIONAL] {
            check(legacy(GB18030, text), Encoding::Legacy(GB18030), text);
        }
    }

    #[test]
    fn a_small_big5_table_is_not_taken_for_gbk() {
        let table = "姓名,城市\n王小明,台北\n";
        for encoding in [BIG5, GB18030] {
            let read = decode(legacy(encoding, table));
            assert_eq!(read.text, table);
            assert!(read.exact);
        }
    }

    #[test]
    fn utf16_is_read_with_and_without_its_mark() {
        for big_endian in [false, true] {
            for mark in [false, true] {
                let encoding = Encoding::Utf16 { big_endian, mark };
                for text in [TRADITIONAL, "Plain.\n", "a 😀\n"] {
                    check(utf16(big_endian, mark, text), encoding, text);
                }
            }
        }
        assert_eq!(utf16(false, true, "a"), b"\xff\xfea\0");
    }

    #[test]
    fn utf8_stays_utf8() {
        for text in [
            "",
            "plain",
            TRADITIONAL,
            "\u{feff}# 標題",
            "é",
            "a \u{fffd}",
            "a stray \0 byte!",
        ] {
            check(text.into(), Encoding::Utf8, text);
        }
    }

    #[test]
    fn what_is_not_text_is_never_exact() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\0".to_vec();
        let zip = b"PK\x03\x04\x14\0\x06\0\x08\0\0\0!\0\xa4\xa4".to_vec();
        let mut cut_utf16 = utf16(false, true, TRADITIONAL);
        cut_utf16.pop();
        for bytes in [png, zip, cut_utf16, b"\xff\xfe\0\xd8".to_vec()] {
            assert!(!decode(bytes.clone()).exact, "{bytes:?}");
        }
    }

    /// Guessing would turn the whole file into other characters.
    #[test]
    fn a_bad_byte_in_utf8_does_not_make_it_another_encoding() {
        let mut bytes = TRADITIONAL.as_bytes().to_vec();
        bytes.insert(TRADITIONAL.find('這').unwrap(), 0xFF);
        let decoded = decode(bytes);
        assert!(!decoded.exact);
        assert_eq!(decoded.text.replace('\u{fffd}', ""), TRADITIONAL);
        assert!(!decode(b"Cut: \xf0\x9f\x98".to_vec()).exact);
    }

    #[test]
    fn a_preview_leaves_out_a_character_cut_at_its_end() {
        for bytes in [
            TRADITIONAL.as_bytes().to_vec(),
            legacy(BIG5, TRADITIONAL),
            utf16(false, true, TRADITIONAL),
        ] {
            for cut in 1..12 {
                let start = decode_start(bytes[..bytes.len() - cut].to_vec());
                assert!(TRADITIONAL.starts_with(&start.text), "{:?}", start.text);
                assert!(start.text.chars().count() + 12 > TRADITIONAL.chars().count());
            }
        }
    }

    #[test]
    fn a_document_keeps_its_encoding_as_its_text_changes() {
        let path = Path::new("/rmdv-encoding/keeps.md");
        open(path, legacy(BIG5, TRADITIONAL));
        assert_eq!(of_document(path).name(), "Big5");
        // Too short to guess from, then nothing left to guess from.
        for text in ["許", "plain"] {
            let bytes = document_bytes(path, text);
            assert_eq!(bytes, legacy(BIG5, text));
            assert_eq!(open(path, bytes), text);
            assert_eq!(of_document(path).name(), "Big5");
        }
        // Another program converted it.
        assert_eq!(open(path, TRADITIONAL.into()), TRADITIONAL);
        assert_eq!(of_document(path), Encoding::Utf8);
    }

    #[test]
    fn a_character_the_encoding_lacks_makes_the_file_utf8() {
        let path = Path::new("/rmdv-encoding/widens.md");
        open(path, legacy(BIG5, TRADITIONAL));
        assert_eq!(widen(path, TRADITIONAL), None);
        let text = format!("{TRADITIONAL}😀");
        assert_eq!(document_bytes(path, &text), text.as_bytes());
        assert_eq!(widen(path, &text), Some((Encoding::Legacy(BIG5), '😀')));
        assert_eq!(of_document(path), Encoding::Utf8);
        assert_eq!(widen(path, &text), None);
    }

    #[test]
    fn a_renamed_document_keeps_its_encoding() {
        let old = Path::new("/rmdv-encoding/old/a.md");
        open(old, legacy(BIG5, TRADITIONAL));
        renamed(old.parent().unwrap(), Path::new("/rmdv-encoding/new"));
        assert_eq!(of_document(old), Encoding::Utf8);
        let new = Path::new("/rmdv-encoding/new/a.md");
        assert_eq!(of_document(new), Encoding::Legacy(BIG5));
    }
}
