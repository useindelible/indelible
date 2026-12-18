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

#[cfg(test)]
mod tests {
    use ind_application::passages::{QuoteLookup, QuotePlacement};

    use super::*;

    fn placed(html: &str, quote: &str, placed: Option<HighlightLocator>) -> QuotePlacement {
        let query = PassageQuery {
            quote: quote.into(),
            context: None,
            placed,
        };
        match search(html, &[query]) {
            QuoteSearch::Searched(lookups) => match lookups.into_iter().next() {
                Some(QuoteLookup::Placed(placed)) => placed,
                other => panic!("{quote:?} in {html:?}: {other:?}"),
            },
            other => panic!("{quote:?} in {html:?}: {other:?}"),
        }
    }

    /// The text, prefix and suffix stored for `quote` found in `html`.
    fn stored(html: &str, quote: &str) -> (String, String, String) {
        let found = placed(html, quote, None);
        (found.text, found.prefix, found.suffix)
    }

    #[test]
    fn stored_text_parts_blocks_and_lines_as_a_selection_does() {
        let list =
            "<ul><li>Nets are checked by hand.</li><li>Hulls are scraped and painted.</li></ul>";
        let table = "<table><tr><td>Cell one</td><td>Cell two</td></tr>\
                     <tr><th>Head</th><td>Value</td></tr></table>";
        let cases = [
            (
                list,
                "Nets are checked by hand. Hulls are scraped and painted.",
                "Nets are checked by hand.\nHulls are scraped and painted.",
            ),
            (
                "<p>First line<br>second line</p>",
                "line second",
                "line\nsecond",
            ),
            (table, "one Cell two Head", "one\tCell two\nHead"),
            (
                "<ul><li>Kept</li>\n<li>apart</li></ul>",
                "Kept apart",
                "Kept\napart",
            ),
        ];
        for (html, quote, text) in cases {
            assert_eq!(stored(html, quote).0, text, "{quote:?} in {html:?}");
        }
        let (_, prefix, suffix) = stored(list, "by hand");
        assert_eq!(prefix, "Nets are checked ");
        assert_eq!(suffix, ".\nHulls are scraped and painted.");
        let (_, prefix, _) = stored(list, "scraped");
        assert!(prefix.ends_with("by hand.\nHulls are "), "{prefix:?}");

        // The stored text, quoted again, finds the same passage, and still holds at a
        // stored place where the same words occur twice.
        let first = placed(list, "hand. Hulls", None);
        assert_eq!(first.text, "hand.\nHulls");
        assert_eq!(placed(list, &first.text, None), first);
        let twice = format!("{list}{list}");
        let second = reader_text(&twice)
            .text
            .rfind("hand.Hulls")
            .unwrap_or_default() as i64;
        let at_second = HighlightLocator::Html {
            start_offset: second,
            end_offset: second + 10,
        };
        let held = placed(&twice, &first.text, Some(at_second.clone()));
        assert_eq!((held.text, held.locator), (first.text, at_second));
    }
}
