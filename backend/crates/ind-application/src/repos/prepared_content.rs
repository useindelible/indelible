use async_trait::async_trait;

use crate::AppError;
use ind_domain::{DocumentId, PreparedItemContent};

#[async_trait]
pub trait PreparedContentProvider: Send + Sync {
    /// The document's content split into the sections and chunks that search and Mila index.
    /// Preparing it may extract text from the document's files and store the result, so it
    /// belongs on background paths, not on reads.
    async fn load_for_document(
        &self,
        document_id: DocumentId,
    ) -> Result<Option<PreparedItemContent>, AppError>;

    /// The plain text already stored for the document: its rendered HTML as text, or else
    /// its extracted text when extraction completed or recovered part of it. Never extracts
    /// and never writes, so a document whose extraction failed or has not run has `None`.
    async fn load_stored_text_for_document(
        &self,
        document_id: DocumentId,
    ) -> Result<Option<String>, AppError>;

    /// The document's rendered HTML as Markdown. `None` when the document has no rendered
    /// HTML, which is the case for PDFs and EPUBs: callers that want their text use
    /// `load_stored_text_for_document`.
    async fn load_markdown_for_document(
        &self,
        document_id: DocumentId,
    ) -> Result<Option<String>, AppError>;
}
