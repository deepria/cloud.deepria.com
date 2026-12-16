#!/usr/bin/env python3
"""Publish the exact local images exported after the integration test."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'deploy/cd'))
from release_manifest import full_sha

def run(args,**kwargs):return subprocess.run(args,capture_output=True,check=True,**kwargs).stdout
if __name__=='__main__':
    sha=full_sha(os.environ['GITHUB_SHA'])
    if os.environ['GITHUB_REF'] not in ('refs/heads/main','refs/tags/staging-'+sha) or os.environ['GITHUB_EVENT_NAME'] not in ('push','workflow_dispatch'):raise SystemExit('Untrusted publish trigger')
    run(['docker','login','ghcr.io','--username',os.environ['GITHUB_ACTOR'],'--password-stdin'],input=os.environ['GHCR_TOKEN'].encode(),timeout=30)
    pins={}
    for component in ('api','web'):
        local='cloud-deepria-'+component+':tested'
        meta=json.loads(run(['docker','image','inspect',local]))[0]
        assert meta['Os']=='linux' and meta['Architecture']=='amd64' and meta['Config']['Labels']['org.opencontainers.image.revision']==sha
        target='ghcr.io/deepria/cloud-deepria-'+component+':'+sha
        run(['docker','tag',local,target],timeout=30)
        output=run(['docker','push',target],timeout=300).decode()
        digests=re.findall(r'digest: (sha256:[0-9a-f]{64})',output);assert len(digests)==1
        pins[component+'_image']='ghcr.io/deepria/cloud-deepria-'+component+'@'+digests[0]
    Path('image-pins.json').write_text(json.dumps(pins,indent=2)+'\n')
    Path('web-version.json').write_bytes(run(['docker','run','--rm','--network','none','--read-only','--entrypoint','cat','cloud-deepria-web:tested','/usr/share/nginx/html/version.json'],timeout=30))
    compiled=json.loads(run(['docker','run','--rm','--network','none','--read-only','cloud-deepria-api:tested','schema-manifest'],timeout=30))
    from release_manifest import schema
    assert compiled==schema(Path(__file__).resolve().parents[1])
    print(json.dumps(pins,indent=2))
