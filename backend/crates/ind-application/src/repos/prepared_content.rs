use async_trait::async_trait;

use crate::AppError;
use ind_domain::{DocumentId, PreparedItemContent};

#[async_trait]
pub trait PreparedContentProvider: Send + Sync {
    /// The document's content split into the sections and chunks that search and Mila index.
    async fn load_for_document(
        &self,
        document_id: DocumentId,
    ) -> Result<Option<PreparedItemContent>, AppError>;

    /// Plain readable text for a document. The search indexer falls back to it for
    /// feed-prepared documents whose `load_for_document` resolves to nothing but whose
    /// rendered HTML exists. The default returns `None`; adapters with document-addressable
    /// assets override it.
    async fn load_readable_text_for_document(
        &self,
        document_id: DocumentId,
    ) -> Result<Option<String>, AppError> {
        let _ = document_id;
        Ok(None)
    }

    /// The document's rendered HTML as Markdown. `None` when the document has no rendered
    /// HTML, which is the case for PDFs and EPUBs: callers that want their text use
    /// `load_readable_text_for_document`.
    async fn load_markdown_for_document(
        &self,
        document_id: DocumentId,
    ) -> Result<Option<String>, AppError>;
}
