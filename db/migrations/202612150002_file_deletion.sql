ALTER TABLE app.files
    ADD COLUMN delete_error boolean NOT NULL DEFAULT false,
    ADD COLUMN delete_retry_at timestamptz;

CREATE INDEX files_pending_delete ON app.files(delete_retry_at, id) WHERE status = 'deleting';
