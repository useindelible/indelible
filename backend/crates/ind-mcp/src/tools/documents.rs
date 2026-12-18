use ind_application::AppError;
use ind_domain::{
    DocumentRef, DocumentType, DomainError, FilterNode, FilterOp, LibraryEntryWithDocument,
    PUBLIC_SEARCH_QUERY_MAX_CHARS, SearchHit, TriageState, UserId,
};
use ind_mcp_types::{
    BulkResult, DocumentKind, DocumentSummary, ListDocumentsInput, ListDocumentsOutput, Location,
    MoveDocumentsInput, SearchDocumentsInput, SearchDocumentsOutput, SearchMode, SearchResult,
    SearchSection,
};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::{check_bulk_size, page_size};
use crate::access::{AiAccess, ReadAccess, WriteAccess};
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

fn kind(document_type: DocumentType) -> DocumentKind {
    match document_type {
        DocumentType::Article => DocumentKind::Article,
        DocumentType::Book => DocumentKind::Book,
        DocumentType::Email => DocumentKind::Email,
        DocumentType::Pdf => DocumentKind::Pdf,
        DocumentType::Tweet => DocumentKind::Tweet,
        DocumentType::Video => DocumentKind::Video,
        DocumentType::Podcast => DocumentKind::Podcast,
    }
}

fn document_type(kind: DocumentKind) -> DocumentType {
    match kind {
        DocumentKind::Article => DocumentType::Article,
        DocumentKind::Book => DocumentType::Book,
        DocumentKind::Email => DocumentType::Email,
        DocumentKind::Pdf => DocumentType::Pdf,
        DocumentKind::Tweet => DocumentType::Tweet,
        DocumentKind::Video => DocumentType::Video,
        DocumentKind::Podcast => DocumentType::Podcast,
    }
}

/// The list filters as the filter expression smart lists use, so the tool and the app
/// read the library through the same query.
fn list_filter(input: &ListDocumentsInput) -> FilterNode {
    let condition = |field: &str, op: FilterOp, value: serde_json::Value| FilterNode::Condition {
        field: field.to_owned(),
        op,
        value,
    };
    let equals = |field: &str, value: serde_json::Value| condition(field, FilterOp::Eq, value);

    let conditions = [
        input
            .location
            .map(|location| equals("triage_state", triage_state(location).as_str().into())),
        input
            .tag
            .as_deref()
            .map(|tag| equals("tag", tag.trim().into())),
        input
            .kind
            .map(|kind| equals("item_type", document_type(kind).as_str().into())),
        input
            .favorite
            .map(|value| equals("is_favorite", value.into())),
        input
            .shortlisted
            .map(|value| equals("is_shortlisted", value.into())),
        input.read.map(|value| equals("is_read", value.into())),
        input
            .updated_since
            .as_deref()
            .map(|since| condition("updated_at", FilterOp::Gte, since.trim().into())),
    ];
    FilterNode::And {
        conditions: conditions.into_iter().flatten().collect(),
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
        kind: kind(document.document_type),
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
        updated_at: entry.updated_at.max(document.updated_at).to_rfc3339(),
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
        description = "List saved documents, newest first. Narrow the list by location, tag, kind, favorite, shortlisted, read state or time of last change; omit every filter for the whole library. Returns metadata only; page with next_cursor.",
        annotations(read_only_hint = true)
    )]
    async fn list_documents(
        &self,
        ReadAccess(user_id): ReadAccess,
        Parameters(input): Parameters<ListDocumentsInput>,
    ) -> Result<Json<ListDocumentsOutput>, ToolError> {
        let page = self
            .ports
            .filters
            .evaluate_library_filter(
                user_id,
                list_filter(&input),
                input.cursor,
                Some(page_size(input.limit, 25, 100)),
            )
            .await?;

        Ok(Json(ListDocumentsOutput {
            documents: page.items.into_iter().map(summary).collect(),
            next_cursor: page.next_cursor.map(|cursor| cursor.0),
        }))
    }

    #[tool(
        description = "Search the text and titles of saved documents. Returns the best matches with the passage that matched, and mode says how they were matched: by keyword, paged with next_cursor, or hybrid, which also matches on meaning and needs a key with the ai:use permission and Mila switched on. A query that uses a filter such as tag:rust is always matched by keyword. A book appears once for each chapter that matches, with the same id and the chapter in section, or once as a whole when the match is its title, its author or words from several chapters. A page can hold fewer results than limit even when next_cursor is set.",
        annotations(read_only_hint = true)
    )]
    async fn search_documents(
        &self,
        ReadAccess(user_id): ReadAccess,
        AiAccess(may_use_ai): AiAccess,
        Parameters(input): Parameters<SearchDocumentsInput>,
    ) -> Result<Json<SearchDocumentsOutput>, ToolError> {
        let query = input.query.trim();
        if query.is_empty() {
            return Err(ToolError::new("query must not be empty"));
        }
        if query.chars().count() > PUBLIC_SEARCH_QUERY_MAX_CHARS {
            return Err(ToolError::new(format!(
                "query must be at most {PUBLIC_SEARCH_QUERY_MAX_CHARS} characters"
            )));
        }

        self.spend_search_budget(user_id).await?;

        let limit = page_size(input.limit, 20, 50);
        // A cursor continues a keyword listing; the hybrid ranking has no pages to continue.
        // Filters such as `tag:rust` are keyword search syntax that the hybrid ranking would
        // read as plain words, so a query that carries one stays a keyword search.
        if may_use_ai
            && input.cursor.is_none()
            && !query.contains(':')
            && let Some(results) = self.hybrid_results(user_id, query, limit).await?
        {
            return Ok(Json(SearchDocumentsOutput {
                mode: SearchMode::Hybrid,
                results,
                next_cursor: None,
            }));
        }

        let page = self
            .ports
            .search
            .search(user_id, query.to_owned(), input.cursor, limit)
            .await?;
        Ok(Json(SearchDocumentsOutput {
            mode: SearchMode::Keyword,
            results: self.saved_only(user_id, page.results, limit).await?,
            next_cursor: page.next_cursor,
        }))
    }
}

/// The embedding provider is the user's own and can be slow or unreachable. A search waits
/// this long for it before answering by keyword instead.
const HYBRID_SEARCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

fn search_result(hit: SearchHit) -> Option<SearchResult> {
    Some(SearchResult {
        id: hit.document_id?.to_string(),
        title: hit.title,
        snippet: hit.snippet,
        url: hit.url,
        score: hit.score,
        saved_at: hit.saved_at.to_rfc3339(),
        section: hit.section.map(|section| SearchSection {
            key: section.key,
            title: section.title,
        }),
    })
}

impl McpServer {
    /// `None` when the search could not use meaning: no provider on the instance, Mila
    /// switched off for the user, or the provider unreachable. The caller then answers
    /// with a plain keyword search and says so, instead of passing off a keyword ranking
    /// as a hybrid one.
    async fn hybrid_results(
        &self,
        user_id: UserId,
        query: &str,
        limit: u32,
    ) -> Result<Option<Vec<SearchResult>>, ToolError> {
        let Some(mila) = self.ports.mila.as_ref() else {
            return Ok(None);
        };
        // Unsaved matches are dropped afterwards, so more are asked for than will be returned.
        let ranked = mila.search_library(user_id, query.to_owned(), limit.saturating_mul(2));
        let found = match tokio::time::timeout(HYBRID_SEARCH_TIMEOUT, ranked).await {
            Ok(found) => found?,
            Err(_) => {
                tracing::warn!("hybrid search timed out; answering with keyword search");
                return Ok(None);
            }
        };
        let Some(found) = found.filter(|found| found.semantic) else {
            return Ok(None);
        };
        Ok(Some(self.saved_only(user_id, found.hits, limit).await?))
    }

    /// Both search indexes cover every prepared document, including ones that only passed
    /// through the feed and previews that are not documents yet. Only saved documents are
    /// something the other tools can act on, so only those are returned.
    async fn saved_only(
        &self,
        user_id: UserId,
        hits: Vec<SearchHit>,
        limit: u32,
    ) -> Result<Vec<SearchResult>, ToolError> {
        let mut results = Vec::with_capacity(hits.len());
        for hit in hits {
            if results.len() == limit as usize {
                break;
            }
            let Some(document_id) = hit.document_id else {
                continue;
            };
            let saved = self
                .ports
                .library
                .resolve(user_id, DocumentRef::Document(document_id))
                .await?;
            if saved.is_some() {
                results.extend(search_result(hit));
            }
        }
        Ok(results)
    }
}
