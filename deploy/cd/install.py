#!/usr/bin/env python3
"""One-time VM105 connection. All files are supplied in the verified local bundle."""
import fcntl
import importlib.util
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
from datetime import datetime,timezone

SOURCE=Path(__file__).resolve().parent
BASE=Path('/etc/cloud-deepria-cd')
STATE=Path('/var/lib/cloud-deepria-cd')
UNITS=Path('/etc/systemd/system')
CONFIG=Path('/etc/web-platform-backup/backup.json')

def run(args):
    r=subprocess.run(args,capture_output=True,timeout=120)
    if r.returncode:raise RuntimeError('Command failed: '+args[0])
    return r.stdout

def copy_once(source,target):
    assert not target.is_symlink()
    if target.exists():assert target.is_file() and target.read_bytes()==source.read_bytes(),'Installed file differs; preserved: '+str(target)
    else:
        with target.open('xb') as out:out.write(source.read_bytes())
    target.chmod(0o600)

def covered(path,sources):
    return any(Path(path).is_relative_to(Path(source)) for source in sources)

def main():
    assert os.geteuid()==0 and socket.gethostname()=='web-platform','Run on VM105 root@web-platform'
    os.umask(0o077)
    for directory in (BASE,STATE):
        assert not directory.is_symlink();directory.mkdir(mode=0o700,exist_ok=True)
        assert directory.stat().st_uid==0 and not directory.stat().st_mode&0o077
    assert run(['systemctl','show','cloud-deepria-cd.timer','--property=LoadState','--value']).strip() in (b'not-found',b'loaded')
    with Path('/var/lib/web-platform-backup/backup.lock').open('a') as lock:
        fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        for name in ('controller.py','release_manifest.py','coolify.php'):copy_once(SOURCE/name,BASE/name)
        for name in ('cloud-deepria-cd.service','cloud-deepria-cd.timer'):copy_once(SOURCE/name,UNITS/name)
        sys.path.insert(0,str(BASE))
        from controller import Platform,write_json
        platform=Platform();platform.head();snapshot=platform.coolify('inspect')
        expected=json.loads((SOURCE/'install-policy.json').read_text())
        assert not snapshot['busy'] and platform.actual_schema()==expected['schema']
        assert platform.runtime(snapshot['pins']),'Current service is not a healthy baseline'
        platform.backup_guard()
        config={'format':1,'compose_contract':snapshot['compose_contract'],'schema':expected['schema'],'database_contract':expected['database_contract']}
        path=BASE/'config.json';assert not path.is_symlink()
        if path.exists():assert json.loads(path.read_text())==config,'Existing CD policy differs; preserved'
        else:write_json(path,config)
        # Append only the new CD paths; preserve all existing backup/retention policies.
        assert CONFIG.is_file() and not CONFIG.is_symlink() and not CONFIG.stat().st_mode&0o077
        old=CONFIG.read_bytes();backup=json.loads(old)
        assert isinstance(backup['config_sources'],list) and isinstance(backup.get('optional_sources',[]),list)
        paths=[str(BASE),str(UNITS/'cloud-deepria-cd.service'),str(UNITS/'cloud-deepria-cd.timer')]
        for entry in paths:
            if not covered(entry,backup['config_sources']+backup.get('optional_sources',[])):backup['config_sources'].append(entry)
        optional=backup.setdefault('optional_sources',[])
        if not covered(str(STATE),backup['config_sources']+optional):optional.append(str(STATE))
        if json.loads(old)!=backup:
            saved=SOURCE/('before-backup-inventory-'+datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ')+'.json')
            with saved.open('xb') as out:out.write(old)
            saved.chmod(0o600)
            write_json(CONFIG,backup)
        tool=Path('/usr/local/libexec/web-platform-backup.py')
        spec=importlib.util.spec_from_file_location('cloud_cd_backup_inventory',tool);module=importlib.util.module_from_spec(spec);sys.modules[spec.name]=module;spec.loader.exec_module(module)
        try:module.Backup(backup).inventory()
        except Exception:
            if CONFIG.read_bytes()!=old:CONFIG.write_bytes(old);CONFIG.chmod(0o600)
            raise
    run(['systemd-analyze','verify',str(UNITS/'cloud-deepria-cd.service'),str(UNITS/'cloud-deepria-cd.timer')])
    run(['systemctl','daemon-reload'])
    run(['/usr/bin/python3',str(BASE/'controller.py'),'--probe'])
    run(['systemctl','enable','--now','cloud-deepria-cd.timer'])
    print('CI/CD baseline and backup inventory verified',flush=True)
    print('Automatic pull-deployment timer enabled; first approved main will deploy automatically',flush=True)
    print('No migration credentials stored; DB changes require a separate rollout',flush=True)
    print('Status: python3 /etc/cloud-deepria-cd/controller.py --status',flush=True)
    print('PWA will be included in the first automatic deployment; no manual Compose edit needed',flush=True)

if __name__=='__main__':
    try:main()
    except Exception:
        import traceback
        os.umask(0o077)
        with (SOURCE/'install-error.log').open('w') as out:traceback.print_exc(file=out)
        raise SystemExit('CI/CD installation stopped; private diagnostic saved. Inspect before retrying.') from None
