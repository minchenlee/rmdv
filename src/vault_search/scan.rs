//! Which files match, and how well.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::query::Query;
use super::text::{fit, fold, Doc, Fit};
use super::typo::Speller;
use super::Request;

/// Lines remembered per file; the snippets come from these.
const MAX_LINES: usize = 200;

const MAX_THREADS: usize = 8;

/// On a line, a match in a heading counts as this many in a paragraph.
const HEADING_LINE: f32 = 4.0;

/// BM25: how fast repeats of a term stop counting, and how much a long file
/// is held against it.
const SATURATION: f32 = 1.2;
const LENGTH: f32 = 0.5;

/// What a full match in the file name or in a heading adds to the text score,
/// which tops out at `SATURATION + 1`. A file is about what these say; it only
/// mentions the rest, however often.
const NAME_WEIGHT: f32 = 2.5;
const HEADING_WEIGHT: f32 = 1.5;

/// One line with at least one match.
#[derive(Debug, Clone, Copy)]
pub struct LineHit {
    /// 0-based.
    pub line: usize,
    /// Bit `i` set: term `i` is on the line.
    pub terms: u32,
    pub score: f32,
}

#[derive(Debug)]
pub struct FileMatch {
    pub path: PathBuf,
    /// Matches in the text.
    pub matches: usize,
    /// The best lines, in line order.
    pub lines: Vec<LineHit>,
    score: f32,
    /// Per term, matches weighted by fit.
    weights: Vec<f32>,
    /// Per term, the best fit in the file name.
    name: Vec<Option<Fit>>,
    /// Per term, the best fit in a heading.
    heading: Vec<Option<Fit>>,
    bytes: usize,
    /// The whole query appears as typed, in the text or the name.
    phrase: bool,
    /// Most distinct terms on one line.
    together: u32,
}

pub struct Found {
    /// Best first.
    pub files: Vec<FileMatch>,
    /// Per term, the files that have it, even those missing another term.
    pub term_files: Vec<usize>,
}

pub fn scan(request: &Request, query: &Query) -> Found {
    let parts = each_file(
        request,
        || Part {
            files: Vec::new(),
            term_files: vec![0; query.terms.len()],
            scanned: 0,
            bytes: 0,
        },
        |part, path| part.add(request, query, path),
    );
    let mut files = Vec::new();
    let mut term_files = vec![0; query.terms.len()];
    let mut scanned = 0;
    let mut bytes = 0;
    for part in parts {
        files.extend(part.files);
        for (total, n) in term_files.iter_mut().zip(part.term_files) {
            *total += n;
        }
        scanned += part.scanned;
        bytes += part.bytes;
    }
    // A rare term says more than one that is in every file.
    let rarity: Vec<f32> = term_files
        .iter()
        .map(|&n| (1.0 + (scanned as f32 - n as f32 + 0.5) / (n as f32 + 0.5)).ln())
        .collect();
    let average = (bytes as f32 / scanned.max(1) as f32).max(1.0);
    for file in &mut files {
        file.score = score(file, &rarity, average);
    }
    files.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| {
                a.path
                    .components()
                    .count()
                    .cmp(&b.path.components().count())
            })
            .then_with(|| a.path.cmp(&b.path))
    });
    Found { files, term_files }
}

/// The closest word in the folder for each speller; the inner `None` when
/// there is none.
pub fn spell(request: &Request, spellers: &[Option<Speller>]) -> Vec<Option<Option<String>>> {
    let parts = each_file(
        request,
        || spellers.to_vec(),
        |spellers, path| {
            let name = fold(&stem(path));
            let doc = request.corpus.load(path);
            for speller in spellers.iter_mut().flatten() {
                speller.scan(&name);
                if let Some(doc) = &doc {
                    speller.scan(&doc.folded);
                }
            }
        },
    );
    let mut merged = spellers.to_vec();
    for part in parts {
        for (into, from) in merged.iter_mut().zip(part) {
            if let (Some(into), Some(from)) = (into, from) {
                into.merge(from);
            }
        }
    }
    merged
        .into_iter()
        .map(|speller| speller.map(Speller::best))
        .collect()
}

/// Run `visit` over every file on a few threads, each with its own state.
/// Stops when a newer search began.
fn each_file<T: Send>(
    request: &Request,
    start: impl Fn() -> T + Sync,
    visit: impl Fn(&mut T, &Path) + Sync,
) -> Vec<T> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(MAX_THREADS)
        .min(request.files.len().max(1));
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let work = || {
            let mut state = start();
            while let Some(path) = request.files.get(next.fetch_add(1, Ordering::Relaxed)) {
                if !request.corpus.is_current(request.seq) {
                    break;
                }
                visit(&mut state, path);
            }
            state
        };
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        workers
            .into_iter()
            .filter_map(|worker| worker.join().ok())
            .collect()
    })
}

struct Part {
    files: Vec<FileMatch>,
    term_files: Vec<usize>,
    scanned: usize,
    bytes: usize,
}

impl Part {
    fn add(&mut self, request: &Request, query: &Query, path: &Path) {
        let doc = request.corpus.load(path);
        self.scanned += 1;
        self.bytes += doc.as_ref().map_or(0, |doc| doc.text.len());
        let file = match_file(request.root.as_deref(), query, path, doc.as_deref());
        let mut has_all = true;
        for (i, has) in file.has.iter().enumerate() {
            self.term_files[i] += usize::from(*has);
            has_all &= *has;
        }
        if has_all && file.beyond_folder {
            self.files.push(file.matched);
        }
    }
}

struct Checked {
    matched: FileMatch,
    /// Per term: in the text, the name, or a folder on the way to the file.
    has: Vec<bool>,
    /// Some term is in the text or the name. A folder name can complete a
    /// match ("clients invoice"), but does not make every file in it one.
    beyond_folder: bool,
}

fn match_file(root: Option<&Path>, query: &Query, path: &Path, doc: Option<&Doc>) -> Checked {
    let name = fold(&stem(path));
    let folder = path.parent().unwrap_or(path);
    let folder = root
        .and_then(|root| folder.strip_prefix(root).ok())
        .map(|folder| fold(&folder.to_string_lossy()))
        .unwrap_or_default();

    let mut lines: Vec<LineHit> = Vec::new();
    let mut matches = 0;
    let mut weights = Vec::with_capacity(query.terms.len());
    let mut names = Vec::with_capacity(query.terms.len());
    let mut in_headings = Vec::with_capacity(query.terms.len());
    let mut has = Vec::with_capacity(query.terms.len());
    let mut beyond_folder = false;
    for (i, term) in query.terms.iter().enumerate() {
        let mut weight = 0.0;
        let mut in_heading = None;
        if let Some(doc) = doc {
            let first = lines.len();
            // Matches come in order, so the line only moves forward.
            let mut line = 0;
            let mut line_end = 0;
            let mut heading = false;
            for (at, _) in doc.folded.match_indices(&term.text) {
                if at >= line_end {
                    line = doc.line_of(at);
                    line_end = doc.line_end(line);
                    heading = doc.is_heading(line);
                }
                matches += 1;
                let fit = fit(&doc.folded, at, at + term.text.len());
                weight += fit.weight();
                let value = if heading {
                    in_heading = in_heading.max(Some(fit));
                    fit.weight() * HEADING_LINE
                } else {
                    fit.weight()
                };
                match lines[first..].last_mut() {
                    Some(last) if last.line == line => last.score = last.score.max(value),
                    _ => lines.push(LineHit {
                        line,
                        terms: 1 << i,
                        score: value,
                    }),
                }
            }
        }
        let in_name = name
            .match_indices(&term.text)
            .map(|(at, _)| fit(&name, at, at + term.text.len()))
            .max();
        beyond_folder |= weight > 0.0 || in_name.is_some();
        has.push(weight > 0.0 || in_name.is_some() || folder.contains(&term.text));
        weights.push(weight);
        names.push(in_name);
        in_headings.push(in_heading);
    }

    let mut phrase = false;
    if has.iter().all(|&has| has) && query.terms.len() > 1 {
        lines = join_lines(lines);
        phrase = name.contains(&query.phrase);
        if let Some(doc) = doc {
            for (at, _) in doc.folded.match_indices(&query.phrase) {
                phrase = true;
                // Terms with a space in them can span lines; the start counts.
                let line = doc.line_of(at);
                if let Ok(i) = lines.binary_search_by_key(&line, |hit| hit.line) {
                    lines[i].score += HEADING_LINE;
                }
            }
        }
    }
    let together = lines.iter().map(|hit| hit.terms.count_ones()).max();
    for hit in &mut lines {
        // Every further term outweighs any heading.
        hit.score += (hit.terms.count_ones() - 1) as f32 * 2.0 * HEADING_LINE;
    }
    if lines.len() > MAX_LINES {
        lines.select_nth_unstable_by(MAX_LINES, |a, b| {
            b.score.total_cmp(&a.score).then(a.line.cmp(&b.line))
        });
        lines.truncate(MAX_LINES);
        lines.sort_by_key(|hit| hit.line);
        lines.shrink_to_fit();
    }
    Checked {
        matched: FileMatch {
            path: path.to_path_buf(),
            matches,
            lines,
            score: 0.0,
            weights,
            name: names,
            heading: in_headings,
            bytes: doc.map_or(0, |doc| doc.text.len()),
            phrase,
            together: together.unwrap_or(0),
        },
        has,
        beyond_folder,
    }
}

/// One entry per line from the per-term entries.
fn join_lines(mut lines: Vec<LineHit>) -> Vec<LineHit> {
    lines.sort_by_key(|hit| hit.line);
    lines.dedup_by(|next, kept| {
        let same = next.line == kept.line;
        if same {
            kept.terms |= next.terms;
            kept.score += next.score;
        }
        same
    });
    lines
}

fn score(file: &FileMatch, rarity: &[f32], average: f32) -> f32 {
    let length = 1.0 - LENGTH + LENGTH * file.bytes as f32 / average;
    let mut score = 0.0;
    for (i, rarity) in rarity.iter().enumerate() {
        let weight = file.weights[i];
        let text = weight * (SATURATION + 1.0) / (weight + SATURATION * length);
        let fit = |fit: Option<Fit>| fit.map_or(0.0, Fit::weight);
        let about = fit(file.name[i]) * NAME_WEIGHT + fit(file.heading[i]) * HEADING_WEIGHT;
        score += rarity * (text + about);
    }
    // The terms belong together: near each other counts, as typed counts more.
    let terms = rarity.len() as f32;
    if terms > 1.0 {
        let near = file.together.saturating_sub(1) as f32 / (terms - 1.0);
        let whole = if file.phrase { 1.0 } else { 0.0 };
        score += rarity.iter().sum::<f32>() * (near + whole);
    }
    score
}

/// The file name without its extension.
pub fn stem(path: &Path) -> std::borrow::Cow<'_, str> {
    path.file_stem().unwrap_or_default().to_string_lossy()
}
