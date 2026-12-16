use super::*;
use crate::passages::QuoteSearch;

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

    /// Places each quote where the document's reader shows it, reading the document once
    /// for all of them. Fails with not-found when the user has no such document.
    fn find_quotes(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        quotes: Vec<String>,
    ) -> BoxFuture<'_, Result<QuoteSearch, AppError>>;
}
