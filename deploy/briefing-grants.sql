-- Run in cloud_stage after migration 202612310001 and before Deploy.
BEGIN;
GRANT SELECT, INSERT ON app.briefing_receipts TO cloud_stage_api;
COMMIT;
