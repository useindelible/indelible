//! Wire types of the Indelible MCP tools: what a client sends and what it gets
//! back. The server and the `ind` command line both build on these, so a field
//! renamed here is renamed for both at once.

mod documents;
mod highlights;
mod tags;

pub use documents::{
    DocumentSummary, ListDocumentsInput, ListDocumentsOutput, Location, SearchDocumentsInput,
    SearchDocumentsOutput, SearchMode, SearchResult,
};
pub use highlights::{GetDocumentHighlightsInput, GetDocumentHighlightsOutput, HighlightSummary};
pub use tags::{ListTagsInput, ListTagsOutput, TagSummary};

/// Tool names as they appear on the wire.
pub mod tool {
    pub const GET_DOCUMENT_HIGHLIGHTS: &str = "get_document_highlights";
    pub const LIST_DOCUMENTS: &str = "list_documents";
    pub const LIST_TAGS: &str = "list_tags";
    pub const SEARCH_DOCUMENTS: &str = "search_documents";

    pub const ALL: &[&str] = &[
        GET_DOCUMENT_HIGHLIGHTS,
        LIST_DOCUMENTS,
        LIST_TAGS,
        SEARCH_DOCUMENTS,
    ];
}
