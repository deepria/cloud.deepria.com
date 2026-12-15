-- Run in cloud_stage after migration 202612150003 and before Deploy.
BEGIN;
GRANT SELECT, INSERT, UPDATE, DELETE ON app.tasks, app.task_groups TO cloud_stage_api;
GRANT SELECT, INSERT, UPDATE ON app.task_boards TO cloud_stage_api;
GRANT SELECT, INSERT ON app.task_requests TO cloud_stage_api;
COMMIT;
