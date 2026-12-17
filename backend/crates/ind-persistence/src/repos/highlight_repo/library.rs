//! Highlights across the whole library, as opposed to those of one document.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use ind_application::AppError;
use ind_application::repos::highlight::{HighlightFilter, LibraryHighlight};
use ind_application::repos::{Cursor, Page};
use ind_domain::{Highlight, UserId};

use super::{HighlightRow, PgHighlightRepository, map_sqlx_error};
use crate::cursor::{clamp_limit, decode_cursor_ts, encode_cursor_ts};

struct LibraryHighlightRow {
    id: Uuid,
    document_id: Uuid,
    user_id: Uuid,
    color: String,
    text_content: String,
    locator: Option<serde_json::Value>,
    source_locator: Option<serde_json::Value>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    document_title: String,
}

/// The values bound to either statement below, apart from the search words.
struct PageParams<'a> {
    user_id: Uuid,
    document_id: Option<Uuid>,
    tag: Option<&'a str>,
    updated_since: Option<DateTime<Utc>>,
    cursor_at: Option<DateTime<Utc>>,
    cursor_id: Option<Uuid>,
    fetch: i64,
}

impl PgHighlightRepository {
    pub(super) async fn list_library_page_impl(
        &self,
        user_id: UserId,
        filter: &HighlightFilter,
        cursor: Option<Cursor>,
        limit: u32,
    ) -> Result<Page<LibraryHighlight>, AppError> {
        let limit = clamp_limit(limit);
        let (cursor_at, cursor_id) = match cursor.as_ref() {
            Some(cursor) => {
                let (at, id) = decode_cursor_ts(cursor)?;
                (Some(at), Some(id))
            }
            None => (None, None),
        };
        let params = PageParams {
            user_id: user_id.into_uuid(),
            document_id: filter.document_id.map(|id| id.into_uuid()),
            tag: filter.tag.as_deref(),
            updated_since: filter.updated_since,
            cursor_at,
            cursor_id,
            fetch: limit + 1,
        };
        let rows = match filter.query.as_deref() {
            Some(query) => self.matching_rows(&params, query).await?,
            None => self.listed_rows(&params).await?,
        };

        let has_more = rows.len() as i64 > limit;
        let items: Vec<LibraryHighlight> = rows
            .into_iter()
            .take(limit as usize)
            .map(|row| {
                let document_title = row.document_title;
                let highlight = Highlight::try_from(HighlightRow {
                    id: row.id,
                    document_id: row.document_id,
                    user_id: row.user_id,
                    color: row.color,
                    text_content: row.text_content,
                    locator: row.locator,
                    source_locator: row.source_locator,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                })?;
                Ok(LibraryHighlight {
                    highlight,
                    document_title,
                })
            })
            .collect::<Result<_, AppError>>()?;

        let next_cursor = has_more
            .then(|| items.last())
            .flatten()
            .map(|last| encode_cursor_ts(last.highlight.created_at, last.highlight.id.into_uuid()));

        Ok(Page { items, next_cursor })
    }

    // A highlight counts as changed when its note did. Bookmarks share the table and are
    // not highlights.
    async fn listed_rows(
        &self,
        params: &PageParams<'_>,
    ) -> Result<Vec<LibraryHighlightRow>, AppError> {
        sqlx::query_as!(
            LibraryHighlightRow,
            r#"SELECT h.id, h.document_id AS "document_id!", h.user_id, h.color, h.text_content,
                      h.locator, h.source_locator, h.created_at,
                      GREATEST(h.updated_at, COALESCE(n.updated_at, h.updated_at))
                          AS "updated_at!",
                      d.title AS document_title
               FROM highlights h
               JOIN documents d ON d.id = h.document_id AND d.user_id = h.user_id
               LEFT JOIN highlight_notes n ON n.highlight_id = h.id
               WHERE h.user_id = $1
                 AND h.color <> 'bookmark'
                 AND EXISTS (
                     SELECT 1 FROM library_entries le
                     WHERE le.document_id = h.document_id
                       AND le.user_id = h.user_id
                       AND le.deleted_at IS NULL
                 )
                 AND ($2::uuid IS NULL OR h.document_id = $2)
                 AND ($3::text IS NULL OR EXISTS (
                     SELECT 1 FROM highlight_tags ht
                     JOIN tags t ON t.id = ht.tag_id
                     WHERE ht.highlight_id = h.id AND lower(t.name) = lower($3)
                 ))
                 AND ($4::timestamptz IS NULL
                      OR GREATEST(h.updated_at, COALESCE(n.updated_at, h.updated_at)) >= $4)
                 AND ($5::timestamptz IS NULL OR (h.created_at, h.id) < ($5, $6))
               ORDER BY h.created_at DESC, h.id DESC
               LIMIT $7"#,
            params.user_id,
            params.document_id,
            params.tag,
            params.updated_since,
            params.cursor_at,
            params.cursor_id,
            params.fetch,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)
    }

    // The words are matched with the `simple` configuration, which neither stems nor
    // drops stop words: a highlight is a quote, and a quote is searched for verbatim.
    // `search_tsv` holds the words of a highlight and of its note as one text, so a query
    // can match with some of its words in the quote and the rest in the note. The match
    // is its own statement rather than an optional condition of the listing: once
    // Postgres caches a generic plan for a statement, a condition that may be switched
    // off can no longer use the index.
    async fn matching_rows(
        &self,
        params: &PageParams<'_>,
        query: &str,
    ) -> Result<Vec<LibraryHighlightRow>, AppError> {
        sqlx::query_as!(
            LibraryHighlightRow,
            r#"SELECT h.id, h.document_id AS "document_id!", h.user_id, h.color, h.text_content,
                      h.locator, h.source_locator, h.created_at,
                      GREATEST(h.updated_at, COALESCE(n.updated_at, h.updated_at))
                          AS "updated_at!",
                      d.title AS document_title
               FROM highlights h
               JOIN documents d ON d.id = h.document_id AND d.user_id = h.user_id
               LEFT JOIN highlight_notes n ON n.highlight_id = h.id
               WHERE h.user_id = $1
                 AND h.search_tsv @@ websearch_to_tsquery('simple', $8)
                 AND h.color <> 'bookmark'
                 AND EXISTS (
                     SELECT 1 FROM library_entries le
                     WHERE le.document_id = h.document_id
                       AND le.user_id = h.user_id
                       AND le.deleted_at IS NULL
                 )
                 AND ($2::uuid IS NULL OR h.document_id = $2)
                 AND ($3::text IS NULL OR EXISTS (
                     SELECT 1 FROM highlight_tags ht
                     JOIN tags t ON t.id = ht.tag_id
                     WHERE ht.highlight_id = h.id AND lower(t.name) = lower($3)
                 ))
                 AND ($4::timestamptz IS NULL
                      OR GREATEST(h.updated_at, COALESCE(n.updated_at, h.updated_at)) >= $4)
                 AND ($5::timestamptz IS NULL OR (h.created_at, h.id) < ($5, $6))
               ORDER BY h.created_at DESC, h.id DESC
               LIMIT $7"#,
            params.user_id,
            params.document_id,
            params.tag,
            params.updated_since,
            params.cursor_at,
            params.cursor_id,
            params.fetch,
            query,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)
    }
}
