//! Ties the letters drawn on a PDF page to the letters of its text.
//!
//! Both sides are compared in one form: compatibility decomposition without combining
//! marks, keeping only letters and digits. A ligature then counts as its letters and an
//! accented letter as its base, whether either side spells it as one character or more.
//!
//! A drawn line takes the first free place in the text where its letters occur in order.
//! Longer lines go first, so a short line such as a page number cannot take letters that
//! belong to a line of prose. A line found nowhere, because some of its glyphs read
//! differently from the text, is placed in parts instead: from the longest run of its
//! words that occurs once on the whole page, word by word outwards while each next word
//! is the next letters of the text. The library can report a ligature's letters beyond
//! the glyphs after it, so a word whose letters are the next ones out of order is tied
//! as a whole. Words that fit nowhere stay untied, and their letters unplaceable.

use std::collections::BTreeMap;
use std::ops::Range;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// The fewest letters a part of a line needs to be placed by occurring once on the page.
const PART_LETTERS: usize = 3;

/// The letters and digits `ch` is compared as.
pub(super) fn compared(ch: char) -> impl Iterator<Item = char> {
    std::iter::once(ch)
        .nfkd()
        .filter(|letter| letter.is_alphanumeric() && !is_combining_mark(*letter))
}

/// A letter as drawn on a line, and the number of the word of the line it is in.
#[derive(Clone, Copy)]
pub(super) struct LineLetter {
    pub(super) letter: char,
    pub(super) word: usize,
}

/// The letters of a drawn line that stand for one letter of the text: one letter, or a
/// whole word whose letters were reported out of order.
#[derive(Clone)]
pub(super) struct Tie {
    pub(super) line: usize,
    pub(super) letters: Range<usize>,
}

/// For each letter of `text`, the drawn letters it is tied to.
pub(super) fn tie(text: &str, lines: &[Vec<LineLetter>]) -> Vec<Option<Tie>> {
    let mut page = Page::of(text);
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by_key(|&line| std::cmp::Reverse(lines[line].len()));
    let mut unplaced = Vec::new();
    for line in order {
        let letters = &lines[line];
        let wanted: String = letters.iter().map(|letter| letter.letter).collect();
        match page.first_free(&wanted, letters.len()) {
            Some(at) => page.claim(at, line, 0..letters.len()),
            None => unplaced.push(line),
        }
    }
    for line in unplaced {
        let letters = &lines[line];
        let mut words: Vec<Range<usize>> = Vec::new();
        for (at, letter) in letters.iter().enumerate() {
            match words.last_mut() {
                Some(word) if letters[word.start].word == letter.word => word.end = at + 1,
                _ => words.push(at..at + 1),
            }
        }
        page.place_parts(line, letters, &words);
    }
    page.ties
}

/// The page's letters, run together, and what each is tied to so far.
struct Page {
    text: String,
    /// The byte offset in `text` of each letter.
    starts: Vec<usize>,
    /// Each claimed run's first letter, mapped to the letter after its last.
    claimed: BTreeMap<usize, usize>,
    ties: Vec<Option<Tie>>,
}

impl Page {
    fn of(text: &str) -> Self {
        let text: String = text.chars().flat_map(compared).collect();
        let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        let ties = vec![None; starts.len()];
        Self {
            text,
            starts,
            claimed: BTreeMap::new(),
            ties,
        }
    }

    fn letter_at(&self, byte: usize) -> Option<usize> {
        self.starts.binary_search(&byte).ok()
    }

    /// The `count` letters from letter `at`.
    fn letters(&self, at: usize, count: usize) -> Option<&str> {
        let from = *self.starts.get(at)?;
        let to = match self.starts.get(at + count) {
            Some(&to) => to,
            None if at + count == self.starts.len() => self.text.len(),
            None => return None,
        };
        self.text.get(from..to)
    }

    fn is_free(&self, at: usize, count: usize) -> bool {
        // Any claimed run starting before this one ends overlaps it unless it ends first.
        self.claimed
            .range(..at + count)
            .next_back()
            .is_none_or(|(_, &end)| end <= at)
    }

    /// The first letter of the first occurrence of `wanted`, `count` letters long, over
    /// letters no line has claimed.
    fn first_free(&self, wanted: &str, count: usize) -> Option<usize> {
        if count == 0 {
            return None;
        }
        let mut from = 0;
        loop {
            let byte = *self.starts.get(from)?;
            let at = self.letter_at(byte + self.text.get(byte..)?.find(wanted)?)?;
            match self.claimed.range(..at + count).next_back() {
                Some((_, &end)) if end > at => from = end,
                _ => return Some(at),
            }
        }
    }

    /// The first letter of `wanted` when it occurs exactly once on the page.
    fn only(&self, wanted: &str) -> Option<usize> {
        let first = self.text.find(wanted)?;
        let next = first + self.text[first..].chars().next()?.len_utf8();
        if self.text[next..].contains(wanted) {
            return None;
        }
        self.letter_at(first)
    }

    /// Ties the letters from `at` one by one to `letters` of `line`.
    fn claim(&mut self, at: usize, line: usize, letters: Range<usize>) {
        self.claimed.insert(at, at + letters.len());
        for (offset, letter) in letters.enumerate() {
            if let Some(tie) = self.ties.get_mut(at + offset) {
                *tie = Some(Tie {
                    line,
                    letters: letter..letter + 1,
                });
            }
        }
    }

    /// Ties every letter from `at` to the whole `word` of `line`.
    fn claim_whole(&mut self, at: usize, line: usize, word: Range<usize>) {
        self.claimed.insert(at, at + word.len());
        for tie in self.ties.iter_mut().skip(at).take(word.len()) {
            *tie = Some(Tie {
                line,
                letters: word.clone(),
            });
        }
    }

    /// Places `words` of a line that occurs nowhere whole, around the longest run of
    /// them that occurs once on the page.
    fn place_parts(&mut self, line: usize, letters: &[LineLetter], words: &[Range<usize>]) {
        let Some((first, last, at)) = self.anchor(letters, words) else {
            return;
        };
        let span = words[first].start..words[last].end;
        let mut end = at + span.len();
        self.claim(at, line, span);
        let mut right = last + 1;
        while let Some(word) = words.get(right) {
            if !self.extend(line, letters, word.clone(), end) {
                break;
            }
            end += word.len();
            right += 1;
        }
        let mut start = at;
        let mut left = first;
        while let Some(word) = left.checked_sub(1).and_then(|before| words.get(before)) {
            let Some(from) = start.checked_sub(word.len()) else {
                break;
            };
            if !self.extend(line, letters, word.clone(), from) {
                break;
            }
            start = from;
            left -= 1;
        }
        self.place_parts(line, letters, &words[..left]);
        self.place_parts(line, letters, &words[right..]);
    }

    /// The first and last of the longest run of `words` that occurs once on the page,
    /// over free letters, and the letter it starts at.
    fn anchor(
        &self,
        letters: &[LineLetter],
        words: &[Range<usize>],
    ) -> Option<(usize, usize, usize)> {
        for size in (1..=words.len()).rev() {
            for first in 0..=words.len() - size {
                let last = first + size - 1;
                let span = words[first].start..words[last].end;
                if span.len() < PART_LETTERS {
                    continue;
                }
                let wanted: String = letters[span.clone()].iter().map(|l| l.letter).collect();
                if let Some(at) = self.only(&wanted)
                    && self.is_free(at, span.len())
                {
                    return Some((first, last, at));
                }
            }
        }
        None
    }

    /// Ties `word` of `line` to the letters from `at` when they are its letters, in order
    /// or not.
    fn extend(
        &mut self,
        line: usize,
        letters: &[LineLetter],
        word: Range<usize>,
        at: usize,
    ) -> bool {
        let wanted: String = letters[word.clone()].iter().map(|l| l.letter).collect();
        let Some(found) = self.letters(at, word.len()) else {
            return false;
        };
        if !self.is_free(at, word.len()) {
            return false;
        }
        if found == wanted {
            self.claim(at, line, word);
            return true;
        }
        let sorted = |letters: &str| {
            let mut letters: Vec<char> = letters.chars().collect();
            letters.sort_unstable();
            letters
        };
        if sorted(found) == sorted(&wanted) {
            self.claim_whole(at, line, word);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{LineLetter, compared, tie};

    /// How each letter of `text` is tied to `lines`, read as the page geometry reads its
    /// glyphs: `.` untied, `1` to one drawn letter, `w` to a whole word.
    fn ties(text: &str, lines: &[&str]) -> String {
        let lines: Vec<Vec<LineLetter>> = lines
            .iter()
            .map(|line| {
                line.split(' ')
                    .enumerate()
                    .flat_map(|(word, letters)| {
                        letters
                            .chars()
                            .flat_map(compared)
                            .map(move |letter| LineLetter { letter, word })
                    })
                    .collect()
            })
            .collect();
        tie(text, &lines)
            .iter()
            .map(|tied| match tied {
                None => '.',
                Some(tied) if tied.letters.len() == 1 => '1',
                Some(_) => 'w',
            })
            .collect()
    }

    #[test]
    fn lines_are_tied_whole_or_in_parts_that_cannot_be_mistaken() {
        let cases = [
            // A ligature's letters reported after the glyph that follows it.
            (
                "the office staff",
                vec!["the offcie staff"],
                "111wwwwww11111",
            ),
            // A ligature read as one character on one side and two on the other.
            ("a \u{fb01}ne day", vec!["a fine day"], "11111111"),
            ("a fine day", vec!["a \u{fb01}ne day"], "11111111"),
            // An accent composed on one side and decomposed on the other.
            ("caf\u{e9} open", vec!["cafe\u{301} open"], "11111111"),
            // A word read as other letters is left out, and the rest of its line kept.
            ("good cafe here", vec!["good cafeAA here"], "1111....1111"),
            // A part occurring more than once on the page anchors nothing.
            (
                "and the cat and the dog",
                vec!["and the bat"],
                "..................",
            ),
        ];
        for (text, lines, expected) in cases {
            assert_eq!(ties(text, &lines), expected, "{text:?} with {lines:?}");
        }
    }
}
