use ind_application::repos::document::DocumentMetadataEdit;
use ind_application::{AppError, LibraryFlag};
use ind_domain::{DomainError, EventOrigin, UserId};
use ind_mcp_types::{BulkResult, DocumentEdit, EditDocumentsInput};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::check_bulk_size;
use crate::access::{Origin, WriteAccess};
use crate::errors::{ToolError, item_result};
use crate::server::McpServer;

const READ_PERCENT: i32 = 100;

impl McpServer {
    /// Every change is set-style, so an edit that fails part-way is safe to send again.
    async fn edit_document(
        &self,
        user_id: UserId,
        origin: &EventOrigin,
        edit: DocumentEdit,
    ) -> Result<(), AppError> {
        let DocumentEdit {
            document,
            title,
            author,
            favorite,
            shortlisted,
            read,
        } = edit;
        let metadata = DocumentMetadataEdit {
            title,
            author: author.map(Some),
        };
        let changes_metadata = metadata != DocumentMetadataEdit::default();
        if !changes_metadata && favorite.is_none() && shortlisted.is_none() && read.is_none() {
            return Err(AppError::Domain(DomainError::Validation {
                field: "document".into(),
                message: "give at least one field to change".into(),
            }));
        }

        let saved = self.bulk_item(user_id, &document).await?;
        let (document_id, entry_id) = (saved.document.id, saved.entry.id);
        if changes_metadata {
            self.ports
                .reader
                .edit_metadata(user_id, document_id, metadata)
                .await?;
        }
        for (flag, value) in [
            (LibraryFlag::Favorite, favorite),
            (LibraryFlag::Shortlisted, shortlisted),
        ] {
            if let Some(value) = value {
                self.ports
                    .library
                    .set_flag(user_id, entry_id, flag, value)
                    .await?;
            }
        }
        match read {
            Some(true) => {
                self.ports
                    .reader
                    .update_progress(user_id, document_id, READ_PERCENT, None, origin.clone())
                    .await?;
            }
            Some(false) => self.ports.reader.mark_unread(user_id, document_id).await?,
            None => {}
        }
        Ok(())
    }
}

#[tool_router(router = edit_tools, vis = "pub(crate)")]
impl McpServer {
    #[tool(
        description = "Change saved documents: title, author, favorite, shortlisted and read state. Each document is edited on its own and reported in results, so some can succeed while others fail; repeating the call is safe. An edited title or author is kept even when the document is reprocessed. Use move_documents to change location.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true
        )
    )]
    async fn edit_documents(
        &self,
        WriteAccess(user_id): WriteAccess,
        Origin(origin): Origin,
        Parameters(input): Parameters<EditDocumentsInput>,
    ) -> Result<Json<BulkResult>, ToolError> {
        check_bulk_size(input.documents.len())?;

        let mut results = Vec::with_capacity(input.documents.len());
        for edit in input.documents {
            let id = edit.document.clone();
            let outcome = self.edit_document(user_id, &origin, edit).await;
            results.push(item_result(id, outcome));
        }
        Ok(Json(BulkResult::new(results)))
    }
}
