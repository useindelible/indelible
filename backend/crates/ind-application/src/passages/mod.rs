//! Placing a quoted passage where a reader shows it, so that a highlight made from a
//! quote is drawn like one made in the reader.

mod search;

pub use search::{Found, Located, QuoteContext, ReadableText, comparable};

#[cfg(test)]
mod tests;
