BEGIN;
GRANT SELECT, INSERT, UPDATE ON app.account_preferences TO cloud_stage_api;
COMMIT;
