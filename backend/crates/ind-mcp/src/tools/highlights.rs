use ind_application::{AppError, HighlightWithNote};
use ind_domain::{DomainError, HighlightId};
use ind_mcp_types::{
    DeleteHighlightInput, DeleteHighlightOutput, GetDocumentHighlightsInput,
    GetDocumentHighlightsOutput, HighlightSummary, SetHighlightNoteInput, SetHighlightNoteOutput,
};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use crate::access::{ReadAccess, WriteAccess};
use crate::errors::ToolError;
use crate::server::McpServer;

pub(crate) fn summary(item: HighlightWithNote) -> HighlightSummary {
    let HighlightWithNote {
        highlight,
        note,
        tags,
    } = item;
    HighlightSummary {
        id: highlight.id.to_string(),
        document_id: highlight.document_id.to_string(),
        document_title: None,
        text: highlight.text_content,
        note: note.map(|note| note.body),
        color: highlight.color,
        tags: tags.into_iter().map(|tag| tag.name).collect(),
        created_at: highlight.created_at.to_rfc3339(),
        updated_at: highlight.updated_at.to_rfc3339(),
    }
}

pub(super) fn highlight_id(value: &str) -> Result<HighlightId, ToolError> {
    value
        .parse()
        .map_err(|_| ToolError::new("expected a highlight id (hlt_...)"))
}

#[tool_router(router = highlight_tools, vis = "pub(crate)")]
impl McpServer {
    #[tool(
        description = "Set the note on a highlight, replacing any existing note. Omit the note or leave it blank to remove it.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true
        )
    )]
    async fn set_highlight_note(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<SetHighlightNoteInput>,
    ) -> Result<Json<SetHighlightNoteOutput>, ToolError> {
        let id = highlight_id(&input.highlight)?;
        let body = input.note.unwrap_or_default();
        let note = if body.trim().is_empty() {
            self.ports.highlights.delete_note(user_id, id).await?;
            None
        } else {
            let note = self.ports.highlights.upsert_note(user_id, id, body).await?;
            Some(note.body)
        };

        Ok(Json(SetHighlightNoteOutput {
            highlight_id: id.to_string(),
            note,
        }))
    }

    #[tool(
        description = "Delete a highlight, with its note and tags. The document itself is untouched. This cannot be undone.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true
        )
    )]
    async fn delete_highlight(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<DeleteHighlightInput>,
    ) -> Result<Json<DeleteHighlightOutput>, ToolError> {
        let id = highlight_id(&input.highlight)?;
        // A highlight that is already gone is the outcome the caller asked
        // for, so a repeated delete reports it instead of failing.
        let deleted = match self.ports.highlights.delete_highlight(user_id, id).await {
            Ok(()) => true,
            Err(AppError::Domain(DomainError::NotFound { .. })) => false,
            Err(error) => return Err(error.into()),
        };

        Ok(Json(DeleteHighlightOutput {
            highlight_id: id.to_string(),
            deleted,
        }))
    }

    #[tool(
        description = "Get every highlight on one saved document, oldest first, with its note and tags.",
        annotations(read_only_hint = true)
    )]
    async fn get_document_highlights(
        &self,
        ReadAccess(user_id): ReadAccess,
        Parameters(input): Parameters<GetDocumentHighlightsInput>,
    ) -> Result<Json<GetDocumentHighlightsOutput>, ToolError> {
        let saved = self.saved_document(user_id, &input.document).await?;
        let highlights = self
            .ports
            .reader
            .list_highlights(user_id, saved.document.id)
            .await?;

        Ok(Json(GetDocumentHighlightsOutput {
            document_id: saved.document.id.to_string(),
            library_id: saved.entry.id.to_string(),
            title: saved.document.title,
            highlights: highlights.into_iter().map(summary).collect(),
        }))
    }
}
