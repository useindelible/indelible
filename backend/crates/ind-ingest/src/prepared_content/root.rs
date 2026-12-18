use std::sync::Arc;

use ind_application::AppError;
use ind_application::storage::ObjectStorage;
use ind_application::text::{ChunkingConfig, chunk_text};

use ind_domain::{
    ArchiveAssetKind, Document, DocumentAsset, PreparedContentKind, PreparedContentLeaf,
    PreparedContentParent, PreparedItemContent, PreparedSectionKind,
};
use ind_html::html_to_text;

use super::HandlerContext;
use super::assets::{find_asset, load_text_asset};

pub(super) fn build_root_prepared(
    document: &Document,
    source_kind: PreparedContentKind,
    plain_text: &str,
    chunking: ChunkingConfig,
) -> PreparedItemContent {
    let parent = PreparedContentParent {
        kind: PreparedSectionKind::Item,
        key: String::new(),
        title: None,
        ordinal: 0,
        text: plain_text.to_string(),
        locator: None,
    };

    let chunks = chunk_text(plain_text, chunking);
    let leaves: Vec<PreparedContentLeaf> = chunks
        .into_iter()
        .map(|chunk| PreparedContentLeaf {
            parent_key: String::new(),
            kind: PreparedSectionKind::Item,
            key: format!(":chunk_{}", chunk.index),
            ordinal: chunk.index,
            text: chunk.content,
            locator: None,
        })
        .collect();

    PreparedItemContent {
        document_id: document.id,
        user_id: document.user_id,
        source_kind,
        title: document.title.clone(),
        root_text: plain_text.to_string(),
        parents: vec![parent],
        leaves,
    }
}

pub(super) async fn try_readable_html(
    ctx: &HandlerContext<'_>,
) -> Result<Option<PreparedItemContent>, AppError> {
    let Some(plain_text) = readable_html_text(ctx.assets, ctx.object_storage).await? else {
        return Ok(None);
    };
    Ok(Some(build_root_prepared(
        ctx.document,
        PreparedContentKind::ReadableHtml,
        &plain_text,
        ctx.chunking,
    )))
}

/// The document's rendered HTML as plain text, when it has any.
pub(super) async fn readable_html_text(
    assets: &[DocumentAsset],
    object_storage: Option<&Arc<dyn ObjectStorage>>,
) -> Result<Option<String>, AppError> {
    let Some(asset) = find_asset(assets, ArchiveAssetKind::ReadableHtml) else {
        return Ok(None);
    };
    if asset.content_type != "text/html" {
        return Ok(None);
    }
    let plain_text = html_to_text(&load_text_asset(object_storage, &asset.s3_key).await?);
    Ok((!plain_text.trim().is_empty()).then_some(plain_text))
}
