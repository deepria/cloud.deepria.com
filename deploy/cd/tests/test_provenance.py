import ast
import base64
import gzip
import importlib.util
import json
from pathlib import Path
import sys
import types
import unittest
from unittest.mock import patch
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from controller import Platform,GuardError,NotReady
from test_controller import release
from release_manifest import schema

class Response:
    def __init__(self,value):self.value=value
    def __enter__(self):return self
    def __exit__(self,*args):pass
    def read(self,n):return json.dumps(self.value).encode()[:n]
class Provenance(unittest.TestCase):
    def test_backup_inventory_does_not_duplicate_existing_parent_paths(self):
        from install import covered
        self.assertTrue(covered('/etc/systemd/system/cloud-deepria-cd.service',['/etc/systemd/system']))
        self.assertFalse(covered('/etc/cloud-deepria-cd',['/etc/coolify']))
        self.assertFalse(covered('/etc/systemd/system-other/file',['/etc/systemd/system']))

    def test_source_branch_event_and_all_required_jobs(self):
        r=release();requests=[]
        run={'head_sha':r['commit'],'head_branch':'main','event':'push','path':'.github/workflows/ci.yml','head_repository':{'full_name':'deepria/cloud.deepria.com'}}
        jobs={'jobs':[{'id':i+1,'name':name,'status':'completed','conclusion':'success'} for i,name in enumerate(('api','web','images','publish','approve'))]}
        def open(request,timeout):
            requests.append(request)
            self.assertNotIn('Authorization',request.headers)
            return Response(jobs if '/jobs?' in request.full_url else run)
        with patch('controller.urllib.request.build_opener',return_value=types.SimpleNamespace(open=open)):
            Platform().verify_ci(r)
            self.assertEqual(len(requests),2)
            jobs['jobs'][-1]['status']='in_progress'
            with self.assertRaises(NotReady):Platform().verify_ci(r)
            jobs['jobs'][-1]['status']='completed';jobs['jobs'][-1]['conclusion']='failure'
            with self.assertRaises(GuardError):Platform().verify_ci(r)
            jobs['jobs'][-1]['conclusion']='success'
            jobs['jobs'].append({'id':50,'name':'api','status':'completed','conclusion':'failure'})
            with self.assertRaises(GuardError):Platform().verify_ci(r)
            run['event']='pull_request'
            with self.assertRaises(GuardError):Platform().verify_ci(r)
    def test_installer_contains_only_reviewed_fixed_source_and_policy(self):
        root=Path(__file__).resolve().parents[3]
        spec=importlib.util.spec_from_file_location('cd_installer_builder',root/'scripts/build_cd_installer.py');module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
        script=module.build('a'*40);tree=ast.parse(script)
        assignments=[node for node in tree.body if isinstance(node,ast.Assign) and any(isinstance(t,ast.Name) and t.id=='payload' for t in node.targets)]
        blob=base64.b64decode(ast.literal_eval(assignments[0].value.args[0]))
        files=json.loads(gzip.decompress(blob))
        self.assertEqual(len(files),7)
        for name,text in files.items():
            if name!='install-policy.json':self.assertEqual(text,(root/'deploy/cd'/name).read_text())
        policy=json.loads(files['install-policy.json']);self.assertEqual(policy['bootstrap_commit'],'a'*40);self.assertEqual(policy['schema'],schema(root))
        self.assertIn('No migration credentials stored',files['install.py'])

if __name__=='__main__':unittest.main()
