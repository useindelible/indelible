use axum::extract::{Path, State};
use ind_application::ports::LibraryExportOperations;
use ind_domain::LibraryExportId;

use super::dto::{LibraryExportResponse, StartLibraryExportRequest};

use crate::error::ApiError;
use crate::extract::Json;
use crate::middleware::RequireLibraryRead;
use crate::state::AppState;

fn export_ops(state: &AppState) -> Result<&dyn LibraryExportOperations, ApiError> {
    state
        .library_export_ops
        .as_deref()
        .ok_or_else(|| ApiError::ServiceUnavailable {
            message: "library export is not configured".to_string(),
        })
}

#[utoipa::path(
    post,
    path = "/api/v1/export/markdown",
    request_body = StartLibraryExportRequest,
    responses(
        (status = 202, description = "Export started", body = LibraryExportResponse),
        (status = 200, description = "The same export is already being built", body = LibraryExportResponse),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "library:read permission required"),
        (status = 409, description = "A different export is still being built"),
        (status = 503, description = "Library export not configured"),
    ),
    security(("bearer" = []), ("api_token" = [])),
    extensions(("x-indelible-permissions" = json!(["library:read"]))),
    tag = "Export",
    summary = "Export the library as a ZIP of Markdown files",
)]
pub async fn start_library_export(
    RequireLibraryRead {
        principal: auth_user,
        ..
    }: RequireLibraryRead,
    State(state): State<AppState>,
    Json(body): Json<StartLibraryExportRequest>,
) -> Result<(http::StatusCode, Json<LibraryExportResponse>), ApiError> {
    let requested = export_ops(&state)?
        .start(auth_user.user_id, body.updated_since)
        .await
        .map_err(ApiError::from)?;
    let status = if requested.created {
        http::StatusCode::ACCEPTED
    } else {
        http::StatusCode::OK
    };
    Ok((status, Json(requested.view.into())))
}

#[utoipa::path(
    get,
    path = "/api/v1/export/markdown/{export_id}",
    params(("export_id" = String, Path, description = "Export id with exp_ prefix")),
    responses(
        (status = 200, description = "Export status", body = LibraryExportResponse),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "library:read permission required"),
        (status = 404, description = "Export not found"),
        (status = 503, description = "Library export not configured"),
    ),
    security(("bearer" = []), ("api_token" = [])),
    extensions(("x-indelible-permissions" = json!(["library:read"]))),
    tag = "Export",
    summary = "Get a library export's status and download link",
)]
pub async fn get_library_export(
    RequireLibraryRead {
        principal: auth_user,
        ..
    }: RequireLibraryRead,
    State(state): State<AppState>,
    Path(export_id): Path<String>,
) -> Result<Json<LibraryExportResponse>, ApiError> {
    let parsed: LibraryExportId = export_id.parse().map_err(|_| ApiError::NotFound {
        entity: "library_export",
        id: export_id,
    })?;
    let view = export_ops(&state)?
        .status(auth_user.user_id, parsed)
        .await
        .map_err(ApiError::from)?;
    Ok(Json(view.into()))
}
