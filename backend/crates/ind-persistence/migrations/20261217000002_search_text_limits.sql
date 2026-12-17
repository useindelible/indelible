-- to_tsvector, and the concatenation of vectors, refuse more than 1,048,575 bytes of
-- words and positions, and nothing bounds the text of a feed entry or a document. Past
-- that limit the row cannot be written at all: one feed entry would stop its feed's
-- poll, one document its indexing.
--
-- Feed entries keep a share of characters per part. The costliest text measured under
-- `english` and `simple`, the two configurations fts_config_for_language returns, is
-- hyphenated pairs of letters not seen before, at 7.5 bytes a character, so the shares
-- below cost at most 843,750 bytes together. Words past a share cannot be found.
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

-- What a text's vector costs against that limit: every distinct word, padded to an even
-- length, with a count of its positions and the positions themselves. NULL when the
-- text is past the limit.
CREATE FUNCTION public.search_text_bytes(config regconfig, value text) RETURNS integer
    LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE
    AS $$
BEGIN
    RETURN (
        SELECT COALESCE(
            sum(octet_length(lexeme) + octet_length(lexeme) % 2 + 2 + 2 * cardinality(positions)),
            0
        )
        FROM unnest(to_tsvector(config, COALESCE(value, '')))
    );
EXCEPTION WHEN program_limit_exceeded THEN
    RETURN NULL;
END;
$$;

-- The longest start of a text whose vector costs at most `budget` bytes. Documents and
-- chunks are measured rather than held to a byte share, because ordinary text costs far
-- less than its size: no position past 16,383 is recorded, so a 1.26 MB book in English
-- costs 67 KB. Only text made of a great many rare words is cut.
CREATE FUNCTION public.search_text_within(
    config regconfig,
    value text,
    budget integer DEFAULT 1048575
) RETURNS text
    LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE
    AS $$
DECLARE
    low integer := 0;
    high integer := char_length(value);
    middle integer;
BEGIN
    IF value IS NULL OR public.search_text_bytes(config, value) <= budget THEN
        RETURN value;
    END IF;
    -- The cost of a prefix is not strictly monotonic, as a cut word may be new where the
    -- whole word was not; only prefixes measured to fit are ever kept.
    WHILE low < high LOOP
        middle := (low + high + 1) / 2;
        IF public.search_text_bytes(config, left(value, middle)) <= budget THEN
            low := middle;
        ELSE
            high := middle - 1;
        END IF;
    END LOOP;
    RETURN left(value, low);
END;
$$;

-- A search document's vector concatenates the vectors of its parts, which costs no more
-- than their sum. The other parts keep their byte shares, so the body takes what is left.
CREATE FUNCTION public.search_document_body_within(
    config regconfig,
    title text,
    section_title text,
    highlight_text text,
    metadata_text text,
    body_text text
) RETURNS text
    LANGUAGE sql IMMUTABLE PARALLEL SAFE
    AS $$
SELECT public.search_text_within(
    config,
    body_text,
    1048575
        - public.search_text_bytes(config, title)
        - public.search_text_bytes(config, section_title)
        - public.search_text_bytes(config, highlight_text)
        - public.search_text_bytes(config, metadata_text)
);
$$;
