#!/usr/bin/env python3
"""Build the reviewed one-time VM installer; no network or live server changes."""
import argparse
import ast
import base64
import gzip
import hashlib
import json
from pathlib import Path
import sys
import textwrap
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'deploy/cd'))
from release_manifest import full_sha,schema,database_contract

ROOT=Path(__file__).resolve().parents[1]
def build(commit):
    full_sha(commit)
    names=['controller.py','release_manifest.py','coolify.php','install.py','cloud-deepria-cd.service','cloud-deepria-cd.timer']
    files={name:(ROOT/'deploy/cd'/name).read_text() for name in names}
    files['install-policy.json']=json.dumps({'bootstrap_commit':commit,'schema':schema(ROOT),'database_contract':database_contract(ROOT)},sort_keys=True,indent=2)
    for name,text in files.items():
        if name.endswith('.py'):ast.parse(text)
    payload=gzip.compress(json.dumps(files,sort_keys=True).encode(),mtime=0)
    wrapper='''#!/usr/bin/env python3
# One-time reviewed bootstrap. Future releases carry only data, never server scripts.
import base64,gzip,hashlib,json,os,socket,subprocess
from pathlib import Path
assert os.geteuid()==0 and socket.gethostname()=='web-platform','Run on VM105 root@web-platform'
os.umask(0o077)
payload=base64.b64decode('''+repr('\n'.join(textwrap.wrap(base64.b64encode(payload).decode(),100)))+''')
assert hashlib.sha256(payload).hexdigest()=='''+repr(hashlib.sha256(payload).hexdigest())+'''
files=json.loads(gzip.decompress(payload))
assert set(files)=={'controller.py','release_manifest.py','coolify.php','install.py','cloud-deepria-cd.service','cloud-deepria-cd.timer','install-policy.json'}
for name,source in files.items():
    if name.endswith('.py'):compile(source,name,'exec')
base=Path('/root/cloud-cicd-setup-'''+commit[:12]+'''');assert not base.is_symlink()
base.mkdir(mode=0o700,exist_ok=True);assert base.stat().st_uid==0 and not base.stat().st_mode&0o077
for name,source in files.items():
    path=base/name;data=source.encode();assert not path.is_symlink()
    if path.exists():assert path.is_file() and path.read_bytes()==data,'Existing setup file differs; preserved'
    else:
        with path.open('xb') as out:out.write(data)
    path.chmod(0o600)
subprocess.run(['/usr/bin/python3',str(base/'install.py')],check=True)
'''
    ast.parse(wrapper)
    return wrapper

if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('--commit',required=True);parser.add_argument('--output',required=True,type=Path);args=parser.parse_args()
    data=build(args.commit).encode();args.output.write_bytes(data)
    args.output.with_suffix(args.output.suffix+'.sha256').write_text(hashlib.sha256(data).hexdigest()+'  '+args.output.name+'\n')
