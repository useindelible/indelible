//! One pass over the documents whose passage highlights were stored without a position
//! before anything filled positions in.
//!
//! The pass runs beside the job queue rather than through it, one document at a time, so
//! work people are waiting on is never queued behind it. Its progress is a document id
//! kept as a maintenance task's cursor: a pass cut short goes on from there, only one
//! worker holds it at a time, and once it reaches the end it is not run again. Highlights
//! stored without a position after that are placed as they are stored.

use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use ind_domain::DocumentId;
use uuid::Uuid;

use super::HighlightPlacement;
use crate::error::AppError;
use crate::repos::highlight::HighlightRepository;
use crate::repos::maintenance::MaintenanceTaskRepository;

const TASK_NAME: &str = "highlight-placement-backfill";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PlacementBackfillStats {
    pub documents: u64,
    pub moved: u64,
    pub left: u64,
    /// Documents that could not be read this time. Their highlights stay as they were.
    pub failed: u64,
}

pub struct HighlightPlacementBackfill {
    highlights: Arc<dyn HighlightRepository>,
    tasks: Arc<dyn MaintenanceTaskRepository>,
    placement: Arc<HighlightPlacement>,
    worker_id: String,
    lease: Duration,
}

impl HighlightPlacementBackfill {
    /// `lease` must outlast the reading of one batch of documents, or another worker may
    /// take the pass over while this one is still in it.
    pub fn new(
        highlights: Arc<dyn HighlightRepository>,
        tasks: Arc<dyn MaintenanceTaskRepository>,
        placement: Arc<HighlightPlacement>,
        worker_id: impl Into<String>,
        lease: Duration,
    ) -> Self {
        Self {
            highlights,
            tasks,
            placement,
            worker_id: worker_id.into(),
            lease,
        }
    }

    /// Runs the pass to its end. `None` when another worker holds it or it already ran.
    pub async fn run(&self, batch_size: i64) -> Result<Option<PlacementBackfillStats>, AppError> {
        let mut stats = None;
        loop {
            let now = Utc::now();
            let Some(lease) = self
                .tasks
                .try_acquire(TASK_NAME, &self.worker_id, now, now + self.lease)
                .await?
            else {
                return Ok(stats);
            };
            let stats = stats.get_or_insert_with(PlacementBackfillStats::default);
            let after = lease
                .continuation_cursor
                .as_deref()
                .and_then(|cursor| Uuid::parse_str(cursor).ok())
                .map(DocumentId::from_uuid);
            let documents = self
                .highlights
                .documents_with_unplaced_highlights(after, batch_size)
                .await?;
            let Some(last) = documents.last().copied() else {
                self.tasks
                    .complete(TASK_NAME, &self.worker_id, never(), None, Utc::now())
                    .await?;
                tracing::info!(
                    documents = stats.documents,
                    moved = stats.moved,
                    left = stats.left,
                    failed = stats.failed,
                    "highlight placement backfill complete"
                );
                return Ok(Some(*stats));
            };
            for document_id in documents {
                stats.documents += 1;
                match self.placement.place_document(document_id).await {
                    Ok(report) => {
                        stats.moved += report.moved as u64;
                        stats.left += report.left as u64;
                    }
                    Err(error) => {
                        stats.failed += 1;
                        tracing::warn!(
                            document_id = %document_id,
                            error = %error,
                            "highlight placement backfill could not place a document's highlights"
                        );
                    }
                }
            }
            let cursor = last.into_uuid().to_string();
            let done = Utc::now();
            self.tasks
                .complete(TASK_NAME, &self.worker_id, done, Some(&cursor), done)
                .await?;
        }
    }
}

/// A next run so far off that the finished pass is never due again.
fn never() -> DateTime<Utc> {
    Utc::now() + Duration::days(365 * 1000)
}
