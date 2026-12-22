//! The lines shown for a matching file.

use std::ops::Range;

use super::query::Query;
use super::scan::{FileMatch, LineHit};
use super::text::{fit, fold, is_unspaced, Doc, Fit};
use super::{ContextLine, Request, VaultHit, CONTEXT, FILE_HITS, MAX_FILE_HITS};

/// Columns before the match past which a line is cut at the front, and
/// the columns kept then. The page does not wrap, so a match further right
/// could be off the edge.
const LEAD: usize = 56;
const LEAD_KEPT: usize = 24;

/// Columns shown of a long line: more than the page is wide.
const MAX_COLUMNS: usize = 320;

/// Bytes within which matches count as one place on a long line.
const NEAR: usize = 80;

/// Headings shown for a hit, innermost last.
const SECTION_LEVELS: usize = 3;

/// At most `room` hits shown up front, and those behind "more" only if all of
/// them fit in `more_room`: "Show 5 more" must not stand for 20.
pub fn hits(
    request: &Request,
    query: &Query,
    file: &FileMatch,
    room: usize,
    more_room: usize,
) -> Vec<VaultHit> {
    let doc = request.corpus.load(&file.path);
    let hit = |line: usize, context: Vec<ContextLine>, section: String, more: bool| VaultHit {
        path: file.path.clone(),
        line: line as u32 + 1,
        section,
        context,
        file_matches: file.matches,
        more,
    };
    let Some(doc) = doc else {
        return vec![hit(0, Vec::new(), String::new(), false)];
    };
    // The file can have changed since the scan; drop lines it no longer has.
    let lines: Vec<LineHit> = file
        .lines
        .iter()
        .filter(|hit| hit.line < doc.line_count())
        .copied()
        .collect();
    if lines.is_empty() {
        // The name matched: show how the file starts.
        let first = (0..doc.line_count())
            .find(|&line| !doc.line(line).trim().is_empty())
            .unwrap_or(0);
        let context = context(&doc, query, first, first..=first + CONTEXT);
        return vec![hit(first, context, String::new(), false)];
    }
    // First line not on the page yet, counting the hits always shown.
    let mut fresh = 0;
    let mut picked = pick(&lines);
    let more = picked.iter().filter(|(_, more)| *more).count();
    let up_front = picked.len() - more;
    if more > more_room || up_front > room {
        picked.retain(|(_, more)| !more);
        picked.truncate(room);
    }
    picked
        .into_iter()
        .map(|(line, more)| {
            let around = line.saturating_sub(CONTEXT).max(fresh)..=line + CONTEXT;
            if !more {
                fresh = around.end() + 1;
            }
            let section = doc.section(line);
            let section = section[section.len().saturating_sub(SECTION_LEVELS)..].join(" › ");
            hit(line, context(&doc, query, line, around), section, more)
        })
        .collect()
}

/// Lines to show, in line order, and whether each waits behind "more". None is
/// inside another's context.
fn pick(lines: &[LineHit]) -> Vec<(usize, bool)> {
    let mut order: Vec<&LineHit> = lines.iter().collect();
    order.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.line.cmp(&b.line)));
    let most = order[0].terms.count_ones();
    let mut picked: Vec<(usize, bool)> = Vec::new();
    let mut covered = 0;
    let mut take = |hit: &LineHit, more: bool| {
        let clear = picked
            .iter()
            .all(|&(line, _)| line.abs_diff(hit.line) > CONTEXT);
        if clear && picked.len() < MAX_FILE_HITS {
            picked.push((hit.line, more));
        }
        clear
    };
    // Up front: a line for each term, then others as good as the best one.
    let mut first = 0;
    for hit in &order {
        if first < FILE_HITS && hit.terms & !covered != 0 && take(hit, false) {
            covered |= hit.terms;
            first += 1;
        }
    }
    for hit in &order {
        if first < FILE_HITS && hit.terms.count_ones() == most && take(hit, false) {
            first += 1;
        }
    }
    for hit in &order {
        take(hit, true);
    }
    picked.sort_unstable();
    picked
}

fn context(
    doc: &Doc,
    query: &Query,
    line: usize,
    around: std::ops::RangeInclusive<usize>,
) -> Vec<ContextLine> {
    let last = (*around.end()).min(doc.line_count() - 1);
    (*around.start()..=last)
        // Blank lines only push the text apart; the line numbers show the gap.
        .filter(|&i| i == line || !doc.line(i).trim().is_empty())
        .map(|i| {
            let source = doc.line(i);
            let (at, ranges) = matches(source, query);
            let (text, ranges) = cut(source, at, ranges);
            ContextLine {
                number: i as u32 + 1,
                // Highlight only the match line (Zed-style): context lines
                // render as dim plain text.
                spans: if i == line {
                    crate::highlight::highlight("md", &text)
                } else {
                    Vec::new()
                },
                text,
                is_match: i == line,
                ranges,
            }
        })
        .collect()
}

/// Byte ranges of the terms in `line`, touching ones joined, and where the
/// best place starts: the most terms close together, then the best word fit.
fn matches(line: &str, query: &Query) -> (usize, Vec<Range<usize>>) {
    let folded = fold(line);
    let mut found: Vec<(Range<usize>, usize, Fit)> = Vec::new();
    for (i, term) in query.terms.iter().enumerate() {
        for (at, text) in folded.match_indices(&term.text) {
            let range = at..at + text.len();
            found.push((range.clone(), i, fit(&folded, range.start, range.end)));
        }
    }
    found.sort_by_key(|(range, ..)| range.start);

    let mut best = (0, 0);
    let mut at = 0;
    // The next match of each term, going right.
    let mut ahead: Vec<Option<(usize, Fit)>> = vec![None; query.terms.len()];
    for (range, term, fit) in found.iter().rev() {
        ahead[*term] = Some((range.start, *fit));
        let near = ahead
            .iter()
            .flatten()
            .filter(|(start, _)| start - range.start <= NEAR);
        let place = near.fold((0, 0), |(terms, fits), (_, fit)| {
            (terms + 1, fits + *fit as usize)
        });
        // From the right, so the leftmost of equal places wins.
        if place >= best {
            best = place;
            at = range.start;
        }
    }

    let mut ranges: Vec<Range<usize>> = found.into_iter().map(|(range, ..)| range).collect();
    ranges.dedup_by(|next, kept| {
        let touch = next.start <= kept.end;
        if touch {
            kept.end = kept.end.max(next.end);
        }
        touch
    });
    (at, ranges)
}

/// `line` cut so the match at byte `at` is near the left edge, with `ranges`
/// moved along.
fn cut(line: &str, at: usize, ranges: Vec<Range<usize>>) -> (String, Vec<Range<usize>>) {
    let columns = |c: char| if is_unspaced(c) { 2 } else { 1 };
    let start = if line[..at].chars().map(columns).sum::<usize>() > LEAD {
        let mut kept = 0;
        let from = line[..at]
            .char_indices()
            .rev()
            .find(|&(_, c)| {
                kept += columns(c);
                kept >= LEAD_KEPT
            })
            .map_or(0, |(i, _)| i);
        // Start on a whole word when one starts soon.
        line[from..at]
            .find(char::is_whitespace)
            .map_or(from, |space| from + space + 1)
    } else {
        0
    };
    // `find` gave the start of a whitespace char; a wide one is over a byte.
    let start = (start..=line.len())
        .find(|&i| line.is_char_boundary(i))
        .unwrap_or(line.len());
    let mut used = 0;
    let end = line[start..]
        .char_indices()
        .find(|&(_, c)| {
            used += columns(c);
            used > MAX_COLUMNS
        })
        .map_or(line.len(), |(i, _)| start + i);
    let lead = if start > 0 { "… " } else { "" };
    let tail = if end < line.len() { " …" } else { "" };
    let text = format!("{lead}{}{tail}", &line[start..end]);
    let ranges = ranges
        .into_iter()
        .filter(|range| range.start < end && range.end > start)
        .map(|range| {
            let at = |i: usize| i.clamp(start, end) - start + lead.len();
            at(range.start)..at(range.end)
        })
        .collect();
    (text, ranges)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(line: &str, query: &str) -> String {
        let (at, ranges) = matches(line, &Query::parse(query));
        let (mut text, ranges) = cut(line, at, ranges);
        for range in ranges.iter().rev() {
            text.insert(range.end, ']');
            text.insert(range.start, '[');
        }
        text
    }

    #[test]
    fn marks_every_term_and_joins_overlaps() {
        assert_eq!(
            marked("Token, refresh token", "token refresh"),
            "[Token], [refresh] [token]"
        );
        assert_eq!(marked("abcd", "abc bcd"), "[abcd]");
        assert_eq!(marked("nothing", "x"), "nothing");
    }

    #[test]
    fn a_match_far_into_a_long_line_is_brought_into_view() {
        let line = format!(
            "{}the needle is here {}",
            "filler words ".repeat(40),
            "z".repeat(900)
        );
        let text = marked(&line, "needle");
        assert!(
            text.starts_with("… words filler words the [needle] is here zzz"),
            "{text}"
        );
        assert!(text.ends_with("z …"));
        assert!(text.chars().count() < MAX_COLUMNS + 10);

        let line = format!("{}重點在這裡", "很長的一段中文沒有空白".repeat(20));
        let text = marked(&line, "重點");
        assert!(text.starts_with("… "), "{text}");
        assert!(text.ends_with("[重點]在這裡"), "{text}");
        assert!(text.chars().count() < 30, "{text}");

        let line = format!("{}\u{3000}尾巴 needle", "很長".repeat(40));
        assert!(marked(&line, "needle").ends_with("[needle]"));
    }

    #[test]
    fn a_long_line_is_cut_where_the_words_are_together() {
        let line = format!(
            "We talked about {}people get signed out so often",
            "other things and ".repeat(8)
        );
        let text = marked(&line, "signed out");
        assert!(text.starts_with("… "), "{text}");
        assert!(text.contains("get [signed] [out] so often"), "{text}");
        assert!(!text.contains("ab[out]"), "{text}");
    }

    fn line(line: usize, terms: u32, score: f32) -> LineHit {
        LineHit { line, terms, score }
    }

    #[test]
    fn shows_the_best_lines_and_keeps_the_rest_behind_more() {
        // Line 10 has both terms; 40 and 50 one each; 11 is in 10's context.
        let picked = pick(&[
            line(10, 0b11, 10.0),
            line(11, 0b01, 1.0),
            line(40, 0b01, 1.0),
            line(50, 0b10, 1.0),
        ]);
        assert_eq!(picked, [(10, false), (40, true), (50, true)]);
        // Terms on separate lines: each gets a place.
        let picked = pick(&[
            line(0, 0b01, 4.0),
            line(10, 0b01, 3.0),
            line(20, 0b01, 3.0),
            line(30, 0b01, 3.0),
            line(40, 0b10, 1.0),
        ]);
        assert_eq!(
            picked,
            [(0, false), (10, false), (20, true), (30, true), (40, false)]
        );
    }
}
