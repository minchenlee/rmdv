//! What the reader typed, split into terms.

use super::text::fold;

/// Terms are tracked in a `u32` mask.
const MAX_TERMS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    /// Folded, never empty.
    pub text: String,
    /// Written in quotes: matched as is, never corrected.
    pub quoted: bool,
}

/// A file matches when it has every term, in any order and any place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub terms: Vec<Term>,
    /// The terms as typed, one space apart. A file that has them side by side
    /// ranks higher.
    pub phrase: String,
}

impl Query {
    /// Whitespace separates terms; quotes (straight or curly) keep a phrase
    /// together. An unclosed quote runs to the end, so the results do not jump
    /// around while a phrase is being typed.
    pub fn parse(raw: &str) -> Self {
        let mut terms: Vec<Term> = Vec::new();
        let mut current = String::new();
        let mut quoted = false;
        let mut push = |text: &mut String, quoted: bool| {
            let folded = fold(text.trim());
            text.clear();
            if !folded.is_empty()
                && terms.len() < MAX_TERMS
                && !terms.iter().any(|term| term.text == folded)
            {
                terms.push(Term {
                    text: folded,
                    quoted,
                });
            }
        };
        for ch in raw.chars() {
            if matches!(ch, '"' | '“' | '”') {
                push(&mut current, quoted);
                quoted = !quoted;
            } else if ch.is_whitespace() && !quoted {
                push(&mut current, false);
            } else {
                current.push(ch);
            }
        }
        push(&mut current, quoted);
        Self::from_terms(terms)
    }

    pub fn from_terms(terms: Vec<Term>) -> Self {
        let phrase = terms
            .iter()
            .map(|term| term.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        Self { terms, phrase }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(raw: &str) -> Vec<(String, bool)> {
        Query::parse(raw)
            .terms
            .into_iter()
            .map(|t| (t.text, t.quoted))
            .collect()
    }

    #[test]
    fn splits_words_and_keeps_quoted_phrases() {
        let t = |s: &str, q| (s.to_string(), q);
        assert_eq!(
            terms("Token  refresh"),
            [t("token", false), t("refresh", false)]
        );
        assert_eq!(
            terms("搜尋\u{3000}設定"),
            [t("搜尋", false), t("設定", false)]
        );
        assert_eq!(
            terms("api \"Rate Limit\" x"),
            [t("api", false), t("rate limit", true), t("x", false)]
        );
        assert_eq!(terms("“rate limit”"), [t("rate limit", true)]);
        assert_eq!(terms("a \"b c"), [t("a", false), t("b c", true)]);
        assert_eq!(terms("a A a"), [t("a", false)]);
        assert!(Query::parse("  \"\" ").is_empty());
    }
}
