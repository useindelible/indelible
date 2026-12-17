use std::sync::Arc;

use ind_application::AppError;
use ind_application::passages::{PassageQuery, QuoteSearch};
use ind_application::storage::ObjectStorage;
use ind_domain::{ArchiveAssetKind, DocumentAsset, HighlightLocator};
use ind_html::reader_text;

use super::text::{QuoteForm, offset, search_sections};
use super::{Source, readiness};
use crate::prepared_content::assets::load_text_asset;

/// The readable HTML the article reader renders.
pub(super) async fn load(
    assets: &[DocumentAsset],
    storage: &Arc<dyn ObjectStorage>,
) -> Result<Source<String>, AppError> {
    let readable = assets
        .iter()
        .filter(|asset| asset.asset_kind == ArchiveAssetKind::ReadableHtml);
    match readiness(readable) {
        Source::Ready(asset) if asset.content_type == "text/html" => Ok(Source::Ready(
            load_text_asset(Some(storage), &asset.s3_key).await?,
        )),
        Source::Ready(_) | Source::NoText => Ok(Source::NoText),
        Source::Preparing => Ok(Source::Preparing),
    }
}

pub(super) fn search(html: &str, queries: &[PassageQuery]) -> QuoteSearch {
    search_sections(
        &[reader_text(html)],
        queries,
        QuoteForm::MaybeMarkdown,
        |found| HighlightLocator::Html {
            start_offset: found.start_utf16 as i64,
            end_offset: found.end_utf16 as i64,
        },
        |placed| match placed {
            HighlightLocator::Html {
                start_offset,
                end_offset,
            } => Some((0, (offset(*start_offset)?, offset(*end_offset)?))),
            _ => None,
        },
    )
}
