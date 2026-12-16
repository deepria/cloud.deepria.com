
### File folders (202612160001)

Apply the file-folder migration with the migration role and then `folder-grants.sql`
with the database administrator before deploying the matching API/web images. The
readiness check requires the full matching migration set. Existing files keep a
NULL folder and appear in the root; file paths, upload IDs and quota charges do
not change. The runtime needs SELECT/INSERT/UPDATE on file_folder_boards,
SELECT/INSERT/UPDATE/DELETE on file_folders and SELECT/INSERT on
file_folder_requests. Existing file table grants cover folder_id.

Folders are private to their owner, with at most 500 folders and 16 levels.
Deleting a folder promotes its direct files and child folders to its parent;
conflicting child-folder names reject the whole operation so nothing is lost.
Upload retries retain their reservation even if its original folder was deleted.
`GET /api/files` retains its legacy all-files default; `folder=root` or a folder
UUID scopes the list. Six sort orders use cursors bound to their scope and sort.
Uploaded-file body backup remains disabled.
