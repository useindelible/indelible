//! Placing a quoted passage where a reader shows it, so that a highlight made from a
//! quote is drawn like one made in the reader.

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
}

#[cfg(test)]
mod tests;
