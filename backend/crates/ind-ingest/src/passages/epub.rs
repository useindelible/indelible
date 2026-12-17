use std::collections::HashMap;
use std::sync::Arc;

use futures::{StreamExt, stream};
use ind_application::AppError;
use ind_application::passages::{PassageQuery, QuoteSearch};
use ind_application::storage::ObjectStorage;
use ind_domain::{ArchiveAssetKind, DocumentAsset, HighlightLocator};
use ind_html::reader_text;
use tracing::warn;

use super::text::{QuoteForm, offset, search_sections};
use super::{Source, readiness};
use crate::epub_processing::EpubTocResponse;
use crate::prepared_content::assets::{load_asset_bytes, load_text_asset};

/// Chapters fetched from storage at once.
const PARALLEL_CHAPTER_LOADS: usize = 8;

pub(super) struct Chapter {
    key: String,
    html: String,
}

/// Every stored chapter's HTML, keyed the way both readers key a book's highlights: by the
/// id of the first contents entry that points at the chapter, or `spine:<n>` when none
/// does.
pub(super) async fn load(
    assets: &[DocumentAsset],
    storage: &Arc<dyn ObjectStorage>,
) -> Result<Source<Vec<Chapter>>, AppError> {
    let book = assets
        .iter()
        .filter(|asset| asset.asset_kind == ArchiveAssetKind::Epub);
    let asset = match readiness(book) {
        Source::Ready(asset) => asset,
        Source::Preparing => return Ok(Source::Preparing),
        Source::NoText => return Ok(Source::NoText),
    };
    let contents = load_asset_bytes(Some(storage), &asset.s3_key).await?;
    let Ok(contents) = serde_json::from_slice::<EpubTocResponse>(&contents) else {
        return Ok(Source::NoText);
    };
    let prefix = asset
        .s3_key
        .strip_suffix("epub_toc.json")
        .unwrap_or_default();
    let chapters = stream::iter(chapter_keys(&contents))
        .map(|(spine, key)| async move {
            let html =
                load_text_asset(Some(storage), &format!("{prefix}epub_ch_{spine}.html")).await;
            (spine, key, html)
        })
        .buffered(PARALLEL_CHAPTER_LOADS)
        .filter_map(|(spine, key, html)| async move {
            match html {
                Ok(html) => Some(Chapter { key, html }),
                // A book that lost a chapter is still read by its other chapters, as it is
                // when it is indexed.
                Err(error) => {
                    warn!(spine, %error, "EPUB chapter is unreadable; quotes skip it");
                    None
                }
            }
        })
        .collect()
        .await;
    Ok(Source::Ready(chapters))
}

/// Stored chapters in spine order with their keys. A book processed before the stored
/// chapter list existed has only the chapters its contents point at.
fn chapter_keys(contents: &EpubTocResponse) -> Vec<(usize, String)> {
    let mut first_entries = HashMap::new();
    for entry in &contents.toc {
        first_entries
            .entry(entry.spine_index)
            .or_insert_with(|| entry.id.clone());
    }
    let mut spines: Vec<usize> = match &contents.metadata.chapters {
        Some(stored) => stored.iter().map(|chapter| chapter.spine_index).collect(),
        None => first_entries.keys().copied().collect(),
    };
    spines.sort_unstable();
    spines.dedup();
    spines
        .into_iter()
        .map(|spine| {
            let key = first_entries
                .get(&spine)
                .cloned()
                .unwrap_or_else(|| format!("spine:{spine}"));
            (spine, key)
        })
        .collect()
}

pub(super) fn search(chapters: Vec<Chapter>, queries: &[PassageQuery]) -> QuoteSearch {
    let sections: Vec<_> = chapters
        .iter()
        .map(|chapter| reader_text(&chapter.html))
        .collect();
    search_sections(
        &sections,
        queries,
        QuoteForm::Plain,
        |found| HighlightLocator::Epub {
            chapter: chapters
                .get(found.section)
                .map(|chapter| chapter.key.clone())
                .unwrap_or_default(),
            start_offset: found.start_utf16 as i64,
            end_offset: found.end_utf16 as i64,
        },
        |placed| match placed {
            HighlightLocator::Epub {
                chapter,
                start_offset,
                end_offset,
            } => Some((
                chapters.iter().position(|stored| &stored.key == chapter)?,
                (offset(*start_offset)?, offset(*end_offset)?),
            )),
            _ => None,
        },
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn entry(id: &str, spine_index: usize) -> serde_json::Value {
        json!({"id": id, "title": id, "depth": 0, "spine_index": spine_index,
               "word_count": 1, "start_page": 1})
    }

    #[test]
    fn a_chapter_is_keyed_by_its_first_contents_entry_or_its_spine_place() {
        let metadata = json!({"total_chapters": 3, "total_words": 3, "estimated_pages": 1});
        let toc = json!([
            entry("intro", 0),
            entry("part", 2),
            entry("section", 2),
            entry("again", 0)
        ]);
        let stored = |spines: &[usize]| {
            spines
                .iter()
                .map(|spine| json!({"spine_index": spine, "href": "c.xhtml", "title": ""}))
                .collect::<Vec<_>>()
        };
        let keys = |metadata: serde_json::Value| {
            let contents: EpubTocResponse =
                serde_json::from_value(json!({"metadata": metadata, "toc": toc})).unwrap();
            chapter_keys(&contents)
        };

        let mut listed = metadata.clone();
        listed["chapters"] = json!(stored(&[0, 1, 2]));
        assert_eq!(
            keys(listed),
            [
                (0, "intro".into()),
                (1, "spine:1".into()),
                (2, "part".into())
            ]
        );
        assert_eq!(keys(metadata), [(0, "intro".into()), (2, "part".into())]);
    }
}
