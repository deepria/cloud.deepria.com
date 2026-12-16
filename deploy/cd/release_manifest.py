#!/usr/bin/env python3
"""Create/validate the data-only deployment manifest. No credentials or commands."""
import hashlib
import json
import re
from pathlib import Path

REPOSITORY='deepria/cloud.deepria.com'
SHA=re.compile(r'[0-9a-f]{40}')
def full_sha(value):
    if not isinstance(value,str) or not SHA.fullmatch(value):raise ValueError('Expected full commit SHA')
    return value

def schema(root):
    rows=[]
    for path in sorted((Path(root)/'db/migrations').glob('*.sql')):
        match=re.fullmatch(r'(\d+)_.+\.sql',path.name)
        if not match:raise ValueError('Unexpected migration filename')
        rows.append({'version':int(match[1]),'checksum':hashlib.sha384(path.read_bytes()).hexdigest()})
    return rows

def database_contract(root):
    root=Path(root)
    files=sorted([*(root/'db/migrations').glob('*.sql'),*(root/'deploy').rglob('*.sql')])
    values=[{'path':str(path.relative_to(root)),'sha256':hashlib.sha256(path.read_bytes()).hexdigest()} for path in files]
    return hashlib.sha256(json.dumps(values,sort_keys=True,separators=(',',':')).encode()).hexdigest()

def validate(value,commit):
    full_sha(commit)
    if not isinstance(value,dict) or set(value)!={'format','repository','commit','api_image','web_image','schema','database_contract','deployment_contract','pwa_version','ci_run_id'}:raise ValueError('Unexpected release fields')
    if value['format']!=1 or value['deployment_contract']!=1 or value['repository']!=REPOSITORY or value['commit']!=commit:raise ValueError('Unexpected release origin or version')
    for component in ('api','web'):
        if not isinstance(value[component+'_image'],str) or not re.fullmatch('ghcr.io/deepria/cloud-deepria-'+component+r'@sha256:[0-9a-f]{64}',value[component+'_image']):raise ValueError('Unpinned or foreign image')
    if not re.fullmatch('[0-9a-f]{64}',value['database_contract']) or not re.fullmatch('[0-9a-f]{20}',value['pwa_version']):raise ValueError('Invalid contract or PWA version')
    if type(value['ci_run_id']) is not int or value['ci_run_id']<=0:raise ValueError('Invalid CI run')
    rows=value['schema']
    if not isinstance(rows,list) or not rows or len(rows)>1000:raise ValueError('Invalid schema list')
    last=0
    for row in rows:
        if not isinstance(row,dict) or set(row)!={'version','checksum'} or type(row['version']) is not int or row['version']<=last or not isinstance(row['checksum'],str) or not re.fullmatch('[0-9a-f]{96}',row['checksum']):raise ValueError('Invalid schema row')
        last=row['version']
    return value

def create(root,commit,pins,pwa_version,run_id):
    value={'format':1,'repository':REPOSITORY,'commit':full_sha(commit),'api_image':pins['api_image'],'web_image':pins['web_image'],'schema':schema(root),'database_contract':database_contract(root),'deployment_contract':1,'pwa_version':pwa_version,'ci_run_id':run_id}
    return validate(value,commit)

if __name__=='__main__':
    import argparse
    parser=argparse.ArgumentParser();parser.add_argument('--commit',required=True);parser.add_argument('--pins',type=Path,required=True);parser.add_argument('--version',type=Path,required=True);parser.add_argument('--output',type=Path,required=True);parser.add_argument('--run-id',type=int,required=True)
    args=parser.parse_args();version=json.loads(args.version.read_text());assert version['revision']==args.commit
    args.output.write_text(json.dumps(create(Path(__file__).resolve().parents[2],args.commit,json.loads(args.pins.read_text()),version['pwa_version'],args.run_id),indent=2)+'\n')
