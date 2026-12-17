//! Keeps passage highlights at the place their document's reader shows their words.
//!
//! A highlight can be stored without a position, as the extension stores one made before
//! it could read the saved copy, and a stored position can stop fitting when the copy is
//! made again. Either way the highlight's own words, and the text around them when it was
//! kept, are looked up in the copy the reader now shows. Found once, the highlight moves
//! there. Otherwise it stays exactly as it is: a highlight nobody can place is still the
//! user's highlight, and a guess would mark words they did not choose.
//!
//! A PDF position is only ever filled in. It is drawn over the PDF the user uploaded, which
//! no later processing replaces, so once known it stays right.

mod backfill;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use chrono::Utc;
use ind_domain::{DocumentId, DocumentType, Highlight, HighlightLocator, HighlightSourceLocator};

use crate::error::AppError;
use crate::event_intents::highlight_updated;
use crate::passages::{PassageQuery, QuoteContext, QuoteLookup, QuoteSearch};
use crate::repos::document::DocumentRepository;
use crate::repos::event::MutationSideEffects;
use crate::repos::highlight::HighlightRepository;
use crate::repos::lifecycle_outbox::search_reindex_document_outbox;
use crate::repos::prepared_content::PassageFinder;

pub use backfill::{HighlightPlacementBackfill, PlacementBackfillStats};

/// What placing one document's highlights came to.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PlacementReport {
    /// Highlights given a position, or moved to the one their words are at now.
    pub moved: usize,
    /// Highlights whose stored position still holds their words.
    pub kept: usize,
    /// Highlights whose words are not in the copy exactly once, left as they were.
    pub left: usize,
    /// The copy has not been made yet; its writing asks for placement again.
    pub preparing: bool,
}

pub struct HighlightPlacement {
    documents: Arc<dyn DocumentRepository>,
    highlights: Arc<dyn HighlightRepository>,
    passages: Arc<dyn PassageFinder>,
}

impl HighlightPlacement {
    pub fn new(
        documents: Arc<dyn DocumentRepository>,
        highlights: Arc<dyn HighlightRepository>,
        passages: Arc<dyn PassageFinder>,
    ) -> Self {
        Self {
            documents,
            highlights,
            passages,
        }
    }

    /// Places every passage highlight of the document that has no position or whose
    /// position no longer holds its words. The document is read only when one of them
    /// may need it.
    pub async fn place_document(
        &self,
        document_id: DocumentId,
    ) -> Result<PlacementReport, AppError> {
        let mut report = PlacementReport::default();
        let highlights = self
            .highlights
            .list_passages_on_document(document_id)
            .await?;
        if highlights.is_empty() {
            return Ok(report);
        }
        let Some(document) = self.documents.find_by_id_global(document_id).await? else {
            return Ok(report);
        };
        let candidates: Vec<Highlight> = highlights
            .into_iter()
            .filter(|highlight| may_need_placing(document.document_type, highlight))
            .collect();
        if candidates.is_empty() {
            return Ok(report);
        }
        let queries = candidates.iter().map(query_for).collect();
        let lookups = match self
            .passages
            .find_passages(document_id, document.document_type, queries)
            .await?
        {
            QuoteSearch::Searched(lookups) => lookups,
            QuoteSearch::Preparing => {
                report.preparing = true;
                return Ok(report);
            }
            QuoteSearch::NoText => {
                report.left = candidates.len();
                return Ok(report);
            }
            QuoteSearch::TooSlow => {
                return Err(AppError::ExternalService {
                    service: "document reader".into(),
                    message: "reading the document to place its highlights took too long".into(),
                });
            }
        };

        for (highlight, lookup) in candidates.iter().zip(lookups) {
            let QuoteLookup::Placed(placement) = lookup else {
                report.left += 1;
                continue;
            };
            if highlight.locator.as_ref() == Some(&placement.locator) {
                report.kept += 1;
                continue;
            }
            let moved = self
                .highlights
                .set_locator(
                    highlight.id,
                    highlight.user_id,
                    highlight.locator.as_ref(),
                    &placement.locator,
                    placement_effects(highlight, &placement.locator),
                )
                .await?;
            if moved.is_some() {
                report.moved += 1;
            } else {
                report.left += 1;
            }
        }
        Ok(report)
    }
}

/// What moving `highlight` to `locator` commits with it: the update event the readers and
/// webhooks follow, and a search reindex only when the move changes the book chapter search
/// files the highlight under. Exports follow highlights by when they were made, so a move
/// sends nothing to them.
pub(crate) fn placement_effects(
    highlight: &Highlight,
    locator: &HighlightLocator,
) -> MutationSideEffects {
    let outbox = if chapter(highlight.locator.as_ref()) == chapter(Some(locator)) {
        Vec::new()
    } else {
        vec![search_reindex_document_outbox(
            highlight.document_id,
            Utc::now(),
        )]
    };
    MutationSideEffects {
        events: vec![highlight_updated(
            highlight.user_id,
            highlight.document_id,
            highlight.id,
        )],
        outbox,
    }
}

fn chapter(locator: Option<&HighlightLocator>) -> Option<&str> {
    match locator {
        Some(HighlightLocator::Epub { chapter, .. }) => Some(chapter),
        _ => None,
    }
}

fn may_need_placing(document_type: DocumentType, highlight: &Highlight) -> bool {
    if highlight.text_content.trim().is_empty() {
        return false;
    }
    document_type != DocumentType::Pdf || highlight.locator.is_none()
}

fn query_for(highlight: &Highlight) -> PassageQuery {
    let (prefix, suffix) = match &highlight.source_locator {
        Some(HighlightSourceLocator::WebPageDomRange { prefix, suffix, .. })
        | Some(HighlightSourceLocator::TextQuote { prefix, suffix }) => {
            (prefix.clone(), suffix.clone())
        }
        None => (None, None),
    };
    PassageQuery {
        quote: highlight.text_content.clone(),
        context: (prefix.is_some() || suffix.is_some()).then_some(QuoteContext { prefix, suffix }),
        placed: highlight.locator.clone(),
    }
}
