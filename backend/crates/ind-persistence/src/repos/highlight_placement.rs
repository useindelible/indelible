use chrono::Utc;
use sqlx::{Postgres, Transaction};

use ind_application::AppError;
use ind_application::repos::lifecycle_outbox::highlight_placement_outbox;
use ind_domain::{ArchiveAssetKind, ArchiveAssetStatus, DocumentId};

use super::write_helpers::enqueue_outbox_tx;

/// Asks, in the transaction that writes a document's asset, for its passage highlights to
/// be placed in the content just written. Only content a reader shows can move a passage,
/// and only a document with passage highlights has any to place.
pub(crate) async fn request_highlight_placement_tx(
    tx: &mut Transaction<'_, Postgres>,
    document_id: DocumentId,
    kind: ArchiveAssetKind,
    status: ArchiveAssetStatus,
) -> Result<(), AppError> {
    let shown = matches!(
        kind,
        ArchiveAssetKind::ReadableHtml
            | ArchiveAssetKind::Epub
            | ArchiveAssetKind::Pdf
            | ArchiveAssetKind::OriginalUpload
    ) && matches!(
        status,
        ArchiveAssetStatus::Completed | ArchiveAssetStatus::Degraded
    );
    if !shown {
        return Ok(());
    }
    let highlighted = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1
               FROM documents d
               JOIN highlights h ON h.user_id = d.user_id AND h.document_id = d.id
               WHERE d.id = $1 AND h.color <> 'bookmark'
           ) AS "highlighted!""#,
        document_id.into_uuid(),
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(|e| AppError::Repository(Box::new(e)))?;
    if highlighted {
        enqueue_outbox_tx(tx, &highlight_placement_outbox(document_id, Utc::now())).await?;
    }
    Ok(())
}
