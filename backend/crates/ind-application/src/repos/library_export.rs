use chrono::{DateTime, Utc};
use ind_domain::{LibraryExport, LibraryExportId, UserId};

use crate::error::AppError;

/// What asking for an export came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryExportStart {
    /// A new export, with the job that builds it queued in the same transaction.
    Started(LibraryExport),
    /// The user already has an export in progress; nothing was created.
    AlreadyActive(LibraryExport),
}

#[async_trait::async_trait]
pub trait LibraryExportRepository: Send + Sync {
    /// Starts an export unless the user has one in progress. An export of theirs that
    /// stalled is failed first, so a dead one never blocks a new request.
    async fn start(
        &self,
        user_id: UserId,
        updated_since: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Result<LibraryExportStart, AppError>;

    async fn find_for_user(
        &self,
        user_id: UserId,
        id: LibraryExportId,
    ) -> Result<Option<LibraryExport>, AppError>;

    /// Lookup without an owner, for a caller that has already proven its right to the
    /// export another way (a signed download link).
    async fn find(&self, id: LibraryExportId) -> Result<Option<LibraryExport>, AppError>;

    /// Claims the export for building. `None` when it is gone or already finished, in
    /// which case there is nothing left to build.
    async fn mark_running(
        &self,
        id: LibraryExportId,
        now: DateTime<Utc>,
    ) -> Result<Option<LibraryExport>, AppError>;

    /// Records the finished ZIP. `false` when the export was no longer running (it was
    /// failed as stalled, or deleted, while the ZIP was being built): the row does not
    /// point at the object, so the caller must remove it.
    async fn mark_completed(
        &self,
        id: LibraryExportId,
        object_key: &str,
        document_count: i32,
        size_bytes: i64,
        now: DateTime<Utc>,
    ) -> Result<bool, AppError>;

    async fn mark_failed(
        &self,
        id: LibraryExportId,
        error: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError>;

    /// Exports past their retention, oldest first.
    async fn list_expired(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<LibraryExport>, AppError>;

    async fn delete(&self, id: LibraryExportId) -> Result<(), AppError>;
}
