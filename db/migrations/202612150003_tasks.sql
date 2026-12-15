CREATE TABLE app.task_boards (
    owner_id uuid PRIMARY KEY REFERENCES app.users(id) ON DELETE CASCADE,
    version bigint NOT NULL DEFAULT 1 CHECK (version BETWEEN 1 AND 9007199254740991)
);
CREATE TABLE app.task_groups (
    id uuid PRIMARY KEY,
    owner_id uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
    name text NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 100),
    position integer NOT NULL CHECK (position >= 0),
    UNIQUE (owner_id, id)
);
CREATE INDEX task_groups_owner_order ON app.task_groups(owner_id, position, id);
CREATE TABLE app.tasks (
    id uuid PRIMARY KEY,
    owner_id uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
    group_id uuid,
    title text NOT NULL CHECK (char_length(btrim(title)) BETWEEN 1 AND 200),
    notes text NOT NULL DEFAULT '' CHECK (char_length(notes) <= 2000),
    priority smallint NOT NULL DEFAULT 0 CHECK (priority BETWEEN 0 AND 3),
    completed boolean NOT NULL DEFAULT false,
    position integer NOT NULL CHECK (position >= 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (owner_id, group_id) REFERENCES app.task_groups(owner_id, id)
);
CREATE INDEX tasks_owner_order ON app.tasks(owner_id, position, id);
CREATE INDEX tasks_owner_group ON app.tasks(owner_id, group_id);
CREATE TABLE app.task_requests (
    owner_id uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
    request_key uuid NOT NULL,
    signature bytea NOT NULL CHECK (octet_length(signature) = 32),
    PRIMARY KEY (owner_id, request_key)
);
