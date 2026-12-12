use chrono::{DateTime, Utc};
use ind_domain::{LibraryExport, LibraryExportId};

use super::*;

/// Issues and checks the links a finished export is downloaded through. The link is the
/// only credential the download needs, so the file can be fetched by a browser tab or a
/// download tool that has no API key.
pub trait ExportLinks: Send + Sync {
    /// An absolute URL that works for a short time.
    fn download_url(&self, export_id: LibraryExportId) -> String;

    fn verify(&self, export_id: LibraryExportId, expires: u64, signature: &str) -> bool;
}

#[derive(Debug, Clone)]
pub struct LibraryExportView {
    pub export: LibraryExport,
    /// Present once the export has completed, until it expires.
    pub download_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LibraryExportRequested {
    pub view: LibraryExportView,
    /// False when an export already in progress was returned instead of a new one.
    pub created: bool,
}

/// Where a finished export's ZIP is, for the route that serves it.
#[derive(Debug, Clone)]
pub struct LibraryExportFile {
    pub object_key: String,
    pub file_name: String,
}

pub trait LibraryExportOperations: Send + Sync {
    /// Asks for a Markdown export of the library, or of the documents changed since
    /// `updated_since`. Asking again while the same export is being built returns that
    /// one.
    fn start(
        &self,
        user_id: UserId,
        updated_since: Option<DateTime<Utc>>,
    ) -> BoxFuture<'_, Result<LibraryExportRequested, AppError>>;

    fn status(
        &self,
        user_id: UserId,
        export_id: LibraryExportId,
    ) -> BoxFuture<'_, Result<LibraryExportView, AppError>>;

    /// Resolves a download link to the file it points at.
    fn file(
        &self,
        export_id: LibraryExportId,
        expires: u64,
        signature: String,
    ) -> BoxFuture<'_, Result<LibraryExportFile, AppError>>;
}
