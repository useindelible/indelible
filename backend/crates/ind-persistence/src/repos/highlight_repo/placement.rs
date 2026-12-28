use uuid::Uuid;

use ind_application::AppError;
use ind_application::repos::event::MutationSideEffects;
use ind_domain::{DocumentId, Highlight, HighlightId, HighlightLocator, UserId};

use super::super::write_helpers::apply_mutation_side_effects_tx;
use super::{HighlightRow, PgHighlightRepository, map_sqlx_error};

impl PgHighlightRepository {
    pub(super) async fn list_unplaced_on_document_impl(
        &self,
        document_id: DocumentId,
    ) -> Result<Vec<Highlight>, AppError> {
        // Through the document's owner, so the lookup uses the owner's highlight index.
        let rows = sqlx::query_as!(
            HighlightRow,
            r#"SELECT h.id, h.document_id AS "document_id!", h.user_id, h.color, h.text_content,
                      h.locator, h.source_locator, h.created_at, h.updated_at
               FROM documents d
               JOIN highlights h ON h.user_id = d.user_id AND h.document_id = d.id
               WHERE d.id = $1 AND h.locator IS NULL AND h.color <> 'bookmark'
               ORDER BY h.created_at ASC, h.id ASC"#,
            document_id.into_uuid(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        rows.into_iter().map(Highlight::try_from).collect()
    }

    pub(super) async fn set_locator_impl(
        &self,
        id: HighlightId,
        user_id: UserId,
        locator: &HighlightLocator,
        effects: MutationSideEffects,
    ) -> Result<bool, AppError> {
        let locator =
            serde_json::to_value(locator).map_err(|e| AppError::Repository(Box::new(e)))?;

        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        let updated = sqlx::query!(
            "UPDATE highlights SET locator = $3, updated_at = now() \
             WHERE id = $1 AND user_id = $2 AND locator IS NULL",
            id.into_uuid(),
            user_id.into_uuid(),
            locator,
        )
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;
        if updated.rows_affected() == 0 {
            return Ok(false);
        }
        apply_mutation_side_effects_tx(&mut tx, effects).await?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(true)
    }

    pub(super) async fn documents_with_unplaced_highlights_impl(
        &self,
        after: Option<DocumentId>,
        limit: i64,
    ) -> Result<Vec<DocumentId>, AppError> {
        let ids = sqlx::query_scalar!(
            r#"SELECT DISTINCT document_id AS "document_id!"
               FROM highlights
               WHERE document_id IS NOT NULL
                 AND locator IS NULL
                 AND color <> 'bookmark'
                 AND ($1::uuid IS NULL OR document_id > $1)
               ORDER BY document_id
               LIMIT $2"#,
            after.map(DocumentId::into_uuid) as Option<Uuid>,
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(ids.into_iter().map(DocumentId::from_uuid).collect())
    }
}
