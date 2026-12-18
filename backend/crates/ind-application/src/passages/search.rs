//! Finding a quoted passage in the text a reader shows.
//!
//! A quote rarely repeats the document's characters exactly: it was copied from a
//! rendered page or written by a model reading a Markdown or plain-text rendering. So
//! both sides are compared in a folded form. Whitespace runs count as one space,
//! typographic quotes and dashes fold to their plain forms, invisible formatting
//! characters are ignored, and a space is kept only where it separates two words: next to
//! punctuation it says nothing. A reader's block edges and line breaks separate words
//! too, although no character in the text says so. "now here" never matches "nowhere".
//!
//! The search is linear in the length of the text whatever the quote and the text hold.

use aho_corasick::AhoCorasick;
use ind_html::ReaderText;

/// Text before and after a passage, used to tell its occurrences apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuoteContext {
    pub prefix: Option<String>,
    pub suffix: Option<String>,
}

/// Where a quote is in the searched text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Located {
    Once(Found),
    Missing,
    /// The quote occurs this many times and nothing given says which one is meant.
    Repeated(usize),
    /// The only occurrence runs from one section into the next.
    Straddles,
}

/// One occurrence: its section, and its bounds in that section's text both as byte
/// offsets and as the UTF-16 code unit offsets a browser counts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub section: usize,
    pub start: usize,
    pub end: usize,
    pub start_utf16: usize,
    pub end_utf16: usize,
}

/// Context is compared over at most this many folded characters on each side, so that
/// telling many occurrences apart stays linear in the text.
const CONTEXT_CHARS: usize = 64;

/// One compared character of the text.
#[derive(Clone, Copy)]
struct Unit {
    section: u32,
    /// Byte offset in the folded string.
    at: u32,
    /// Byte offset in the section's text.
    origin: u32,
    utf16: u32,
    len: u8,
    len_utf16: u8,
}

struct Folded {
    /// The compared form: folded characters, with one space wherever two words part.
    text: String,
    units: Vec<Unit>,
}

/// Searchable text made of sections, such as an article's body, a book's chapters or a
/// PDF's pages. Sections part words from one another, and an occurrence may not run from
/// one into the next.
pub struct ReadableText {
    folded: Folded,
}

impl ReadableText {
    pub fn new(sections: &[ReaderText]) -> Self {
        Self {
            folded: fold(sections),
        }
    }

    /// Whether the readable text has anything a quote could match.
    pub fn is_empty(&self) -> bool {
        self.folded.units.is_empty()
    }

    /// Finds `quote`. Several occurrences are narrowed to the ones `context` surrounds,
    /// when it is given.
    pub fn find(&self, quote: &ReaderText, context: Option<&QuoteContext>) -> Located {
        let quote = fold(std::slice::from_ref(quote));
        if quote.units.is_empty() {
            return Located::Missing;
        }
        // A pattern too large for the automaton is far beyond any quote callers accept;
        // reporting it missing is the honest answer to an impossible search.
        let Ok(searcher) = AhoCorasick::new([quote.text.as_str()]) else {
            return Located::Missing;
        };
        let matches: Vec<(usize, usize)> = searcher
            .find_overlapping_iter(self.folded.text.as_str())
            .map(|found| (found.start(), found.end()))
            .collect();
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

    /// The occurrence of `quote` that fills the UTF-16 range `start..end` of a section, if
    /// the text there reads as the quote.
    pub fn holds_at(
        &self,
        section: usize,
        (start, end): (usize, usize),
        quote: &ReaderText,
    ) -> Option<Found> {
        let quote = fold(std::slice::from_ref(quote));
        let section = u32::try_from(section).ok()?;
        let units = &self.folded.units;
        let before = |at: usize| {
            move |unit: &Unit| {
                unit.section < section || (unit.section == section && (unit.utf16 as usize) < at)
            }
        };
        let first = units.partition_point(before(start));
        let past = units.partition_point(before(end));
        let (first, last) = (units.get(first)?, units.get(past.checked_sub(1)?)?);
        if first.section != section
            || last.section != section
            || last.utf16 as usize + usize::from(last.len_utf16) > end
        {
            return None;
        }
        let to = units
            .get(past)
            .map_or(self.folded.text.len(), |next| next.at as usize);
        let held = self.folded.text.get(first.at as usize..to)?.trim_end();
        (!quote.text.is_empty() && held == quote.text).then_some(Found {
            section: section as usize,
            start: first.origin as usize,
            end: last.origin as usize + usize::from(last.len),
            start_utf16: first.utf16 as usize,
            end_utf16: last.utf16 as usize + usize::from(last.len_utf16),
        })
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

    fn found(&self, (start, end): (usize, usize)) -> Located {
        let units = &self.folded.units;
        let first = units.partition_point(|unit| (unit.at as usize) < start);
        let last = units
            .partition_point(|unit| (unit.at as usize) < end)
            .checked_sub(1);
        let (Some(first), Some(last)) = (units.get(first), last.and_then(|last| units.get(last)))
        else {
            return Located::Missing;
        };
        if first.section != last.section {
            return Located::Straddles;
        }
        Located::Once(Found {
            section: first.section as usize,
            start: first.origin as usize,
            end: last.origin as usize + usize::from(last.len),
            start_utf16: first.utf16 as usize,
            end_utf16: last.utf16 as usize + usize::from(last.len_utf16),
        })
    }
}

/// The text in its compared form. Two spellings of one passage that differ only in what
/// comparison ignores give the same string.
pub fn comparable(text: &str) -> String {
    fold(&[ReaderText {
        text: text.to_owned(),
        breaks: Vec::new(),
    }])
    .text
}

fn fold(sections: &[ReaderText]) -> Folded {
    let capacity = sections.iter().map(|section| section.text.len()).sum();
    let mut folded = Folded {
        text: String::with_capacity(capacity),
        units: Vec::with_capacity(capacity),
    };
    let mut previous: Option<char> = None;
    for (index, section) in sections.iter().enumerate() {
        let mut gap = true;
        let mut breaks = section.breaks.iter().peekable();
        let mut utf16 = 0;
        for (origin, ch) in section.text.char_indices() {
            while breaks.next_if(|&&at| at <= origin).is_some() {
                gap = true;
            }
            let len_utf16 = ch.len_utf16();
            let unit_utf16 = utf16;
            utf16 += len_utf16;
            if ch.is_whitespace() {
                gap = true;
                continue;
            }
            if is_invisible(ch) {
                continue;
            }
            let len = ch.len_utf8();
            let ch = fold_char(ch);
            if gap && ch.is_alphanumeric() && previous.is_some_and(char::is_alphanumeric) {
                folded.text.push(' ');
            }
            folded.units.push(Unit {
                section: index as u32,
                at: folded.text.len() as u32,
                origin: origin as u32,
                utf16: unit_utf16 as u32,
                len: len as u8,
                len_utf16: len_utf16 as u8,
            });
            folded.text.push(ch);
            previous = Some(ch);
            gap = false;
        }
    }
    folded
}

fn fold_char(ch: char) -> char {
    match ch {
        '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' => '\'',
        '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{201f}' => '"',
        '\u{2010}' | '\u{2011}' | '\u{2013}' | '\u{2014}' => '-',
        other => other,
    }
}

/// Characters a reader does not show: the soft hyphen and zero-width formatting marks.
fn is_invisible(ch: char) -> bool {
    matches!(
        ch,
        '\u{ad}' | '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}'
    )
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
