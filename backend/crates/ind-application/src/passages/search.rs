//! Quotes and text are compared folded: spacing, typographic quotes and dashes, and
//! invisible characters are ignored, but "now here" never matches "nowhere".
//! Accents and ligatures match however either side stores them.

use aho_corasick::AhoCorasick;
use ind_html::ReaderText;

use super::fold::{Folded, Unit, fold};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuoteContext {
    pub prefix: Option<String>,
    pub suffix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Located {
    Once(Found),
    Missing,
    Repeated(usize),
    Straddles,
}

/// Bounds in the section's text, in bytes and in the UTF-16 units a browser counts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub section: usize,
    pub start: usize,
    pub end: usize,
    pub start_utf16: usize,
    pub end_utf16: usize,
}

/// Bounded so that telling many occurrences apart stays linear in the text.
const CONTEXT_CHARS: usize = 64;

pub struct ReadableText {
    folded: Folded,
}

impl ReadableText {
    pub fn new(sections: &[ReaderText]) -> Self {
        Self {
            folded: fold(sections),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.folded.units.is_empty()
    }

    pub fn find(&self, quote: &ReaderText, context: Option<&QuoteContext>) -> Located {
        let quote = fold(std::slice::from_ref(quote));
        if quote.units.is_empty() {
            return Located::Missing;
        }
        let Ok(searcher) = AhoCorasick::new([quote.text.as_str()]) else {
            return Located::Missing;
        };
        let mut matches: Vec<(usize, usize)> = searcher
            .find_overlapping_iter(self.folded.text.as_str())
            .map(|found| (found.start(), found.end()))
            .filter(|&found| self.units_of(found).is_some())
            .collect();
        // Matches that differ only among the letters of the ligatures at their ends cover
        // the same characters of the text, and they come out one after another.
        matches.dedup_by_key(|&mut found| {
            self.units_of(found)
                .map(|(first, last)| (first.section, first.origin, last.origin + last.len))
        });
        let chosen = match matches.as_slice() {
            [] => return Located::Missing,
            [only] => *only,
            many => {
                let fitting: Vec<_> = context
                    .map(|context| self.surrounded_by(many, context))
                    .unwrap_or_default();
                match fitting.as_slice() {
                    [only] => *only,
                    _ => return Located::Repeated(many.len()),
                }
            }
        };
        self.found(chosen)
    }

    fn surrounded_by(
        &self,
        matches: &[(usize, usize)],
        context: &QuoteContext,
    ) -> Vec<(usize, usize)> {
        let prefix = context
            .prefix
            .as_deref()
            .map(comparable)
            .unwrap_or_default();
        let prefix = last_chars(prefix.trim(), CONTEXT_CHARS);
        let suffix = context
            .suffix
            .as_deref()
            .map(comparable)
            .unwrap_or_default();
        let suffix = first_chars(suffix.trim(), CONTEXT_CHARS);
        if prefix.is_empty() && suffix.is_empty() {
            return Vec::new();
        }
        let text = self.folded.text.as_str();
        matches
            .iter()
            .copied()
            .filter(|&(start, end)| {
                text[..start].trim_end().ends_with(prefix)
                    && text[end..].trim_start().starts_with(suffix)
            })
            .collect()
    }

    /// The first and last units of the folded range `start..end`, unless it parts a letter
    /// from its marks.
    fn units_of(&self, (start, end): (usize, usize)) -> Option<(&Unit, &Unit)> {
        let units = &self.folded.units;
        let first = units.partition_point(|unit| (unit.at as usize) < start);
        let past = units.partition_point(|unit| (unit.at as usize) < end);
        let parts = |at: usize| units.get(at).is_some_and(|unit| unit.attached);
        if parts(first) || parts(past) {
            return None;
        }
        Some((units.get(first)?, units.get(past.checked_sub(1)?)?))
    }

    fn found(&self, chosen: (usize, usize)) -> Located {
        let Some((first, last)) = self.units_of(chosen) else {
            return Located::Missing;
        };
        if first.section != last.section {
            return Located::Straddles;
        }
        Located::Once(Found {
            section: first.section as usize,
            start: first.origin as usize,
            end: last.origin as usize + last.len as usize,
            start_utf16: first.utf16 as usize,
            end_utf16: last.utf16 as usize + last.len_utf16 as usize,
        })
    }
}

pub fn comparable(text: &str) -> String {
    fold(&[ReaderText {
        text: text.to_owned(),
        breaks: Vec::new(),
        cells: Vec::new(),
    }])
    .text
}

fn last_chars(text: &str, count: usize) -> &str {
    let from = text
        .char_indices()
        .rev()
        .nth(count.saturating_sub(1))
        .map_or(0, |(at, _)| at);
    &text[from..]
}

fn first_chars(text: &str, count: usize) -> &str {
    let to = text
        .char_indices()
        .nth(count)
        .map_or(text.len(), |(at, _)| at);
    &text[..to]
}
