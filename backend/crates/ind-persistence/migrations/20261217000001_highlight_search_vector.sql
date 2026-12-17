-- A keyword search over highlights reads a highlight and its note as one text, so a
-- query can find some of its words in the quote and the rest in the note. That text
-- spans two tables, which no index can cover, so its vector is stored on the highlight
-- and kept current by triggers on both tables: every writer, an import or an account
-- purge included, keeps it right without knowing it exists.
--
-- to_tsvector refuses a text whose words and positions take more than 1 MB, and nothing
-- bounds a highlight or a note. Each part is cut to 60,000 characters, so the vector
-- always fits and a long quote cannot crowd out its note: the costliest text measured,
-- hyphenated pairs of letters not seen before, takes 7.5 bytes a character. Words past
-- the cut cannot be found.
CREATE FUNCTION public.highlight_search_tsv(text_content text, note_body text)
    RETURNS tsvector
    LANGUAGE sql IMMUTABLE PARALLEL SAFE
    AS $$
SELECT to_tsvector(
    'simple',
    left(text_content, 60000) || ' ' || left(COALESCE(note_body, ''), 60000)
);
$$;

ALTER TABLE highlights ADD COLUMN search_tsv tsvector;

UPDATE highlights h
SET search_tsv = public.highlight_search_tsv(
    h.text_content,
    (SELECT n.body FROM highlight_notes n WHERE n.highlight_id = h.id)
);

ALTER TABLE highlights ALTER COLUMN search_tsv SET NOT NULL;

CREATE INDEX idx_highlights_user_search_tsv ON highlights USING gin (user_id, search_tsv);

CREATE FUNCTION public.highlights_search_tsv_update() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
    NEW.search_tsv := public.highlight_search_tsv(
        NEW.text_content,
        (SELECT n.body FROM public.highlight_notes n WHERE n.highlight_id = NEW.id)
    );
    RETURN NEW;
END;
$$;

CREATE TRIGGER trg_highlights_search_tsv
    BEFORE INSERT OR UPDATE OF text_content ON highlights
    FOR EACH ROW EXECUTE FUNCTION public.highlights_search_tsv_update();

-- Runs after the note change, so the vector is rebuilt from the note as it now is, or
-- without it once it is gone. A highlight deleted along with its note is not found.
-- OLD is NULL on insert and NEW on delete, and a NULL in the list matches nothing.
CREATE FUNCTION public.highlight_notes_search_tsv_update() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
    UPDATE public.highlights h
    SET search_tsv = public.highlight_search_tsv(
        h.text_content,
        (SELECT n.body FROM public.highlight_notes n WHERE n.highlight_id = h.id)
    )
    WHERE h.id IN (OLD.highlight_id, NEW.highlight_id);
    RETURN NULL;
END;
$$;

CREATE TRIGGER trg_highlight_notes_search_tsv
    AFTER INSERT OR UPDATE OF body, highlight_id OR DELETE ON highlight_notes
    FOR EACH ROW EXECUTE FUNCTION public.highlight_notes_search_tsv_update();
