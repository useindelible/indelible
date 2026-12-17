//! Places quoted passages in a document as its reader shows it, from the stored assets the
//! reader itself loads.
//!
//! Reading runs on the blocking pool: a user's upload can take a while to parse, and the
//! async workers that serve requests must not wait on it. At most [`PARALLEL_READS`]
//! documents are read at once, and a read that outlasts [`READ_TIMEOUT`] is answered as
//! too slow while it finishes in the background, still holding its place in the limit.

mod epub;
mod html;
mod pdf;
mod pdf_geometry;
mod pdf_letters;
mod text;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ind_application::AppError;
use ind_application::passages::{PassageQuery, QuoteSearch};
use ind_application::repos::document_asset::DocumentAssetRepository;
use ind_application::repos::prepared_content::PassageFinder;
use ind_application::storage::ObjectStorage;
use ind_domain::{ArchiveAssetStatus, DocumentAsset, DocumentId, DocumentType};
use tokio::sync::Semaphore;

const PARALLEL_READS: usize = 2;
const READ_TIMEOUT: Duration = Duration::from_secs(20);

pub struct AssetPassageFinder {
    assets: Arc<dyn DocumentAssetRepository>,
    storage: Arc<dyn ObjectStorage>,
    reads: Arc<Semaphore>,
}

impl AssetPassageFinder {
    pub fn new(assets: Arc<dyn DocumentAssetRepository>, storage: Arc<dyn ObjectStorage>) -> Self {
        Self {
            assets,
            storage,
            reads: Arc::new(Semaphore::new(PARALLEL_READS)),
        }
    }

    /// Runs `read` on the blocking pool once a place in the limit is free. `None` when the
    /// wait and the read together outlast the timeout.
    async fn read<T: Send + 'static>(
        &self,
        read: impl FnOnce() -> T + Send + 'static,
    ) -> Result<Option<T>, AppError> {
        let reads = self.reads.clone();
        let reading = async move {
            let place = reads.acquire_owned().await.map_err(blocked)?;
            tokio::task::spawn_blocking(move || {
                let _place = place;
                read()
            })
            .await
            .map_err(blocked)
        };
        match tokio::time::timeout(READ_TIMEOUT, reading).await {
            Ok(result) => result.map(Some),
            Err(_) => Ok(None),
        }
    }
}

fn blocked(error: impl std::error::Error) -> AppError {
    AppError::ExternalService {
        service: "document reader".into(),
        message: error.to_string(),
    }
}

/// What the reader of a document has to show, or why it shows nothing yet.
enum Source<T> {
    Ready(T),
    Preparing,
    NoText,
}

/// The state of the asset a reader shows, judged from the asset rows that could hold it.
fn readiness<'a>(assets: impl IntoIterator<Item = &'a DocumentAsset>) -> Source<&'a DocumentAsset> {
    let candidates: Vec<_> = assets.into_iter().collect();
    if let Some(ready) = candidates.iter().find(|asset| {
        matches!(
            asset.status,
            ArchiveAssetStatus::Completed | ArchiveAssetStatus::Degraded
        ) && !asset.s3_key.trim().is_empty()
    }) {
        return Source::Ready(ready);
    }
    let preparing = candidates.is_empty()
        || candidates
            .iter()
            .any(|asset| asset.status == ArchiveAssetStatus::Pending);
    if preparing {
        Source::Preparing
    } else {
        Source::NoText
    }
}

#[async_trait]
impl PassageFinder for AssetPassageFinder {
    async fn find_passages(
        &self,
        document_id: DocumentId,
        document_type: DocumentType,
        queries: Vec<PassageQuery>,
    ) -> Result<QuoteSearch, AppError> {
        let assets = self.assets.find_by_document(document_id).await?;
        let storage = &self.storage;
        match document_type {
            DocumentType::Book => {
                let source = epub::load(&assets, storage).await?;
                self.search(source, move |chapters| epub::search(chapters, &queries))
                    .await
            }
            DocumentType::Pdf => {
                let source = pdf::load(&assets, storage).await?;
                self.search(source, move |bytes| pdf::search(&bytes, &queries))
                    .await
            }
            DocumentType::Article
            | DocumentType::Email
            | DocumentType::Tweet
            | DocumentType::Video
            | DocumentType::Podcast => {
                let source = html::load(&assets, storage).await?;
                self.search(source, move |html| html::search(&html, &queries))
                    .await
            }
        }
    }
}

impl AssetPassageFinder {
    async fn search<T: Send + 'static>(
        &self,
        source: Source<T>,
        search: impl FnOnce(T) -> QuoteSearch + Send + 'static,
    ) -> Result<QuoteSearch, AppError> {
        let loaded = match source {
            Source::Ready(loaded) => loaded,
            Source::Preparing => return Ok(QuoteSearch::Preparing),
            Source::NoText => return Ok(QuoteSearch::NoText),
        };
        Ok(self
            .read(move || search(loaded))
            .await?
            .unwrap_or(QuoteSearch::TooSlow))
    }
}
