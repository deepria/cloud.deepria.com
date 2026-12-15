ALTER TABLE app.users
    ADD COLUMN is_admin boolean NOT NULL DEFAULT false,
    ADD COLUMN storage_limit_bytes bigint,
    ADD COLUMN storage_limit_version bigint NOT NULL DEFAULT 1,
    ADD CONSTRAINT users_storage_limit_check
        CHECK (storage_limit_bytes IS NULL OR storage_limit_bytes BETWEEN 0 AND 9007199254740991),
    ADD CONSTRAINT users_storage_limit_version_check CHECK (storage_limit_version > 0);

CREATE TABLE app.storage_limit_changes (
    id uuid PRIMARY KEY,
    actor_id uuid NOT NULL REFERENCES app.users(id),
    user_id uuid NOT NULL REFERENCES app.users(id),
    previous_limit_bytes bigint,
    new_limit_bytes bigint,
    user_version bigint NOT NULL,
    changed_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX storage_limit_changes_recent ON app.storage_limit_changes(changed_at DESC, id);
CREATE INDEX files_owner_storage ON app.files(owner_id) WHERE status <> 'cancelled';
