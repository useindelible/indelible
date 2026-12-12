use super::*;

#[utoipa::path(
    post,
    path = "/api/v1/documents/{document_id}/highlights",
    params(("document_id" = String, Path, description = "Document id with doc_ prefix")),
    request_body = CreateHighlightBody,
    responses(
        (status = 201, description = "Highlight created", body = HighlightResponse),
        (status = 200, description = "Highlight already existed with identical content", body = HighlightResponse),
        (status = 400, description = "Malformed body or highlight id"),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Document not found"),
        (status = 409, description = "Highlight id already used with different content"),
        (status = 422, description = "Document not yet rendered, or validation error"),
        (status = 503, description = "Document reader service not configured"),
    ),
    security(("bearer" = []), ("api_token" = [])),
    extensions(("x-indelible-permissions" = json!(["library:write"]))),
    tag = "Documents",
    summary = "Create a highlight on a document",
)]
pub async fn create_document_highlight(
    RequireLibraryWrite {
        principal: auth_user,
        ..
    }: RequireLibraryWrite,
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    ValidatedJson(body): ValidatedJson<CreateHighlightBody>,
) -> Result<(http::StatusCode, crate::extract::Json<HighlightResponse>), ApiError> {
    let ops = require_document_reader_ops(&state)?;
    let document_id = parse_document_id(&document_id)?;
    let creation = ops
        .create_highlight(
            auth_user.user_id,
            document_id,
            CreateHighlightRequest {
                requested_id: body.id,
                color: body.color,
                text_content: body.text_content,
                locator: Some(body.locator.into()),
                source_locator: body.source_locator.map(Into::into),
            },
        )
        .await
        .map_err(ApiError::from)?;
    let status = if creation.created {
        http::StatusCode::CREATED
    } else {
        http::StatusCode::OK
    };
    Ok((
        status,
        crate::extract::Json(HighlightResponse::from_domain(creation.highlight)),
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/documents/{document_id}/highlights",
    params(("document_id" = String, Path, description = "Document id with doc_ prefix")),
    responses(
        (status = 200, description = "Highlights with notes for the document", body = HighlightListResponse),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Document not found"),
        (status = 503, description = "Document reader service not configured"),
    ),
    security(("bearer" = []), ("api_token" = [])),
    extensions(("x-indelible-permissions" = json!(["library:read"]))),
    tag = "Documents",
    summary = "List a document's highlights with their notes",
)]
pub async fn list_document_highlights(
    RequireLibraryRead {
        principal: auth_user,
        ..
    }: RequireLibraryRead,
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<crate::extract::Json<HighlightListResponse>, ApiError> {
    let ops = require_document_reader_ops(&state)?;
    let document_id = parse_document_id(&document_id)?;
    let highlights = ops
        .list_highlights(auth_user.user_id, document_id)
        .await
        .map_err(ApiError::from)?;
    let count = highlights.len();
    let items: Vec<HighlightWithNoteResponse> = highlights
        .into_iter()
        .map(HighlightWithNoteResponse::from_domain)
        .collect();
    Ok(crate::extract::Json(HighlightListResponse {
        highlights: items,
        count,
    }))
}
