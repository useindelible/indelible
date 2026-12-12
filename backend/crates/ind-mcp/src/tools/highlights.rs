use ind_application::HighlightWithNote;
use ind_mcp_types::{GetDocumentHighlightsInput, GetDocumentHighlightsOutput, HighlightSummary};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use crate::access::ReadAccess;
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
        text: highlight.text_content,
        note: note.map(|note| note.body),
        color: highlight.color,
        tags: tags.into_iter().map(|tag| tag.name).collect(),
        created_at: highlight.created_at.to_rfc3339(),
        updated_at: highlight.updated_at.to_rfc3339(),
    }
}

#[tool_router(router = highlight_tools, vis = "pub(crate)")]
impl McpServer {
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
