//! Notes and tags on highlights.

use std::collections::HashMap;

use chrono::Utc;
use uuid::Uuid;

use ind_application::AppError;
use ind_application::repos::event::MutationSideEffects;
use ind_domain::{DomainError, HighlightId, HighlightNote, Tag, UserId};

use super::super::write_helpers::apply_mutation_side_effects_tx;
use super::rows::{HighlightNoteRow, HighlightTagRow, TagRow};
use super::{PgHighlightRepository, map_sqlx_error};

impl PgHighlightRepository {
    pub(super) async fn upsert_note_impl(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
        body: &str,
        effects: MutationSideEffects,
    ) -> Result<HighlightNote, AppError> {
        let id = Uuid::now_v7();
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        // SELECT from highlights verifies ownership before the INSERT/UPDATE.
        // If highlight_id does not belong to user_id the SELECT returns no rows,
        // nothing is written, and fetch_optional returns None -> NotFound.
        let row = sqlx::query_as!(
            HighlightNoteRow,
            "INSERT INTO highlight_notes (id, highlight_id, body, created_at, updated_at) \
             SELECT $1, h.id, $3, $4, $4 FROM highlights h \
             WHERE h.id = $2 AND h.user_id = $5 \
             ON CONFLICT (highlight_id) DO UPDATE SET \
             body = EXCLUDED.body, \
             updated_at = EXCLUDED.updated_at \
             RETURNING id, highlight_id, body, created_at, updated_at",
            id,
            highlight_id.into_uuid(),
            body,
            now,
            user_id.into_uuid(),
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?
        .ok_or_else(|| {
            AppError::Domain(DomainError::NotFound {
                entity: "highlight",
                id: highlight_id.to_string(),
            })
        })?;

        apply_mutation_side_effects_tx(&mut tx, effects).await?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(HighlightNote::from(row))
    }

    pub(super) async fn delete_note_impl(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
        effects: MutationSideEffects,
    ) -> Result<(), AppError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        sqlx::query!(
            "DELETE FROM highlight_notes \
             WHERE highlight_id = $1 \
             AND EXISTS (SELECT 1 FROM highlights WHERE id = $1 AND user_id = $2)",
            highlight_id.into_uuid(),
            user_id.into_uuid(),
        )
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;

        apply_mutation_side_effects_tx(&mut tx, effects).await?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    pub(super) async fn get_note_impl(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
    ) -> Result<Option<HighlightNote>, AppError> {
        let row = sqlx::query_as!(
            HighlightNoteRow,
            "SELECT hn.id, hn.highlight_id, hn.body, hn.created_at, hn.updated_at \
             FROM highlight_notes hn \
             JOIN highlights h ON h.id = hn.highlight_id \
             WHERE hn.highlight_id = $1 AND h.user_id = $2",
            highlight_id.into_uuid(),
            user_id.into_uuid(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(row.map(HighlightNote::from))
    }

    pub(super) async fn list_tags_impl(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
    ) -> Result<Vec<Tag>, AppError> {
        let rows = sqlx::query_as!(
            TagRow,
            "SELECT t.id, t.user_id, t.name, t.color, t.parent_id, t.created_at \
             FROM tags t \
             JOIN highlight_tags ht ON ht.tag_id = t.id \
             JOIN highlights h ON h.id = ht.highlight_id \
             WHERE ht.highlight_id = $1 AND h.user_id = $2 \
             ORDER BY t.name ASC",
            highlight_id.into_uuid(),
            user_id.into_uuid(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(rows.into_iter().map(Tag::from).collect())
    }

    pub(super) async fn list_tags_for_highlights_impl(
        &self,
        highlight_ids: &[HighlightId],
        user_id: UserId,
    ) -> Result<HashMap<HighlightId, Vec<Tag>>, AppError> {
        if highlight_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let highlight_uuids: Vec<Uuid> = highlight_ids.iter().map(|id| id.into_uuid()).collect();
        let rows = sqlx::query_as!(
            HighlightTagRow,
            "SELECT ht.highlight_id, t.id, t.user_id, t.name, t.color, t.parent_id, t.created_at \
             FROM tags t \
             JOIN highlight_tags ht ON ht.tag_id = t.id \
             JOIN highlights h ON h.id = ht.highlight_id \
             WHERE ht.highlight_id = ANY($1) AND h.user_id = $2 \
             ORDER BY ht.highlight_id ASC, t.name ASC",
            &highlight_uuids,
            user_id.into_uuid(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        let mut tags_by_highlight: HashMap<HighlightId, Vec<Tag>> = HashMap::new();
        for row in rows {
            let highlight_id = HighlightId::from_uuid(row.highlight_id);
            tags_by_highlight
                .entry(highlight_id)
                .or_default()
                .push(Tag::from(TagRow {
                    id: row.id,
                    user_id: row.user_id,
                    name: row.name,
                    color: row.color,
                    parent_id: row.parent_id,
                    created_at: row.created_at,
                }));
        }

        Ok(tags_by_highlight)
    }
}
