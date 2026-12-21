CREATE TABLE app.account_preferences (
    owner_id uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
    kind text NOT NULL CHECK (kind IN ('memo-snippets', 'task-collapsed-groups', 'task-tab-groups')),
    version bigint NOT NULL DEFAULT 1 CHECK (version BETWEEN 1 AND 9007199254740991),
    value jsonb NOT NULL CHECK (jsonb_typeof(value) = 'array'),
    PRIMARY KEY (owner_id, kind)
);
