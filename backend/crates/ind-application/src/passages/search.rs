//! Quotes and text are compared folded: spacing, typographic quotes and dashes, and
//! invisible characters are ignored, but "now here" never matches "nowhere".

use aho_corasick::AhoCorasick;
use ind_html::ReaderText;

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

#[derive(Clone, Copy)]
struct Unit {
    section: u32,
    /// Byte offset in the folded text.
    at: u32,
    /// Byte offset in the section's text.
    origin: u32,
    utf16: u32,
    len: u8,
    len_utf16: u8,
}

struct Folded {
    text: String,
    units: Vec<Unit>,
}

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
