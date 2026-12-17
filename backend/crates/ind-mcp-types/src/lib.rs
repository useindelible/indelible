//! Wire types of the Indelible MCP tools: what a client sends and what it gets
//! back. The server and the `ind` command line both build on these, so a field
//! renamed here is renamed for both at once.

mod bulk;
mod documents;
mod exports;
mod highlights;
mod tags;

pub use bulk::{BulkResult, ItemResult, ItemStatus, MAX_BULK_ITEMS};
pub use documents::{
    ContentFormat, DocumentContent, DocumentEdit, DocumentKind, DocumentSummary,
    EditDocumentsInput, GetDocumentInput, GetDocumentOutput, ListDocumentsInput,
    ListDocumentsOutput, Location, MoveDocumentsInput, SaveDocumentInput, SaveDocumentOutput,
    SearchDocumentsInput, SearchDocumentsOutput, SearchMode, SearchResult, SearchSection,
};
pub use exports::{
    ExportDocumentsInput, ExportDocumentsOutput, ExportState, ExportStatus, GetExportStatusInput,
};
pub use highlights::{
    CreateHighlightOutput, CreateHighlightsInput, CreateHighlightsOutput, CreatedHighlight,
    DeleteHighlightInput, DeleteHighlightOutput, GetDocumentHighlightsInput,
    GetDocumentHighlightsOutput, HighlightColor, HighlightDraft, HighlightSummary,
    ListHighlightsInput, ListHighlightsOutput, SearchHighlightsInput, SetHighlightNoteInput,
    SetHighlightNoteOutput, UpdateHighlightInput, UpdateHighlightOutput,
};
pub use tags::{
    DocumentTagsInput, DocumentTagsOutput, HighlightTagsInput, HighlightTagsOutput, ListTagsInput,
    ListTagsOutput, TagSummary,
};

/// Tool names as they appear on the wire.
pub mod tool {
    pub const ADD_TAGS_TO_DOCUMENT: &str = "add_tags_to_document";
    pub const ADD_TAGS_TO_HIGHLIGHT: &str = "add_tags_to_highlight";
    pub const CREATE_HIGHLIGHT: &str = "create_highlight";
    pub const CREATE_HIGHLIGHTS: &str = "create_highlights";
    pub const DELETE_HIGHLIGHT: &str = "delete_highlight";
    pub const EDIT_DOCUMENTS: &str = "edit_documents";
    pub const EXPORT_DOCUMENTS: &str = "export_documents";
    pub const GET_DOCUMENT: &str = "get_document";
    pub const GET_DOCUMENT_HIGHLIGHTS: &str = "get_document_highlights";
    pub const GET_EXPORT_STATUS: &str = "get_export_status";
    pub const LIST_DOCUMENTS: &str = "list_documents";
    pub const LIST_HIGHLIGHTS: &str = "list_highlights";
    pub const LIST_TAGS: &str = "list_tags";
    pub const MOVE_DOCUMENTS: &str = "move_documents";
    pub const REMOVE_TAGS_FROM_DOCUMENT: &str = "remove_tags_from_document";
    pub const REMOVE_TAGS_FROM_HIGHLIGHT: &str = "remove_tags_from_highlight";
    pub const SAVE_DOCUMENT: &str = "save_document";
    pub const SEARCH_DOCUMENTS: &str = "search_documents";
    pub const SEARCH_HIGHLIGHTS: &str = "search_highlights";
    pub const SET_HIGHLIGHT_NOTE: &str = "set_highlight_note";
    pub const UPDATE_HIGHLIGHT: &str = "update_highlight";

    /// Tools a key with `library:read` can run.
    pub const READ: &[&str] = &[
        EXPORT_DOCUMENTS,
        GET_DOCUMENT,
        GET_DOCUMENT_HIGHLIGHTS,
        GET_EXPORT_STATUS,
        LIST_DOCUMENTS,
        LIST_HIGHLIGHTS,
        LIST_TAGS,
        SEARCH_DOCUMENTS,
        SEARCH_HIGHLIGHTS,
    ];

    /// Tools a key with `library:write` can run.
    pub const WRITE: &[&str] = &[
        ADD_TAGS_TO_DOCUMENT,
        ADD_TAGS_TO_HIGHLIGHT,
        CREATE_HIGHLIGHT,
        CREATE_HIGHLIGHTS,
        DELETE_HIGHLIGHT,
        EDIT_DOCUMENTS,
        MOVE_DOCUMENTS,
        REMOVE_TAGS_FROM_DOCUMENT,
        REMOVE_TAGS_FROM_HIGHLIGHT,
        SAVE_DOCUMENT,
        SET_HIGHLIGHT_NOTE,
        UPDATE_HIGHLIGHT,
    ];
}
