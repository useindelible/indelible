use std::sync::Arc;

use futures::future::BoxFuture;
use ind_domain::{DocumentId, DomainError, UserId};

use crate::AppError;
use crate::ports::{DocumentContent, DocumentContentFormat, DocumentContentOperations};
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

    pub async fn get_content(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> Result<Option<DocumentContent>, AppError> {
        // The content provider looks documents up without a user scope, so ownership is
        // settled here before anything is loaded.
        self.documents
            .find_by_id(user_id, document_id)
            .await?
            .ok_or_else(|| {
                AppError::Domain(DomainError::NotFound {
                    entity: "document",
                    id: document_id.to_string(),
                })
            })?;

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
}
