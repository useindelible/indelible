//! `highlight.place_document`, and the one pass that places highlights stored without a
//! position before positions were filled in.

use std::sync::Arc;

use ind_application::AppError;
use ind_application::handlers::highlight_placement::{
    HighlightPlacement, HighlightPlacementBackfill, PlacementBackfillStats,
};
use ind_application::repos::highlight::HighlightRepository;
use ind_application::repos::maintenance::MaintenanceTaskRepository;
use ind_domain::{GenericJobEnvelope, PlaceDocumentHighlightsJob, job_types};

use crate::context::WorkerContext;

const BACKFILL_BATCH_SIZE: i64 = 25;
/// Long enough for a batch whose every document takes the reader's whole time limit.
const BACKFILL_LEASE: chrono::Duration = chrono::Duration::minutes(15);

pub async fn dispatch_generic_job(
    ctx: &WorkerContext,
    envelope: GenericJobEnvelope,
) -> Result<Option<()>, AppError> {
    if envelope.job_type != job_types::HIGHLIGHT_PLACE_DOCUMENT {
        return Ok(None);
    }
    let job: PlaceDocumentHighlightsJob =
        serde_json::from_value(envelope.payload).map_err(|e| AppError::Repository(Box::new(e)))?;
    let Some(placement) = ctx.highlight_placement.as_ref() else {
        tracing::warn!(
            document_id = %job.document_id,
            "object storage not configured; highlights are left where they are"
        );
        return Ok(Some(()));
    };
    let report = placement.place_document(job.document_id).await?;
    tracing::info!(
        document_id = %job.document_id,
        moved = report.moved,
        kept = report.kept,
        left = report.left,
        preparing = report.preparing,
        "placed a document's highlights"
    );
    Ok(Some(()))
}

/// Runs the placement pass over highlights stored without a position. `None` when another
/// worker holds it or it already ran.
pub async fn run_highlight_placement_backfill(
    placement: Arc<HighlightPlacement>,
    highlights: Arc<dyn HighlightRepository>,
    tasks: Arc<dyn MaintenanceTaskRepository>,
    worker_id: &str,
) -> Result<Option<PlacementBackfillStats>, AppError> {
    HighlightPlacementBackfill::new(highlights, tasks, placement, worker_id, BACKFILL_LEASE)
        .run(BACKFILL_BATCH_SIZE)
        .await
}
