# Cloud CI/CD

`main` push (or Actions → CI & Deploy → Run workflow → main) runs lint/type/unit,
fresh PostgreSQL and the real tusd/container suite. Successful runs export the
exact tested images, publish their immutable digests to GHCR, then publish a
`deploy-<full SHA>` release with a data-only `release.json`. PRs never publish or
deploy. Older or superseded main runs do not approve a deployment.

A root-only VM105 timer polls the public repository. It downloads no executable
source, needs no GitHub/server token, and accepts only the approval tag matching
current main. It verifies the trusted main workflow run and successful api/web/images/publish/approve jobs,
pinned image platforms/revisions, compiled SQLx
manifest, live migration versions/checksums and an installed migration+grant
fingerprint. A changed DB contract pauses deployment for a separate DB rollout;
it never stores migration passwords or runs migrations/grants automatically.

The installed Coolify helper targets only service `hhnstqoaveei5fqx1r3l8yfy`.
It preserves the raw Compose except API/web image pins and checks the service
set, worker identity, NFS subpath/access and normalized Compose fingerprint.
Only the existing Coolify StartService operation starts the deployment. A mutex,
persist-before-submit journal and activity observation prevent duplicate starts.
An ambiguous submission is held for inspection rather than automatically retried.

Container image IDs, internal readiness, public `/api/ready`, `/api/version` and
`/version.json`, anonymous access denial and existing backup exclusion are checked.
A known failed deploy requests the previous image pins and verifies recovery;
that failed SHA is not automatically attempted again. Rollback is blocked if the
DB contract changed. A failed or ambiguous rollback requires operator review.

## One-time connection

The reviewed installer bundle creates `/etc/cloud-deepria-cd`, a root-only
`/var/lib/cloud-deepria-cd` journal and `cloud-deepria-cd.service/.timer`.
It probes the actual Coolify parser and healthy runtime before enabling the timer,
adds only these CD paths to the current DB/config backup inventory, verifies the
inventory and preserves the original backup config in the private staging folder.
DB/config daily backups and uploaded-file body backup exclusion stay unchanged.
The first approved main includes the prepared PWA; no manual Compose copy needed.

After the user's VM installer succeeds, set repository variable `CLOUD_CD_ENABLED`
to `true` so future Actions runs also observe the public deployment. Initially it
is absent, so CI release publication succeeds without falsely claiming the VM
connection or first production rollout has been verified.

## Operations

- `python3 /etc/cloud-deepria-cd/controller.py --status`
- `journalctl -u cloud-deepria-cd.service --no-pager -n 40`
- Pause: `systemctl stop cloud-deepria-cd.timer` (does not stop the app).
- Source change: normal feature branch/PR → main. Use the Actions run and Coolify
  activity for progress; do not edit Compose for each application release.
- If schema/grants change, prepare a concrete backed-up DB rollout and update the
  installed database policy and verified deployment baseline together only after
  the matching schema, grants and new images have been applied and checked.
  The old API intentionally becomes unready after an incompatible schema change;
  the generic image-only controller does not bypass that guard.
  An image-only rollback cannot undo SQL migrations; there is no force bypass.
- Changes to installed `deploy/cd` code require a reviewed installer update and,
  for incompatible protocol changes, a deployment-contract version bump.
- Do not delete status/pending files or reset a rejected SHA before inspecting
  Coolify. A new fix commit proceeds normally once any pending rollback finishes.

The helper follows the already-used Deepria Blog VM/Coolify deployment integration.
Coolify internals can change on upgrades; the probe fails closed if the service
configuration/parser differs. See [Coolify service lifecycle](https://coolify.io/docs/services/operations/overview)
and [GitHub workflow artifacts](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/download-workflow-artifacts).
