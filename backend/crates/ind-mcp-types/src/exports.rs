use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ExportDocumentsInput {
    /// Export only documents changed at or after this RFC 3339 time. Omit for the whole
    /// library.
    pub updated_since: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportState {
    /// Queued; nothing has been written yet.
    Pending,
    Running,
    /// The ZIP is ready at `download_url`.
    Completed,
    /// See `error`. Start a new export to try again.
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExportStatus {
    /// Export id (`exp_...`), for `get_export_status`.
    pub export_id: String,
    pub status: ExportState,
    /// Documents in the ZIP, once the export has completed.
    pub document_count: i32,
    /// Size of the ZIP in bytes, once the export has completed.
    pub size_bytes: Option<i64>,
    /// Why the export failed.
    pub error: Option<String>,
    /// Where to download the ZIP, once the export has completed. The link needs no API
    /// key and works for fifteen minutes; ask for the status again to get a new one.
    pub download_url: Option<String>,
    /// When the export and its file are removed, RFC 3339.
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExportDocumentsOutput {
    pub export: ExportStatus,
    /// False when the same export was already being built and was returned instead of
    /// starting another.
    pub created: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GetExportStatusInput {
    /// Export id (`exp_...`) returned by `export_documents`.
    pub export_id: String,
}
