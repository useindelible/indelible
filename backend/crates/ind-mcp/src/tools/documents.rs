use ind_application::AppError;
use ind_application::repos::Cursor;
use ind_domain::{DocumentRef, DomainError, LibraryEntryWithDocument, TriageState, UserId};
use ind_mcp_types::{
    BulkResult, DocumentSummary, ListDocumentsInput, ListDocumentsOutput, Location,
    MoveDocumentsInput, SearchDocumentsInput, SearchDocumentsOutput, SearchMode, SearchResult,
};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::{check_bulk_size, page_size};
use crate::access::{ReadAccess, WriteAccess};
use crate::errors::{ToolError, item_result};
use crate::server::McpServer;

fn location(state: TriageState) -> Location {
    match state {
        TriageState::Inbox => Location::Inbox,
        TriageState::Later => Location::Later,
        TriageState::Archive => Location::Archive,
    }
}

pub(super) fn triage_state(location: Location) -> TriageState {
    match location {
        Location::Inbox => TriageState::Inbox,
        Location::Later => TriageState::Later,
        Location::Archive => TriageState::Archive,
    }
}

pub(super) fn summary(saved: LibraryEntryWithDocument) -> DocumentSummary {
    let LibraryEntryWithDocument {
        entry,
        document,
        progress_percent,
        ..
    } = saved;
    DocumentSummary {
        id: document.id.to_string(),
        library_id: entry.id.to_string(),
        title: document.title,
        author: document.author,
        url: document.canonical_url.or(document.original_url),
        excerpt: document.excerpt,
        location: location(entry.triage_state),
        favorite: entry.is_favorite,
        shortlisted: entry.is_shortlisted,
        word_count: document.word_count,
        reading_time_minutes: document.reading_time_minutes,
        reading_progress: progress_percent,
        saved_at: entry.saved_at.to_rfc3339(),
        updated_at: entry.updated_at.to_rfc3339(),
        published_at: document.published_at.map(|at| at.to_rfc3339()),
    }
}

impl McpServer {
    /// Resolves one item of a bulk call. Unlike `saved_document`, a miss is a typed
    /// not-found, so the item is reported as such instead of failing the call.
    pub(super) async fn bulk_item(
        &self,
        user_id: UserId,
        document: &str,
    ) -> Result<LibraryEntryWithDocument, AppError> {
        let reference: DocumentRef = document.parse()?;
        let saved = self.ports.library.resolve(user_id, reference).await?;
        saved.ok_or_else(|| {
            AppError::Domain(DomainError::NotFound {
                entity: "saved document",
                id: document.to_owned(),
            })
        })
    }

    async fn move_document(
        &self,
        user_id: UserId,
        document: &str,
        state: TriageState,
    ) -> Result<(), AppError> {
        let saved = self.bulk_item(user_id, document).await?;
        self.ports
            .library
            .set_triage(user_id, saved.entry.id, state)
            .await?;
        Ok(())
    }
}

#[tool_router(router = document_tools, vis = "pub(crate)")]
impl McpServer {
    #[tool(
        description = "Move saved documents to the inbox, later or archive. Each document is moved on its own and reported in results, so some can succeed while others fail; repeating the call is safe.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    async fn move_documents(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<MoveDocumentsInput>,
    ) -> Result<Json<BulkResult>, ToolError> {
        check_bulk_size(input.documents.len())?;
        let state = triage_state(input.location);

        let mut results = Vec::with_capacity(input.documents.len());
        for document in input.documents {
            let outcome = self.move_document(user_id, &document, state).await;
            results.push(item_result(document, outcome));
        }
        Ok(Json(BulkResult::new(results)))
    }

    #[tool(
        description = "List saved documents, newest first. Filter by location (inbox, later or archive) or omit it for the whole library. Returns metadata only; page with next_cursor.",
        annotations(read_only_hint = true)
    )]
    async fn list_documents(
        &self,
        ReadAccess(user_id): ReadAccess,
        Parameters(input): Parameters<ListDocumentsInput>,
    ) -> Result<Json<ListDocumentsOutput>, ToolError> {
        let page = self
            .ports
            .library
            .list(
                user_id,
                input.location.map(triage_state),
                input.cursor.map(Cursor),
                page_size(input.limit, 25, 100),
            )
            .await?;

        Ok(Json(ListDocumentsOutput {
            documents: page.items.into_iter().map(summary).collect(),
            next_cursor: page.next_cursor.map(|cursor| cursor.0),
        }))
    }

    #[tool(
        description = "Search the text and titles of saved documents. Returns the best matches with the passage that matched; page with next_cursor.",
        annotations(read_only_hint = true)
    )]
    async fn search_documents(
        &self,
        ReadAccess(user_id): ReadAccess,
        Parameters(input): Parameters<SearchDocumentsInput>,
    ) -> Result<Json<SearchDocumentsOutput>, ToolError> {
        let query = input.query.trim();
        if query.is_empty() {
            return Err(ToolError::new("query must not be empty"));
        }

        let quota = self.ports.search.consume_search_limit(user_id).await?;
        if !quota.allowed {
            return Err(ToolError::new(format!(
                "search rate limit reached; retry in {} seconds",
                quota.retry_after_secs.unwrap_or(60)
            )));
        }

        let page = self
            .ports
            .search
            .search(
                user_id,
                query.to_owned(),
                input.cursor,
                page_size(input.limit, 20, 50),
            )
            .await?;

        Ok(Json(SearchDocumentsOutput {
            mode: SearchMode::Keyword,
            // Feed previews match too but are not documents yet, so they have
            // nothing the other tools could act on.
            results: page
                .results
                .into_iter()
                .filter_map(|hit| {
                    Some(SearchResult {
                        id: hit.document_id?.to_string(),
                        title: hit.title,
                        snippet: hit.snippet,
                        url: hit.url,
                        score: hit.score,
                        saved_at: hit.saved_at.to_rfc3339(),
                    })
                })
                .collect(),
            next_cursor: page.next_cursor,
        }))
    }
}
