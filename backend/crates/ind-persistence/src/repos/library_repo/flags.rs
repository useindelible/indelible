//! Setting favorite and shortlist to a stated value, where the toggles flip whatever is there.

use ind_application::AppError;
use ind_application::event_intents::library_entry_favorite_changed;
use ind_application::repos::library::LibraryFlag;
use ind_domain::{DomainError, LibraryEntry, LibraryEntryId, UserId};

use super::PgLibraryRepository;
use super::rows::{LibraryEntryRow, map_library_error};
use crate::repos::write_helpers::apply_mutation_side_effects_tx;
use ind_application::repos::event::MutationSideEffects;

impl PgLibraryRepository {
    pub(super) async fn set_flag_impl(
        &self,
        id: LibraryEntryId,
        user_id: UserId,
        flag: LibraryFlag,
        value: bool,
    ) -> Result<LibraryEntry, AppError> {
        let mut tx = self.pool.begin().await.map_err(map_library_error)?;

        // Reading under a row lock tells a real change from a repeat, so a repeated call
        // neither bumps `updated_at` nor emits a second event.
        let current = sqlx::query_as!(
            LibraryEntryRow,
            "SELECT id, user_id, document_id, saved_at, triage_state, is_favorite, \
                    is_shortlisted, deleted_at, source, source_delivery_id, created_at, \
                    updated_at \
             FROM library_entries \
             WHERE id = $1 AND user_id = $2 AND deleted_at IS NULL \
             FOR UPDATE",
            id.into_uuid(),
            user_id.into_uuid(),
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_library_error)?
        .ok_or_else(|| {
            AppError::Domain(DomainError::NotFound {
                entity: "LibraryEntry",
                id: id.to_string(),
            })
        })?;

        let already_set = match flag {
            LibraryFlag::Favorite => current.is_favorite == value,
            LibraryFlag::Shortlisted => current.is_shortlisted == value,
        };
        if already_set {
            return current.into_entry();
        }

        let row = match flag {
            LibraryFlag::Favorite => {
                sqlx::query_as!(
                    LibraryEntryRow,
                    "UPDATE library_entries SET is_favorite = $2, updated_at = now() \
                 WHERE id = $1 \
                 RETURNING id, user_id, document_id, saved_at, triage_state, is_favorite, \
                           is_shortlisted, deleted_at, source, source_delivery_id, created_at, \
                           updated_at",
                    id.into_uuid(),
                    value,
                )
                .fetch_one(&mut *tx)
                .await
            }
            LibraryFlag::Shortlisted => {
                sqlx::query_as!(
                    LibraryEntryRow,
                    "UPDATE library_entries SET is_shortlisted = $2, updated_at = now() \
                 WHERE id = $1 \
                 RETURNING id, user_id, document_id, saved_at, triage_state, is_favorite, \
                           is_shortlisted, deleted_at, source, source_delivery_id, created_at, \
                           updated_at",
                    id.into_uuid(),
                    value,
                )
                .fetch_one(&mut *tx)
                .await
            }
        }
        .map_err(map_library_error)?;

        let entry = row.into_entry()?;
        // The event catalog has a favorite event and none for the shortlist.
        if flag == LibraryFlag::Favorite {
            let effects =
                MutationSideEffects::with_event(library_entry_favorite_changed(user_id, &entry));
            apply_mutation_side_effects_tx(&mut tx, effects).await?;
        }
        tx.commit().await.map_err(map_library_error)?;
        Ok(entry)
    }
}
