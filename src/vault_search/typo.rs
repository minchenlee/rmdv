//! Closest word in the folder for a term that is nowhere in it.

use std::collections::HashMap;

use super::text::is_unspaced;

/// Longer runs are hashes, URLs and data, not words.
const MAX_WORD_CHARS: usize = 32;

/// Edits allowed for a term of `chars` chars; 0 means it is not corrected.
fn allowed(chars: usize) -> usize {
    match chars {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    }
}

/// Collects words close to one term.
#[derive(Clone)]
pub struct Speller {
    term: Vec<char>,
    letters: u32,
    limit: usize,
    /// Word → (rank, times seen). A lower rank is a closer word.
    found: HashMap<String, (usize, usize)>,
    rows: [Vec<usize>; 3],
}

impl Speller {
    /// `None` when `term` is too short to correct, or in a script where an
    /// edit distance says nothing.
    pub fn new(term: &str) -> Option<Self> {
        let chars: Vec<char> = term.chars().collect();
        let limit = allowed(chars.len());
        if limit == 0
            || chars.len() > MAX_WORD_CHARS
            || !chars.iter().all(|c| c.is_alphanumeric())
            || chars.iter().any(|&c| is_unspaced(c) || c.is_numeric())
        {
            return None;
        }
        Some(Self {
            letters: letters(term),
            term: chars,
            limit,
            found: HashMap::new(),
            rows: Default::default(),
        })
    }

    pub fn scan(&mut self, folded: &str) {
        for word in folded.split(|c: char| !c.is_alphanumeric() || is_unspaced(c)) {
            // Each letter of the term the word lacks costs an edit; this
            // rules out nearly every word without measuring it.
            if word.len() + self.limit < self.term.len()
                || (self.letters & !letters(word)).count_ones() as usize > self.limit
            {
                continue;
            }
            if let Some((_, count)) = self.found.get_mut(word) {
                *count += 1;
            } else if let Some(rank) = self.rank(word) {
                self.found.insert(word.to_string(), (rank, 1));
            }
        }
    }

    pub fn merge(&mut self, other: Self) {
        for (word, (rank, count)) in other.found {
            self.found.entry(word).or_insert((rank, 0)).1 += count;
        }
    }

    /// The closest word; the more frequent of two equally close ones.
    pub fn best(self) -> Option<String> {
        self.found
            .into_iter()
            .min_by(|(a, (a_rank, a_count)), (b, (b_rank, b_count))| {
                (a_rank, std::cmp::Reverse(a_count), a).cmp(&(
                    b_rank,
                    std::cmp::Reverse(b_count),
                    b,
                ))
            })
            .map(|(word, _)| word)
    }

    /// `None` when `word` is out of reach. The term may also be the misspelled
    /// start of a longer word, as it is while someone is still typing it.
    fn rank(&mut self, word: &str) -> Option<usize> {
        let word: Vec<char> = word.chars().take(MAX_WORD_CHARS + 1).collect();
        if word.len() > MAX_WORD_CHARS {
            return None;
        }
        let (whole, start) = self.distance(&word);
        let edits = if whole <= self.limit {
            2 * whole
        } else if start <= self.limit && self.term.len() > 4 {
            2 * start + 1
        } else {
            return None;
        };
        // People rarely get the first letter wrong.
        let first = if word.first() == self.term.first() {
            0
        } else {
            2
        };
        Some(edits + first)
    }

    /// Edit distance (insert, delete, replace, swap neighbours) from the term
    /// to all of `word`, and to the closest prefix of `word`.
    fn distance(&mut self, word: &[char]) -> (usize, usize) {
        let term = &self.term;
        let [older, prev, row] = &mut self.rows;
        prev.clear();
        prev.extend(0..=word.len());
        older.clone_from(prev);
        for (i, &t) in term.iter().enumerate() {
            row.clear();
            row.push(i + 1);
            for (j, &w) in word.iter().enumerate() {
                let mut best = (prev[j] + usize::from(t != w))
                    .min(prev[j + 1] + 1)
                    .min(row[j] + 1);
                if i > 0 && j > 0 && t == word[j - 1] && term[i - 1] == w {
                    best = best.min(older[j - 1] + 1);
                }
                row.push(best);
            }
            std::mem::swap(older, prev);
            std::mem::swap(prev, row);
        }
        let start = prev.iter().copied().min().unwrap_or(usize::MAX);
        (prev[word.len()], start)
    }
}

/// Which letters occur, a–z in one bit each and the rest sharing the others.
fn letters(word: &str) -> u32 {
    word.chars().fold(0, |mask, c| {
        mask | 1
            << match c {
                'a'..='z' => c as u32 - 'a' as u32,
                _ => 26 + c as u32 % 6,
            }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn correct(term: &str, text: &str) -> Option<String> {
        let mut speller = Speller::new(term)?;
        speller.scan(text);
        speller.best()
    }

    #[test]
    fn finds_the_closest_word() {
        let text = "the kubernetes cluster runs migration jobs; café résumé";
        for (typo, word) in [
            ("kubrenetes", "kubernetes"),
            ("kubenetes", "kubernetes"),
            ("migratoin", "migration"),
            ("clustre", "cluster"),
            ("cafe", "café"),
        ] {
            assert_eq!(correct(typo, text).as_deref(), Some(word), "{typo}");
        }
    }

    #[test]
    fn completes_a_half_typed_typo() {
        assert_eq!(
            correct("kubren", "a kubernetes cluster").as_deref(),
            Some("kubernetes")
        );
    }

    #[test]
    fn prefers_fewer_edits_then_frequency() {
        assert_eq!(
            correct("tokan", "taken taken taken token").as_deref(),
            Some("token")
        );
        assert_eq!(correct("plen", "plan plan plenty").as_deref(), Some("plan"));
    }

    #[test]
    fn leaves_short_numeric_cjk_and_distant_terms_alone() {
        assert_eq!(correct("teh", "the"), None);
        assert_eq!(correct("2025", "2026"), None);
        assert_eq!(correct("搜尋設定", "搜索設定"), None);
        assert_eq!(correct("banana", "the kubernetes cluster"), None);
    }
}
