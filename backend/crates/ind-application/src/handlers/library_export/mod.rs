use std::sync::Arc;

use chrono::{DateTime, SubsecRound, Utc};
use futures::future::BoxFuture;
use ind_domain::{
    DomainError, LIBRARY_EXPORT_STALL_AFTER, LIBRARY_EXPORT_STALLED, LibraryExport,
    LibraryExportId, LibraryExportStatus, UserId,
};

use crate::AppError;
use crate::ports::{
    ExportLinks, LibraryExportFile, LibraryExportOperations, LibraryExportRequested,
    LibraryExportView,
};
use crate::repos::library_export::{LibraryExportRepository, LibraryExportStart};

pub mod markdown;

pub struct LibraryExportService {
    exports: Arc<dyn LibraryExportRepository>,
    links: Arc<dyn ExportLinks>,
}

impl LibraryExportService {
    pub fn new(exports: Arc<dyn LibraryExportRepository>, links: Arc<dyn ExportLinks>) -> Self {
        Self { exports, links }
    }

    fn view(&self, export: LibraryExport, now: DateTime<Utc>) -> LibraryExportView {
        let downloadable = export.status == LibraryExportStatus::Completed
            && export.object_key.is_some()
            && export.expires_at > now;
        LibraryExportView {
            download_url: downloadable.then(|| self.links.download_url(export.id)),
            export,
        }
    }
}

fn not_found(export_id: LibraryExportId) -> AppError {
    AppError::Domain(DomainError::NotFound {
        entity: "library_export",
        id: export_id.to_string(),
    })
}

impl LibraryExportOperations for LibraryExportService {
    fn start(
        &self,
        user_id: UserId,
        updated_since: Option<DateTime<Utc>>,
    ) -> BoxFuture<'_, Result<LibraryExportRequested, AppError>> {
        Box::pin(async move {
            let now = Utc::now();
            // The database keeps microseconds; comparing against what it stored needs the
            // same precision on this side.
            let updated_since = updated_since.map(|since| since.trunc_subsecs(6));
            let (export, created) = match self.exports.start(user_id, updated_since, now).await? {
                LibraryExportStart::Started(export) => (export, true),
                LibraryExportStart::AlreadyActive(export)
                    if export.updated_since == updated_since =>
                {
                    (export, false)
                }
                LibraryExportStart::AlreadyActive(export) => {
                    return Err(AppError::Domain(DomainError::Conflict {
                        entity: "library_export",
                        message: format!(
                            "export {} is still being built; wait for it to finish before \
                             starting a different one",
                            export.id
                        ),
                    }));
                }
            };
            Ok(LibraryExportRequested {
                view: self.view(export, now),
                created,
            })
        })
    }

    fn status(
        &self,
        user_id: UserId,
        export_id: LibraryExportId,
    ) -> BoxFuture<'_, Result<LibraryExportView, AppError>> {
        Box::pin(async move {
            let now = Utc::now();
            let mut export = self
                .exports
                .find_for_user(user_id, export_id)
                .await?
                .ok_or_else(|| not_found(export_id))?;

            // A job that died with its worker never reports back. Whoever asks after the
            // deadline settles it, so the caller is told to start again instead of waiting
            // on an export nothing is building.
            if export.status.is_active() && export.created_at + LIBRARY_EXPORT_STALL_AFTER < now {
                self.exports
                    .mark_failed(export_id, LIBRARY_EXPORT_STALLED, now)
                    .await?;
                export = self
                    .exports
                    .find_for_user(user_id, export_id)
                    .await?
                    .ok_or_else(|| not_found(export_id))?;
            }
            Ok(self.view(export, now))
        })
    }

    fn file(
        &self,
        export_id: LibraryExportId,
        expires: u64,
        signature: String,
    ) -> BoxFuture<'_, Result<LibraryExportFile, AppError>> {
        Box::pin(async move {
            if !self.links.verify(export_id, expires, &signature) {
                return Err(AppError::Forbidden);
            }
            let export = self
                .exports
                .find(export_id)
                .await?
                .filter(|export| export.expires_at > Utc::now())
                .ok_or_else(|| not_found(export_id))?;
            let object_key = export.object_key.ok_or_else(|| not_found(export_id))?;
            Ok(LibraryExportFile {
                object_key,
                file_name: format!(
                    "indelible-export-{}.zip",
                    export.created_at.format("%Y%m%d-%H%M%S")
                ),
            })
        })
    }
}
