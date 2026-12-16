use ind_application::AppError;
use ind_domain::{ArchiveAssetKind, ArchiveAssetStatus, PreparedContentKind, PreparedItemContent};

use super::HandlerContext;
use super::assets::{find_asset, load_asset_bytes, load_extracted_text};
use super::root::build_root_prepared;
use super::upsert_extracted_text_asset;

pub(super) async fn try_pdf(
    ctx: &HandlerContext<'_>,
) -> Result<Option<PreparedItemContent>, AppError> {
    let Some(upload_asset) = find_asset(ctx.assets, ArchiveAssetKind::OriginalUpload) else {
        return Ok(None);
    };
    if upload_asset.content_type != "application/pdf" {
        return Ok(None);
    }

    if let Some(text) = load_extracted_text(
        ctx.assets,
        ctx.object_storage,
        &[ArchiveAssetStatus::Completed],
    )
    .await?
    {
        return Ok(Some(build_root_prepared(
            ctx.document,
            PreparedContentKind::Pdf,
            &text,
            ctx.chunking,
        )));
    }

    let bytes = load_asset_bytes(ctx.object_storage, &upload_asset.s3_key).await?;
    let text = match crate::extract_pdf_text(&bytes) {
        Ok(t) if !t.trim().is_empty() => t,
        Ok(_) => {
            upsert_extracted_text_asset(
                ctx,
                None,
                ArchiveAssetStatus::Failed,
                Some("PDF text extraction produced no text".into()),
            )
            .await?;
            return Ok(None);
        }
        Err(err) => {
            upsert_extracted_text_asset(
                ctx,
                None,
                ArchiveAssetStatus::Failed,
                Some(format!("PDF text extraction failed: {err}")),
            )
            .await?;
            return Ok(None);
        }
    };

    upsert_extracted_text_asset(ctx, Some(&text), ArchiveAssetStatus::Completed, None).await?;

    Ok(Some(build_root_prepared(
        ctx.document,
        PreparedContentKind::Pdf,
        &text,
        ctx.chunking,
    )))
}
