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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HighlightColor {
    Yellow,
    Blue,
    Green,
    Pink,
    Purple,
}

/// A passage to highlight, named by quoting it.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct HighlightDraft {
    /// Document id (`doc_...`) or library id (`lib_...`).
    pub document: String,
    /// The passage, quoted as it reads in the document. It has to occur
    /// exactly once there: quote more of the surrounding text if it repeats.
    pub quote: String,
    /// A note to put on the highlight.
    pub note: Option<String>,
    /// Defaults to yellow.
    pub color: Option<HighlightColor>,
    /// Tags to add to the highlight, at most 20.
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CreateHighlightOutput {
    pub highlight_id: String,
    /// Document id (`doc_...`) the highlight was made on.
    pub document_id: String,
    /// False when the document already had a highlight of this passage; the
    /// note and tags given are applied to it all the same.
    pub created: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CreateHighlightsInput {
    /// The passages to highlight, at most 50. They may be on different
    /// documents.
    pub highlights: Vec<HighlightDraft>,
}

/// What happened to one passage of a `create_highlights` call.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CreatedHighlight {
    /// Position of the passage in the request, counted from 0.
    pub index: usize,
    pub status: crate::ItemStatus,
    /// Why the passage was not highlighted.
    pub message: Option<String>,
    pub highlight_id: Option<String>,
    /// False when the document already had a highlight of this passage.
    pub created: Option<bool>,
}

/// Passages are highlighted one by one, so some can succeed while others
/// fail; repeating the call is safe.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CreateHighlightsOutput {
    /// One entry per passage, in the order given.
    pub results: Vec<CreatedHighlight>,
    pub succeeded: usize,
    pub failed: usize,
}

/// Fields left out are untouched. The highlighted passage itself cannot be
/// changed: delete the highlight and make a new one.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct UpdateHighlightInput {
    /// Highlight id (`hlt_...`).
    pub highlight: String,
    /// The note to keep on the highlight. An empty string removes the note.
    pub note: Option<String>,
    pub color: Option<HighlightColor>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct UpdateHighlightOutput {
    pub highlight_id: String,
    /// The note this call left on the highlight; absent when the note was
    /// removed or not part of the call.
    pub note: Option<String>,
    /// The color this call set; absent when color was not part of the call.
    pub color: Option<HighlightColor>,
}
