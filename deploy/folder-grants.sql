BEGIN;
GRANT SELECT,INSERT,UPDATE ON app.file_folder_boards TO cloud_stage_api;
GRANT SELECT,INSERT,UPDATE,DELETE ON app.file_folders TO cloud_stage_api;
GRANT SELECT,INSERT ON app.file_folder_requests TO cloud_stage_api;
-- Existing file table SELECT/INSERT/UPDATE grants also cover the new folder_id.
COMMIT;
