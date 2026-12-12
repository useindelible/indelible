use ind_application::repos::document::DocumentMetadataEdit;

use super::*;

#[utoipa::path(
    patch,
    path = "/api/v1/documents/{document_id}",
    params(("document_id" = String, Path, description = "Document id with doc_ prefix")),
    request_body = UpdateDocumentMetadataBody,
    responses(
        (status = 200, description = "Document updated", body = DocumentMetadataResponse),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Document not found"),
        (status = 422, description = "Validation error"),
        (status = 503, description = "Document reader service not configured"),
    ),
    security(("bearer" = []), ("api_token" = [])),
    extensions(("x-indelible-permissions" = json!(["library:write"]))),
    tag = "Documents",
    summary = "Edit a document's title or author",
)]
pub async fn update_document_metadata(
    RequireLibraryWrite {
        principal: auth_user,
        ..
    }: RequireLibraryWrite,
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    ValidatedJson(body): ValidatedJson<UpdateDocumentMetadataBody>,
) -> Result<ApiResponse<DocumentMetadataResponse>, ApiError> {
    let ops = require_document_reader_ops(&state)?;
    let document_id = parse_document_id(&document_id)?;
    let document = ops
        .edit_metadata(
            auth_user.user_id,
            document_id,
            DocumentMetadataEdit {
                title: body.title,
                author: body.author,
            },
        )
        .await
        .map_err(ApiError::from)?;
    Ok(ApiResponse::new(DocumentMetadataResponse {
        document_id: document.id.to_string(),
        title: document.title,
        author: document.author,
    }))
}
