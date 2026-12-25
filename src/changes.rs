//! What changed between the version of a document last read and the one on
//! screen: line by line for the marks beside the text, word by word for the
//! tints inside it.
//!
//! Only lines that hold text are compared. Blank lines, trailing whitespace
//! and line endings make no change, so every index here counts "text lines",
//! from 0, on their own.

use similar::{Algorithm, DiffOp};
use std::ops::Range;
use std::time::{Duration, Instant};

/// A line without its trailing whitespace, as a hash that stays the same
/// across runs and versions: baselines on disk hold it.
pub type LineHash = u32;

/// A rewritten document must not hold up the interface: past this the rest
/// counts as one change.
const LINE_BUDGET: Duration = Duration::from_millis(40);
/// The same for the words of all its passages: the ones that come after this
/// have no tints.
pub const WORD_BUDGET: Duration = Duration::from_millis(24);

/// Two passages with less than this in common are different passages: tinting
/// single words would only sprinkle color over the new one.
const RELATED: f32 = 0.4;

/// The text lines of one version of a document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lines {
    hashes: Vec<LineHash>,
    /// Where each line is in the text, without its trailing whitespace.
    spans: Vec<Range<usize>>,
    /// Whether a blank line, or nothing, comes before each line.
    apart: Vec<bool>,
}

impl Lines {
    pub fn of(text: &str) -> Self {
        let mut lines = Self::default();
        let mut start = 0;
        let mut apart = true;
        for line in text.split('\n') {
            let kept = line.trim_end();
            if kept.is_empty() {
                apart = true;
            } else {
                lines.hashes.push(line_hash(kept));
                lines.spans.push(start..start + kept.len());
                lines.apart.push(apart);
                apart = false;
            }
            start += line.len() + 1;
        }
        lines
    }

    pub fn len(&self) -> usize {
        self.hashes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }

    pub fn hashes(&self) -> &[LineHash] {
        &self.hashes
    }

    /// The bytes line `i` holds.
    pub fn span(&self, i: usize) -> Range<usize> {
        self.spans[i].clone()
    }

    /// The bytes from the first to the last of `lines`, blank lines between
    /// them included. `None` for no line.
    pub fn bytes(&self, lines: &Range<usize>) -> Option<Range<usize>> {
        let last = lines.end.checked_sub(1).filter(|&l| l >= lines.start)?;
        Some(self.spans.get(lines.start)?.start..self.spans.get(last)?.end)
    }

    /// The text lines that hold a byte of `bytes`.
    pub fn touching(&self, bytes: &Range<usize>) -> Range<usize> {
        let start = self.spans.partition_point(|s| s.end <= bytes.start);
        let end = self.spans.partition_point(|s| s.start < bytes.end);
        start..end.max(start)
    }
}

/// FNV-1a, folded to 32 bits. The standard library's hasher may change
/// between releases, and these hashes are compared across them.
fn line_hash(line: &str) -> LineHash {
    let h = fnv(line.as_bytes(), FNV_START);
    (h ^ (h >> 32)) as u32
}

const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;

fn fnv(bytes: &[u8], start: u64) -> u64 {
    bytes.iter().fold(start, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// One number for a whole version: equal for equal text lines.
pub fn digest(hashes: &[LineHash]) -> u64 {
    hashes
        .iter()
        .fold(FNV_START, |h, line| fnv(&line.to_le_bytes(), h))
}

/// The same for a file that is not text.
pub fn digest_bytes(bytes: &[u8]) -> u64 {
    fnv(bytes, FNV_START)
}

/// A passage that changed: these text lines of the old version became these
/// of the new one. An empty `old` is new text, an empty `new` is removed text
/// (and says before which line it stood).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

/// The passages that differ, in order.
pub fn diff(old: &[LineHash], new: &Lines) -> Vec<Hunk> {
    let mut hunks = hunks(old, &new.hashes);
    for k in 0..hunks.len() {
        if hunks[k].old.is_empty() {
            let from = k.checked_sub(1).map_or(0, |p| hunks[p].new.end);
            let to = hunks.get(k + 1).map_or(new.len(), |n| n.new.start);
            slide(&mut hunks[k], new, from..to);
        }
    }
    hunks
}

/// The hunks between two versions whose text is not needed.
fn hunks(old: &[LineHash], new: &[LineHash]) -> Vec<Hunk> {
    let ops = similar::capture_diff_slices_deadline(
        Algorithm::Patience,
        old,
        new,
        Some(Instant::now() + LINE_BUDGET),
    );
    joined(&ops).map(|(old, new)| Hunk { old, new }).collect()
}

/// The changed stretches of `ops`, neighbours joined into one.
fn joined(ops: &[DiffOp]) -> impl Iterator<Item = (Range<usize>, Range<usize>)> {
    let mut out: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    for op in ops {
        if matches!(op, DiffOp::Equal { .. }) {
            continue;
        }
        let (old, new) = (op.old_range(), op.new_range());
        match out.last_mut() {
            Some(last) if last.0.end == old.start && last.1.end == new.start => {
                last.0.end = old.end;
                last.1.end = new.end;
            }
            _ => out.push((old, new)),
        }
    }
    out.into_iter()
}

/// New text beside an equal line can be read two ways: after "```" of one
/// listing, a second listing is either "```, code, ```" or "code, ```, ```".
/// Take the reading that starts and ends at a blank line.
fn slide(hunk: &mut Hunk, new: &Lines, room: Range<usize>) {
    let score = |at: &Range<usize>| {
        let starts = new.apart[at.start];
        let ends = new.apart.get(at.end).copied().unwrap_or(true);
        u8::from(starts) * 2 + u8::from(ends)
    };
    let mut at = hunk.new.clone();
    while at.start > room.start && new.hashes[at.start - 1] == new.hashes[at.end - 1] {
        at = at.start - 1..at.end - 1;
    }
    let mut shift = at.start as isize - hunk.new.start as isize;
    let (mut best, mut best_shift) = (score(&at), shift);
    while at.end < room.end && new.hashes[at.start] == new.hashes[at.end] {
        at = at.start + 1..at.end + 1;
        shift += 1;
        // Of equals, the last: the first copy is the old one.
        if score(&at) >= best {
            (best, best_shift) = (score(&at), shift);
        }
    }
    let by = |i: usize| (i as isize + best_shift) as usize;
    hunk.new = by(hunk.new.start)..by(hunk.new.end);
    hunk.old = by(hunk.old.start)..by(hunk.old.end);
}

/// Where the passages of the loaded text are in `now`, which may hold the
/// reader's own edits since: the text line each starts at. `None` for one the
/// reader edited.
pub fn follow(hunks: &[Hunk], loaded: &Lines, now: &Lines) -> Vec<Option<usize>> {
    let own = if loaded.hashes == now.hashes {
        Vec::new()
    } else {
        self::hunks(&loaded.hashes, &now.hashes)
    };
    hunks
        .iter()
        .map(|hunk| {
            let at = &hunk.new;
            let edited = own
                .iter()
                .any(|o| o.old.start < at.end && at.start < o.old.end);
            let shift: isize = own
                .iter()
                .take_while(|o| o.old.end <= at.start)
                .map(|o| o.new.len() as isize - o.old.len() as isize)
                .sum();
            (!edited).then_some((at.start as isize + shift) as usize)
        })
        .collect()
}

/// The version read so far, as a mix of the old one and the one on screen:
/// `now` with the hunks that are still unread taken back.
///
/// `hunks` lead from `base` to the text that was loaded, and `unread` says
/// which text line of `now` an unread one starts at (see [`follow`]).
pub fn fold(
    base: &Version,
    hunks: &[Hunk],
    now: &str,
    lines: Lines,
    unread: impl Fn(usize) -> Option<usize>,
) -> Version {
    let kept: Vec<(usize, usize)> = (0..hunks.len())
        .filter_map(|k| Some((k, unread(k)?)))
        .collect();
    if kept.is_empty() {
        return Version {
            hashes: lines.hashes,
            text: Some(now.to_string()),
        };
    }
    let Some(old_text) = base.text.as_deref() else {
        let mut hashes = Vec::with_capacity(lines.len());
        let mut at = 0;
        for (k, start) in kept {
            hashes.extend_from_slice(&lines.hashes[at..start]);
            hashes.extend_from_slice(&base.hashes[hunks[k].old.clone()]);
            at = start + hunks[k].new.len();
        }
        hashes.extend_from_slice(&lines.hashes[at..]);
        return Version { hashes, text: None };
    };
    let old = Lines::of(old_text);
    let mut out = String::with_capacity(now.len().max(old_text.len()));
    let mut at = 0;
    for (k, start) in kept {
        let hunk = &hunks[k];
        let mut copy_to = |out: &mut String, to: usize| {
            out.push_str(&now[at.min(to)..to]);
            at = to;
        };
        let end = start + hunk.new.len();
        let before = old.bytes(&hunk.old).map(|bytes| &old_text[bytes]);
        match (lines.bytes(&(start..end)), before) {
            (Some(new), Some(before)) => {
                copy_to(&mut out, new.start);
                out.push_str(before);
                at = new.end;
            }
            // Only new text: it goes with its line break, so the lines around
            // it are neighbours again.
            (Some(new), None) => {
                copy_to(&mut out, new.start);
                at = now[new.end..]
                    .find('\n')
                    .map_or(now.len(), |n| new.end + n + 1);
            }
            // Only removed text: back in after the line it followed.
            (None, Some(before)) => {
                let to = start.checked_sub(1).map_or(0, |i| lines.spans[i].end);
                copy_to(&mut out, to);
                if start > 0 {
                    let gap = if old.apart[hunk.old.start] {
                        "\n\n"
                    } else {
                        "\n"
                    };
                    out.push_str(gap);
                }
                out.push_str(before);
                match lines.apart.get(start) {
                    Some(false) if old.apart.get(hunk.old.end) == Some(&true) => out.push('\n'),
                    Some(true) if start == 0 => out.push_str("\n\n"),
                    _ => {}
                }
            }
            (None, None) => {}
        }
    }
    out.push_str(&now[at.min(now.len())..]);
    Version {
        hashes: Lines::of(&out).hashes,
        text: Some(out),
    }
}

/// A version of a document: its line hashes, and its text where rmdv may
/// keep it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Version {
    pub hashes: Vec<LineHash>,
    pub text: Option<String>,
}

impl Version {
    pub fn of(text: &str) -> Self {
        Self {
            hashes: Lines::of(text).hashes,
            text: Some(text.to_string()),
        }
    }

    pub fn digest(&self) -> u64 {
        digest(&self.hashes)
    }
}

/// The words that differ between an old and a new passage, as byte ranges.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Words {
    pub old: Vec<Range<usize>>,
    pub new: Vec<Range<usize>>,
}

/// The words of `new` that are not in `old`, and the other way round. `None`
/// when the two have too little in common, or when it is past `until` before
/// that is known.
pub fn words(old: &str, new: &str, until: Instant) -> Option<Words> {
    if old == new {
        return Some(Words::default());
    }
    if Instant::now() >= until {
        return None;
    }
    let (a, b) = (tokens(old), tokens(new));
    let ops = similar::capture_diff_slices_deadline(
        Algorithm::Myers,
        &strs(old, &a),
        &strs(new, &b),
        Some(until),
    );
    let weigh = |text: &str, tokens: &[Range<usize>]| -> usize {
        tokens.iter().map(|t| weight(&text[t.clone()])).sum()
    };
    let shared: usize = ops
        .iter()
        .filter(|op| matches!(op, DiffOp::Equal { .. }))
        .map(|op| weigh(old, &a[op.old_range()]))
        .sum();
    let all = weigh(old, &a).max(weigh(new, &b));
    if all == 0 || (shared as f32) < RELATED * all as f32 {
        return None;
    }
    let mut stretches: Vec<(Range<usize>, Range<usize>)> = joined(&ops).collect();
    // A single character that happens to match in the middle of a rewritten
    // stretch is part of the rewrite.
    let mut k = 1;
    while k < stretches.len() {
        let island = weigh(new, &b[stretches[k - 1].1.end..stretches[k].1.start]);
        let around: usize = stretches[k - 1..=k]
            .iter()
            .map(|(o, n)| weigh(old, &a[o.clone()]).max(weigh(new, &b[n.clone()])))
            .sum();
        if island <= 2 && island < around {
            let (o, n) = stretches.remove(k);
            stretches[k - 1].0.end = o.end;
            stretches[k - 1].1.end = n.end;
        } else {
            k += 1;
        }
    }
    let bytes = |tokens: &[Range<usize>], text: &str, r: &Range<usize>| {
        let first = tokens.get(r.start)?.start;
        let last = tokens.get(r.end.checked_sub(1)?)?.end;
        // Spaces at the ends would stick out of the tint.
        let part = &text[first..last];
        let lead = part.len() - part.trim_start().len();
        let kept = part.trim().len();
        (r.end > r.start && kept > 0).then_some(first + lead..first + lead + kept)
    };
    Some(Words {
        old: stretches
            .iter()
            .filter_map(|(o, _)| bytes(&a, old, o))
            .collect(),
        new: stretches
            .iter()
            .filter_map(|(_, n)| bytes(&b, new, n))
            .collect(),
    })
}

/// Which old passage each new one came from, in order: the pairing that keeps
/// the most in common. Long lists pair by place.
pub fn pair(old: &[&str], new: &[&str]) -> Vec<Option<usize>> {
    const MOST: usize = 2_500;
    if old.len() * new.len() > MOST {
        return (0..new.len())
            .map(|i| (i < old.len()).then_some(i))
            .collect();
    }
    let bags: Vec<_> = old.iter().map(|t| bag(t)).collect();
    let others: Vec<_> = new.iter().map(|t| bag(t)).collect();
    // `best[i][j]`: the most the first `i` new and `j` old passages share.
    let mut best = vec![vec![0.0f32; old.len() + 1]; new.len() + 1];
    for i in 1..=new.len() {
        for j in 1..=old.len() {
            let alike = likeness(&bags[j - 1], &others[i - 1]);
            let both = if alike >= RELATED {
                best[i - 1][j - 1] + alike
            } else {
                0.0
            };
            best[i][j] = best[i - 1][j].max(best[i][j - 1]).max(both);
        }
    }
    let mut out = vec![None; new.len()];
    let (mut i, mut j) = (new.len(), old.len());
    while i > 0 && j > 0 {
        if best[i][j] == best[i - 1][j] {
            i -= 1;
        } else if best[i][j] == best[i][j - 1] {
            j -= 1;
        } else {
            out[i - 1] = Some(j - 1);
            i -= 1;
            j -= 1;
        }
    }
    out
}

/// The words of a passage with what they weigh, sorted.
fn bag(text: &str) -> Vec<(u64, usize)> {
    let mut bag: Vec<_> = tokens(text)
        .into_iter()
        .map(|t| &text[t])
        .map(|word| (fnv(word.as_bytes(), FNV_START), weight(word)))
        .filter(|(_, weight)| *weight > 0)
        .collect();
    bag.sort_unstable();
    bag
}

/// How much two passages share, 0 to 1.
fn likeness(a: &[(u64, usize)], b: &[(u64, usize)]) -> f32 {
    let total = |bag: &[(u64, usize)]| bag.iter().map(|(_, w)| w).sum::<usize>();
    let (mut i, mut j, mut shared) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                shared += a[i].1;
                i += 1;
                j += 1;
            }
        }
    }
    match total(a).max(total(b)) {
        // Two passages without a word (rules, images) are the same thing.
        0 => 1.0,
        all => shared as f32 / all as f32,
    }
}

/// How much a token counts: letters by number, a Han character as two, and
/// spaces and punctuation as nothing.
fn weight(token: &str) -> usize {
    match token.chars().next() {
        Some(c) if stands_alone(c) => 2,
        Some(c) if c.is_alphanumeric() => token.chars().count(),
        _ => 0,
    }
}

fn strs<'a>(text: &'a str, tokens: &[Range<usize>]) -> Vec<&'a str> {
    tokens.iter().map(|t| &text[t.clone()]).collect()
}

/// `text` as words, single Han and kana characters, runs of spaces, and
/// single punctuation marks.
fn tokens(text: &str) -> Vec<Range<usize>> {
    #[derive(PartialEq, Clone, Copy)]
    enum Class {
        Word,
        Space,
        Single,
    }
    let class = |c: char| {
        if c.is_whitespace() {
            Class::Space
        } else if c.is_alphanumeric() && !stands_alone(c) {
            Class::Word
        } else {
            Class::Single
        }
    };
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut last = Class::Single;
    for (at, c) in text.char_indices() {
        let now = class(c);
        let end = at + c.len_utf8();
        match out.last_mut() {
            Some(token) if now == last && now != Class::Single => token.end = end,
            _ => out.push(at..end),
        }
        last = now;
    }
    out
}

/// A character that is a word of its own: Chinese and Japanese write without
/// spaces.
fn stands_alone(c: char) -> bool {
    matches!(u32::from(c),
        0x2E80..=0x2FDF // radicals
        | 0x3005..=0x3007
        | 0x3021..=0x3029
        | 0x3040..=0x30FF // kana
        | 0x31F0..=0x31FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0x20000..=0x3FFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Lines {
        Lines::of(text)
    }

    fn words(old: &str, new: &str) -> Option<Words> {
        super::words(old, new, Instant::now() + Duration::from_secs(60))
    }

    /// The changes from `old` to `new` as (removed text, new text).
    fn changes<'a>(old: &'a str, new: &'a str) -> Vec<(&'a str, &'a str)> {
        let (a, b) = (lines(old), lines(new));
        let part = |text: &'a str, lines: &Lines, r: &Range<usize>| {
            lines.bytes(r).map_or("", |bytes| &text[bytes])
        };
        diff(a.hashes(), &b)
            .iter()
            .map(|h| (part(old, &a, &h.old), part(new, &b, &h.new)))
            .collect()
    }

    fn folded(base: &str, loaded: &str, now: &str, unread: &[usize]) -> String {
        let base = Version::of(base);
        let loaded = lines(loaded);
        let hunks = diff(&base.hashes, &loaded);
        let places = follow(&hunks, &loaded, &lines(now));
        let fold = |base: &Version| {
            fold(base, &hunks, now, lines(now), |k| {
                places[k].filter(|_| unread.contains(&k))
            })
        };
        let version = fold(&base);
        assert_eq!(
            version.hashes,
            Lines::of(version.text.as_deref().unwrap()).hashes
        );
        // Without the text the same lines come out.
        let bare = Version { text: None, ..base };
        assert_eq!(fold(&bare).hashes, version.hashes);
        version.text.unwrap()
    }

    #[test]
    fn hashes_stay_the_same_across_versions() {
        // Baselines on disk hold these numbers.
        assert_eq!(
            lines("a\nb  \n\n中文").hashes(),
            [0x2962_30c0, 0x2962_2ee9, 0x8987_125c]
        );
        assert_eq!(
            digest(lines("a").hashes()),
            digest(lines("a  \r\n\n").hashes())
        );
    }

    #[test]
    fn blank_lines_and_trailing_spaces_are_no_change() {
        assert_eq!(changes("a\n\nb\n", "a  \n\n\n\nb"), []);
        assert_eq!(changes("a\r\nb\r\n", "a\nb\n"), []);
        assert_eq!(changes("", "\n\n"), []);
    }

    #[test]
    fn a_change_is_one_passage_with_what_it_replaced() {
        assert_eq!(changes("a\n\nb\n\nc", "a\n\nB\n\nc"), [("b", "B")]);
        assert_eq!(changes("a\n\nc", "a\n\nb1\n\nb2\n\nc"), [("", "b1\n\nb2")]);
        assert_eq!(changes("a\n\nb\n\nc", "a\n\nc"), [("b", "")]);
        assert_eq!(
            changes("a\nb\nc\nd\ne", "a\nB\nc\nd\nE\nf"),
            [("b", "B"), ("e", "E\nf")]
        );
    }

    #[test]
    fn new_text_between_equal_lines_starts_at_a_blank_line() {
        let old = "```\none\n```\n\nend";
        let new = "```\none\n```\n\n```\ntwo\n```\n\nend";
        assert_eq!(changes(old, new), [("", "```\ntwo\n```")]);
        let old = "## A\n\n---\n\n## C";
        let new = "## A\n\n---\n\n## B\n\n---\n\n## C";
        assert_eq!(changes(old, new), [("", "## B\n\n---")]);
    }

    #[test]
    fn a_slide_never_reaches_into_the_next_change() {
        let old = "x\n\ny";
        let new = "x\n\nx\n\nx\n\nz";
        let hunks = diff(lines(old).hashes(), &lines(new));
        assert!(hunks.windows(2).all(|w| w[0].new.end <= w[1].new.start));
    }

    #[test]
    fn the_lines_of_a_byte_range() {
        let text = "a\n\nbb\ncc";
        let lines = lines(text);
        assert_eq!(lines.touching(&(3..5)), 1..2);
        assert_eq!(lines.touching(&(3..8)), 1..3);
        assert_eq!(lines.touching(&(1..3)), 1..1, "only the blank line");
        assert_eq!(lines.bytes(&(0..2)), Some(0..5));
        assert_eq!(lines.bytes(&(1..1)), None);
    }

    #[test]
    fn everything_read_leaves_the_text_on_screen() {
        assert_eq!(folded("a\n\nb", "a\n\nB", "a\n\nB\n", &[]), "a\n\nB\n");
    }

    #[test]
    fn unread_changes_are_taken_back() {
        let (old, new) = ("a\n\nb\n\nc\n\nd\n", "a\n\nB\n\nc\n\nD\n");
        assert_eq!(folded(old, new, new, &[1]), "a\n\nB\n\nc\n\nd\n");
        assert_eq!(folded(old, new, new, &[0, 1]), old);
        // New text goes, removed text comes back.
        assert_eq!(
            folded("a\n\nc\n", "a\n\nb\n\nc\n", "a\n\nb\n\nc\n", &[0]),
            "a\n\n\nc\n"
        );
        assert_eq!(folded("a\nc\n", "a\nb\nc\n", "a\nb\nc\n", &[0]), "a\nc\n");
        assert_eq!(
            folded("a\n\nb\n\nc\n", "a\n\nc\n", "a\n\nc\n", &[0]),
            "a\n\nb\n\nc\n"
        );
        assert_eq!(
            folded("- a\n- b\n- c\n", "- a\n- c\n", "- a\n- c\n", &[0]),
            "- a\n- b\n- c\n"
        );
    }

    #[test]
    fn removed_text_comes_back_at_the_ends_too() {
        assert_eq!(folded("a\n\nb\n", "b\n", "b\n", &[0]), "a\n\nb\n");
        assert_eq!(folded("a\n\nb\n", "a\n", "a\n", &[0]), "a\n\nb\n");
        assert_eq!(folded("a\n", "", "", &[0]), "a");
    }

    #[test]
    fn own_edits_are_read_wherever_they_are() {
        let (old, new) = ("a\n\nb\n\nc\n\nd", "a\n\nB\n\nc\n\nD");
        // Typed above, between and below: the unread change is still found.
        let now = "mine\n\na\n\nB\n\nc, mine\n\nmine\n\nD\n\nmine";
        assert_eq!(
            folded(old, new, now, &[0, 1]),
            "mine\n\na\n\nb\n\nc, mine\n\nmine\n\nd\n\nmine"
        );
        // Typed into the change: read.
        let now = "a\n\nB, mine\n\nc\n\nD";
        assert_eq!(folded(old, new, now, &[0, 1]), "a\n\nB, mine\n\nc\n\nd");
    }

    #[test]
    fn a_folded_version_shows_only_what_was_unread() {
        let old = "# T\n\none\n\ntwo\n\nthree\n\nfour\n";
        let new = "# T\n\none!\n\ntwo\n\nnew\n\nthree\n";
        let all = changes(old, new).len();
        for unread in 0..all {
            let base = folded(old, new, new, &[unread]);
            let left = changes(&base, new);
            assert_eq!(left, [changes(old, new)[unread]], "{base:?}");
        }
    }

    fn marked(old: &str, new: &str) -> Option<(String, String)> {
        let show = |text: &str, ranges: &[Range<usize>]| {
            let mut out = String::new();
            let mut at = 0;
            for r in ranges {
                out += &text[at..r.start];
                out += &format!("[{}]", &text[r.clone()]);
                at = r.end;
            }
            out + &text[at..]
        };
        words(old, new).map(|w| (show(old, &w.old), show(new, &w.new)))
    }

    #[test]
    fn changed_words_in_a_line() {
        assert_eq!(
            marked("Ship on Monday, not before.", "Ship on Friday, not before."),
            Some((
                "Ship on [Monday], not before.".into(),
                "Ship on [Friday], not before.".into()
            ))
        );
        assert_eq!(
            marked("Keep it short.", "Keep it very short."),
            Some(("Keep it short.".into(), "Keep it [very] short.".into()))
        );
    }

    #[test]
    fn changed_words_in_chinese() {
        assert_eq!(
            marked(
                "開放給十位內部使用者試用一週。",
                "開放給十位內部使用者試用兩週。"
            ),
            Some((
                "開放給十位內部使用者試用[一]週。".into(),
                "開放給十位內部使用者試用[兩]週。".into()
            ))
        );
        let (_, new) = marked(
            "開放給十位內部使用者試用一週。",
            "開放給十位內部使用者試用兩週，每天看一次錯誤紀錄。",
        )
        .unwrap();
        assert_eq!(new, "開放給十位內部使用者試用[兩週，每天看一次錯誤紀錄]。");
    }

    #[test]
    fn a_rewritten_passage_has_no_word_marks() {
        assert_eq!(words("Ship on Monday.", "The table is too wide."), None);
        assert_eq!(words("", "new"), None);
        assert_eq!(words("same", "same"), Some(Words::default()));
    }

    #[test]
    fn past_its_time_nothing_is_compared_by_word() {
        let over = Instant::now();
        let (old, new) = ("Ship on Monday.", "Ship on Friday.");
        assert_eq!(super::words(old, new, over), None);
        assert_eq!(super::words(old, old, over), Some(Words::default()));
    }

    #[test]
    fn passages_pair_with_the_one_they_came_from() {
        let old = ["Ship on Monday.", "Ask the support team first."];
        let new = [
            "A new opening.",
            "Ship on Friday.",
            "Ask the support team twice.",
        ];
        assert_eq!(pair(&old, &new), [None, Some(0), Some(1)]);
        assert_eq!(pair(&[], &new), [None, None, None]);
        assert_eq!(pair(&old, &[]), []);
    }

    #[test]
    fn a_rewritten_document_stays_within_its_time() {
        let text = |seed: usize| -> String {
            (0..40_000)
                .map(|i| format!("line {}\n", (i * 7919 + seed) % 100_003))
                .collect()
        };
        let (old, new) = (text(1), text(50_000));
        let new = lines(&new);
        let started = Instant::now();
        let hunks = diff(lines(&old).hashes(), &new);
        assert!(!hunks.is_empty());
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
