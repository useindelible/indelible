use std::sync::Arc;

use crate::config::ServerConfig;
use ind_application::ports::{
    DocumentContentOperations, ExtensionSaveOperations, LibraryExportOperations,
};
use ind_application::repos::mila_config::MilaConfigRepository;
use ind_application::storage::ObjectStorage;
use ind_http_api::routes::asset_urls::SignedExportLinks;
use ind_ingest::{AssetBackedPreparedContentProvider, AssetPassageFinder};
use ind_persistence::repos::{
    PgDocumentAssetRepository, PgDocumentLifecycle, PgDocumentRepository,
    PgLibraryExportRepository, PgUserPreferencesRepository,
};

pub(super) struct StorageServices {
    pub storage: Option<Arc<dyn ObjectStorage>>,
}

pub(super) async fn build_storage_services(
    config: &ServerConfig,
) -> anyhow::Result<StorageServices> {
    if !config.storage.s3_enabled {
        tracing::info!("S3 storage disabled by configuration");
        return Ok(StorageServices { storage: None });
    }

    let s3 = ind_persistence::storage::S3Client::from_config(config.storage.s3_config()?);
    let storage: Arc<dyn ObjectStorage> = Arc::new(s3);
    tracing::info!(
        mode = ?config.storage.asset_serving_mode,
        "S3 storage configured with asset serving"
    );
    Ok(StorageServices {
        storage: Some(storage),
    })
}

pub(super) fn build_extension_save_ops(
    pool: &sqlx::PgPool,
    storage: Option<&Arc<dyn ObjectStorage>>,
    url_guard: Arc<dyn ind_application::ports::OutboundUrlGuard>,
) -> Option<Arc<dyn ExtensionSaveOperations>> {
    if let Some(s3_client) = storage {
        let save_service = ind_application::ExtensionSaveService::new(
            Arc::new(PgDocumentLifecycle::new(pool.clone())),
            Arc::new(PgDocumentAssetRepository::new(pool.clone())),
            s3_client.clone(),
            Arc::new(PgUserPreferencesRepository::new(pool.clone())),
            url_guard,
        );
        tracing::info!("extension save service initialized with S3");
        Some(Arc::new(save_service))
    } else {
        tracing::warn!("S3 not configured — extension save endpoints will return 400");
        None
    }
}

/// Exports are files in object storage, so without storage there is nothing to offer.
pub(super) fn build_library_export_ops(
    pool: &sqlx::PgPool,
    storage: Option<&Arc<dyn ObjectStorage>>,
    base_url: &str,
    server_secret: &[u8],
) -> Option<Arc<dyn LibraryExportOperations>> {
    storage?;
    Some(Arc::new(ind_application::LibraryExportService::new(
        Arc::new(PgLibraryExportRepository::new(pool.clone())),
        Arc::new(SignedExportLinks::new(base_url, server_secret)),
    )))
}

/// Document text is read from stored assets, so it exists only with object storage.
pub(super) fn build_document_content_ops(
    pool: &sqlx::PgPool,
    storage: Option<&Arc<dyn ObjectStorage>>,
    mila_config: Arc<dyn MilaConfigRepository>,
) -> Option<Arc<dyn DocumentContentOperations>> {
    let storage = storage?;
    let documents = Arc::new(PgDocumentRepository::new(pool.clone()));
    let assets = Arc::new(PgDocumentAssetRepository::new(pool.clone()));
    let provider = AssetBackedPreparedContentProvider::new(
        documents.clone(),
        assets.clone(),
        mila_config,
        Some(storage.clone()),
    );
    Some(Arc::new(ind_application::DocumentContentService::new(
        documents,
        Arc::new(provider),
        Arc::new(AssetPassageFinder::new(assets, storage.clone())),
    )))
}
