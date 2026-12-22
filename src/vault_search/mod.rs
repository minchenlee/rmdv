//! Folder-wide full-text search (⌘⇧F).
//!
//! No index. A query scans every file, on a few threads, from texts that stay
//! in memory while the page is open ([`Corpus`]). A file matches when it has
//! every term, in any order, in its text or its name. Files come out best
//! first; from each, the lines that say most. When a term is nowhere in the
//! folder, the closest word that is stands in for it.

mod corpus;
mod query;
mod scan;
mod snippet;
mod text;
mod typo;

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::ast::HlSpan;

pub use corpus::{Corpus, MAX_FILE_BYTES};
use query::{Query, Term};

/// One source line shown in a hit's context window.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ContextLine {
    /// 1-based source line number.
    pub number: u32,
    /// The line, cut around the match when it is long.
    pub text: String,
    /// True for the line the hit is about.
    pub is_match: bool,
    /// Byte ranges of `text` that match a term, in order, not overlapping.
    pub ranges: Vec<Range<usize>>,
    /// Markdown syntax-highlight spans over `text` (byte ranges), computed once
    /// here so the render path doesn't re-parse every frame.
    pub spans: Vec<HlSpan>,
}

/// One place in one file, with surrounding context lines.
#[derive(Debug, Clone, Default)]
pub struct VaultHit {
    pub path: PathBuf,
    /// 1-based line number of the match, matching the `Cmd::Goto` convention.
    pub line: u32,
    /// Headings the line is under, such as `Setup › macOS`. Empty outside
    /// Markdown and above the first heading.
    pub section: String,
    /// The match line plus up to [`CONTEXT`] lines each side, in order. Empty
    /// when only the name of a file without text matched.
    pub context: Vec<ContextLine>,
    /// Matches in the whole file, shown or not.
    pub file_matches: usize,
    /// Shown only once the reader asks for more from this file.
    pub more: bool,
}

/// Result of one query, tagged with the request `seq` so the UI can drop a
/// result whose query has since been superseded.
#[derive(Debug, Clone, Default)]
pub struct VaultResults {
    /// Best file first; within a file, in line order.
    pub hits: Vec<VaultHit>,
    /// Matches in every matching file, shown or not.
    pub matches: usize,
    /// Every matching file, shown or not.
    pub files: usize,
    /// Some matching files are not in `hits`.
    pub truncated: bool,
    /// The query these results are for, when a term had to be corrected.
    pub corrected: Option<String>,
    pub seq: u64,
}

/// Hard cap on the hits shown at first, across all files.
pub const MAX_HITS: usize = 200;

/// Cap on the hits behind "more", across all files. The best files keep
/// theirs; past the cap, a file has none.
const MAX_MORE_HITS: usize = 400;

/// Hits shown for a file before "more".
pub const FILE_HITS: usize = 3;

/// Hits kept for one file, "more" included.
const MAX_FILE_HITS: usize = 25;

/// Number of context lines shown above and below each match line.
pub const CONTEXT: usize = 2;

/// Pause before a search started by typing, so a burst of keys scans once.
const DEBOUNCE: Duration = Duration::from_millis(60);

pub struct Request {
    pub corpus: Arc<Corpus>,
    pub files: Vec<PathBuf>,
    /// The open folder; paths match relative to it.
    pub root: Option<PathBuf>,
    pub query: String,
    /// Echoed back unchanged for staleness.
    pub seq: u64,
    /// Wait for a pause in typing first.
    pub debounce: bool,
}

/// Search every file for the query. Unreadable, non-UTF-8, and oversized
/// ([`MAX_FILE_BYTES`]) files match by name only. Stops early, with no hits,
/// once the corpus moved on to a newer search.
pub async fn run(request: Request) -> VaultResults {
    let seq = request.seq;
    if request.debounce {
        tokio::time::sleep(DEBOUNCE).await;
    }
    if !request.corpus.is_current(seq) {
        return VaultResults {
            seq,
            ..Default::default()
        };
    }
    tokio::task::spawn_blocking(move || search(&request))
        .await
        .unwrap_or_default()
}

fn search(request: &Request) -> VaultResults {
    let mut query = Query::parse(&request.query);
    if query.is_empty() {
        return VaultResults {
            seq: request.seq,
            ..Default::default()
        };
    }
    let mut found = scan::scan(request, &query);
    let mut corrected = None;
    if found.files.is_empty() {
        if let Some(better) = correct(request, &query, &found.term_files) {
            let again = scan::scan(request, &better);
            if !again.files.is_empty() {
                found = again;
                corrected = Some(display(&better));
                query = better;
            }
        }
    }
    let mut hits = Vec::new();
    let mut listed = 0;
    let (mut room, mut more_room) = (MAX_HITS, MAX_MORE_HITS);
    for file in &found.files {
        if room == 0 {
            break;
        }
        let mut file_hits = snippet::hits(request, &query, file, room, more_room);
        let more = file_hits.iter().filter(|hit| hit.more).count();
        more_room -= more;
        room -= file_hits.len() - more;
        hits.append(&mut file_hits);
        listed += 1;
    }
    VaultResults {
        hits,
        matches: found.files.iter().map(|file| file.matches.max(1)).sum(),
        files: found.files.len(),
        truncated: listed < found.files.len(),
        corrected,
        seq: request.seq,
    }
}

/// `query` with the terms found in no file replaced by the closest word.
fn correct(request: &Request, query: &Query, term_files: &[usize]) -> Option<Query> {
    let spellers: Vec<Option<typo::Speller>> = query
        .terms
        .iter()
        .zip(term_files)
        .map(|(term, &files)| {
            (files == 0 && !term.quoted)
                .then(|| typo::Speller::new(&term.text))
                .flatten()
        })
        .collect();
    // A missing term with no speller leaves nothing to find.
    let hopeless =
        |(speller, &files): (&Option<typo::Speller>, &usize)| speller.is_none() && files == 0;
    if spellers.iter().zip(term_files).any(hopeless) || spellers.iter().all(Option::is_none) {
        return None;
    }
    let words = scan::spell(request, &spellers);
    let mut terms: Vec<Term> = Vec::new();
    for (term, word) in query.terms.iter().zip(words) {
        let mut term = term.clone();
        if let Some(word) = word {
            term.text = word?;
        }
        if !terms.contains(&term) {
            terms.push(term);
        }
    }
    Some(Query::from_terms(terms))
}

/// `query` as someone would type it.
fn display(query: &Query) -> String {
    query
        .terms
        .iter()
        .map(|term| {
            if term.quoted {
                format!("\"{}\"", term.text)
            } else {
                term.text.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests;
