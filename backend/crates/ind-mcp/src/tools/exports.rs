use ind_application::ports::LibraryExportView;
use ind_domain::{LibraryExportId, LibraryExportStatus};
use ind_mcp_types::{
    ExportDocumentsInput, ExportDocumentsOutput, ExportState, ExportStatus, GetExportStatusInput,
};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::timestamp;
use crate::access::ReadAccess;
use crate::errors::ToolError;
use crate::server::McpServer;

fn status(view: LibraryExportView) -> ExportStatus {
    let export = view.export;
    ExportStatus {
        export_id: export.id.to_string(),
        status: match export.status {
            LibraryExportStatus::Pending => ExportState::Pending,
            LibraryExportStatus::Running => ExportState::Running,
            LibraryExportStatus::Completed => ExportState::Completed,
            LibraryExportStatus::Failed => ExportState::Failed,
        },
        document_count: export.document_count,
        size_bytes: export.size_bytes,
        error: export.error,
        download_url: view.download_url,
        expires_at: export.expires_at.to_rfc3339(),
    }
}

#[tool_router(router = export_tools, vis = "pub(crate)")]
impl McpServer {
    #[tool(
        description = "Start exporting the library as a ZIP of Markdown files, one per saved document, each with its metadata, text, highlights and notes. Give updated_since to export only what changed since then. The export is built in the background: poll get_export_status with the returned export_id until it is completed. Changes nothing in the library; one export runs at a time, and asking again for the same one returns it.",
        annotations(read_only_hint = true, idempotent_hint = true)
    )]
    async fn export_documents(
        &self,
        ReadAccess(user_id): ReadAccess,
        Parameters(input): Parameters<ExportDocumentsInput>,
    ) -> Result<Json<ExportDocumentsOutput>, ToolError> {
        let updated_since = input
            .updated_since
            .as_deref()
            .map(|since| timestamp("updated_since", since))
            .transpose()?;
        let requested = self.ports.exports.start(user_id, updated_since).await?;
        Ok(Json(ExportDocumentsOutput {
            export: status(requested.view),
            created: requested.created,
        }))
    }

    #[tool(
        description = "Check an export started with export_documents. Once status is completed, download_url is a link to the ZIP that works for fifteen minutes without an API key; call again for a fresh link. A failed export says why in error.",
        annotations(read_only_hint = true)
    )]
    async fn get_export_status(
        &self,
        ReadAccess(user_id): ReadAccess,
        Parameters(input): Parameters<GetExportStatusInput>,
    ) -> Result<Json<ExportStatus>, ToolError> {
        let export_id: LibraryExportId = input
            .export_id
            .trim()
            .parse()
            .map_err(|_| ToolError::new("export_id must be an export id such as exp_..."))?;
        let view = self.ports.exports.status(user_id, export_id).await?;
        Ok(Json(status(view)))
    }
}
