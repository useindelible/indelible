use super::*;
use chrono::{DateTime, Utc};
use ind_domain::{
    Document, DocumentAsset, DocumentId, EventOrigin, LibraryEntry, NewReadingEvent,
    ReadingPosition, UserDocumentState,
};

use crate::repos::document::DocumentMetadataEdit;
use crate::repos::document_note::NoteWrite;
use crate::repos::epub_format::EpubChapterListState;
use crate::repos::user_document_state::AppendOutcome;

/// Reader read-model for a materialized document. Distinguishes a prepared-but-unsaved
/// document (`library_entry` is `None`) from a saved Library entry (`Some`).
pub struct DocumentReaderView {
    pub document: Document,
    pub state: Option<UserDocumentState>,
    pub library_entry: Option<LibraryEntry>,
    pub assets: Vec<DocumentAsset>,
}

pub struct EpubTocAsset {
    pub asset: DocumentAsset,
    pub chapter_list: EpubChapterListState,
}

pub struct CreateHighlightRequest {
    /// Caller-supplied id. `None` lets the server mint one, which is never a replay.
    pub requested_id: Option<HighlightId>,
    pub color: String,
    pub text_content: String,
    pub locator: Option<HighlightLocator>,
    pub source_locator: Option<HighlightSourceLocator>,
}

/// Outcome of a highlight create. `created` is false when a caller-supplied id replayed an
/// identical highlight, which the HTTP layer answers with 200 instead of 201.
#[derive(Debug, Clone)]
pub struct HighlightCreation {
    pub highlight: Highlight,
    pub created: bool,
}

pub struct DocumentReprocessOutput {
    pub queued: bool,
    pub job_type: String,
    pub retry_after_seconds: Option<u64>,
}

/// HTTP-facing port for the document reader and its authored capabilities. Highlights and notes
/// require the document to have a completed readable asset (canonical rendered content); progress
/// writes `user_document_state` without requiring a Library entry.
pub trait DocumentReaderOperations: Send + Sync {
    fn get_reader(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> BoxFuture<'_, Result<DocumentReaderView, AppError>>;

    /// Look up a completed asset by kind. URL projection for clients happens in
    /// the HTTP layer, which owns `asset_serving_mode`; this port hands back
    /// only the asset record.
    fn get_completed_asset(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        kind: ArchiveAssetKind,
    ) -> BoxFuture<'_, Result<DocumentAsset, AppError>>;

    /// The completed EPUB TOC asset and whether its TOC lists every stored chapter.
    fn get_epub_toc_asset(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> BoxFuture<'_, Result<EpubTocAsset, AppError>>;

    fn reprocess_document(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> BoxFuture<'_, Result<DocumentReprocessOutput, AppError>>;

    /// Changes the title or author as the reader's own edit, which later enrichment keeps.
    fn edit_metadata(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        edit: DocumentMetadataEdit,
    ) -> BoxFuture<'_, Result<Document, AppError>>;

    fn create_highlight(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        request: CreateHighlightRequest,
    ) -> BoxFuture<'_, Result<HighlightCreation, AppError>>;

    fn list_highlights(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> BoxFuture<'_, Result<Vec<HighlightWithNote>, AppError>>;

    fn get_note(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> BoxFuture<'_, Result<Option<DocumentNote>, AppError>>;

    /// `base` is the note version the client last saw; the write is refused with the stored
    /// note when that version is stale. No base writes unconditionally.
    fn upsert_note(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        body: String,
        base: Option<DateTime<Utc>>,
    ) -> BoxFuture<'_, Result<NoteWrite, AppError>>;

    fn update_progress(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        progress_percent: i32,
        position: Option<ReadingPosition>,
        origin: EventOrigin,
    ) -> BoxFuture<'_, Result<UserDocumentState, AppError>>;

    /// Resets read status while keeping the chapter position.
    fn mark_unread(
        &self,
        user_id: UserId,
        document_id: DocumentId,
    ) -> BoxFuture<'_, Result<(), AppError>>;

    fn append_reading_events(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        events: Vec<NewReadingEvent>,
    ) -> BoxFuture<'_, Result<AppendOutcome, AppError>>;
}
