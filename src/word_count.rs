//! Counting words, for the footer's word count and reading time.
//!
//! Chinese and Japanese put no spaces between words, so splitting at spaces
//! makes a whole paragraph one word. As word processors do, each Han
//! character and each kana counts as one word there; everything else is
//! counted by its spaces, Korean included.

use std::ops::{Add, Sub};

/// What a text holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Words {
    /// Every word, the characters of [`Self::cjk`] included.
    pub all: usize,
    /// Han characters and kana.
    pub cjk: usize,
}

/// Counts `text`. A run without a letter or digit (`#`, `-`, `|---|`) is not
/// a word. The counts of two texts add up to the count of both together when
/// one of them ends, or the other starts, with white space.
pub fn count(text: &str) -> Words {
    let mut words = Words::default();
    let mut in_word = false;
    for c in text.chars() {
        if c.is_ascii() {
            if c.is_whitespace() {
                in_word = false;
            } else if !in_word && c.is_ascii_alphanumeric() {
                in_word = true;
                words.all += 1;
            }
        } else if is_cjk(c) {
            in_word = false;
            words.all += 1;
            words.cjk += 1;
        } else if c.is_whitespace() || is_cjk_punctuation(c) {
            in_word = false;
        } else if !in_word && c.is_alphanumeric() {
            in_word = true;
            words.all += 1;
        }
    }
    words
}

fn is_cjk(c: char) -> bool {
    matches!(c,
        '々' | '〇'
        | '\u{3041}'..='\u{3096}' // Hiragana
        | '\u{30A1}'..='\u{30FA}' | '\u{30FC}' // Katakana, with its long mark
        | '\u{31F0}'..='\u{31FF}' // small Katakana
        | '\u{FF66}'..='\u{FF9D}' // half-width Katakana
        | '\u{3400}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{3FFFF}')
}

/// Brackets and stops of Chinese and Japanese text: a word ends at them
/// without a space (`Rust，Iced`).
fn is_cjk_punctuation(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{303F}' | '\u{30FB}' | '\u{FF01}'..='\u{FF0F}'
        | '\u{FF1A}'..='\u{FF20}' | '\u{FF3B}'..='\u{FF40}' | '\u{FF5B}'..='\u{FF65}')
}

impl Words {
    /// Whole minutes to read this, at least one: 200 words a minute, or 500
    /// characters of Chinese or Japanese.
    pub fn minutes(self) -> usize {
        let spaced = self.all.saturating_sub(self.cjk);
        ((spaced as f32) / 200.0 + (self.cjk as f32) / 500.0)
            .ceil()
            .max(1.0) as usize
    }
}

impl Add for Words {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self {
            all: self.all + other.all,
            cjk: self.cjk + other.cjk,
        }
    }
}

/// Stops at zero.
impl Sub for Words {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self {
            all: self.all.saturating_sub(other.all),
            cjk: self.cjk.saturating_sub(other.cjk),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{count, Words};

    fn words(text: &str) -> (usize, usize) {
        let Words { all, cjk } = count(text);
        (all, cjk)
    }

    #[test]
    fn spaced_text_is_counted_by_its_spaces() {
        assert_eq!(words(""), (0, 0));
        assert_eq!(words("It's a well-known fact, café."), (5, 0));
        assert_eq!(words("한국어 문장 하나"), (3, 0));
    }

    #[test]
    fn each_chinese_or_japanese_character_is_a_word() {
        assert_eq!(words("這是一段中文，沒有空格。"), (10, 10));
        assert_eq!(words("カレーを食べる"), (7, 7));
        assert_eq!(words("𠮷野家"), (3, 3));
    }

    #[test]
    fn mixed_text_counts_both() {
        assert_eq!(words("用 Rust 寫"), (3, 2));
        assert_eq!(words("用Rust寫"), (3, 2));
        assert_eq!(words("Rust，Iced"), (2, 0));
    }

    #[test]
    fn marks_alone_are_not_words() {
        assert_eq!(
            words("# **標題**\n\n- 項目\n\n| a | b |\n|---|---|\n"),
            (6, 4)
        );
    }

    #[test]
    fn chinese_reads_by_the_character() {
        let minutes = |text: &str| count(text).minutes();
        assert_eq!(minutes(""), 1);
        assert_eq!(minutes(&"字".repeat(1000)), 2);
        assert_eq!(minutes(&"word ".repeat(1000)), 5);
        assert_eq!(
            minutes(&format!("{}{}", "字".repeat(500), "word ".repeat(200))),
            2
        );
    }

    #[test]
    fn counts_add_up_at_white_space() {
        let (a, b) = ("# 標題 one", " two 三");
        assert_eq!(count(a) + count(b), count(&format!("{a}{b}")));
        assert_eq!(count(a) - count(a), Words::default());
    }
}
