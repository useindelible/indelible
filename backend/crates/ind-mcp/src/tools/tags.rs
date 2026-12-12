use ind_mcp_types::{ListTagsInput, ListTagsOutput, TagSummary};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::page_size;
use crate::access::ReadAccess;
use crate::errors::ToolError;
use crate::server::McpServer;

#[tool_router(router = tag_tools, vis = "pub(crate)")]
impl McpServer {
    #[tool(
        description = "List the tags in the library, with how many saved documents and highlights carry each.",
        annotations(read_only_hint = true)
    )]
    async fn list_tags(
        &self,
        ReadAccess(user_id): ReadAccess,
        Parameters(input): Parameters<ListTagsInput>,
    ) -> Result<Json<ListTagsOutput>, ToolError> {
        let limit = page_size(input.limit, 100, 200);
        let page = self
            .ports
            .tags
            .list_tags(user_id, input.cursor, Some(limit), None)
            .await?;

        Ok(Json(ListTagsOutput {
            tags: page
                .items
                .into_iter()
                .map(|item| TagSummary {
                    id: item.tag.id.to_string(),
                    name: item.tag.name,
                    document_count: item.item_count,
                    highlight_count: item.highlight_count,
                })
                .collect(),
            next_cursor: page.next_cursor.map(|cursor| cursor.0),
        }))
    }
}
