ALTER TABLE app.tasks
    ADD COLUMN due_date date CHECK (due_date BETWEEN DATE '0001-01-01' AND DATE '9999-12-31'),
    ADD COLUMN action_url text CHECK (octet_length(action_url) <= 2048 AND action_url LIKE 'https://%'),
    ADD COLUMN action_label text CHECK (
        action_url IS NOT NULL AND char_length(btrim(action_label)) BETWEEN 1 AND 100
        OR action_label IS NULL
    ),
    ADD COLUMN source_url text CHECK (octet_length(source_url) <= 2048 AND source_url LIKE 'https://%');

-- A receipt intentionally survives deletion of the task or its group.
CREATE TABLE app.briefing_receipts (
    owner_id uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
    external_id text NOT NULL CHECK (external_id ~ '^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$'),
    PRIMARY KEY (owner_id, external_id)
);
