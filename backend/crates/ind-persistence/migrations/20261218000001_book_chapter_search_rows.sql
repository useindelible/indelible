-- Chapter rows of a book match on the chapter's own words. The title and author stay on the
-- book's whole-book row, so a search for them finds the book once rather than once per chapter.
-- The stored vector is a generated column and follows the cleared text.
UPDATE public.search_documents
SET title = '', metadata_text = ''
WHERE section_key <> ''
  AND (title <> '' OR metadata_text <> '');

-- A book's whole-book row repeats the text of every chapter. It answers a query only when no
-- single chapter does: the title, the author, or words spread over several chapters. Every
-- search over search_documents asks this, so a book is never listed whole beside its chapters.
CREATE FUNCTION public.search_row_is_narrowest_match(
    row_document_id uuid,
    row_section_key text,
    query tsquery
) RETURNS boolean
LANGUAGE sql STABLE PARALLEL SAFE
AS $$
    SELECT row_section_key <> ''
        OR NOT EXISTS (
            SELECT 1
            FROM public.search_documents chapter
            WHERE chapter.document_id = row_document_id
              AND chapter.section_key <> ''
              AND chapter.document_tsv @@ query
        )
$$;
