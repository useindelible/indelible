mod backfill;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use chrono::Utc;
use ind_domain::{DocumentId, Highlight, HighlightLocator, HighlightSourceLocator};

use crate::error::AppError;
use crate::event_intents::highlight_updated;
use crate::passages::{PassageQuery, QuoteContext, QuoteLookup, QuoteSearch};
use crate::repos::document::DocumentRepository;
use crate::repos::event::MutationSideEffects;
use crate::repos::highlight::HighlightRepository;
use crate::repos::lifecycle_outbox::search_reindex_document_outbox;
use crate::repos::prepared_content::PassageFinder;

pub use backfill::{HighlightPlacementBackfill, PlacementBackfillStats};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PlacementReport {
    pub placed: usize,
    /// Highlights whose words are not in the copy exactly once.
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

    pub async fn place_document(
        &self,
        document_id: DocumentId,
    ) -> Result<PlacementReport, AppError> {
        let mut report = PlacementReport::default();
        let highlights = self
            .highlights
            .list_unplaced_on_document(document_id)
            .await?;
        if highlights.is_empty() {
            return Ok(report);
        }
        let Some(document) = self.documents.find_by_id_global(document_id).await? else {
            return Ok(report);
        };
        let queries = highlights.iter().map(query_for).collect();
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
                report.left = highlights.len();
                return Ok(report);
            }
            QuoteSearch::TooSlow => {
                return Err(AppError::ExternalService {
                    service: "document reader".into(),
                    message: "reading the document to place its highlights took too long".into(),
                });
            }
        };

        for (highlight, lookup) in highlights.iter().zip(lookups) {
            let QuoteLookup::Placed(placement) = lookup else {
                report.left += 1;
                continue;
            };
            let placed = self
                .highlights
                .set_locator(
                    highlight.id,
                    highlight.user_id,
                    &placement.locator,
                    placement_effects(highlight, &placement.locator),
                )
                .await?;
            if placed {
                report.placed += 1;
            } else {
                report.left += 1;
            }
        }
        Ok(report)
    }
}

/// Exports follow highlights by when they were made, so placing one sends them nothing.
pub(crate) fn placement_effects(
    highlight: &Highlight,
    locator: &HighlightLocator,
) -> MutationSideEffects {
    // Search files a book's highlight under its chapter, which only now is known.
    let outbox = if matches!(locator, HighlightLocator::Epub { .. }) {
        vec![search_reindex_document_outbox(
            highlight.document_id,
            Utc::now(),
        )]
    } else {
        Vec::new()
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
    }
}
