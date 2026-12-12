use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ListTagsInput {
    /// `next_cursor` from the previous page.
    pub cursor: Option<String>,
    /// Tags per page, 1 to 200. Defaults to 100.
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TagSummary {
    pub id: String,
    pub name: String,
    /// Saved documents carrying this tag.
    pub document_count: i64,
    /// Highlights carrying this tag.
    pub highlight_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ListTagsOutput {
    pub tags: Vec<TagSummary>,
    /// Present when more tags follow.
    pub next_cursor: Option<String>,
}
