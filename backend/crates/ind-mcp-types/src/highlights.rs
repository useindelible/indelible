use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GetDocumentHighlightsInput {
    /// Document id (`doc_...`) or library id (`lib_...`).
    pub document: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct HighlightSummary {
    pub id: String,
    /// Document id (`doc_...`) the highlight belongs to.
    pub document_id: String,
    /// The highlighted passage.
    pub text: String,
    /// The reader's note on the passage.
    pub note: Option<String>,
    pub color: String,
    pub tags: Vec<String>,
    /// When it was made, RFC 3339.
    pub created_at: String,
    /// When it or its note last changed, RFC 3339.
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GetDocumentHighlightsOutput {
    /// Document id (`doc_...`).
    pub document_id: String,
    /// The caller's library entry for the document (`lib_...`).
    pub library_id: String,
    pub title: String,
    pub highlights: Vec<HighlightSummary>,
}
