//! Spelling: a set of known words, the words of a text body that are not in
//! it, and suggestions for them.
//!
//! No word list ships with the application (English lists are variously
//! GPL or otherwise encumbered); the app builds the set from the word lists
//! the machine already has. The Dictionary and its distance are Open
//! Project's (`aop-core/src/spelling.rs`), so both apps suggest alike.

use std::collections::HashSet;

use crate::presentation::Presentation;
use crate::text::TextBody;

/// A set of known words.
#[derive(Debug, Clone, Default)]
pub struct Dictionary {
    words: HashSet<String>,
}

impl Dictionary {
    /// Build from anything that yields words. Case and surrounding punctuation
    /// are normalised here so that callers do not each have to remember to.
    pub fn from_words<I, S>(words: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        Dictionary {
            words: words
                .into_iter()
                .filter_map(|word| normalise(word.as_ref()))
                .collect(),
        }
    }

    pub fn add(&mut self, word: &str) {
        if let Some(word) = normalise(word) {
            self.words.insert(word);
        }
    }

    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    pub fn contains(&self, word: &str) -> bool {
        normalise(word).is_some_and(|word| self.words.contains(&word))
    }

    /// Words close enough to be what was meant.
    ///
    /// Only within an edit or two, and only of a similar length, because a
    /// suggestion three edits away is not a suggestion, it is a different word.
    pub fn suggest(&self, word: &str, limit: usize) -> Vec<String> {
        let Some(target) = normalise(word) else {
            return Vec::new();
        };
        let allowed = if target.chars().count() <= 4 { 1 } else { 2 };

        let mut found: Vec<(usize, &String)> = self
            .words
            .iter()
            .filter(|candidate| {
                candidate.len().abs_diff(target.len()) <= allowed
                    && candidate.as_bytes().first() == target.as_bytes().first()
            })
            .filter_map(|candidate| {
                let distance = edit_distance(&target, candidate, allowed)?;
                (distance > 0).then_some((distance, candidate))
            })
            .collect();

        // Closest first; then the word of the most similar length, since a
        // misspelling is usually the same size as what was meant rather than
        // several letters shorter; then alphabetical so the list does not
        // reshuffle itself between runs.
        found.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| {
                    a.1.chars()
                        .count()
                        .abs_diff(target.chars().count())
                        .cmp(&b.1.chars().count().abs_diff(target.chars().count()))
                })
                .then_with(|| a.1.cmp(b.1))
        });
        found
            .into_iter()
            .take(limit)
            .map(|(_, word)| word.clone())
            .collect()
    }
}

/// Reduce a word to the form the dictionary holds, or nothing if it is not a
/// word at all.
///
/// Anything with a digit in it is left alone: `PO-4471`, `v2` and `3ds` are
/// identifiers, and flagging them would bury the real mistakes.
fn normalise(word: &str) -> Option<String> {
    let trimmed = word.trim_matches(|c: char| !c.is_alphanumeric());
    if trimmed.len() < 2 || trimmed.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    if !trimmed.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '-') {
        return None;
    }
    Some(trimmed.to_lowercase())
}

/// Edit distance counting a swapped pair of letters as one mistake, abandoned
/// once it exceeds `limit`.
///
/// Two letters typed in the wrong order is the most common typo there is, and
/// plain Levenshtein charges two edits for it. That is enough to push the word
/// actually meant below a crowd of unrelated words that happen to be two edits
/// away: `complaince` ranks `complain`, `complaint` and `complaisance` above
/// `compliance`. Counting the swap once puts the right word first.
///
/// The bound is what keeps this usable against a dictionary of a hundred
/// thousand words: most candidates are abandoned after a row or two.
fn edit_distance(a: &str, b: &str, limit: usize) -> Option<usize> {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > limit {
        return None;
    }

    // Three rows, because a transposition looks two back on both axes.
    let mut before_previous = vec![0usize; b.len() + 1];
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0usize; b.len() + 1];

    for (i, &ac) in a.iter().enumerate() {
        current[0] = i + 1;
        let mut row_best = current[0];
        for (j, &bc) in b.iter().enumerate() {
            let cost = usize::from(ac != bc);
            let mut best = (previous[j] + cost)
                .min(previous[j + 1] + 1)
                .min(current[j] + 1);

            // The swap: this letter is the previous one of the other word and
            // vice versa.
            if i > 0 && j > 0 && ac == b[j - 1] && a[i - 1] == bc {
                best = best.min(before_previous[j - 1] + 1);
            }

            current[j + 1] = best;
            row_best = row_best.min(best);
        }
        if row_best > limit {
            return None;
        }
        std::mem::swap(&mut before_previous, &mut previous);
        std::mem::swap(&mut previous, &mut current);
    }

    let distance = previous[b.len()];
    (distance <= limit).then_some(distance)
}

/// Whether `word` is known, allowing the endings a word list of stems
/// (Hunspell's) leaves off: plurals, past tenses, -ing, -ly and 's.
pub fn known(dictionary: &Dictionary, word: &str) -> bool {
    if dictionary.contains(word) {
        return true;
    }
    let lower = word.to_lowercase();
    let lower = lower.trim_end_matches(|c: char| !c.is_alphanumeric());
    for (ending, back) in [("'s", ""), ("s", ""), ("es", ""), ("ies", "y"), ("ed", ""), ("ed", "e"), ("ied", "y"), ("ing", ""), ("ing", "e"), ("ly", ""), ("er", ""), ("est", "")] {
        if let Some(stem) = lower.strip_suffix(ending)
            && stem.len() >= 2
            && dictionary.contains(&format!("{stem}{back}"))
        {
            return true;
        }
    }
    false
}

/// The words of `text` that are not known, as character ranges.
pub fn misspelled(text: &str, dictionary: &Dictionary, ignored: &HashSet<String>) -> Vec<(usize, usize, String)> {
    if dictionary.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_alphanumeric() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_alphanumeric() || (chars[i] == '\'' && i + 1 < chars.len() && chars[i + 1].is_alphabetic())) {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        // All capitals is an acronym; a capital inside is a name like iPhone.
        let shouting = word.chars().filter(|c| c.is_alphabetic()).all(|c| c.is_uppercase());
        if normalise(&word).is_some() && !shouting && !ignored.contains(&word.to_lowercase()) && !known(dictionary, &word) {
            out.push((start, i, word));
        }
    }
    out
}

/// The misspelled words of a text body, by position (see [`crate::typing`]).
pub fn in_body(body: &TextBody, dictionary: &Dictionary, ignored: &HashSet<String>) -> Vec<(usize, usize, String)> {
    misspelled(&body.plain_text(), dictionary, ignored)
}

/// One misspelling in the deck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub slide: usize,
    pub shape: u32,
    pub start: usize,
    pub end: usize,
    pub word: String,
}

/// Every misspelling in the deck, slide by slide, shape by shape.
pub fn check(pres: &Presentation, dictionary: &Dictionary, ignored: &HashSet<String>) -> Vec<Found> {
    let mut out = Vec::new();
    for (slide, s) in pres.slides.iter().enumerate() {
        for shape in &s.tree {
            let (Some(id), Some(body)) = (shape.id(), shape.text()) else { continue };
            for (start, end, word) in in_body(body, dictionary, ignored) {
                out.push(Found { slide, shape: id, start, end, word });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_words_are_found_and_suggested() {
        let dict = Dictionary::from_words(["the", "quick", "brown", "fox", "jump", "compliance"]);
        let found = misspelled("Teh quick brown fox jumps, NASA 42", &dict, &HashSet::new());
        assert_eq!(found, vec![(0, 3, "Teh".to_string())]);
        assert_eq!(dict.suggest("teh", 3).first().map(String::as_str), Some("the"));
        assert_eq!(dict.suggest("complaince", 1), vec!["compliance".to_string()]);
        let ignored: HashSet<String> = ["teh".to_string()].into();
        assert!(misspelled("teh", &dict, &ignored).is_empty());
    }
}
