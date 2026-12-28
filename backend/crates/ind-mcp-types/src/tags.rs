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

/// Input of both `add_tags_to_document` and `remove_tags_from_document`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DocumentTagsInput {
    /// Document id (`doc_...`) or library id (`lib_...`).
    pub document: String,
    /// Tag names, 1 to 20. Case and surrounding spaces are ignored.
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DocumentTagsOutput {
    /// Document id (`doc_...`).
    pub document_id: String,
    /// The caller's library entry for the document (`lib_...`).
    pub library_id: String,
    /// Every tag now on the document.
    pub tags: Vec<String>,
}

/// Input of both `add_tags_to_highlight` and `remove_tags_from_highlight`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct HighlightTagsInput {
    /// Highlight id (`hlt_...`).
    pub highlight: String,
    /// Tag names, 1 to 20. Case and surrounding spaces are ignored.
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct HighlightTagsOutput {
    pub highlight_id: String,
    /// Every tag now on the highlight.
    pub tags: Vec<String>,
}
