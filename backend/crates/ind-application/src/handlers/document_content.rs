use std::sync::Arc;

use futures::future::BoxFuture;
use ind_domain::{DocumentId, DomainError, UserId};

use crate::AppError;
use crate::ports::{
    DocumentContent, DocumentContentFormat, DocumentContentOperations, QuotePresence,
};
use crate::repos::document::DocumentRepository;
use crate::repos::prepared_content::PreparedContentProvider;

pub struct DocumentContentService {
    documents: Arc<dyn DocumentRepository>,
    content: Arc<dyn PreparedContentProvider>,
}

impl DocumentContentService {
    pub fn new(
        documents: Arc<dyn DocumentRepository>,
        content: Arc<dyn PreparedContentProvider>,
    ) -> Self {
        Self { documents, content }
    }

    /// The content provider looks documents up without a user scope, so ownership is
    /// settled here before anything is loaded.
    async fn require_owned(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> Result<(), AppError> {
        self.documents
            .find_by_id(user_id, document_id)
            .await?
            .map(|_| ())
            .ok_or_else(|| {
                AppError::Domain(DomainError::NotFound {
                    entity: "document",
                    id: document_id.to_string(),
                })
            })
    }

    pub async fn find_quote(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        quote: &str,
    ) -> Result<Option<QuotePresence>, AppError> {
        self.require_owned(user_id, document_id).await?;
        let text = self
            .content
            .load_stored_text_for_document(document_id)
            .await?;
        Ok(text.map(|text| quote_presence(&text, quote)))
    }

    pub async fn get_content(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> Result<Option<DocumentContent>, AppError> {
        self.require_owned(user_id, document_id).await?;

        if let Some(text) = self.content.load_markdown_for_document(document_id).await? {
            return Ok(Some(DocumentContent {
                format: DocumentContentFormat::Markdown,
                text,
            }));
        }
        let text = self
            .content
            .load_stored_text_for_document(document_id)
            .await?;
        Ok(text.map(|text| DocumentContent {
            format: DocumentContentFormat::PlainText,
            text,
        }))
    }
}

impl DocumentContentOperations for DocumentContentService {
    fn get_content(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> BoxFuture<'_, Result<Option<DocumentContent>, AppError>> {
        Box::pin(self.get_content(user_id, document_id))
    }

    fn find_quote(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        quote: String,
    ) -> BoxFuture<'_, Result<Option<QuotePresence>, AppError>> {
        Box::pin(async move { self.find_quote(user_id, document_id, &quote).await })
    }
}

const CONTEXT_CHARS: usize = 32;

/// One compared character: where it sits in the folded characters and in the original
/// text, and whether a space between two words comes before it.
#[derive(Clone, Copy)]
struct Unit {
    at: usize,
    origin: usize,
    spaced: bool,
}

/// Text as quotes are compared. A quote copied out of a rendered page differs from the
/// stored text at line breaks, in typographic quotes and dashes, and in the spaces the
/// stored text has around inline markup ("one owner ." for `one <b>owner</b>.`). So
/// whitespace runs count as one space, typographic quotes and dashes fold to their plain
/// forms, and a space is kept only where it separates two words: next to punctuation it
/// says nothing.
struct Folded {
    letters: String,
    units: Vec<Unit>,
}

fn fold(text: &str) -> Folded {
    let mut letters = String::with_capacity(text.len());
    let mut units = Vec::new();
    let mut gap = false;
    for (origin, ch) in text.char_indices() {
        if ch.is_whitespace() {
            gap = true;
            continue;
        }
        let ch = match ch {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            other => other,
        };
        let spaced = gap
            && ch.is_alphanumeric()
            && letters
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric);
        units.push(Unit {
            at: letters.len(),
            origin,
            spaced,
        });
        letters.push(ch);
        gap = false;
    }
    Folded { letters, units }
}

/// The text in its compared form, with the spaces that separate words. Two spellings of
/// one passage that differ only in what comparison ignores give the same string.
pub fn comparable(text: &str) -> String {
    let folded = fold(text);
    let mut comparable = String::with_capacity(text.len());
    for (unit, ch) in folded.units.iter().zip(folded.letters.chars()) {
        if unit.spaced {
            comparable.push(' ');
        }
        comparable.push(ch);
    }
    comparable
}

enum Fit {
    Exact,
    /// The text separates words the quote runs together, as the stored text does around
    /// inline markup the quote was copied across.
    Loose,
}

/// How a stretch of text with the quote's characters fits the quote's spacing. A space
/// the quote puts between two words must be in the text: "now here" is not "nowhere".
fn fit(text: &[Unit], quote: &[Unit]) -> Option<Fit> {
    let mut fit = Fit::Exact;
    for (text, quote) in text.iter().zip(quote).skip(1) {
        match (text.spaced, quote.spaced) {
            (false, true) => return None,
            (true, false) => fit = Fit::Loose,
            _ => {}
        }
    }
    Some(fit)
}

/// Whether `quote` reads as `passage`: the same characters, every space the quote puts
/// between two words also in the passage.
pub fn quote_reads_as(quote: &str, passage: &str) -> bool {
    let (quote, passage) = (fold(quote), fold(passage));
    quote.letters == passage.letters && fit(&passage.units, &quote.units).is_some()
}

fn quote_presence(text: &str, quote: &str) -> QuotePresence {
    let quote = fold(quote);
    if quote.units.is_empty() {
        return QuotePresence::Missing;
    }
    let folded = fold(text);

    let (mut exact, mut loose) = (Vec::new(), Vec::new());
    let mut from = 0;
    while let Some(found) = folded.letters[from..].find(&quote.letters) {
        let at = from + found;
        let start = folded.units.partition_point(|unit| unit.at < at);
        if let Some(window) = folded.units.get(start..start + quote.units.len()) {
            match fit(window, &quote.units) {
                Some(Fit::Exact) => exact.push(window),
                Some(Fit::Loose) => loose.push(window),
                None => {}
            }
        }
        from = at
            + folded.letters[at..]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
    }

    // A loose match only counts when there is no exact one, so a quote of "nowhere"
    // finds the document's "nowhere" rather than its "now here".
    let matches = if exact.is_empty() { loose } else { exact };
    match matches.as_slice() {
        [] => QuotePresence::Missing,
        [window] => passage_at(text, window),
        many => QuotePresence::Repeated(many.len()),
    }
}

fn passage_at(text: &str, window: &[Unit]) -> QuotePresence {
    let (Some(first), Some(last)) = (window.first(), window.last()) else {
        return QuotePresence::Missing;
    };
    let start = first.origin;
    let end = last.origin + text[last.origin..].chars().next().map_or(0, char::len_utf8);
    let before = &text[..start];
    let prefix_from = before
        .char_indices()
        .rev()
        .nth(CONTEXT_CHARS - 1)
        .map_or(0, |(at, _)| at);
    QuotePresence::Unique {
        text: text[start..end].to_owned(),
        prefix: before[prefix_from..].to_owned(),
        suffix: text[end..].chars().take(CONTEXT_CHARS).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNERS: &str =
        "Each value has one owner . It\u{2019}s dropped \u{2014} once.\nEach value moves.";
    const PLACES: &str = "It was nowhere; now here it is.";
    /// Stored text of `a foo<b>bar</b> b`, with the space the conversion puts between nodes.
    const MARKUP: &str = "a foo bar b";

    fn found(text: &str, quote: &str) -> String {
        match quote_presence(text, quote) {
            QuotePresence::Unique { text, .. } => text,
            QuotePresence::Repeated(count) => format!("{count} times"),
            QuotePresence::Missing => "missing".into(),
        }
    }

    #[test]
    fn a_quote_is_found_by_its_words_whatever_its_spacing() {
        for (text, quote, expected) in [
            (OWNERS, "one owner.", "one owner ."),
            (OWNERS, "one  owner", "one owner"),
            (
                OWNERS,
                "It's dropped - once.",
                "It\u{2019}s dropped \u{2014} once.",
            ),
            (
                OWNERS,
                "owner. It\u{2019}s\n dropped",
                "owner . It\u{2019}s dropped",
            ),
            (OWNERS, "Each value", "2 times"),
            (OWNERS, "Eachvalue", "2 times"),
            (OWNERS, "two owners", "missing"),
            (OWNERS, "  ", "missing"),
            (PLACES, "now here", "now here"),
            (PLACES, "nowhere", "nowhere"),
            (PLACES, "nowhere;now", "nowhere; now"),
            ("go nowhere", "now here", "missing"),
            ("go now here", "nowhere", "now here"),
            (MARKUP, "foobar", "foo bar"),
            (MARKUP, "foo bar", "foo bar"),
            (MARKUP, "a foo", "a foo"),
            (MARKUP, "afoo", "a foo"),
            ("caf\u{e9} au lait", "caf\u{e9}au", "caf\u{e9} au"),
            ("aaa", "aa", "2 times"),
        ] {
            assert_eq!(found(text, quote), expected, "{quote:?} in {text:?}");
        }
    }

    #[test]
    fn spellings_of_one_passage_compare_alike_and_other_words_do_not() {
        for (quote, passage, reads_as) in [
            ("one owner.", "one owner .", true),
            ("It's\n now", "It\u{2019}s now", true),
            ("foobar", "foo bar", true),
            ("nowhere", "now here", true),
            ("now here", "nowhere", false),
            ("now here", "now there", false),
        ] {
            assert_eq!(quote_reads_as(quote, passage), reads_as, "{quote:?}");
            let alike = comparable(quote) == comparable(passage);
            assert_eq!(
                alike,
                reads_as && quote_reads_as(passage, quote),
                "{quote:?}"
            );
        }
    }

    #[test]
    fn a_unique_quote_comes_with_the_text_around_it() {
        assert_eq!(
            quote_presence(OWNERS, "one owner."),
            QuotePresence::Unique {
                text: "one owner .".into(),
                prefix: "Each value has ".into(),
                suffix: " It\u{2019}s dropped \u{2014} once.\nEach value".into(),
            }
        );
        assert_eq!(
            quote_presence("caf\u{e9} au lait", "au"),
            QuotePresence::Unique {
                text: "au".into(),
                prefix: "caf\u{e9} ".into(),
                suffix: " lait".into(),
            }
        );
        assert_eq!(
            quote_presence("only this", "only this"),
            QuotePresence::Unique {
                text: "only this".into(),
                prefix: String::new(),
                suffix: String::new(),
            }
        );
    }
}
