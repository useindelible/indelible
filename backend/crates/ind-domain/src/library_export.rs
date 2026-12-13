use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::string_enum::impl_string_enum;
use crate::{LibraryExportId, UserId};

/// How long a finished export, and the row describing it, are kept.
pub const LIBRARY_EXPORT_RETENTION: Duration = Duration::hours(24);

/// An export still `pending` this long after it was asked for, or still `running` this long
/// after a worker picked it up, is taken for dead and the caller is told to start another.
pub const LIBRARY_EXPORT_STALL_AFTER: Duration = Duration::minutes(30);

/// What a caller is told about an export that stalled.
pub const LIBRARY_EXPORT_STALLED: &str = "the export did not finish in time; start it again";

/// The most Markdown one export may carry, before compression. The worker holds the whole
/// ZIP in memory, so this is what bounds it. Past it the export fails with a reason that
/// tells the caller to narrow it with `updated_since`.
pub const LIBRARY_EXPORT_MAX_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryExportStatus {
    Pending,
    Running,
    Completed,
    Failed,
}

impl_string_enum!(LibraryExportStatus, "library export status", {
    Pending => "pending",
    Running => "running",
    Completed => "completed",
    Failed => "failed",
});

impl LibraryExportStatus {
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Pending | Self::Running)
    }
}

/// One requested Markdown export of a user's library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryExport {
    pub id: LibraryExportId,
    pub user_id: UserId,
    pub status: LibraryExportStatus,
    /// Only documents changed at or after this time are included; `None` means all.
    pub updated_since: Option<DateTime<Utc>>,
    pub document_count: i32,
    pub size_bytes: Option<i64>,
    /// Where the ZIP is in object storage, once the export has completed.
    pub object_key: Option<String>,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub expires_at: DateTime<Utc>,
}

impl LibraryExport {
    /// Where the export's ZIP is kept. Derived from the ids alone, so the object can be
    /// removed for an export whose row never came to record it.
    pub fn archive_key(&self) -> String {
        format!("{}/exports/{}.zip", self.user_id, self.id)
    }

    /// The clock starts over when a worker picks the export up: time spent waiting in the
    /// queue must not eat into the time allowed for building.
    pub fn is_stalled(&self, now: DateTime<Utc>) -> bool {
        self.status.is_active()
            && self.started_at.unwrap_or(self.created_at) + LIBRARY_EXPORT_STALL_AFTER < now
    }
}

/// Payload of the job that builds an export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryExportJob {
    pub user_id: UserId,
    pub export_id: LibraryExportId,
}
