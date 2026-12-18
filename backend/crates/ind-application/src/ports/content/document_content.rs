use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentContentFormat {
    Markdown,
    PlainText,
}

#[derive(Debug, Clone)]
pub struct DocumentContent {
    pub format: DocumentContentFormat,
    pub text: String,
}

/// Whether a quoted passage can be pinned to one place in a document's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuotePresence {
    /// The passage occurs once. `prefix` and `suffix` are the text just before and after
    /// it, which is what lets a reader find the same place again.
    Unique {
        prefix: String,
        suffix: String,
    },
    Missing,
    /// The passage occurs this many times, so the quote alone does not say which one is meant.
    Repeated(usize),
}

/// The readable content of a document as text a person or a model can read, as opposed to
/// the reader view, which hands out the stored assets.
pub trait DocumentContentOperations: Send + Sync {
    /// `None` while the document has no readable content yet. Fails with not-found when the
    /// user has no such document.
    fn get_content(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> BoxFuture<'_, Result<Option<DocumentContent>, AppError>>;

    /// Looks `quote` up in the document's readable text, ignoring differences in spacing
    /// and in typographic quotes and dashes. `None` while the document has no readable
    /// text yet.
    fn find_quote(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        quote: String,
    ) -> BoxFuture<'_, Result<Option<QuotePresence>, AppError>>;
}
