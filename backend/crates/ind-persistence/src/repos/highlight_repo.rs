use std::collections::HashMap;

use chrono::Utc;
use sqlx::PgPool;
use uuid::Uuid;

use ind_application::AppError;
use ind_application::repos::event::MutationSideEffects;
use ind_application::repos::highlight::{
    HighlightFilter, HighlightRepository, HighlightWrite, LibraryHighlight,
};
use ind_application::repos::{Cursor, Page};
use ind_domain::{
    DocumentId, DomainError, Highlight, HighlightId, HighlightLocator, HighlightNote, NewHighlight,
    Tag, UserId,
};

use super::write_helpers::apply_mutation_side_effects_tx;
use rows::HighlightRow;

mod annotations;
mod document;
mod library;
mod placement;
mod rows;

pub struct PgHighlightRepository {
    pool: PgPool,
}

impl PgHighlightRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

pub(super) fn map_sqlx_error(err: sqlx::Error) -> AppError {
    super::map_sqlx_error("highlight", "duplicate highlight", err)
}

#[async_trait::async_trait]
impl HighlightRepository for PgHighlightRepository {
    async fn list_library_page(
        &self,
        user_id: UserId,
        filter: &HighlightFilter,
        cursor: Option<Cursor>,
        limit: u32,
    ) -> Result<Page<LibraryHighlight>, AppError> {
        self.list_library_page_impl(user_id, filter, cursor, limit)
            .await
    }

    async fn create(
        &self,
        highlight: &NewHighlight,
        effects: MutationSideEffects,
    ) -> Result<Highlight, AppError> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        let locator_json = highlight
            .locator
            .as_ref()
            .map(serde_json::to_value)
            .transpose()
            .map_err(|e| AppError::Repository(Box::new(e)))?;
        let source_locator_json = highlight
            .source_locator
            .as_ref()
            .map(serde_json::to_value)
            .transpose()
            .map_err(|e| AppError::Repository(Box::new(e)))?;
        let row = sqlx::query_as!(
            HighlightRow,
            "INSERT INTO highlights (id, document_id, user_id, color, text_content, locator, source_locator, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8) \
             RETURNING id, document_id AS \"document_id!\", user_id, color, text_content, locator, source_locator, created_at, updated_at",
            highlight.id.into_uuid(),
            highlight.document_id.into_uuid(),
            highlight.user_id.into_uuid(),
            &highlight.color,
            &highlight.text_content,
            locator_json,
            source_locator_json,
            now,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;

        apply_mutation_side_effects_tx(&mut tx, effects).await?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Highlight::try_from(row)
    }

    async fn create_for_document(
        &self,
        highlight: &NewHighlight,
        effects: MutationSideEffects,
    ) -> Result<HighlightWrite, AppError> {
        self.create_for_document_impl(highlight, effects).await
    }

    async fn list_by_document(
        &self,
        document_id: DocumentId,
        user_id: UserId,
    ) -> Result<Vec<Highlight>, AppError> {
        self.list_by_document_impl(document_id, user_id).await
    }

    async fn count_by_document(
        &self,
        document_id: DocumentId,
        user_id: UserId,
    ) -> Result<i64, AppError> {
        self.count_by_document_impl(document_id, user_id).await
    }

    async fn get_by_id(
        &self,
        id: HighlightId,
        user_id: UserId,
    ) -> Result<Option<Highlight>, AppError> {
        let row = sqlx::query_as!(
            HighlightRow,
            "SELECT id, document_id AS \"document_id!\", user_id, color, text_content, locator, source_locator, created_at, updated_at \
             FROM highlights \
             WHERE id = $1 AND user_id = $2",
            id.into_uuid(),
            user_id.into_uuid()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        row.map(Highlight::try_from).transpose()
    }

    async fn list_recent_by_user(
        &self,
        user_id: UserId,
        limit: i64,
    ) -> Result<Vec<Highlight>, AppError> {
        let rows = sqlx::query_as!(
            HighlightRow,
            "SELECT id, document_id AS \"document_id!\", user_id, color, text_content, locator, source_locator, created_at, updated_at \
             FROM highlights \
             WHERE user_id = $1 \
             ORDER BY created_at DESC \
             LIMIT $2",
            user_id.into_uuid(),
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        rows.into_iter().map(Highlight::try_from).collect()
    }

    async fn update_color(
        &self,
        id: HighlightId,
        user_id: UserId,
        color: &str,
        effects: MutationSideEffects,
    ) -> Result<Highlight, AppError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        let row = sqlx::query_as!(
            HighlightRow,
            "UPDATE highlights SET color = $3, updated_at = now() \
             WHERE id = $1 AND user_id = $2 \
             RETURNING id, document_id AS \"document_id!\", user_id, color, text_content, locator, source_locator, created_at, updated_at",
            id.into_uuid(),
            user_id.into_uuid(),
            color,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?
        .ok_or_else(|| {
            AppError::Domain(DomainError::NotFound {
                entity: "highlight",
                id: id.to_string(),
            })
        })?;

        apply_mutation_side_effects_tx(&mut tx, effects).await?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Highlight::try_from(row)
    }

    async fn delete(
        &self,
        id: HighlightId,
        user_id: UserId,
        effects: MutationSideEffects,
    ) -> Result<(), AppError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;
        let result = sqlx::query!(
            "DELETE FROM highlights WHERE id = $1 AND user_id = $2",
            id.into_uuid(),
            user_id.into_uuid()
        )
        .execute(&mut *tx)
        .await
        .map_err(map_sqlx_error)?;

        if result.rows_affected() == 0 {
            return Err(AppError::Domain(DomainError::NotFound {
                entity: "highlight",
                id: id.to_string(),
            }));
        }

        apply_mutation_side_effects_tx(&mut tx, effects).await?;
        tx.commit().await.map_err(map_sqlx_error)?;
        Ok(())
    }

    async fn upsert_note(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
        body: &str,
        effects: MutationSideEffects,
    ) -> Result<HighlightNote, AppError> {
        self.upsert_note_impl(highlight_id, user_id, body, effects)
            .await
    }

    async fn delete_note(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
        effects: MutationSideEffects,
    ) -> Result<(), AppError> {
        self.delete_note_impl(highlight_id, user_id, effects).await
    }

    async fn get_note(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
    ) -> Result<Option<HighlightNote>, AppError> {
        self.get_note_impl(highlight_id, user_id).await
    }

    async fn list_tags(
        &self,
        highlight_id: HighlightId,
        user_id: UserId,
    ) -> Result<Vec<Tag>, AppError> {
        self.list_tags_impl(highlight_id, user_id).await
    }

    async fn list_tags_for_highlights(
        &self,
        highlight_ids: &[HighlightId],
        user_id: UserId,
    ) -> Result<HashMap<HighlightId, Vec<Tag>>, AppError> {
        self.list_tags_for_highlights_impl(highlight_ids, user_id)
            .await
    }

    async fn list_by_document_after_cursor(
        &self,
        document_id: ind_domain::DocumentId,
        user_id: UserId,
        after_created_at: Option<chrono::DateTime<chrono::Utc>>,
        after_id: Option<HighlightId>,
        limit: i64,
    ) -> Result<Vec<Highlight>, ind_application::AppError> {
        let rows = sqlx::query_as!(
            HighlightRow,
            r#"SELECT id, document_id AS "document_id!", user_id, color, text_content, locator, source_locator, created_at, updated_at
               FROM highlights
               WHERE document_id = $1
                 AND user_id = $2
                 AND (
                       $3::timestamptz IS NULL
                       OR created_at > $3
                       OR (created_at = $3 AND id > $4::uuid)
                     )
               ORDER BY created_at ASC, id ASC
               LIMIT $5"#,
            document_id.into_uuid(),
            user_id.into_uuid(),
            after_created_at as Option<chrono::DateTime<chrono::Utc>>,
            after_id.map(|id| id.into_uuid()) as Option<Uuid>,
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        rows.into_iter().map(Highlight::try_from).collect()
    }

    async fn list_passages_on_document(
        &self,
        document_id: DocumentId,
    ) -> Result<Vec<Highlight>, AppError> {
        self.list_passages_on_document_impl(document_id).await
    }

    async fn set_locator(
        &self,
        id: HighlightId,
        user_id: UserId,
        expected: Option<&HighlightLocator>,
        locator: &HighlightLocator,
        effects: MutationSideEffects,
    ) -> Result<Option<Highlight>, AppError> {
        self.set_locator_impl(id, user_id, expected, locator, effects)
            .await
    }

    async fn documents_with_unplaced_highlights(
        &self,
        after: Option<DocumentId>,
        limit: i64,
    ) -> Result<Vec<DocumentId>, AppError> {
        self.documents_with_unplaced_highlights_impl(after, limit)
            .await
    }
}
