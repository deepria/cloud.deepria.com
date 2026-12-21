#!/usr/bin/env python3
"""One-time VM105 operator rollout for migration 202612210001."""
from argparse import ArgumentParser
from datetime import datetime, timedelta, timezone
from fcntl import LOCK_EX, LOCK_NB, flock
from getpass import getpass
import os
from pathlib import Path
import socket
import sys
import time
from urllib.parse import quote

sys.path.insert(0, "/etc/cloud-deepria-cd")
from controller import (  # noqa: E402
    BASE,
    PG,
    STATE,
    GuardError,
    Platform,
    command,
    decode,
    full_sha,
    write_json,
)

VERSION = 202612210001
TIMER = "cloud-deepria-cd.timer"
BACKUP = Path("/var/lib/web-platform-backup/status.json")
CHECKPOINT = STATE / "account-preferences-rollout.json"


def verify(condition, message):
    if not condition:
        raise GuardError(message)


def read(path):
    return decode(path.read_bytes())


def psql(query):
    return command(
        ["docker", "exec", "-i", "--user", "postgres", PG, "psql", "-XAt",
         "-U", "postgres", "-d", "cloud_stage", "-v", "ON_ERROR_STOP=1"],
        data=query.encode(),
    ).decode().strip()


def candidate(platform, sha):
    verify(platform.head() == sha, "Release is no longer current main")
    release = platform.release(sha)
    verify(release is not None, "CI has not published the release yet")
    platform.verify_ci(release)
    verify(release["schema"][-1]["version"] == VERSION, "Unexpected migration")
    return release


def verify_baseline(platform, release, config, state):
    verify(not state.get("pending") and state.get("current"), "Inspect pending or missing CD baseline")
    snapshot = platform.coolify("inspect")
    previous = state["current"]
    verify(not snapshot["busy"], "Coolify already has an active deployment")
    verify(snapshot["compose_contract"] == config["compose_contract"], "Compose contract differs")
    verify(snapshot["pins"] == previous["pins"], "Running image pins differ from CD baseline")
    verify(config["schema"] == release["schema"][:-1], "Unexpected migration set")
    verify(platform.actual_schema() == config["schema"], "Live migration set differs")
    verify(platform.runtime(previous["pins"], previous["release"]), "Previous runtime is not healthy")
    platform.backup_guard()
    return snapshot


def prepare(platform, sha):
    release = candidate(platform, sha)
    verify(not CHECKPOINT.exists(), "A previous preference rollout checkpoint exists")
    verify_baseline(platform, release, read(BASE / "config.json"), read(STATE / "status.json"))
    platform.pull(release)
    started = datetime.now(timezone.utc)
    print("Creating and verifying a DB/config backup", flush=True)
    command(["systemctl", "start", "web-platform-backup.service"], timeout=1900)
    backup = read(BACKUP)
    verify(backup.get("phase") == "drive_verified" and
           datetime.fromisoformat(backup["completed_at"]) >= started, "Fresh Drive backup not verified")
    write_json(CHECKPOINT, {
        "commit": sha, "backup": backup["run_id"], "prepared": datetime.now(timezone.utc).isoformat(),
        "phase": "prepared",
    })
    print("Images and backup verified. Apply can now run in the maintenance window.")


def apply(platform, sha):
    release = candidate(platform, sha)
    info = read(CHECKPOINT)
    verify(info["commit"] == sha and info["phase"] == "prepared", "Prepare this release first or inspect the previous attempt")
    prepared = datetime.fromisoformat(info["prepared"])
    verify(datetime.now(timezone.utc) - prepared < timedelta(hours=4), "Backup checkpoint is older than four hours")
    backup = read(BACKUP)
    verify(backup["phase"] == "drive_verified" and backup["run_id"] == info["backup"],
           "Latest backup is no longer the prepared checkpoint")
    password = getpass("VM105 cloud_stage_migrate password: ")
    verify(bool(password), "Empty migration password")
    credentials = dict(os.environ, MIGRATION_DATABASE_URL=(
        "postgresql://cloud_stage_migrate:" + quote(password, safe="") + "@" + PG + ":5432/cloud_stage"
    ))
    command(["systemctl", "stop", TIMER])
    with (STATE / "lock").open("a") as lock, Path("/var/lib/web-platform-backup/backup.lock").open("a") as backup_lock:
        flock(lock, LOCK_EX | LOCK_NB)
        flock(backup_lock, LOCK_EX | LOCK_NB)
        config = read(BASE / "config.json")
        state = read(STATE / "status.json")
        snapshot = verify_baseline(platform, release, config, state)
        verify(platform.head() == sha, "Main advanced before the migration")
        info["phase"] = "migrating"
        write_json(CHECKPOINT, info)
        print("Applying the account preferences migration and restricted grants", flush=True)
        command(
            ["docker", "run", "--rm", "--network", "coolify", "-e", "MIGRATION_DATABASE_URL",
             release["api_image"], "migrate"],
            env=credentials, timeout=180,
        )
        del credentials, password
        psql("""BEGIN;
GRANT SELECT, INSERT, UPDATE ON app.account_preferences TO cloud_stage_api;
COMMIT;
""")
        verify(platform.actual_schema() == release["schema"], "New migration history differs")
        verify(psql("""SELECT
    has_table_privilege('cloud_stage_api','app.account_preferences','SELECT')
    AND has_table_privilege('cloud_stage_api','app.account_preferences','INSERT')
    AND has_table_privilege('cloud_stage_api','app.account_preferences','UPDATE')
    AND NOT has_table_privilege('cloud_stage_api','app.account_preferences','DELETE')
    AND NOT has_table_privilege('cloud_stage_api','app.account_preferences','TRUNCATE');""") == "t",
               "Effective runtime grants differ")
        pins = {key: release[key] for key in ("api_image", "web_image")}
        info["phase"] = "submitting"
        write_json(CHECKPOINT, info)
        started = platform.coolify(
            "deploy", pins=pins, expected_pins=snapshot["pins"], compose_contract=config["compose_contract"],
        )
        activity = started.get("activity")
        verify(type(activity) is int and activity > 0, "Coolify activity was not confirmed")
        info.update(phase="deploying", activity=activity)
        write_json(CHECKPOINT, info)
        print("Waiting for the new web, API, and worker", flush=True)
        deadline = time.monotonic() + 900
        while time.monotonic() < deadline:
            status = platform.coolify("status", activity=activity)["status"]
            if status == "finished" and platform.runtime(pins, release):
                break
            verify(status in ("queued", "in_progress", "finished"), "Coolify deployment failed")
            time.sleep(5)
        else:
            raise GuardError("Deployment verification timed out")
        status = command(
            ["curl", "--max-time", "10", "--silent", "--show-error", "--output", "/dev/null",
             "--write-out", "%{http_code}", "https://cloud.deepria.com/api/preferences/memo-snippets"]
        )
        verify(status == b"401", "Anonymous access guard failed")
        config.update(database_contract=release["database_contract"], schema=release["schema"])
        state.update(
            phase="verified", pending=None, current={"pins": pins, "release": release},
            target=sha, last_error=None, next_check_at=0, updated_at=int(time.time()),
        )
        write_json(BASE / "config.json", config)
        write_json(STATE / "status.json", state)
        info["phase"] = "verified"
        write_json(CHECKPOINT, info)
    command(["systemctl", "start", TIMER])
    print("Verified public deployment and resumed automatic deployment:", sha)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("step", choices=("prepare", "apply"))
    parser.add_argument("revision", type=full_sha)
    args = parser.parse_args()
    verify(os.geteuid() == 0 and socket.gethostname() == "web-platform", "Run on VM105 root@web-platform")
    os.umask(0o077)
    action = prepare if args.step == "prepare" else apply
    action(Platform(), args.revision)


if __name__ == "__main__":
    try:
        main()
    except (GuardError, OSError, ValueError, KeyError, TimeoutError) as error:
        # Never print DB connection strings or subprocess output.
        reason = str(error) if isinstance(error, GuardError) else type(error).__name__
        raise SystemExit("Rollout stopped. Inspect the rollout checkpoint before retrying. " + reason) from None
