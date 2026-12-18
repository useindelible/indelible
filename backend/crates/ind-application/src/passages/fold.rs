//! The compared form of a text, and where each of its characters came from.
//!
//! A letter compares alike however it is stored: canonically composed, so that "é" and
//! "e" followed by a combining acute are one letter, and with the Latin ligatures
//! U+FB00 to U+FB06 spelled out as their letters. Letters that look different stay
//! different: there is no compatibility folding beyond those ligatures, so "²" is not
//! "2", and marks are never dropped, so "cafe" is not "café".
//!
//! A letter and the marks after it form one cluster, which an occurrence takes whole: it
//! may neither start at one of the cluster's marks nor end before them. A ligature is one
//! character of the text however many letters it spells, so an occurrence that starts or
//! ends among its letters covers all of it.

use ind_html::ReaderText;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

/// One compared character of the text.
#[derive(Clone, Copy)]
pub(super) struct Unit {
    pub(super) section: u32,
    /// Byte offset in the folded string.
    pub(super) at: u32,
    /// Byte offset in the section's text of the character, or the cluster, it comes from.
    pub(super) origin: u32,
    pub(super) utf16: u32,
    /// The length of that character or cluster, which a letter's marks can make long.
    pub(super) len: u32,
    pub(super) len_utf16: u32,
    /// A mark that cannot be parted from the letter before it.
    pub(super) attached: bool,
}

pub(super) struct Folded {
    /// The compared form: folded characters, with one space wherever two words part.
    pub(super) text: String,
    pub(super) units: Vec<Unit>,
}

/// No character before the combining marks changes under canonical composition.
const COMPOSING: char = '\u{300}';

/// Where a cluster lies in its section, in bytes and in UTF-16 code units.
struct Span {
    origin: usize,
    end: usize,
    utf16: usize,
    end_utf16: usize,
}

pub(super) fn fold(sections: &[ReaderText]) -> Folded {
    let capacity = sections.iter().map(|section| section.text.len()).sum();
    let mut folded = Folded {
        text: String::with_capacity(capacity),
        units: Vec::with_capacity(capacity),
    };
    let mut previous: Option<char> = None;
    let mut cluster = String::new();
    for (index, section) in sections.iter().enumerate() {
        let text = section.text.as_str();
        let mut gap = true;
        let mut breaks = section.breaks.iter().peekable();
        let bytes = text.as_bytes();
        let (mut origin, mut utf16) = (0, 0);
        while let Some(&byte) = bytes.get(origin) {
            while breaks.next_if(|&&at| at <= origin).is_some() {
                gap = true;
            }
            // An ASCII character followed by another, or by nothing, is a cluster of its
            // own: no mark or invisible character is ASCII.
            if byte.is_ascii() && bytes.get(origin + 1).is_none_or(u8::is_ascii) {
                let ch = char::from(byte);
                if ch.is_whitespace() {
                    gap = true;
                } else {
                    let span = Span {
                        origin,
                        end: origin + 1,
                        utf16,
                        end_utf16: utf16 + 1,
                    };
                    folded.push(ch, index, &span, false, gap, &mut previous);
                    gap = false;
                }
                origin += 1;
                utf16 += 1;
                continue;
            }
            let Some(ch) = text.get(origin..).and_then(|rest| rest.chars().next()) else {
                break;
            };
            let mut span = Span {
                origin,
                end: origin + ch.len_utf8(),
                utf16,
                end_utf16: utf16 + ch.len_utf16(),
            };
            let joins = text
                .get(span.end..)
                .and_then(|rest| rest.chars().next())
                .is_some_and(|next| !next.is_ascii() && may_join(next));
            if ch.is_whitespace() {
                gap = true;
            } else if is_invisible(ch) {
                // Shown as nothing, so it neither parts nor joins words.
            } else if ch.is_ascii() && !joins {
                folded.push(ch, index, &span, false, gap, &mut previous);
                gap = false;
            } else {
                let marked = joins && !is_combining_mark(ch) && {
                    cluster.clear();
                    match ligature(ch) {
                        Some(letters) => cluster.push_str(letters),
                        None => cluster.push(ch),
                    }
                    take_marks(text, &mut breaks, &mut span, &mut cluster)
                };
                let mut space = gap;
                let mut push = |letter: char, attached: bool| {
                    folded.push(letter, index, &span, attached, space, &mut previous);
                    space = false;
                };
                if marked {
                    for (at, letter) in cluster.nfc().enumerate() {
                        push(letter, at > 0 && is_combining_mark(letter));
                    }
                } else if let Some(letters) = ligature(ch) {
                    letters.chars().for_each(|letter| push(letter, false));
                } else if ch < COMPOSING || is_nfc_quick(std::iter::once(ch)) == IsNormalized::Yes {
                    push(ch, false);
                } else {
                    std::iter::once(ch)
                        .nfc()
                        .for_each(|letter| push(letter, false));
                }
                gap = false;
            }
            origin = span.end;
            utf16 = span.end_utf16;
        }
    }
    folded
}

impl Folded {
    /// Adds `letter`, from the character or cluster at `span`, with a space before it when
    /// `gap` parts it from the word before.
    fn push(
        &mut self,
        letter: char,
        section: usize,
        span: &Span,
        attached: bool,
        gap: bool,
        previous: &mut Option<char>,
    ) {
        let letter = fold_char(letter);
        if gap && letter.is_alphanumeric() && previous.is_some_and(char::is_alphanumeric) {
            self.text.push(' ');
        }
        self.units.push(Unit {
            section: section as u32,
            at: self.text.len() as u32,
            origin: span.origin as u32,
            utf16: span.utf16 as u32,
            len: (span.end - span.origin) as u32,
            len_utf16: (span.end_utf16 - span.utf16) as u32,
            attached,
        });
        self.text.push(letter);
        *previous = Some(letter);
    }
}

/// Whether `ch` may belong to the cluster of the letter before it.
fn may_join(ch: char) -> bool {
    is_combining_mark(ch) || is_invisible(ch)
}

/// Takes the marks that follow a letter into its cluster, through invisible characters
/// but not across a block break. Invisible characters after the last mark are left.
fn take_marks(
    text: &str,
    breaks: &mut std::iter::Peekable<std::slice::Iter<'_, usize>>,
    span: &mut Span,
    cluster: &mut String,
) -> bool {
    let mut marked = false;
    let mut end_utf16 = span.end_utf16;
    let start = span.end;
    for (offset, next) in text.get(start..).unwrap_or_default().char_indices() {
        let at = start + offset;
        if breaks.peek().is_some_and(|&&parting| parting <= at) || !may_join(next) {
            break;
        }
        end_utf16 += next.len_utf16();
        if is_combining_mark(next) {
            cluster.push(next);
            marked = true;
            span.end = at + next.len_utf8();
            span.end_utf16 = end_utf16;
        }
    }
    marked
}

/// The letters a Latin ligature spells.
fn ligature(ch: char) -> Option<&'static str> {
    match ch {
        '\u{fb00}' => Some("ff"),
        '\u{fb01}' => Some("fi"),
        '\u{fb02}' => Some("fl"),
        '\u{fb03}' => Some("ffi"),
        '\u{fb04}' => Some("ffl"),
        '\u{fb05}' | '\u{fb06}' => Some("st"),
        _ => None,
    }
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
pub(super) fn is_invisible(ch: char) -> bool {
    matches!(
        ch,
        '\u{ad}' | '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}'
    )
}
