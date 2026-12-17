use std::collections::HashMap;
use std::sync::Arc;

use ind_application::AppError;
use ind_application::passages::{Located, PassageQuery, QuoteLookup, QuoteSearch, ReadableText};
use ind_application::storage::ObjectStorage;
use ind_domain::{ArchiveAssetKind, DocumentAsset, HighlightLocator};
use ind_html::ReaderText;

use super::pdf_geometry::PageGeometry;
use super::text::{QuoteForm, locate, lookup, placement};
use super::{Source, readiness};
use crate::pdf_extraction::open_pdf;
use crate::prepared_content::assets::load_asset_bytes;

/// The length the readers keep.
const SNAPSHOT_CHARS: usize = 100;

/// The PDF the reader renders: its `pdf` rendition, else the uploaded original.
pub(super) async fn load(
    assets: &[DocumentAsset],
    storage: &Arc<dyn ObjectStorage>,
) -> Result<Source<Vec<u8>>, AppError> {
    let mut candidates: Vec<_> = assets
        .iter()
        .filter(|asset| {
            asset.asset_kind == ArchiveAssetKind::Pdf
                || (asset.asset_kind == ArchiveAssetKind::OriginalUpload
                    && asset.content_type == "application/pdf")
        })
        .collect();
    candidates.sort_by_key(|asset| asset.asset_kind != ArchiveAssetKind::Pdf);
    match readiness(candidates) {
        Source::Ready(asset) => Ok(Source::Ready(
            load_asset_bytes(Some(storage), &asset.s3_key).await?,
        )),
        Source::Preparing => Ok(Source::Preparing),
        Source::NoText => Ok(Source::NoText),
    }
}

/// Glyph positions cost far more to read than text, so only pages with a quote are measured.
pub(super) fn search(bytes: &[u8], queries: &[PassageQuery]) -> QuoteSearch {
    let Ok(document) = open_pdf(bytes) else {
        return QuoteSearch::NoText;
    };
    let page_count = document.page_count().unwrap_or(0);
    let pages: Vec<ReaderText> = (0..page_count)
        .map(|page| ReaderText {
            text: document.extract_text(page).unwrap_or_default(),
            breaks: Vec::new(),
            cells: Vec::new(),
        })
        .collect();
    let text = ReadableText::new(&pages);
    if text.is_empty() {
        return QuoteSearch::NoText;
    }

    let mut geometry: HashMap<usize, Option<PageGeometry>> = HashMap::new();
    let lookups = queries
        .iter()
        .map(|query| {
            let located = locate(&text, query, QuoteForm::Plain);
            let Located::Once(found) = located else {
                return lookup(located);
            };
            let Some(page) = pages.get(found.section) else {
                return QuoteLookup::Missing;
            };
            let boxes = geometry
                .entry(found.section)
                .or_insert_with(|| PageGeometry::read(&document, found.section, &page.text))
                .as_ref()
                .and_then(|geometry| geometry.boxes(&page.text, &found));
            let Some(boxes) = boxes else {
                return QuoteLookup::Unplaceable;
            };
            let passage = &page.text[found.start..found.end];
            let locator = HighlightLocator::Pdf {
                page: found.section as i32 + 1,
                x: boxes.bounds.x,
                y: boxes.bounds.y,
                width: boxes.bounds.width,
                height: boxes.bounds.height,
                text_snapshot: passage.trim().chars().take(SNAPSHOT_CHARS).collect(),
                rects: Some(boxes.lines),
            };
            QuoteLookup::Placed(placement(page, &found, locator))
        })
        .collect();
    QuoteSearch::Searched(lookups)
}
