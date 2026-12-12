use chrono::{DateTime, Utc};
use ind_application::{HighlightFilter, LibraryHighlightItem};
use ind_domain::UserId;
use ind_mcp_types::{
    HighlightSummary, ListHighlightsInput, ListHighlightsOutput, SearchHighlightsInput,
};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::highlights::summary;
use super::page_size;
use crate::access::ReadAccess;
use crate::errors::ToolError;
use crate::server::McpServer;

fn library_summary(item: LibraryHighlightItem) -> HighlightSummary {
    HighlightSummary {
        document_title: Some(item.document_title),
        ..summary(item.highlight)
    }
}

fn timestamp(field: &str, value: &str) -> Result<DateTime<Utc>, ToolError> {
    value.trim().parse().map_err(|_| {
        ToolError::new(format!(
            "{field} must be an RFC 3339 time such as 2026-01-31T09:00:00Z"
        ))
    })
}

impl McpServer {
    async fn highlights_page(
        &self,
        user_id: UserId,
        filter: HighlightFilter,
        cursor: Option<String>,
        limit: u32,
    ) -> Result<Json<ListHighlightsOutput>, ToolError> {
        let page = self
            .ports
            .highlights
            .list_library_highlights(user_id, filter, cursor, limit)
            .await?;
        Ok(Json(ListHighlightsOutput {
            highlights: page.items.into_iter().map(library_summary).collect(),
            next_cursor: page.next_cursor.map(|cursor| cursor.0),
        }))
    }
}

#[tool_router(router = highlight_list_tools, vis = "pub(crate)")]
impl McpServer {
    #[tool(
        description = "List highlights across the whole library, newest first, with their notes, tags and the document each was made on. Narrow the list by document, tag or time of last change; page with next_cursor.",
        annotations(read_only_hint = true)
    )]
    async fn list_highlights(
        &self,
        ReadAccess(user_id): ReadAccess,
        Parameters(input): Parameters<ListHighlightsInput>,
    ) -> Result<Json<ListHighlightsOutput>, ToolError> {
        let document_id = match input.document.as_deref() {
            Some(document) => Some(self.saved_document(user_id, document).await?.document.id),
            None => None,
        };
        let filter = HighlightFilter {
            query: None,
            document_id,
            tag: input.tag.map(|tag| tag.trim().to_owned()),
            updated_since: input
                .updated_since
                .as_deref()
                .map(|since| timestamp("updated_since", since))
                .transpose()?,
        };
        self.highlights_page(
            user_id,
            filter,
            input.cursor,
            page_size(input.limit, 50, 100),
        )
        .await
    }

    #[tool(
        description = "Search highlighted passages and their notes by keyword across the whole library. Words are matched exactly, without stemming; put a phrase in quotes. Newest matches first; page with next_cursor.",
        annotations(read_only_hint = true)
    )]
    async fn search_highlights(
        &self,
        ReadAccess(user_id): ReadAccess,
        Parameters(input): Parameters<SearchHighlightsInput>,
    ) -> Result<Json<ListHighlightsOutput>, ToolError> {
        let filter = HighlightFilter {
            query: Some(input.query),
            ..HighlightFilter::default()
        };
        self.highlights_page(
            user_id,
            filter,
            input.cursor,
            page_size(input.limit, 20, 100),
        )
        .await
    }
}
