mod fold;
mod search;

use ind_domain::HighlightLocator;

pub use search::{Found, Located, QuoteContext, ReadableText, comparable};

#[derive(Debug, Clone, PartialEq)]
pub struct PassageQuery {
    pub quote: String,
    pub context: Option<QuoteContext>,
}

/// One lookup per query in order, or why nothing in the document can be placed.
#[derive(Debug, Clone, PartialEq)]
pub enum QuoteSearch {
    Searched(Vec<QuoteLookup>),
    Preparing,
    NoText,
    TooSlow,
}

#[derive(Debug, Clone, PartialEq)]
pub enum QuoteLookup {
    Placed(QuotePlacement),
    Missing,
    Repeated(usize),
    /// The only occurrence runs from one chapter or page into the next.
    Straddles,
    /// The quote is in the page's text, but its boxes on the page are unknown.
    Unplaceable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuotePlacement {
    /// The passage as the document has it, which can differ from the quote in spacing and
    /// punctuation marks.
    pub text: String,
    pub prefix: String,
    pub suffix: String,
    pub locator: HighlightLocator,
}

#[cfg(test)]
mod tests;
