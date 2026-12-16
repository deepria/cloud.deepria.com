#!/usr/bin/env python3
"""Publish a data-only approval only after tests and both image pushes succeed."""
import json
import os
from pathlib import Path
import subprocess
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'deploy/cd'))
from release_manifest import REPOSITORY, full_sha, validate

def run(args):return subprocess.run(args,check=True,capture_output=True,timeout=60).stdout
if __name__=='__main__':
    sha=full_sha(os.environ['GITHUB_SHA'])
    assert os.environ['GITHUB_REF']=='refs/heads/main' and os.environ['GITHUB_EVENT_NAME'] in ('push','workflow_dispatch')
    current=run(['git','ls-remote','--refs','origin','refs/heads/main']).decode().strip()
    if current!=sha+'\trefs/heads/main':print('Main advanced; approval skipped');raise SystemExit(0)
    manifest=validate(json.loads(Path('release.json').read_text()),sha)
    tag='deploy-'+sha
    # The first approval is immutable in this workflow. Reruns reuse it, never clobber.
    existing=subprocess.run(['gh','release','view',tag,'--repo',REPOSITORY,'--json','isDraft,tagName'],capture_output=True,timeout=30)
    if existing.returncode==0:
        info=json.loads(existing.stdout)
        if info['isDraft']:raise SystemExit('An incomplete draft exists; inspect it before retrying')
        ref=json.loads(run(['gh','api','repos/'+REPOSITORY+'/git/ref/tags/'+tag]))
        assert ref['object']['type']=='commit' and ref['object']['sha']==sha
        old=json.loads(run(['gh','release','download',tag,'--repo',REPOSITORY,'--pattern','release.json','--output','-']))
        validate(old,sha)
        if old['schema']!=manifest['schema'] or old['database_contract']!=manifest['database_contract'] or old['pwa_version']!=manifest['pwa_version']:raise SystemExit('Existing approval has a different contract')
        print('Existing published approval retained');raise SystemExit(0)
    # A pre-existing tag must resolve to exactly this commit.
    refs=run(['git','ls-remote','--refs','origin','refs/tags/'+tag]).decode().strip()
    if refs and refs!=sha+'\trefs/tags/'+tag:raise SystemExit('Existing approval tag differs')
    run(['gh','release','create',tag,'release.json','install-vm105.py','install-vm105.py.sha256','--repo',REPOSITORY,'--target',sha,'--title','Deploy '+sha[:12],'--notes','CI-verified pinned images. Schema and grants must match the installed database contract.','--draft'])
    run(['gh','release','edit',tag,'--repo',REPOSITORY,'--draft=false','--latest=false'])
    print('Published deployment approval '+sha)
