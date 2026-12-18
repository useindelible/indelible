use std::sync::Arc;

use futures::future::BoxFuture;
use ind_domain::{Document, DocumentId, DomainError, UserId};

use crate::AppError;
use crate::passages::{PassageQuery, QuoteSearch};
use crate::ports::{DocumentContent, DocumentContentFormat, DocumentContentOperations};
use crate::repos::document::DocumentRepository;
use crate::repos::prepared_content::{PassageFinder, PreparedContentProvider};

pub struct DocumentContentService {
    documents: Arc<dyn DocumentRepository>,
    content: Arc<dyn PreparedContentProvider>,
    passages: Arc<dyn PassageFinder>,
}

impl DocumentContentService {
    pub fn new(
        documents: Arc<dyn DocumentRepository>,
        content: Arc<dyn PreparedContentProvider>,
        passages: Arc<dyn PassageFinder>,
    ) -> Self {
        Self {
            documents,
            content,
            passages,
        }
    }

    /// The content provider looks documents up without a user scope, so ownership is
    /// settled here before anything is loaded.
    async fn require_owned(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> Result<Document, AppError> {
        self.documents
            .find_by_id(user_id, document_id)
            .await?
            .ok_or_else(|| {
                AppError::Domain(DomainError::NotFound {
                    entity: "document",
                    id: document_id.to_string(),
                })
            })
    }

    pub async fn find_quotes(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        quotes: Vec<String>,
    ) -> Result<QuoteSearch, AppError> {
        let document = self.require_owned(user_id, document_id).await?;
        let queries = quotes
            .into_iter()
            .map(|quote| PassageQuery {
                quote,
                context: None,
                placed: None,
            })
            .collect();
        self.passages
            .find_passages(document_id, document.document_type, queries)
            .await
    }

    pub async fn get_content(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> Result<Option<DocumentContent>, AppError> {
        self.require_owned(user_id, document_id).await?;
        load_document_content(self.content.as_ref(), document_id).await
    }
}

/// The document's text as a reader or an export should see it: Markdown where the document
/// has rendered HTML, and the stored plain text otherwise, which is all a PDF or an EPUB has
/// to offer. Never checks ownership; callers that serve a user settle that first.
pub async fn load_document_content(
    content: &dyn PreparedContentProvider,
    document_id: DocumentId,
) -> Result<Option<DocumentContent>, AppError> {
    if let Some(text) = content.load_markdown_for_document(document_id).await? {
        return Ok(Some(DocumentContent {
            format: DocumentContentFormat::Markdown,
            text,
        }));
    }
    let text = content.load_stored_text_for_document(document_id).await?;
    Ok(text.map(|text| DocumentContent {
        format: DocumentContentFormat::PlainText,
        text,
    }))
}

impl DocumentContentOperations for DocumentContentService {
    fn get_content(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> BoxFuture<'_, Result<Option<DocumentContent>, AppError>> {
        Box::pin(self.get_content(user_id, document_id))
    }

    fn find_quotes(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        quotes: Vec<String>,
    ) -> BoxFuture<'_, Result<QuoteSearch, AppError>> {
        Box::pin(self.find_quotes(user_id, document_id, quotes))
    }
}
