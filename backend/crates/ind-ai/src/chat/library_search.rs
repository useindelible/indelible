use ind_application::AppError;
use ind_application::ports::LibrarySearch;
use ind_application::repos::content_vector::{CrossDocumentFtsQuery, CrossDocumentVectorQuery};
use ind_domain::UserId;
use tracing::warn;

use super::MilaChatService;
use super::fusion::{MAX_PER_SECTION, apply_diversity_cap, reciprocal_rank_fusion};

/// Candidates fetched per result wanted, so that keeping one passage per document still
/// leaves enough documents to fill the page.
const CANDIDATES_PER_RESULT: i64 = 4;

impl MilaChatService {
    /// Document search over the whole library. Unlike a chat turn, a failing keyword
    /// search is an error here: without it there is nothing to rank. A failing embedding
    /// provider only costs the semantic half, and the result says so.
    pub async fn search_library(
        &self,
        user_id: UserId,
        query: &str,
        limit: u32,
    ) -> Result<Option<LibrarySearch>, AppError> {
        let Some(config) = self
            .mila_config_repo
            .get_by_user(user_id)
            .await?
            .filter(|config| config.enabled)
        else {
            return Ok(None);
        };
        let candidates = i64::from(limit.max(1)).saturating_mul(CANDIDATES_PER_RESULT);

        let keyword_query = CrossDocumentFtsQuery {
            user_id,
            text_query: query.to_owned(),
            limit: candidates,
        };
        let (keyword_hits, embedding) = futures::join!(
            self.content_vector_repo.fts_cross_document(&keyword_query),
            self.embed_query(&config, user_id, query),
        );
        let keyword_hits = keyword_hits?;

        let semantic_hits = match embedding {
            Ok(query_embedding) => {
                let semantic_query = CrossDocumentVectorQuery {
                    user_id,
                    query_embedding,
                    embedding_model: config.embedding_model.clone(),
                    embedding_dim: config.embedding_dim,
                    section_kind: None,
                    limit: candidates,
                };
                self.content_vector_repo
                    .search_cross_document(&semantic_query)
                    .await
                    .inspect_err(|error| warn!(%error, "semantic library search failed"))
                    .ok()
            }
            Err(error) => {
                warn!(%error, "query embedding failed; ranking keyword matches only");
                None
            }
        };
        // A library with nothing embedded yet answers the vector query with no rows. That
        // ranking is keyword-only, and callers are told so.
        let semantic = semantic_hits.as_ref().is_some_and(|hits| !hits.is_empty());

        let fused = reciprocal_rank_fusion(
            semantic_hits.unwrap_or_default(),
            keyword_hits,
            MAX_PER_SECTION,
        );
        Ok(Some(LibrarySearch {
            hits: apply_diversity_cap(fused, 1, limit.max(1) as usize),
            semantic,
        }))
    }
}
