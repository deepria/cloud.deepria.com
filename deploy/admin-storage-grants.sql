-- Apply to cloud_stage after 202612150001 migrations and before deploying the new API.
-- Preserve existing session/memo/file privileges; never grant role-management columns.
BEGIN;
GRANT UPDATE (storage_limit_bytes, storage_limit_version) ON app.users TO cloud_stage_api;
GRANT SELECT, INSERT ON app.storage_limit_changes TO cloud_stage_api;
DO $$
BEGIN
    IF has_column_privilege('cloud_stage_api', 'app.users', 'is_admin', 'UPDATE')
       OR has_column_privilege('cloud_stage_api', 'app.users', 'active', 'UPDATE') THEN
        RAISE EXCEPTION 'Runtime role has unexpected account-management rights; inspect existing grants';
    END IF;
END $$;
COMMIT;
