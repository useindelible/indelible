-- A query can match with some words in a highlight and the rest in its note. No index spans
-- two tables, so the highlight keeps a copy of its note. The cuts bound the vector, which
-- Postgres refuses past 1 MB.
ALTER TABLE highlights
    ADD COLUMN note_body text,
    ADD COLUMN search_tsv tsvector NOT NULL GENERATED ALWAYS AS (
        to_tsvector(
            'simple'::regconfig,
            left(text_content, 60000) || ' ' || left(COALESCE(note_body, ''), 60000)
        )
    ) STORED;

UPDATE highlights h
SET note_body = n.body
FROM highlight_notes n
WHERE n.highlight_id = h.id;

CREATE INDEX idx_highlights_user_search_tsv ON highlights USING gin (user_id, search_tsv);

CREATE FUNCTION public.copy_note_to_highlight() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
    UPDATE public.highlights h
    SET note_body = (SELECT n.body FROM public.highlight_notes n WHERE n.highlight_id = h.id)
    WHERE h.id IN (OLD.highlight_id, NEW.highlight_id);
    RETURN NULL;
END;
$$;

CREATE TRIGGER trg_highlight_notes_copy_to_highlight
    AFTER INSERT OR UPDATE OF body, highlight_id OR DELETE ON highlight_notes
    FOR EACH ROW EXECUTE FUNCTION public.copy_note_to_highlight();
