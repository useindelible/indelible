use ind_application::AppError;
use ind_application::repos::content_vector::SingleDocumentFtsQuery;
use ind_domain::SearchHit;

use super::super::PgContentVectorRepository;
use super::super::types::{FtsHitRow, map_sqlx_error};

impl PgContentVectorRepository {
    pub(in crate::repos::content_vector_repo) async fn fts_single_document_impl(
        &self,
        query: &SingleDocumentFtsQuery,
    ) -> Result<Vec<SearchHit>, AppError> {
        let rows = sqlx::query_as!(
            FtsHitRow,
            r#"
            WITH matches AS (
                SELECT
                    cv.id AS chunk_id,
                    cv.document_id,
                    cv.content AS snippet,
                    NULL::uuid AS search_document_id,
                    NULL::regconfig AS headline_config,
                    (
                        ts_rank_cd(
                            cv.content_tsv,
                            fts_relaxed_query('english'::regconfig, $2),
                            32
                        )::double precision
                        + CASE
                            WHEN cv.content_tsv @@ plainto_tsquery('english'::regconfig, $2)
                                THEN 0.25::double precision
                            ELSE 0.0::double precision
                          END
                    ) AS fts_rank,
                    CASE WHEN cv.section_key = '' THEN NULL ELSE cv.section_kind END AS section_kind,
                    CASE WHEN cv.section_key = '' THEN NULL ELSE cv.section_key END AS section_key,
                    NULL::text AS section_title
                FROM content_vectors cv
                WHERE cv.user_id = $1
                  AND cv.document_id = $3
                  AND cv.search_config = 'english'::regconfig
                  AND cv.content_tsv @@ fts_relaxed_query('english'::regconfig, $2)

                UNION ALL

                SELECT
                    cv.id AS chunk_id,
                    cv.document_id,
                    cv.content AS snippet,
                    NULL::uuid AS search_document_id,
                    NULL::regconfig AS headline_config,
                    (
                        ts_rank_cd(
                            cv.content_tsv,
                            fts_relaxed_query('simple'::regconfig, $2),
                            32
                        )::double precision
                        + CASE
                            WHEN cv.content_tsv @@ plainto_tsquery('simple'::regconfig, $2)
                                THEN 0.25::double precision
                            ELSE 0.0::double precision
                          END
                    ) AS fts_rank,
                    CASE WHEN cv.section_key = '' THEN NULL ELSE cv.section_kind END AS section_kind,
                    CASE WHEN cv.section_key = '' THEN NULL ELSE cv.section_key END AS section_key,
                    NULL::text AS section_title
                FROM content_vectors cv
                WHERE cv.user_id = $1
                  AND cv.document_id = $3
                  AND cv.search_config = 'simple'::regconfig
                  AND cv.content_tsv @@ fts_relaxed_query('simple'::regconfig, $2)

                UNION ALL

                SELECT
                    NULL::uuid AS chunk_id,
                    sd.document_id,
                    NULL::text AS snippet,
                    sd.id AS search_document_id,
                    'english'::regconfig AS headline_config,
                    (
                        ts_rank_cd(
                            sd.document_tsv,
                            fts_relaxed_query('english'::regconfig, $2),
                            32
                        )::double precision
                        + CASE
                            WHEN sd.document_tsv @@ plainto_tsquery('english'::regconfig, $2)
                                THEN 0.25::double precision
                            ELSE 0.0::double precision
                          END
                    ) AS fts_rank,
                    CASE WHEN sd.section_key = '' THEN NULL ELSE sd.document_kind END AS section_kind,
                    CASE WHEN sd.section_key = '' THEN NULL ELSE sd.section_key END AS section_key,
                    CASE WHEN sd.section_key = '' THEN NULL ELSE sd.section_title END AS section_title
                FROM search_documents sd
                WHERE sd.user_id = $1
                  AND sd.document_id = $3
                  AND sd.search_config = 'english'::regconfig
                  AND sd.document_tsv @@ fts_relaxed_query('english'::regconfig, $2)
                  AND public.search_row_is_narrowest_match(
                      sd.document_id,
                      sd.section_key,
                      fts_relaxed_query('english'::regconfig, $2)
                  )
                  AND NOT EXISTS (
                      SELECT 1
                      FROM content_vectors existing
                      WHERE existing.user_id = $1
                        AND existing.document_id = sd.document_id
                  )

                UNION ALL

                SELECT
                    NULL::uuid AS chunk_id,
                    sd.document_id,
                    NULL::text AS snippet,
                    sd.id AS search_document_id,
                    'simple'::regconfig AS headline_config,
                    (
                        ts_rank_cd(
                            sd.document_tsv,
                            fts_relaxed_query('simple'::regconfig, $2),
                            32
                        )::double precision
                        + CASE
                            WHEN sd.document_tsv @@ plainto_tsquery('simple'::regconfig, $2)
                                THEN 0.25::double precision
                            ELSE 0.0::double precision
                          END
                    ) AS fts_rank,
                    CASE WHEN sd.section_key = '' THEN NULL ELSE sd.document_kind END AS section_kind,
                    CASE WHEN sd.section_key = '' THEN NULL ELSE sd.section_key END AS section_key,
                    CASE WHEN sd.section_key = '' THEN NULL ELSE sd.section_title END AS section_title
                FROM search_documents sd
                WHERE sd.user_id = $1
                  AND sd.document_id = $3
                  AND sd.search_config = 'simple'::regconfig
                  AND sd.document_tsv @@ fts_relaxed_query('simple'::regconfig, $2)
                  AND public.search_row_is_narrowest_match(
                      sd.document_id,
                      sd.section_key,
                      fts_relaxed_query('simple'::regconfig, $2)
                  )
                  AND NOT EXISTS (
                      SELECT 1
                      FROM content_vectors existing
                      WHERE existing.user_id = $1
                        AND existing.document_id = sd.document_id
                  )
            ),
            page AS (
                SELECT
                    matches.*,
                    d.title AS item_title,
                    d.document_type AS item_type,
                    COALESCE(d.canonical_url, d.original_url) AS url,
                    COALESCE(le.saved_at, d.created_at) AS saved_at,
                    d.updated_at
                FROM matches
                JOIN documents d ON d.id = matches.document_id AND d.user_id = $1
                LEFT JOIN library_entries le
                    ON le.document_id = d.id AND le.user_id = $1 AND le.deleted_at IS NULL
                WHERE le.id IS NOT NULL
                   OR EXISTS (
                       SELECT 1
                       FROM feed_deliveries fd_visible
                       WHERE fd_visible.document_id = d.id
                         AND fd_visible.user_id = $1
                         AND fd_visible.hidden_at IS NULL
                   )
                ORDER BY matches.fts_rank DESC, COALESCE(le.saved_at, d.created_at) DESC
                LIMIT $4
            )
            -- A document not yet cut into passages is matched on its whole text. Its excerpt
            -- is made for the returned rows only, as ts_headline reads all of the text.
            SELECT
                COALESCE(page.chunk_id, page.document_id) AS "chunk_id!",
                (page.chunk_id IS NULL) AS "coarse_fallback!",
                page.document_id AS "document_id!",
                page.item_title AS "item_title!",
                COALESCE(
                    page.snippet,
                    ts_headline(
                        page.headline_config,
                        concat_ws(
                            E'\n',
                            NULLIF(sd.title, ''),
                            NULLIF(sd.section_title, ''),
                            NULLIF(sd.highlight_text, ''),
                            NULLIF(sd.metadata_text, ''),
                            NULLIF(sd.body_text, '')
                        ),
                        fts_relaxed_query(page.headline_config, $2),
                        'StartSel=<<,StopSel=>>,MaxFragments=1,MinWords=8,MaxWords=40'
                    )
                ) AS "snippet!",
                page.fts_rank AS "fts_rank!",
                page.item_type AS "item_type!",
                page.url,
                page.saved_at AS "saved_at!",
                page.updated_at AS "updated_at!",
                page.section_kind,
                page.section_key,
                page.section_title
            FROM page
            LEFT JOIN search_documents sd ON sd.id = page.search_document_id
            ORDER BY page.fts_rank DESC, page.saved_at DESC
            "#,
            query.user_id.into_uuid(),
            &query.text_query,
            query.document_id.into_uuid(),
            query.limit,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        rows.into_iter()
            .map(SearchHit::try_from)
            .collect::<Result<Vec<_>, _>>()
    }
}
