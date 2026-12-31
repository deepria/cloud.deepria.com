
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

### PWA web release

Web-only rollout; no schema, runtime grants, API image or worker identity change.
The build generates a content-versioned `/sw.js`, public asset list, install
manifest, regular/maskable/Apple icons and generic `/offline.html`. Nginx sends
no-cache for the worker, manifest and index. API/OAuth/upload/private paths,
non-GET and foreign requests bypass the worker. App navigations use the network,
with generic connection help only on a network failure; authenticated HTML and
API responses are never put into Cache Storage. No background write queue exists.

Updates remain waiting until the user requests an update, or all existing windows
close. The update action checks editor/upload/request blockers, freezes the current
UI during activation and reloads only that window. There is no clients.claim or
controllerchange reload. Old public caches stay while another window is open;
a sole loaded client matching the active build prunes older app-owned caches.
Browsers without install prompts receive manual install instructions. True OS
installation/standalone behavior still needs the user's phone verification.

References: [service worker lifecycle](https://web.dev/articles/service-worker-lifecycle),
[installability](https://developer.mozilla.org/en-US/docs/Web/Progressive_web_apps/Guides/Making_PWAs_installable).

### Briefing integration (202612310001)

The [briefing runbook](briefings.md) covers the batch API, PostgreSQL grants,
Coolify rollout, Cloudflare Access and Dot setup.
