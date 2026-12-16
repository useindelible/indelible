use std::sync::Arc;

use futures::StreamExt;
use ind_application::AppError;
use ind_application::storage::ObjectStorage;
use ind_domain::{ArchiveAssetKind, ArchiveAssetStatus, DocumentAsset};

pub(super) fn find_asset(
    assets: &[DocumentAsset],
    kind: ArchiveAssetKind,
) -> Option<&DocumentAsset> {
    assets.iter().find(|a| {
        a.asset_kind == kind
            && a.status == ArchiveAssetStatus::Completed
            && !a.s3_key.trim().is_empty()
    })
}

pub(super) async fn load_asset_bytes(
    object_storage: Option<&Arc<dyn ObjectStorage>>,
    key: &str,
) -> Result<Vec<u8>, AppError> {
    let storage = object_storage.ok_or_else(|| AppError::ExternalService {
        service: "storage".into(),
        message: "storage not configured".into(),
    })?;
    let object = storage.get_object(key).await?;
    let mut stream = object.body;
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|err| AppError::Repository(Box::new(err)))?;
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub(super) async fn load_text_asset(
    object_storage: Option<&Arc<dyn ObjectStorage>>,
    key: &str,
) -> Result<String, AppError> {
    let bytes = load_asset_bytes(object_storage, key).await?;
    String::from_utf8(bytes).map_err(|err| AppError::Repository(Box::new(err)))
}

/// The document's extracted text, when its asset is in one of the `usable` states and
/// holds any text.
pub(super) async fn load_extracted_text(
    assets: &[DocumentAsset],
    object_storage: Option<&Arc<dyn ObjectStorage>>,
    usable: &[ArchiveAssetStatus],
) -> Result<Option<String>, AppError> {
    let Some(extracted) = assets.iter().find(|asset| {
        asset.asset_kind == ArchiveAssetKind::ExtractedText
            && usable.contains(&asset.status)
            && asset.content_type == "text/plain"
            && !asset.s3_key.is_empty()
    }) else {
        return Ok(None);
    };
    let text = load_text_asset(object_storage, &extracted.s3_key).await?;
    Ok((!text.trim().is_empty()).then_some(text))
}
