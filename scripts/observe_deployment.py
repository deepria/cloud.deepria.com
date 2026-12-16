#!/usr/bin/env python3
"""Observe public revisions without sending any management credentials."""
import json
import os
import re
import subprocess
import time
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'deploy/cd'))
from release_manifest import full_sha

def get(path):
    r=subprocess.run(['curl','--max-time','8','--max-filesize','65536','--fail','--silent','--show-error','--header','Cache-Control: no-cache','https://cloud.deepria.com'+path],capture_output=True,timeout=10)
    try:return json.loads(r.stdout) if r.returncode==0 else {}
    except (ValueError,UnicodeError):return {}
if __name__=='__main__':
    sha=full_sha(os.environ['GITHUB_SHA'])
    for attempt in range(80):
        current=subprocess.run(['git','ls-remote','--refs','origin','refs/heads/main'],capture_output=True,check=True,timeout=20).stdout.decode().strip()
        if current!=sha+'\trefs/heads/main':print('Main advanced; observation superseded');raise SystemExit(0)
        if get('/version.json').get('revision')==sha and get('/api/version').get('revision')==sha and get('/api/ready').get('status')=='ready':
            print('Verified production web/API revision '+sha);raise SystemExit(0)
        print('Waiting for VM deployment ('+str(attempt+1)+')',flush=True);time.sleep(10)
    raise SystemExit('Production did not reach the approved revision. Inspect cloud-deepria-cd.service/status.json; no deployment was retried here.')
