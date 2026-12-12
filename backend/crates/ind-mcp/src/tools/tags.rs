use ind_application::TagChange;
use ind_domain::{Tag, UserId, normalize_tag_names};
use ind_mcp_types::{
    DocumentTagsInput, DocumentTagsOutput, HighlightTagsInput, HighlightTagsOutput, ListTagsInput,
    ListTagsOutput, TagSummary,
};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::highlights::highlight_id;
use super::page_size;
use crate::access::{ReadAccess, WriteAccess};
use crate::errors::ToolError;
use crate::server::McpServer;

fn names(tags: Vec<Tag>) -> Vec<String> {
    tags.into_iter().map(|tag| tag.name).collect()
}

impl McpServer {
    async fn change_document_tags(
        &self,
        user_id: UserId,
        input: DocumentTagsInput,
        change: TagChange,
    ) -> Result<Json<DocumentTagsOutput>, ToolError> {
        let tag_names = requested_tags(input.tags)?;
        let saved = self.saved_document(user_id, &input.document).await?;
        let tags = self
            .ports
            .tags
            .change_library_entry_tags(user_id, saved.entry.id, tag_names, change)
            .await?;

        Ok(Json(DocumentTagsOutput {
            document_id: saved.document.id.to_string(),
            library_id: saved.entry.id.to_string(),
            tags: names(tags),
        }))
    }

    async fn change_highlight_tags(
        &self,
        user_id: UserId,
        input: HighlightTagsInput,
        change: TagChange,
    ) -> Result<Json<HighlightTagsOutput>, ToolError> {
        let tag_names = requested_tags(input.tags)?;
        let id = highlight_id(&input.highlight)?;
        let tags = self
            .ports
            .highlights
            .change_highlight_tags(user_id, id, tag_names, change)
            .await?;

        Ok(Json(HighlightTagsOutput {
            highlight_id: id.to_string(),
            tags: names(tags),
        }))
    }
}

fn requested_tags(tags: Vec<String>) -> Result<Vec<String>, ToolError> {
    let tag_names = normalize_tag_names(tags)?;
    if tag_names.is_empty() {
        return Err(ToolError::new("name at least one tag"));
    }
    Ok(tag_names)
}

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

    #[tool(
        description = "Add tags to a saved document, keeping the tags it already has. Tags that do not exist yet are created. A document holds at most 20 tags.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    async fn add_tags_to_document(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<DocumentTagsInput>,
    ) -> Result<Json<DocumentTagsOutput>, ToolError> {
        self.change_document_tags(user_id, input, TagChange::Add)
            .await
    }

    #[tool(
        description = "Remove tags from a saved document. Tags it does not carry are ignored, and the tags themselves stay in the library.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true
        )
    )]
    async fn remove_tags_from_document(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<DocumentTagsInput>,
    ) -> Result<Json<DocumentTagsOutput>, ToolError> {
        self.change_document_tags(user_id, input, TagChange::Remove)
            .await
    }

    #[tool(
        description = "Add tags to a highlight, keeping the tags it already has. Tags that do not exist yet are created. A highlight holds at most 20 tags.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    async fn add_tags_to_highlight(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<HighlightTagsInput>,
    ) -> Result<Json<HighlightTagsOutput>, ToolError> {
        self.change_highlight_tags(user_id, input, TagChange::Add)
            .await
    }

    #[tool(
        description = "Remove tags from a highlight. Tags it does not carry are ignored, and the tags themselves stay in the library.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true
        )
    )]
    async fn remove_tags_from_highlight(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<HighlightTagsInput>,
    ) -> Result<Json<HighlightTagsOutput>, ToolError> {
        self.change_highlight_tags(user_id, input, TagChange::Remove)
            .await
    }
}
