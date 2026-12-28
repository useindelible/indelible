-- Postgres refuses a vector past 1 MB. The costliest text, hyphenated pairs of letters not
-- seen before, takes 7.5 bytes a character, so these cuts always fit.
CREATE OR REPLACE FUNCTION public.feed_source_entries_tsv_update() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
DECLARE
    search_config regconfig;
BEGIN
    search_config := public.fts_config_for_language(NEW.language);
    NEW.search_tsv :=
        setweight(to_tsvector(search_config, left(COALESCE(NEW.title, ''), 2000)), 'A') ||
        setweight(to_tsvector(search_config, left(COALESCE(NEW.author, ''), 500)), 'B') ||
        setweight(to_tsvector(search_config, left(COALESCE(NEW.excerpt, ''), 10000)), 'C') ||
        setweight(
            to_tsvector(search_config, left(COALESCE(NEW.content_html, ''), 100000)),
            'D'
        );
    RETURN NEW;
END;
$$;

-- 36,000 characters always fit beside the 216 KiB of other parts that the indexer allows,
-- which take at most 3.5 bytes of vector a byte.
CREATE FUNCTION public.indexable_body(
    config regconfig,
    body text,
    title text DEFAULT '',
    section_title text DEFAULT '',
    highlight_text text DEFAULT '',
    metadata_text text DEFAULT ''
) RETURNS text
    LANGUAGE plpgsql IMMUTABLE
    AS $$
BEGIN
    PERFORM to_tsvector(config, title) ||
        to_tsvector(config, COALESCE(section_title, '')) ||
        to_tsvector(config, highlight_text) ||
        to_tsvector(config, metadata_text) ||
        to_tsvector(config, body);
    RETURN body;
EXCEPTION WHEN program_limit_exceeded THEN
    RETURN left(body, 36000);
END;
$$;
