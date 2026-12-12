use serde_json::Value;
use utoipa::OpenApi;

use super::ApiDoc;
use super::postprocess::{dedup_paginated_data_items, retain_token_operations};

/// The complete API contract, as the generated web, extension and mobile
/// clients consume it.
pub fn openapi_document() -> Result<Value, serde_json::Error> {
    let mut spec = serde_json::to_value(ApiDoc::openapi())?;
    dedup_paginated_data_items(&mut spec);
    Ok(spec)
}

/// The part of the contract external callers can rely on: every operation an
/// API token can call. Session, onboarding and extension routes serve the
/// first-party apps and stay out of the published reference.
pub fn public_api_document() -> Result<Value, serde_json::Error> {
    let mut spec = openapi_document()?;
    retain_token_operations(&mut spec);
    Ok(spec)
}
