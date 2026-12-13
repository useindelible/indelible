use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use ind_application::AppError;
use ind_application::repos::library_export::{LibraryExportRepository, LibraryExportStart};
use ind_application::repos::lifecycle_outbox::library_export_outbox;
use ind_domain::{
    LIBRARY_EXPORT_RETENTION, LIBRARY_EXPORT_STALL_AFTER, LIBRARY_EXPORT_STALLED, LibraryExport,
    LibraryExportId, LibraryExportJob, LibraryExportStatus, UserId,
};

use super::write_helpers::enqueue_outbox_tx;

pub struct PgLibraryExportRepository {
    pool: PgPool,
}

impl PgLibraryExportRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

struct ExportRow {
    id: Uuid,
    user_id: Uuid,
    status: String,
    updated_since: Option<DateTime<Utc>>,
    document_count: i32,
    size_bytes: Option<i64>,
    object_key: Option<String>,
    error: Option<String>,
    created_at: DateTime<Utc>,
    started_at: Option<DateTime<Utc>>,
    finished_at: Option<DateTime<Utc>>,
    expires_at: DateTime<Utc>,
}

impl TryFrom<ExportRow> for LibraryExport {
    type Error = AppError;

    fn try_from(row: ExportRow) -> Result<Self, Self::Error> {
        let status: LibraryExportStatus = row
            .status
            .parse()
            .map_err(|message: String| AppError::Repository(message.into()))?;
        Ok(Self {
            id: LibraryExportId::from_uuid(row.id),
            user_id: UserId::from_uuid(row.user_id),
            status,
            updated_since: row.updated_since,
            document_count: row.document_count,
            size_bytes: row.size_bytes,
            object_key: row.object_key,
            error: row.error,
            created_at: row.created_at,
            started_at: row.started_at,
            finished_at: row.finished_at,
            expires_at: row.expires_at,
        })
    }
}

fn map_err(err: sqlx::Error) -> AppError {
    super::map_sqlx_error("library_export", "library export conflict", err)
}

#[async_trait::async_trait]
impl LibraryExportRepository for PgLibraryExportRepository {
    async fn start(
        &self,
        user_id: UserId,
        updated_since: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Result<LibraryExportStart, AppError> {
        let mut tx = self.pool.begin().await.map_err(map_err)?;

        sqlx::query!(
            "UPDATE library_exports \
             SET status = 'failed', error = $3, finished_at = $2 \
             WHERE user_id = $1 \
             AND status = ANY (ARRAY['pending', 'running']) \
             AND COALESCE(started_at, created_at) < $4",
            user_id.as_uuid(),
            now,
            LIBRARY_EXPORT_STALLED,
            now - LIBRARY_EXPORT_STALL_AFTER,
        )
        .execute(&mut *tx)
        .await
        .map_err(map_err)?;

        let id = LibraryExportId::new();
        let inserted = sqlx::query_as!(
            ExportRow,
            "INSERT INTO library_exports \
             (id, user_id, status, updated_since, created_at, expires_at) \
             VALUES ($1, $2, 'pending', $3, $4, $5) \
             ON CONFLICT (user_id) WHERE status = ANY (ARRAY['pending', 'running']) \
             DO NOTHING \
             RETURNING id, user_id, status, updated_since, document_count, size_bytes, \
             object_key, error, created_at, started_at, finished_at, expires_at",
            id.as_uuid(),
            user_id.as_uuid(),
            updated_since,
            now,
            now + LIBRARY_EXPORT_RETENTION,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_err)?;

        let started = match inserted {
            Some(row) => {
                let job = LibraryExportJob {
                    user_id,
                    export_id: id,
                };
                enqueue_outbox_tx(&mut tx, &library_export_outbox(&job, now)).await?;
                LibraryExportStart::Started(row.try_into()?)
            }
            None => {
                let active = sqlx::query_as!(
                    ExportRow,
                    "SELECT id, user_id, status, updated_since, document_count, size_bytes, \
                     object_key, error, created_at, started_at, finished_at, expires_at \
                     FROM library_exports \
                     WHERE user_id = $1 AND status = ANY (ARRAY['pending', 'running'])",
                    user_id.as_uuid(),
                )
                .fetch_one(&mut *tx)
                .await
                .map_err(map_err)?;
                LibraryExportStart::AlreadyActive(active.try_into()?)
            }
        };
        tx.commit().await.map_err(map_err)?;
        Ok(started)
    }

    async fn find_for_user(
        &self,
        user_id: UserId,
        id: LibraryExportId,
    ) -> Result<Option<LibraryExport>, AppError> {
        sqlx::query_as!(
            ExportRow,
            "SELECT id, user_id, status, updated_since, document_count, size_bytes, \
             object_key, error, created_at, started_at, finished_at, expires_at \
             FROM library_exports WHERE id = $1 AND user_id = $2",
            id.as_uuid(),
            user_id.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn find(&self, id: LibraryExportId) -> Result<Option<LibraryExport>, AppError> {
        sqlx::query_as!(
            ExportRow,
            "SELECT id, user_id, status, updated_since, document_count, size_bytes, \
             object_key, error, created_at, started_at, finished_at, expires_at \
             FROM library_exports WHERE id = $1",
            id.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn mark_running(
        &self,
        id: LibraryExportId,
        now: DateTime<Utc>,
    ) -> Result<Option<LibraryExport>, AppError> {
        sqlx::query_as!(
            ExportRow,
            "UPDATE library_exports \
             SET status = 'running', started_at = COALESCE(started_at, $2) \
             WHERE id = $1 AND status = ANY (ARRAY['pending', 'running']) \
             RETURNING id, user_id, status, updated_since, document_count, size_bytes, \
             object_key, error, created_at, started_at, finished_at, expires_at",
            id.as_uuid(),
            now,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(map_err)?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn mark_completed(
        &self,
        id: LibraryExportId,
        object_key: &str,
        document_count: i32,
        size_bytes: i64,
        now: DateTime<Utc>,
    ) -> Result<bool, AppError> {
        let claimed = sqlx::query!(
            "UPDATE library_exports \
             SET status = 'completed', object_key = $2, document_count = $3, \
             size_bytes = $4, finished_at = $5, error = NULL \
             WHERE id = $1 AND status = 'running'",
            id.as_uuid(),
            object_key,
            document_count,
            size_bytes,
            now,
        )
        .execute(&self.pool)
        .await
        .map_err(map_err)?
        .rows_affected();
        Ok(claimed == 1)
    }

    async fn mark_failed(
        &self,
        id: LibraryExportId,
        error: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        sqlx::query!(
            "UPDATE library_exports \
             SET status = 'failed', error = $2, finished_at = $3 \
             WHERE id = $1 AND status = ANY (ARRAY['pending', 'running'])",
            id.as_uuid(),
            error,
            now,
        )
        .execute(&self.pool)
        .await
        .map_err(map_err)?;
        Ok(())
    }

    async fn list_expired(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<LibraryExport>, AppError> {
        sqlx::query_as!(
            ExportRow,
            "SELECT id, user_id, status, updated_since, document_count, size_bytes, \
             object_key, error, created_at, started_at, finished_at, expires_at \
             FROM library_exports WHERE expires_at < $1 ORDER BY expires_at LIMIT $2",
            now,
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_err)?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }

    async fn delete(&self, id: LibraryExportId) -> Result<(), AppError> {
        sqlx::query!("DELETE FROM library_exports WHERE id = $1", id.as_uuid())
            .execute(&self.pool)
            .await
            .map_err(map_err)?;
        Ok(())
    }
}
