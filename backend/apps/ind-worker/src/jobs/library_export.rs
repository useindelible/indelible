use std::collections::HashSet;
use std::io::{Cursor, Write};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use chrono::{DateTime, Utc};
use ind_application::AppError;
use ind_application::handlers::library_export::markdown::{
    ExportedDocument, ExportedHighlight, file_stem, render,
};
use ind_application::repos::highlight::HighlightRepository;
use ind_application::repos::library_export::LibraryExportRepository;
use ind_application::repos::prepared_content::PreparedContentProvider;
use ind_application::storage::ObjectStorage;
use ind_domain::{
    GenericJobEnvelope, HighlightId, LIBRARY_EXPORT_MAX_BYTES, LibraryEntryWithDocument,
    LibraryExport, LibraryExportJob, UserId, job_types,
};
use ind_ingest::AssetBackedPreparedContentProvider;
use tokio::time::MissedTickBehavior;
use zip::write::SimpleFileOptions;

use crate::context::WorkerContext;

const PAGE_SIZE: u32 = 100;
const CLEANUP_INTERVAL: Duration = Duration::from_secs(3600);
const CLEANUP_BATCH: i64 = 100;

pub async fn dispatch_generic_job(
    ctx: &WorkerContext,
    envelope: GenericJobEnvelope,
) -> Result<Option<()>, AppError> {
    if envelope.job_type != job_types::LIBRARY_EXPORT_MARKDOWN {
        return Ok(None);
    }
    let job: LibraryExportJob =
        serde_json::from_value(envelope.payload).map_err(|e| AppError::Repository(Box::new(e)))?;
    handle_library_export(ctx, &job).await?;
    Ok(Some(()))
}

/// Why an export stops for good, as opposed to failing in a way a retry might fix.
struct Refused(String);

enum BuildError {
    Refused(Refused),
    Failed(AppError),
}

impl From<AppError> for BuildError {
    fn from(error: AppError) -> Self {
        Self::Failed(error)
    }
}

struct Archive {
    bytes: Vec<u8>,
    documents: i32,
}

/// Builds the ZIP for one export and records the outcome on its row.
///
/// A failure that a retry could fix leaves the row as it is and returns the error, so the
/// queue retries. If every retry fails, the row is settled by whoever next asks about it
/// after the stall deadline. A failure no retry can fix is written to the row at once.
pub async fn handle_library_export(
    ctx: &WorkerContext,
    job: &LibraryExportJob,
) -> Result<(), AppError> {
    let exports = ctx.library_export_repo.as_ref();
    let Some(export) = exports.mark_running(job.export_id, Utc::now()).await? else {
        return Ok(());
    };
    let Some(storage) = ctx.object_storage.as_ref() else {
        return exports
            .mark_failed(
                export.id,
                "this server has no object storage, so it cannot keep an export",
                Utc::now(),
            )
            .await;
    };

    let archive = match build_archive(ctx, &export).await {
        Ok(archive) => archive,
        Err(BuildError::Refused(Refused(reason))) => {
            return exports.mark_failed(export.id, &reason, Utc::now()).await;
        }
        Err(BuildError::Failed(error)) => return Err(error),
    };

    let object_key = export.archive_key();
    let uploaded = storage
        .upload(&object_key, "application/zip", Bytes::from(archive.bytes))
        .await?;
    let recorded = exports
        .mark_completed(
            export.id,
            &object_key,
            archive.documents,
            uploaded.size_bytes,
            Utc::now(),
        )
        .await?;
    if !recorded {
        // The export was failed as stalled while this ZIP was being built, so no row
        // points at it and nothing would ever serve or expire it.
        storage.delete(&object_key).await?;
    }
    Ok(())
}

async fn build_archive(ctx: &WorkerContext, export: &LibraryExport) -> Result<Archive, BuildError> {
    let highlights = ctx
        .highlight_repo
        .as_ref()
        .ok_or_else(|| AppError::ExternalService {
            service: "library-export".into(),
            message: "highlight repository is not configured".into(),
        })?;
    let content = AssetBackedPreparedContentProvider::new(
        ctx.document_repo.clone(),
        ctx.document_asset_repo.clone(),
        ctx.mila_config_repo.clone(),
        ctx.object_storage.clone(),
    );

    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut names = HashSet::new();
    let mut text_bytes = 0u64;
    let mut documents = 0i32;
    let mut cursor = None;

    loop {
        let page = ctx
            .library_repo
            .list_by_user(export.user_id, None, cursor, PAGE_SIZE)
            .await?;
        for item in &page.items {
            if !changed_since(item, export.updated_since) {
                continue;
            }
            let markdown = document_markdown(ctx, highlights.as_ref(), &content, item).await?;
            text_bytes += markdown.len() as u64;
            if text_bytes > LIBRARY_EXPORT_MAX_BYTES {
                return Err(BuildError::Refused(Refused(format!(
                    "the export is larger than {} MiB; export part of the library at a time \
                     with updated_since",
                    LIBRARY_EXPORT_MAX_BYTES / (1024 * 1024)
                ))));
            }
            let name = unique_name(&mut names, &item.document.title);
            zip.start_file(name, options).map_err(zip_error)?;
            zip.write_all(markdown.as_bytes()).map_err(io_error)?;
            documents += 1;
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }

    let bytes = zip.finish().map_err(zip_error)?.into_inner();
    Ok(Archive { bytes, documents })
}

fn changed_since(item: &LibraryEntryWithDocument, since: Option<DateTime<Utc>>) -> bool {
    since.is_none_or(|since| item.entry.updated_at.max(item.document.updated_at) >= since)
}

/// File systems that fold case would let `Notes.md` overwrite `notes.md` on extraction, so
/// names are compared without case.
fn unique_name(taken: &mut HashSet<String>, title: &str) -> String {
    let stem = file_stem(title);
    let mut name = format!("{stem}.md");
    let mut copy = 2;
    while !taken.insert(name.to_lowercase()) {
        name = format!("{stem} ({copy}).md");
        copy += 1;
    }
    name
}

async fn document_markdown(
    ctx: &WorkerContext,
    highlights: &dyn HighlightRepository,
    content: &AssetBackedPreparedContentProvider,
    item: &LibraryEntryWithDocument,
) -> Result<String, AppError> {
    let user_id: UserId = item.entry.user_id;
    let tags = ctx
        .tag_repo
        .list_by_library_entry(user_id, item.entry.id)
        .await?
        .into_iter()
        .map(|tag| tag.name)
        .collect();

    // A document whose stored text cannot be read is still worth exporting for its
    // metadata and highlights; refusing the whole library over one bad asset is not.
    let body = content
        .load_markdown_for_document(item.document.id)
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(
                document_id = %item.document.id,
                %error,
                "library export: document text unavailable, exporting without it"
            );
            None
        });

    let mut found = highlights
        .list_by_document(item.document.id, user_id)
        .await?;
    found.sort_by_key(|highlight| (highlight.created_at, highlight.id.into_uuid()));
    let ids: Vec<HighlightId> = found.iter().map(|highlight| highlight.id).collect();
    let mut tags_by_highlight = highlights.list_tags_for_highlights(&ids, user_id).await?;
    let mut exported = Vec::with_capacity(found.len());
    for highlight in found {
        let note = highlights.get_note(highlight.id, user_id).await?;
        exported.push(ExportedHighlight {
            note: note.map(|note| note.body),
            tags: tags_by_highlight
                .remove(&highlight.id)
                .unwrap_or_default()
                .into_iter()
                .map(|tag| tag.name)
                .collect(),
            text: highlight.text_content,
            color: highlight.color,
            created_at: highlight.created_at,
        });
    }

    Ok(render(&ExportedDocument {
        document: &item.document,
        entry: &item.entry,
        tags,
        body,
        highlights: exported,
    }))
}

fn zip_error(error: zip::result::ZipError) -> AppError {
    AppError::Repository(Box::new(error))
}

fn io_error(error: std::io::Error) -> AppError {
    AppError::Repository(Box::new(error))
}

pub async fn run_export_cleanup_loop(
    exports: Arc<dyn LibraryExportRepository>,
    storage: Arc<dyn ObjectStorage>,
) {
    let mut interval = tokio::time::interval(CLEANUP_INTERVAL);
    interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        interval.tick().await;
        match remove_expired_exports(exports.as_ref(), storage.as_ref(), Utc::now()).await {
            Ok(removed) => tracing::info!(removed, "library export cleanup: removed expired"),
            Err(error) => tracing::error!(%error, "library export cleanup failed"),
        }
    }
}

/// Removes exports past their retention: the ZIP first, then the row, so a failed delete
/// leaves the row behind to be tried again instead of an object nothing points at. The ZIP
/// is removed by its derived key whether or not the row recorded one, which also clears an
/// upload whose worker died before it could record it.
pub async fn remove_expired_exports(
    exports: &dyn LibraryExportRepository,
    storage: &dyn ObjectStorage,
    now: DateTime<Utc>,
) -> Result<u64, AppError> {
    let mut removed = 0;
    loop {
        let expired = exports.list_expired(now, CLEANUP_BATCH).await?;
        let batch = expired.len();
        for export in expired {
            storage.delete(&export.archive_key()).await?;
            exports.delete(export.id).await?;
            removed += 1;
        }
        if (batch as i64) < CLEANUP_BATCH {
            return Ok(removed);
        }
    }
}
