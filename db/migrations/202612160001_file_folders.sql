CREATE TABLE app.file_folder_boards (
    owner_id uuid PRIMARY KEY REFERENCES app.users(id) ON DELETE CASCADE,
    version bigint NOT NULL DEFAULT 1 CHECK (version BETWEEN 1 AND 9007199254740991)
);
CREATE TABLE app.file_folders (
    id uuid PRIMARY KEY,
    owner_id uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
    parent_id uuid,
    name text NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 100),
    UNIQUE (owner_id,id),
    UNIQUE NULLS NOT DISTINCT (owner_id,parent_id,name) DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY (owner_id,parent_id) REFERENCES app.file_folders(owner_id,id)
);
CREATE INDEX file_folders_owner_parent ON app.file_folders(owner_id,parent_id);
CREATE TABLE app.file_folder_requests (
    owner_id uuid NOT NULL REFERENCES app.users(id) ON DELETE CASCADE,
    request_key uuid NOT NULL,
    signature bytea NOT NULL CHECK (octet_length(signature)=32),
    PRIMARY KEY (owner_id,request_key)
);
ALTER TABLE app.files ADD COLUMN folder_id uuid;
ALTER TABLE app.files ADD CONSTRAINT files_folder_owner_fk
    FOREIGN KEY (owner_id,folder_id) REFERENCES app.file_folders(owner_id,id);
CREATE INDEX files_folder_created ON app.files(owner_id,folder_id,created_at DESC,id DESC) WHERE status <> 'cancelled';
CREATE INDEX files_folder_name ON app.files(owner_id,folder_id,original_name COLLATE "C",id) WHERE status <> 'cancelled';
CREATE INDEX files_folder_size ON app.files(owner_id,folder_id,size_bytes,id) WHERE status <> 'cancelled';
