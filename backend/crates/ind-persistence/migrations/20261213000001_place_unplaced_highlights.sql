-- Spaced out so that a large library's backlog never holds up jobs people wait on.
INSERT INTO job_outbox (job_type, payload, dedupe_key, available_at, created_at)
SELECT 'highlight.place_document',
       jsonb_build_object('document_id', 'doc_' || document_id),
       'highlight.place_document:doc_' || document_id,
       now() + row_number() OVER (ORDER BY document_id) * interval '5 seconds',
       now()
FROM (
    SELECT DISTINCT document_id
    FROM highlights
    WHERE locator IS NULL
      AND color <> 'bookmark'
      AND text_content ~ '\S'
) unplaced
ON CONFLICT (dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING;
