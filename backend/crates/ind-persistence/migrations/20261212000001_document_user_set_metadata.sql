-- A title or author the reader typed themselves must survive later enrichment
-- (rendered metadata, YouTube lookup, reprocessing), which otherwise refills
-- or replaces those fields.
ALTER TABLE documents
    ADD COLUMN title_user_set boolean NOT NULL DEFAULT false,
    ADD COLUMN author_user_set boolean NOT NULL DEFAULT false;
