use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use http::StatusCode;
use ind_application::asset_serving::AssetServingMode;
use ind_application::storage::ObjectStorage;
use ind_domain::{ArchiveAssetKind, DocumentId, LibraryExportId, UserId};

use crate::error::ApiError;
use crate::middleware::{AvatarAssetAccess, DocumentAssetAccess};
use crate::state::AppState;

const PRESIGNED_REDIRECT_EXPIRY: Duration = Duration::from_secs(3600);

/// In `presigned` mode the proxy answers with a redirect to a presigned URL
/// instead of streaming, offloading asset bandwidth to the object store. This
/// is the only place allowed to presign: response bodies always carry API
/// URLs, so an operator whose S3 endpoint is not browser-reachable (the
/// shipped compose default) can never receive a dead URL in a payload.
async fn presigned_redirect(
    storage: &dyn ObjectStorage,
    key: &str,
    expiry: Duration,
) -> Result<Response, ApiError> {
    let url = storage
        .presigned_url(key, expiry)
        .await
        .map_err(ApiError::from)?;
    let response = Response::builder()
        .status(StatusCode::FOUND)
        .header(http::header::LOCATION, &url)
        // Signed URLs expire; never let intermediaries cache the redirect.
        .header(http::header::CACHE_CONTROL, "private, no-store")
        .body(Body::empty())
        .map_err(|error| ApiError::Internal {
            message: format!("failed to build redirect response: {error}"),
        })?
        .into_response();
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/api/v1/assets/{user_id}/avatars/{filename}",
    params(
        ("user_id" = String, Path, description = "User ID with usr_ prefix"),
        ("filename" = String, Path, description = "Avatar filename (e.g. avatar.jpg)"),
    ),
    responses(
        (status = 200, description = "Avatar binary stream", content_type = "application/octet-stream"),
        (status = 302, description = "Redirect to a presigned URL (presigned mode)"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "User access JWT or signed asset cookie required"),
        (status = 404, description = "Avatar not found or not owned by caller"),
        (status = 503, description = "Storage not configured"),
    ),
    security(("bearer" = []), ("asset_cookie" = [])),
    tag = "Asset Proxy",
    summary = "Download a profile avatar",
)]
pub async fn stream_avatar(
    asset_access: AvatarAssetAccess,
    State(state): State<AppState>,
    Path((user_id_str, filename)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    let storage = state
        .storage
        .as_ref()
        .ok_or_else(|| ApiError::ServiceUnavailable {
            message: "storage not configured".to_string(),
        })?;

    let owner_id: UserId = user_id_str.parse().map_err(|_| ApiError::NotFound {
        entity: "Avatar",
        id: user_id_str.clone(),
    })?;

    if asset_access.user_id != owner_id {
        return Err(ApiError::NotFound {
            entity: "Avatar",
            id: user_id_str,
        });
    }

    let avatar_key = format!("{owner_id}/avatars/{filename}");
    if !crate::validation::avatar_key_belongs_to_user(&owner_id, &avatar_key) {
        return Err(ApiError::NotFound {
            entity: "Avatar",
            id: avatar_key,
        });
    }

    if state.config.asset_serving_mode == AssetServingMode::Presigned {
        return presigned_redirect(storage.as_ref(), &avatar_key, PRESIGNED_REDIRECT_EXPIRY).await;
    }

    let object_data = storage
        .get_object(&avatar_key)
        .await
        .map_err(ApiError::from)?;
    build_stream_response(object_data)
}

#[utoipa::path(
    get,
    path = "/api/v1/assets/documents/{document_id}/{asset_kind}",
    params(
        ("document_id" = String, Path, description = "Document ID with doc_ prefix"),
        ("asset_kind" = String, Path, description = "Document asset kind (e.g. thumbnail)"),
    ),
    responses(
        (status = 200, description = "Document asset binary stream", content_type = "application/octet-stream"),
        (status = 302, description = "Redirect to a presigned URL (presigned mode)"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Insufficient permissions"),
        (status = 404, description = "Document or asset not found"),
        (status = 503, description = "Storage or document reader service not configured"),
    ),
    security(("bearer" = []), ("api_token" = []), ("asset_cookie" = [])),
    extensions(("x-indelible-permissions" = json!(["library:read"]))),
    tag = "Asset Proxy",
    summary = "Download a document asset",
)]
pub async fn stream_document_asset(
    asset_access: DocumentAssetAccess,
    State(state): State<AppState>,
    Path((document_id_str, asset_kind_str)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    let storage = state
        .storage
        .as_ref()
        .ok_or_else(|| ApiError::ServiceUnavailable {
            message: "storage not configured".to_string(),
        })?;
    let ops = state
        .document_reader_ops
        .as_deref()
        .ok_or_else(|| ApiError::ServiceUnavailable {
            message: "document reader service not configured".to_string(),
        })?;

    let document_id: DocumentId = document_id_str.parse().map_err(|_| ApiError::NotFound {
        entity: "Document",
        id: document_id_str.clone(),
    })?;
    let kind: ArchiveAssetKind = asset_kind_str.parse().map_err(|_| ApiError::BadRequest {
        message: format!("unknown asset kind: {asset_kind_str}"),
    })?;

    let asset = ops
        .get_completed_asset(asset_access.user_id, document_id, kind)
        .await
        .map_err(ApiError::from)?;

    if state.config.asset_serving_mode == AssetServingMode::Presigned {
        return presigned_redirect(storage.as_ref(), &asset.s3_key, PRESIGNED_REDIRECT_EXPIRY)
            .await;
    }

    let object_data = storage
        .get_object(&asset.s3_key)
        .await
        .map_err(ApiError::from)?;
    build_stream_response_with_kind(object_data, Some(asset.asset_kind))
}

#[derive(Debug, serde::Deserialize, utoipa::IntoParams)]
pub struct ExportLinkParams {
    /// Unix time the link stops working, as issued with the link.
    pub expires: u64,
    /// Signature issued with the link.
    pub sig: String,
}

#[utoipa::path(
    get,
    path = "/api/v1/assets/exports/{export_id}",
    params(
        ("export_id" = String, Path, description = "Export id with exp_ prefix"),
        ExportLinkParams,
    ),
    responses(
        (status = 200, description = "ZIP of Markdown files", content_type = "application/zip"),
        (status = 302, description = "Redirect to a presigned URL (presigned mode)"),
        (status = 403, description = "The link is invalid or has expired"),
        (status = 404, description = "Export not found, not finished, or removed"),
        (status = 503, description = "Storage or library export not configured"),
    ),
    tag = "Asset Proxy",
    summary = "Download a library export through its signed link",
)]
pub async fn download_library_export(
    State(state): State<AppState>,
    Path(export_id): Path<String>,
    Query(link): Query<ExportLinkParams>,
) -> Result<Response, ApiError> {
    let storage = state
        .storage
        .as_ref()
        .ok_or_else(|| ApiError::ServiceUnavailable {
            message: "storage not configured".to_string(),
        })?;
    let ops = state
        .library_export_ops
        .as_ref()
        .ok_or_else(|| ApiError::ServiceUnavailable {
            message: "library export is not configured".to_string(),
        })?;
    let parsed: LibraryExportId = export_id.parse().map_err(|_| ApiError::NotFound {
        entity: "library_export",
        id: export_id,
    })?;
    let file = ops
        .file(parsed, link.expires, link.sig)
        .await
        .map_err(ApiError::from)?;

    if state.config.asset_serving_mode == AssetServingMode::Presigned {
        // The storage link is a second credential for the same file, so it must not
        // outlive the signed link that led to it.
        let remaining = link
            .expires
            .saturating_sub(chrono::Utc::now().timestamp().max(0) as u64)
            .max(1);
        return presigned_redirect(
            storage.as_ref(),
            &file.object_key,
            Duration::from_secs(remaining),
        )
        .await;
    }

    let object_data = storage
        .get_object(&file.object_key)
        .await
        .map_err(ApiError::from)?;
    Response::builder()
        .status(StatusCode::OK)
        .header(http::header::CONTENT_TYPE, "application/zip")
        .header(http::header::CONTENT_LENGTH, object_data.content_length)
        .header(
            http::header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", file.file_name),
        )
        // The link is a credential; nothing between the server and the reader keeps it.
        .header(http::header::CACHE_CONTROL, "private, no-store")
        .body(Body::from_stream(object_data.body))
        .map_err(|error| ApiError::Internal {
            message: format!("failed to build export response: {error}"),
        })
}

fn build_stream_response(
    object_data: ind_application::storage::ObjectData,
) -> Result<Response, ApiError> {
    build_stream_response_with_kind(object_data, None)
}

fn build_stream_response_with_kind(
    object_data: ind_application::storage::ObjectData,
    kind: Option<ArchiveAssetKind>,
) -> Result<Response, ApiError> {
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(http::header::CONTENT_TYPE, &object_data.content_type)
        .header(http::header::CONTENT_LENGTH, object_data.content_length)
        .header(http::header::CACHE_CONTROL, "private, max-age=3600");
    for (name, value) in extra_response_headers_for(kind, &object_data.content_type) {
        builder = builder.header(name, value);
    }
    let response = builder
        .body(Body::from_stream(object_data.body))
        .map_err(|error| ApiError::Internal {
            message: format!("failed to build asset response: {error}"),
        })?
        .into_response();
    Ok(response)
}

/// Security headers to attach to asset responses based on asset kind.
/// `OriginalHtml` and an HTML `OriginalUpload` carry unsanitized user/sender
/// HTML; forcing `Content-Disposition: attachment` makes browsers download
/// rather than render them in our origin. `ReadableHtml` is sanitized by ammonia
/// but still gets `X-Content-Type-Options: nosniff` for defense in depth.
fn extra_response_headers_for(
    kind: Option<ArchiveAssetKind>,
    content_type: &str,
) -> Vec<(http::HeaderName, http::HeaderValue)> {
    let Some(kind) = kind else {
        return Vec::new();
    };
    let nosniff = || {
        (
            http::header::HeaderName::from_static("x-content-type-options"),
            http::HeaderValue::from_static("nosniff"),
        )
    };
    let attachment = |filename: &'static str| {
        (
            http::header::CONTENT_DISPOSITION,
            http::HeaderValue::from_static(filename),
        )
    };
    match kind {
        ArchiveAssetKind::OriginalHtml => {
            vec![
                nosniff(),
                attachment("attachment; filename=\"original.html\""),
            ]
        }
        ArchiveAssetKind::OriginalUpload => {
            // The original upload is an archive copy, never rendered in-app (the
            // in-app copy is the sanitized ReadableHtml asset). nosniff always;
            // for an HTML original also force download so raw uploaded HTML can't
            // execute as a document in our origin.
            let mut headers = vec![nosniff()];
            if is_html_content_type(content_type) {
                headers.push(attachment("attachment; filename=\"original_upload.html\""));
            }
            headers
        }
        ArchiveAssetKind::ReadableHtml => vec![nosniff()],
        _ => Vec::new(),
    }
}

fn is_html_content_type(content_type: &str) -> bool {
    content_type
        .split(';')
        .next()
        .map(str::trim)
        .is_some_and(|mime| mime.eq_ignore_ascii_case("text/html"))
}

pub fn asset_proxy_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/assets/{user_id}/avatars/{filename}",
            get(stream_avatar),
        )
        .route(
            "/api/v1/assets/documents/{document_id}/{asset_kind}",
            get(stream_document_asset),
        )
        .route(
            "/api/v1/assets/exports/{export_id}",
            get(download_library_export),
        )
}
