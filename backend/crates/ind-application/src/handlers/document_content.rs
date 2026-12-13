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
            .load_readable_text_for_document(document_id)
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
            .load_readable_text_for_document(document_id)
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

fn folded(ch: char) -> Option<char> {
    match ch {
        ch if ch.is_whitespace() => None,
        '\u{2018}' | '\u{2019}' => Some('\''),
        '\u{201c}' | '\u{201d}' => Some('"'),
        '\u{2013}' | '\u{2014}' => Some('-'),
        other => Some(other),
    }
}

/// Text as it is compared: without whitespace, and with typographic quotes and dashes
/// folded to their plain forms. A quote copied out of a rendered page differs from the
/// stored text in exactly those ways, at line breaks, between paragraphs and around
/// inline markup.
pub fn comparable(text: &str) -> String {
    text.chars().filter_map(folded).collect()
}

fn quote_presence(text: &str, quote: &str) -> QuotePresence {
    let quote = comparable(quote);
    if quote.is_empty() {
        return QuotePresence::Missing;
    }
    // Each compared character remembers where it sits in the original text, so a match
    // can be turned back into the words around it.
    let (haystack, origins): (String, Vec<usize>) = text
        .char_indices()
        .filter_map(|(at, ch)| folded(ch).map(|ch| (ch, at)))
        .unzip();

    let mut matches = haystack.match_indices(&quote);
    let Some((first, _)) = matches.next() else {
        return QuotePresence::Missing;
    };
    let others = matches.count();
    if others > 0 {
        return QuotePresence::Repeated(others + 1);
    }

    let start = haystack[..first].chars().count();
    let last = start + quote.chars().count() - 1;
    let before = &text[..origins[start]];
    let after_at = origins[last]
        + text[origins[last]..]
            .chars()
            .next()
            .map_or(0, char::len_utf8);
    let prefix_from = before
        .char_indices()
        .rev()
        .nth(CONTEXT_CHARS - 1)
        .map_or(0, |(at, _)| at);
    QuotePresence::Unique {
        text: text[origins[start]..after_at].to_owned(),
        prefix: before[prefix_from..].to_owned(),
        suffix: text[after_at..].chars().take(CONTEXT_CHARS).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str =
        "Each value has one owner . It\u{2019}s dropped \u{2014} once.\nEach value moves.";

    #[test]
    fn a_quote_is_found_despite_spacing_and_typographic_differences() {
        for quote in [
            "one owner.",
            "It's dropped - once.",
            "owner. It\u{2019}s\n dropped",
        ] {
            assert!(
                matches!(quote_presence(TEXT, quote), QuotePresence::Unique { .. }),
                "{quote}"
            );
        }
        for (quote, expected) in [
            ("Each value", QuotePresence::Repeated(2)),
            ("two owners", QuotePresence::Missing),
            ("  ", QuotePresence::Missing),
        ] {
            assert_eq!(quote_presence(TEXT, quote), expected, "{quote}");
        }
    }

    #[test]
    fn a_unique_quote_comes_with_the_text_around_it() {
        assert_eq!(
            quote_presence(TEXT, "one owner."),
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
