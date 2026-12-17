//! Placing a quoted passage where a reader shows it, so that a highlight made from a
//! quote is drawn like one made in the reader.

mod fold;
mod search;

use ind_domain::HighlightLocator;

pub use search::{Found, Located, QuoteContext, ReadableText, comparable};

/// A quote to place in a document, with the text around it when the caller knows it.
#[derive(Debug, Clone, PartialEq)]
pub struct PassageQuery {
    pub quote: String,
    pub context: Option<QuoteContext>,
    /// Where a highlight of the quote is stored. A text position that still holds the quote
    /// is answered as it is, without searching: the quote may occur elsewhere too, and the
    /// highlight already says which occurrence it marks.
    pub placed: Option<HighlightLocator>,
}

/// The outcome of placing quotes in one document, one lookup per query in order, or why
/// nothing in the document can be placed.
#[derive(Debug, Clone, PartialEq)]
pub enum QuoteSearch {
    Searched(Vec<QuoteLookup>),
    /// The document's readable content has not been made yet.
    Preparing,
    /// The document was prepared but holds no text, as a scanned PDF does.
    NoText,
    /// Reading the document took longer than a request may wait.
    TooSlow,
}

#[derive(Debug, Clone, PartialEq)]
pub enum QuoteLookup {
    Placed(QuotePlacement),
    Missing,
    /// The quote occurs this many times, so it does not say which occurrence is meant.
    Repeated(usize),
    /// The quote's only occurrence runs from one chapter or page into the next, where no
    /// single position can hold it.
    Straddles,
    /// The quote was found in the text but not on the page it was found on.
    Unplaceable,
}

/// Where a quote is in the reader, ready to be stored as a highlight.
#[derive(Debug, Clone, PartialEq)]
pub struct QuotePlacement {
    /// The passage as the reader's text holds it, which can differ from the quote in
    /// spacing and punctuation marks. A reader whose stored position has gone stale finds
    /// the passage again by this text and the context around it.
    pub text: String,
    pub prefix: String,
    pub suffix: String,
    pub locator: HighlightLocator,
    /// For text offsets, how far the passage's bounds may move over whitespace alone. A
    /// selection made in a reader often takes in a space on either side.
    pub reach: Option<(i64, i64)>,
}

/// Bounding boxes on a page that overlap at least this much, as a share of their union,
/// mark the same passage.
const SAME_PLACE_OVERLAP: f64 = 0.5;

impl QuotePlacement {
    /// Whether a highlight at `locator` marks this passage.
    pub fn marks_same_passage(&self, locator: &HighlightLocator) -> bool {
        match (&self.locator, locator) {
            (
                HighlightLocator::Html {
                    start_offset,
                    end_offset,
                },
                HighlightLocator::Html {
                    start_offset: start,
                    end_offset: end,
                },
            ) => self.within_reach((*start_offset, *end_offset), (*start, *end)),
            (
                HighlightLocator::Epub {
                    chapter,
                    start_offset,
                    end_offset,
                },
                HighlightLocator::Epub {
                    chapter: other,
                    start_offset: start,
                    end_offset: end,
                },
            ) => {
                chapter == other && self.within_reach((*start_offset, *end_offset), (*start, *end))
            }
            (
                HighlightLocator::Pdf {
                    page,
                    x,
                    y,
                    width,
                    height,
                    ..
                },
                HighlightLocator::Pdf {
                    page: other,
                    x: other_x,
                    y: other_y,
                    width: other_width,
                    height: other_height,
                    ..
                },
            ) => {
                page == other
                    && overlap(
                        (*x, *y, *width, *height),
                        (*other_x, *other_y, *other_width, *other_height),
                    ) >= SAME_PLACE_OVERLAP
            }
            _ => false,
        }
    }

    fn within_reach(&self, (start, end): (i64, i64), (other_start, other_end): (i64, i64)) -> bool {
        let (from, to) = self.reach.unwrap_or((start, end));
        (from..=start).contains(&other_start) && (end..=to).contains(&other_end)
    }
}

/// The area two boxes share as a share of the area they cover together.
fn overlap(
    (x, y, width, height): (f64, f64, f64, f64),
    (other_x, other_y, other_width, other_height): (f64, f64, f64, f64),
) -> f64 {
    let across = (x + width).min(other_x + other_width) - x.max(other_x);
    let down = (y + height).min(other_y + other_height) - y.max(other_y);
    if across <= 0.0 || down <= 0.0 {
        return 0.0;
    }
    let shared = across * down;
    shared / (width * height + other_width * other_height - shared)
}

#[cfg(test)]
mod tests;
