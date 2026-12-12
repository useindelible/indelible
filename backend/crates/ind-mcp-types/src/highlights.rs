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
    /// Title of that document. Present in library-wide listings; left out
    /// where the result names the document once.
    pub document_title: Option<String>,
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

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SetHighlightNoteInput {
    /// Highlight id (`hlt_...`).
    pub highlight: String,
    /// The note to keep on the highlight, replacing any existing one. Omit or
    /// leave blank to remove the note.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SetHighlightNoteOutput {
    pub highlight_id: String,
    /// The note now on the highlight; absent when it was removed.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DeleteHighlightInput {
    /// Highlight id (`hlt_...`).
    pub highlight: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DeleteHighlightOutput {
    pub highlight_id: String,
    /// False when the caller has no such highlight, so there was nothing to
    /// delete.
    pub deleted: bool,
}

/// Every filter that is given must match. Omit them all for every highlight.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ListHighlightsInput {
    /// Only highlights on this document: a document id (`doc_...`) or library
    /// id (`lib_...`).
    pub document: Option<String>,
    /// Only highlights carrying this tag.
    pub tag: Option<String>,
    /// Only highlights changed at or after this time, RFC 3339.
    pub updated_since: Option<String>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<String>,
    /// Highlights per page, 1 to 100. Defaults to 50.
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SearchHighlightsInput {
    /// Words or a quoted phrase to find in highlighted text and notes. Words
    /// are matched exactly, without stemming.
    pub query: String,
    /// `next_cursor` from the previous page.
    pub cursor: Option<String>,
    /// Highlights per page, 1 to 100. Defaults to 20.
    pub limit: Option<u32>,
}

/// One page of highlights, newest first.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ListHighlightsOutput {
    pub highlights: Vec<HighlightSummary>,
    /// Present when more highlights follow.
    pub next_cursor: Option<String>,
}
