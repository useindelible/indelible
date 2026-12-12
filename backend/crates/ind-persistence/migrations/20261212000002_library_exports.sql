-- One row per requested Markdown export of a library. The ZIP itself lives in
-- object storage under `object_key`; the row and the object are both removed
-- once `expires_at` passes.
CREATE TABLE library_exports (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    status text NOT NULL,
    updated_since timestamp with time zone,
    document_count integer NOT NULL DEFAULT 0,
    size_bytes bigint,
    object_key text,
    error text,
    created_at timestamp with time zone NOT NULL,
    started_at timestamp with time zone,
    finished_at timestamp with time zone,
    expires_at timestamp with time zone NOT NULL,
    CONSTRAINT ck_library_exports_status
        CHECK (status = ANY (ARRAY['pending', 'running', 'completed', 'failed']))
);

-- One export per user at a time: building one reads every document the user
-- has, so a second request joins the first instead of doubling the work.
CREATE UNIQUE INDEX uq_library_exports_active ON library_exports (user_id)
    WHERE status = ANY (ARRAY['pending', 'running']);
CREATE INDEX idx_library_exports_expires ON library_exports (expires_at);
