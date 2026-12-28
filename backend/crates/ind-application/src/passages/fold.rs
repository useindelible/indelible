//! The compared form of a text, and where each of its characters came from.
//!
//! Letters are composed, so that "é" matches however it is stored, and only the Latin
//! ligatures are spelled out, so that "²" is not "2".

use std::borrow::Cow;

use ind_html::ReaderText;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use unicode_segmentation::UnicodeSegmentation;

/// Where characters lie in their section's text, in bytes and in UTF-16 code units.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub(super) start: u32,
    pub(super) end: u32,
    pub(super) start_utf16: u32,
    pub(super) end_utf16: u32,
}

/// One compared character of the text.
#[derive(Clone, Copy)]
pub(super) struct Unit {
    pub(super) section: u32,
    /// Byte offset in the folded string.
    pub(super) at: u32,
    /// The whole grapheme cluster it comes from, which an occurrence never covers in part.
    pub(super) place: Place,
    /// A mark that cannot be parted from the letter before it.
    pub(super) attached: bool,
}

pub(super) struct Folded {
    /// The compared form: folded characters, with one space wherever two words part.
    pub(super) text: String,
    pub(super) units: Vec<Unit>,
}

pub(super) fn fold(sections: &[ReaderText]) -> Folded {
    let capacity = sections.iter().map(|section| section.text.len()).sum();
    let mut folded = Folded {
        text: String::with_capacity(capacity),
        units: Vec::with_capacity(capacity),
    };
    let mut shown = String::new();
    let mut places = Vec::new();
    for (index, section) in sections.iter().enumerate() {
        let (mut start, mut start_utf16) = (0, 0);
        for &end in section.breaks.iter().chain([&section.text.len()]) {
            shown.clear();
            places.clear();
            for ch in section.text[start..end].chars() {
                let place = Place {
                    start: start as u32,
                    end: (start + ch.len_utf8()) as u32,
                    start_utf16,
                    end_utf16: start_utf16 + ch.len_utf16() as u32,
                };
                (start, start_utf16) = (place.end as usize, place.end_utf16);
                if !is_invisible(ch) {
                    shown.push(ch);
                    places.push(place);
                }
            }
            folded.push_block(&shown, &places, index as u32);
        }
    }
    folded
}

impl Folded {
    /// Adds a block's characters, which lie at `places`, parted from the block before.
    fn push_block(&mut self, shown: &str, places: &[Place], section: u32) {
        let mut places = places.iter().copied();
        let mut gap = true;
        for cluster in shown.graphemes(true) {
            let Some(mut place) = places.next() else {
                return;
            };
            if let Some(last) = cluster.chars().skip(1).zip(&mut places).last() {
                (place.end, place.end_utf16) = (last.1.end, last.1.end_utf16);
            }
            let letters: Cow<'_, str> = match cluster.len() {
                1 => cluster.into(),
                _ => cluster.chars().flat_map(spelled).nfc().collect(),
            };
            for (nth, letter) in letters.chars().map(fold_char).enumerate() {
                if letter.is_whitespace() {
                    gap = true;
                    continue;
                }
                let joins = |last: char| last.is_alphanumeric() && letter.is_alphanumeric();
                if gap && self.text.chars().next_back().is_some_and(joins) {
                    self.text.push(' ');
                }
                gap = false;
                self.units.push(Unit {
                    section,
                    at: self.text.len() as u32,
                    place,
                    attached: nth > 0 && is_combining_mark(letter),
                });
                self.text.push(letter);
            }
        }
    }
}

/// The letters of a Latin ligature, or the character itself.
fn spelled(ch: char) -> impl Iterator<Item = char> {
    let one = std::iter::once(ch);
    match ch {
        '\u{fb00}'..='\u{fb06}' => one.nfkd(),
        _ => one.nfd(),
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
fn is_invisible(ch: char) -> bool {
    matches!(
        ch,
        '\u{ad}' | '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}'
    )
}
