use super::*;
use ind_domain::SearchHit;

/// What Mila's retrieval found in the library for a query.
#[derive(Debug, Clone)]
pub struct LibrarySearch {
    /// The best passage of each matching document, best first.
    pub hits: Vec<SearchHit>,
    /// False when the embedding provider could not be reached, so only keyword matches
    /// were ranked.
    pub semantic: bool,
}

pub trait MilaChatPort: Send + Sync {
    fn stream_chat(
        &self,
        user_id: UserId,
        request: MilaStreamRequest,
    ) -> BoxFuture<'_, Result<MilaStreamOutputStream, AppError>>;

    /// Ranks the library against `query` by meaning as well as by keyword, the way a chat
    /// turn gathers its sources. `None` when Mila is switched off for the user; the query
    /// is then never sent to an embedding provider.
    fn search_library(
        &self,
        user_id: UserId,
        query: String,
        limit: u32,
    ) -> BoxFuture<'_, Result<Option<LibrarySearch>, AppError>>;
}
