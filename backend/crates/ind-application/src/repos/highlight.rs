use std::collections::HashMap;

use chrono::{DateTime, Utc};

use crate::error::AppError;
use crate::repos::event::MutationSideEffects;
use crate::repos::{Cursor, Page};
use ind_domain::{
    DocumentId, Highlight, HighlightId, HighlightLocator, HighlightNote, NewHighlight, Tag, UserId,
};

/// Result of a create keyed on a caller-supplied id. `IdTaken` means the row already existed
/// and no side effects were applied, so a replay never re-emits events or reindex work.
#[derive(Debug)]
pub enum HighlightWrite {
    Inserted(Box<Highlight>),
    IdTaken,
}

/// Narrows a library-wide highlight listing. Every field that is set must match.
#[derive(Debug, Clone, Default)]
pub struct HighlightFilter {
    /// Words to find in the highlighted text or in its note.
    pub query: Option<String>,
    pub document_id: Option<DocumentId>,
    pub tag: Option<String>,
    pub updated_since: Option<DateTime<Utc>>,
}

/// A highlight together with the title of the document it was made on.
#[derive(Debug, Clone)]
pub struct LibraryHighlight {
    pub highlight: Highlight,
    pub document_title: String,
}

#[async_trait::async_trait]
pub trait HighlightRepository: Send + Sync {
    /// Highlights on the documents saved in the library, newest first. Highlights on a
    /// trashed or never-saved document are left out.
    async fn list_library_page(
        &self,
        user_id: UserId,
        filter: &HighlightFilter,
        cursor: Option<Cursor>,
        limit: u32,
    ) -> Result<Page<LibraryHighlight>, AppError>;

    async fn create(
        &self,
        highlight: &NewHighlight,
        effects: MutationSideEffects,
    ) -> Result<Highlight, AppError>;
    /// Create a highlight and commit any `effects` (the `document.highlighted` event plus
    /// document search reindex / embed outbox rows) atomically with the annotation. An id
    /// already present yields `IdTaken` with nothing written, so a retry is safe; callers
    /// resolving `IdTaken` compare against the stored row, which a later mutation such as
    /// `update_color` can move out from under a still-queued retry.
    async fn create_for_document(
        &self,
        highlight: &NewHighlight,
        effects: MutationSideEffects,
    ) -> Result<HighlightWrite, AppError>;
    async fn list_by_document(
        &self,
        document_id: DocumentId,
        user_id: UserId,
    ) -> Result<Vec<Highlight>, AppError>;
    async fn count_by_document(
        &self,
        document_id: DocumentId,
        user_id: UserId,
    ) -> Result<i64, AppError>;
    async fn get_by_id(
        &self,
        id: HighlightId,
        user_id: UserId,
    ) -> Result<Option<Highlight>, AppError>;
    async fn list_recent_by_user(
        &self,
        user_id: UserId,
        limit: i64,
    ) -> Result<Vec<Highlight>, AppError>;
    async fn update_color(
        &self,
        id: HighlightId,
        user_id: UserId,
        color: &str,
        effects: MutationSideEffects,
    ) -> Result<Highlight, AppError>;
    async fn delete(
        &self,
        id: HighlightId,
        user_id: UserId,
        effects: MutationSideEffects,
    ) -> Result<(), AppError>;
    async fn upsert_note(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
        body: &str,
        effects: MutationSideEffects,
    ) -> Result<HighlightNote, AppError>;
    async fn delete_note(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
        effects: MutationSideEffects,
    ) -> Result<(), AppError>;
    async fn get_note(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
    ) -> Result<Option<HighlightNote>, AppError>;
    async fn list_tags(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
    ) -> Result<Vec<Tag>, AppError>;
    async fn list_tags_for_highlights(
        &self,
        highlight_ids: &[HighlightId],
        user_id: UserId,
    ) -> Result<HashMap<HighlightId, Vec<Tag>>, AppError>;

    /// Cursor-paginated highlights for a document, ordered by `(created_at, id)` ascending.
    async fn list_by_document_after_cursor(
        &self,
        document_id: DocumentId,
        user_id: UserId,
        after_created_at: Option<DateTime<Utc>>,
        after_id: Option<HighlightId>,
        limit: i64,
    ) -> Result<Vec<Highlight>, AppError>;

    /// The highlights of passages on a document, whoever made them. Bookmarks mark a page
    /// rather than a passage, so they are left out.
    async fn list_passages_on_document(
        &self,
        document_id: DocumentId,
    ) -> Result<Vec<Highlight>, AppError>;

    /// Moves a highlight to `locator` and commits `effects` with it, provided its stored
    /// position is still `expected`. `None` when it is not: someone changed it since it was
    /// read, and their change stands.
    async fn set_locator(
        &self,
        id: HighlightId,
        user_id: UserId,
        expected: Option<&HighlightLocator>,
        locator: &HighlightLocator,
        effects: MutationSideEffects,
    ) -> Result<Option<Highlight>, AppError>;

    /// Documents, in id order after `after`, holding a passage highlight with no position.
    async fn documents_with_unplaced_highlights(
        &self,
        after: Option<DocumentId>,
        limit: i64,
    ) -> Result<Vec<DocumentId>, AppError>;
}
