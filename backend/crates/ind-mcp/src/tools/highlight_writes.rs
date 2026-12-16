use ind_mcp_types::{
    CreateHighlightOutput, CreateHighlightsInput, CreateHighlightsOutput, CreatedHighlight,
    HighlightColor, HighlightDraft, ItemStatus, UpdateHighlightInput, UpdateHighlightOutput,
};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::check_bulk_size;
use super::highlights::highlight_id;
use crate::access::WriteAccess;
use crate::errors::{ToolError, item_result};
use crate::server::McpServer;

pub(super) fn color_name(color: HighlightColor) -> &'static str {
    match color {
        HighlightColor::Yellow => "yellow",
        HighlightColor::Blue => "blue",
        HighlightColor::Green => "green",
        HighlightColor::Pink => "pink",
        HighlightColor::Purple => "purple",
    }
}

#[tool_router(router = highlight_write_tools, vis = "pub(crate)")]
impl McpServer {
    #[tool(
        description = "Highlight a passage of a saved document by quoting it, optionally with a note and tags. The quote must occur exactly once in the document and lie within one chapter of a book or one page of a PDF. The highlight is placed where the passage is in the reader, so it shows there like one made by hand. Highlighting a passage that is already highlighted returns that highlight with created false; its note is kept as it is, and any tags are added.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    async fn create_highlight(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(draft): Parameters<HighlightDraft>,
    ) -> Result<Json<CreateHighlightOutput>, ToolError> {
        let highlighted = self
            .highlight_quotes(user_id, vec![draft])
            .await
            .into_iter()
            .next()
            .ok_or_else(|| ToolError::new("nothing to highlight"))??;
        Ok(Json(CreateHighlightOutput {
            highlight_id: highlighted.highlight_id.to_string(),
            document_id: highlighted.document_id.to_string(),
            created: highlighted.created,
        }))
    }

    #[tool(
        description = "Highlight several passages in one call, on one or more saved documents. Each passage is handled on its own and reported in results, so some can succeed while others fail; repeating the call is safe. Each document is read once for all its passages. A passage that is already highlighted keeps its note.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    async fn create_highlights(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<CreateHighlightsInput>,
    ) -> Result<Json<CreateHighlightsOutput>, ToolError> {
        check_bulk_size(input.highlights.len())?;

        let outcomes = self.highlight_quotes(user_id, input.highlights).await;
        let mut results = Vec::with_capacity(outcomes.len());
        for (index, outcome) in outcomes.into_iter().enumerate() {
            let (highlight_id, created) = match &outcome {
                Ok(highlighted) => (
                    Some(highlighted.highlight_id.to_string()),
                    Some(highlighted.created),
                ),
                Err(_) => (None, None),
            };
            let reported = item_result(index.to_string(), outcome.map(|_| ()));
            results.push(CreatedHighlight {
                index,
                status: reported.status,
                message: reported.message,
                highlight_id,
                created,
            });
        }
        let succeeded = results
            .iter()
            .filter(|result| result.status == ItemStatus::Ok)
            .count();
        Ok(Json(CreateHighlightsOutput {
            failed: results.len() - succeeded,
            succeeded,
            results,
        }))
    }

    #[tool(
        description = "Change a highlight's note, color or both. An empty note removes the note. The highlighted passage itself cannot be changed.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true
        )
    )]
    async fn update_highlight(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<UpdateHighlightInput>,
    ) -> Result<Json<UpdateHighlightOutput>, ToolError> {
        let id = highlight_id(&input.highlight)?;
        if input.note.is_none() && input.color.is_none() {
            return Err(ToolError::new("give a note or a color to change"));
        }

        if let Some(color) = input.color {
            self.ports
                .highlights
                .update_highlight_color(user_id, id, color_name(color).to_owned())
                .await?;
        }
        let note = match input.note {
            Some(note) if note.trim().is_empty() => {
                self.ports.highlights.delete_note(user_id, id).await?;
                None
            }
            Some(note) => Some(
                self.ports
                    .highlights
                    .upsert_note(user_id, id, note)
                    .await?
                    .body,
            ),
            None => None,
        };

        Ok(Json(UpdateHighlightOutput {
            highlight_id: id.to_string(),
            note,
            color: input.color,
        }))
    }
}
