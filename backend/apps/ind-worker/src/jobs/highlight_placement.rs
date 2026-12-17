//! `highlight.place_document`.

use ind_application::AppError;
use ind_domain::{GenericJobEnvelope, PlaceDocumentHighlightsJob, job_types};

use crate::context::WorkerContext;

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
