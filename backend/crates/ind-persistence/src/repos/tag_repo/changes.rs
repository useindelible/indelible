//! Adding and removing individual tags without replacing the whole set.

use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use ind_application::AppError;
use ind_application::event_intents::library_entry_tagged;
use ind_application::repos::event::MutationSideEffects;
use ind_application::repos::tag::TagChange;
use ind_domain::{
    DocumentId, DomainError, HighlightId, LibraryEntryId, MAX_TAGS_PER_TARGET, Tag, TagId, UserId,
    too_many_tags,
};

use crate::repos::write_helpers::apply_mutation_side_effects_tx;

use super::rows::TagRow;
use super::{PgTagRepository, map_sqlx_error};

impl PgTagRepository {
    pub(super) async fn change_library_entry_tags_impl(
        &self,
        user_id: UserId,
        library_entry_id: LibraryEntryId,
        tag_ids: &[TagId],
        change: TagChange,
    ) -> Result<Vec<Tag>, AppError> {
        let tag_uuids = uuids(tag_ids);
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;

        // The row lock serializes concurrent changes to one entry, so the limit check below
        // counts every tag another request has already committed.
        let document_id = sqlx::query_scalar!(
            "SELECT document_id FROM library_entries \
             WHERE id = $1 AND user_id = $2 AND deleted_at IS NULL \
             FOR UPDATE",
            library_entry_id.into_uuid(),
            user_id.into_uuid(),
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?
        .ok_or_else(|| not_found("library entry", library_entry_id.to_string()))?;

        let changed = match change {
            TagChange::Add => {
                sqlx::query!(
                    "INSERT INTO library_entry_tags \
                    (user_id, library_entry_id, tag_id, source, added_at) \
                 SELECT $1, $2, t.id, 'manual', now() \
                 FROM tags t WHERE t.id = ANY($3) AND t.user_id = $1 \
                 ON CONFLICT (library_entry_id, tag_id) DO NOTHING",
                    user_id.into_uuid(),
                    library_entry_id.into_uuid(),
                    &tag_uuids,
                )
                .execute(&mut *tx)
                .await
            }
            TagChange::Remove => {
                sqlx::query!(
                    "DELETE FROM library_entry_tags \
                 WHERE library_entry_id = $1 AND user_id = $2 AND tag_id = ANY($3)",
                    library_entry_id.into_uuid(),
                    user_id.into_uuid(),
                    &tag_uuids,
                )
                .execute(&mut *tx)
                .await
            }
        }
        .map_err(map_sqlx_error)?
        .rows_affected();

        let tags: Vec<Tag> = sqlx::query_as!(
            TagRow,
            "SELECT t.id, t.user_id, t.name, t.color, t.parent_id, t.created_at \
             FROM tags t \
             JOIN library_entry_tags let ON let.tag_id = t.id \
             WHERE let.library_entry_id = $1 AND t.user_id = $2 \
             ORDER BY t.name ASC",
            library_entry_id.into_uuid(),
            user_id.into_uuid(),
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?
        .into_iter()
        .map(Tag::from)
        .collect();

        let event = library_entry_tagged(
            user_id,
            library_entry_id,
            DocumentId::from_uuid(document_id),
            &tags,
        );
        finish(
            tx,
            change,
            changed,
            tags,
            MutationSideEffects::with_event(event),
        )
        .await
    }

    pub(super) async fn change_highlight_tags_impl(
        &self,
        user_id: UserId,
        highlight_id: HighlightId,
        tag_ids: &[TagId],
        change: TagChange,
        effects: MutationSideEffects,
    ) -> Result<Vec<Tag>, AppError> {
        let tag_uuids = uuids(tag_ids);
        let mut tx = self.pool.begin().await.map_err(map_sqlx_error)?;

        // Same reason as for library entries: the lock makes the limit check race-free.
        sqlx::query_scalar!(
            "SELECT id FROM highlights WHERE id = $1 AND user_id = $2 FOR UPDATE",
            highlight_id.into_uuid(),
            user_id.into_uuid(),
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx_error)?
        .ok_or_else(|| not_found("highlight", highlight_id.to_string()))?;

        let changed = match change {
            TagChange::Add => {
                sqlx::query!(
                    "INSERT INTO highlight_tags (highlight_id, tag_id, added_at) \
                 SELECT $1, t.id, now() \
                 FROM tags t WHERE t.id = ANY($2) AND t.user_id = $3 \
                 ON CONFLICT DO NOTHING",
                    highlight_id.into_uuid(),
                    &tag_uuids,
                    user_id.into_uuid(),
                )
                .execute(&mut *tx)
                .await
            }
            TagChange::Remove => {
                sqlx::query!(
                    "DELETE FROM highlight_tags WHERE highlight_id = $1 AND tag_id = ANY($2)",
                    highlight_id.into_uuid(),
                    &tag_uuids,
                )
                .execute(&mut *tx)
                .await
            }
        }
        .map_err(map_sqlx_error)?
        .rows_affected();

        let tags: Vec<Tag> = sqlx::query_as!(
            TagRow,
            "SELECT t.id, t.user_id, t.name, t.color, t.parent_id, t.created_at \
             FROM tags t \
             JOIN highlight_tags ht ON ht.tag_id = t.id \
             WHERE ht.highlight_id = $1 AND t.user_id = $2 \
             ORDER BY t.name ASC",
            highlight_id.into_uuid(),
            user_id.into_uuid(),
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(map_sqlx_error)?
        .into_iter()
        .map(Tag::from)
        .collect();

        finish(tx, change, changed, tags, effects).await
    }
}

/// Rejects an add that would leave the target over the tag limit, and commits `effects` only
/// when the membership changed so that repeating a call emits nothing. An add that changed
/// nothing is never rejected: a target an import left over the limit can still be re-tagged
/// with what it already has.
async fn finish(
    mut tx: Transaction<'_, Postgres>,
    change: TagChange,
    changed: u64,
    tags: Vec<Tag>,
    effects: MutationSideEffects,
) -> Result<Vec<Tag>, AppError> {
    if change == TagChange::Add && changed > 0 && tags.len() > MAX_TAGS_PER_TARGET {
        return Err(AppError::Domain(too_many_tags()));
    }
    if changed > 0 {
        apply_mutation_side_effects_tx(&mut tx, effects).await?;
    }
    tx.commit().await.map_err(map_sqlx_error)?;
    Ok(tags)
}

fn uuids(tag_ids: &[TagId]) -> Vec<Uuid> {
    tag_ids.iter().map(|id| id.into_uuid()).collect()
}

fn not_found(entity: &'static str, id: String) -> AppError {
    AppError::Domain(DomainError::NotFound { entity, id })
}
