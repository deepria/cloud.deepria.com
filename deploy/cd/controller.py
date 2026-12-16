#!/usr/bin/env python3
"""VM105 pull deployment controller. Trusted installed code; releases are data only."""
from __future__ import annotations
import argparse
import fcntl
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
from release_manifest import REPOSITORY, full_sha, validate

PROJECT='hhnstqoaveei5fqx1r3l8yfy'
PG='mdpuj2r2naxmfdmgoxsyfdiq'
BASE=Path('/etc/cloud-deepria-cd')
STATE=Path('/var/lib/cloud-deepria-cd')
PUBLIC='https://cloud.deepria.com'
class GuardError(Exception):pass
class NotReady(Exception):pass

class PublicRedirects(urllib.request.HTTPRedirectHandler):
    def redirect_request(self,request,fp,code,msg,headers,url):
        parsed=urllib.parse.urlsplit(url)
        if parsed.scheme!='https' or parsed.hostname not in {'github.com','release-assets.githubusercontent.com','objects.githubusercontent.com'} or parsed.username or parsed.password:raise GuardError('Unexpected release redirect')
        return super().redirect_request(request,fp,code,msg,headers,url)

def command(args,*,data=None,env=None,timeout=30):
    result=subprocess.run(args,input=data,env=env,capture_output=True,timeout=timeout)
    if result.returncode:
        reason=re.fullmatch(rb'Cloud CD guard: ([A-Za-z ]{1,100})\n?',result.stderr) if args[-1]=='php' else None
        raise GuardError(reason[1].decode() if reason else 'Command failed: '+args[0])
    return result.stdout

def decode(raw):
    def unique(pairs):
        result={}
        for key,value in pairs:
            if key in result:raise GuardError('Duplicate JSON key')
            result[key]=value
        return result
    return json.loads(raw,object_pairs_hook=unique)

def fetch_release(commit):
    url='https://github.com/'+REPOSITORY+'/releases/download/deploy-'+full_sha(commit)+'/release.json'
    try:
        request=urllib.request.Request(url,headers={'User-Agent':'deepria-cloud-cd/1','Accept':'application/json'})
        with urllib.request.build_opener(PublicRedirects).open(request,timeout=20) as response:
            raw=response.read(65537)
            if len(raw)>65536:raise GuardError('Release manifest too large')
            return validate(decode(raw),commit)
    except urllib.error.HTTPError as error:
        if error.code==404:return None
        raise GuardError('Release download HTTP '+str(error.code)) from None

def write_json(path,value):
    temp=path.with_suffix('.new')
    if path.is_symlink() or temp.is_symlink():raise GuardError('Unsafe state path')
    with temp.open('w') as out:
        os.chmod(temp,0o600);json.dump(value,out,sort_keys=True,indent=2);out.write('\n');out.flush();os.fsync(out.fileno())
    os.replace(temp,path)
    directory=os.open(path.parent,os.O_RDONLY|os.O_DIRECTORY)
    try:os.fsync(directory)
    finally:os.close(directory)

class Platform:
    def __init__(self,base=BASE):self.base=base
    def coolify(self,operation,**kwargs):
        payload=json.dumps({'operation':operation,**kwargs},separators=(',',':'))
        result=command(['docker','exec','-i','-e','CLOUD_CD_REQUEST', 'coolify','php'],data=(self.base/'coolify.php').read_bytes(),env=dict(os.environ,CLOUD_CD_REQUEST=payload),timeout=60)
        return decode(result)
    def head(self):
        raw=command(['git','ls-remote','--refs','https://github.com/'+REPOSITORY+'.git','refs/heads/main'],env=dict(os.environ,GIT_TERMINAL_PROMPT='0'),timeout=20).decode().strip()
        match=re.fullmatch(r'([0-9a-f]{40})\trefs/heads/main',raw)
        if not match:raise GuardError('Cannot resolve main')
        return match[1]
    def release(self,commit):
        raw=command(['git','ls-remote','--refs','https://github.com/'+REPOSITORY+'.git','refs/tags/deploy-'+full_sha(commit)],env=dict(os.environ,GIT_TERMINAL_PROMPT='0'),timeout=20).decode().strip()
        if not raw:return None
        if raw!=commit+'\trefs/tags/deploy-'+commit:raise GuardError('Approval tag target differs')
        return fetch_release(commit)
    def verify_ci(self,release):
        def read(path):
            request=urllib.request.Request('https://api.github.com/repos/'+REPOSITORY+path,headers={'User-Agent':'deepria-cloud-cd/1','Accept':'application/vnd.github+json'})
            with urllib.request.build_opener(PublicRedirects).open(request,timeout=20) as response:
                raw=response.read(1048577)
                if len(raw)>1048576:raise GuardError('CI response too large')
                return decode(raw)
        run=read('/actions/runs/'+str(release['ci_run_id']))
        if run.get('head_sha')!=release['commit'] or run.get('head_branch')!='main' or run.get('event') not in ('push','workflow_dispatch') or run.get('path','').split('@')[0]!='.github/workflows/ci.yml' or run.get('head_repository',{}).get('full_name')!=REPOSITORY:raise GuardError('Release CI provenance differs')
        if run.get('conclusion') not in (None,'success'):raise GuardError('Release workflow failed or was cancelled')
        result=read('/actions/runs/'+str(release['ci_run_id'])+'/jobs?filter=all&per_page=100')
        jobs=result.get('jobs',[])
        if result.get('total_count',len(jobs))>len(jobs):raise GuardError('Too many CI attempts; use a new release commit')
        latest={}
        for job in jobs:
            if type(job.get('id')) is int and job['id']>0 and isinstance(job.get('name'),str):
                if job['name'] not in latest or job['id']>latest[job['name']]['id']:latest[job['name']]=job
        passed={name for name,job in latest.items() if job.get('status')=='completed' and job.get('conclusion')=='success'}
        if not {'api','web','images','publish'}.issubset(passed):raise GuardError('Release has not passed required CI jobs')
        approval=latest.get('approve',{})
        if approval.get('status')!='completed':raise NotReady('Approval publication is finishing')
        if approval.get('conclusion')!='success':raise GuardError('Release approval job failed')
    def actual_schema(self):
        query="SELECT coalesce(json_agg(json_build_object('version',version,'checksum',encode(checksum,'hex'),'success',success) ORDER BY version),'[]'::json) FROM public._sqlx_migrations;"
        rows=decode(command(['docker','exec','--user','postgres',PG,'psql','-XAt','-U','postgres','-d','cloud_stage','-v','ON_ERROR_STOP=1','-c',query]))
        if any(not row['success'] for row in rows):raise GuardError('Failed database migration exists')
        return [{'version':row['version'],'checksum':row['checksum']} for row in rows]
    def backup_guard(self):
        active=command(['systemctl','show','web-platform-backup.service','--property=ActiveState','--value']).strip()
        if active in (b'active',b'activating',b'deactivating'):raise NotReady('Daily backup is running')
        config=decode(Path('/etc/web-platform-backup/backup.json').read_bytes())
        if not any(v['volume']=='cloud-deepria-uploads' for v in config.get('unbacked_file_volumes',[])) or any(v['volume']=='cloud-deepria-uploads' for v in config.get('external_file_backups',[])):raise GuardError('File-body backup exclusion changed')
        if b'cloud-file-backup.service' in command(['systemctl','show','web-platform-backup.service','--property=ExecStartPre','--value']):raise GuardError('File-body backup dependency changed')
        if command(['systemctl','is-active','web-platform-backup.timer']).strip()!=b'active':raise GuardError('Daily DB/config backup timer inactive')
    def pull(self,release):
        for name in ('api','web'):
            pin=release[name+'_image'];command(['docker','pull',pin],timeout=300)
            image=decode(command(['docker','image','inspect',pin]))[0]
            if image['Os']!='linux' or image['Architecture']!='amd64' or image['Config'].get('Labels',{}).get('org.opencontainers.image.revision')!=release['commit']:raise GuardError('Image revision/platform differs')
        embedded=decode(command(['docker','run','--rm','--network','none','--read-only','--cap-drop','ALL','--security-opt','no-new-privileges','--pids-limit','64','--memory','128m',release['api_image'],'schema-manifest']))
        if embedded!=release['schema']:raise GuardError('Compiled migration manifest differs')
    def public_json(self,path):
        raw=command(['curl','--max-time','10','--max-filesize','65536','--fail','--silent','--show-error','--header','Cache-Control: no-cache',PUBLIC+path],timeout=15)
        return decode(raw)
    def runtime(self,pins,release=None):
        try:
            containers=decode(command(['docker','inspect',*[name+'-'+PROJECT for name in ('api','verify-uploads','web','tusd')]]))
            ids={name:decode(command(['docker','image','inspect',pins[name+'_image']]))[0]['Id'] for name in ('api','web')}
            for name,c in zip(('api','verify-uploads','web','tusd'),containers):
                if not c['State']['Running']:return False
                if name!='tusd' and c['Image']!=ids['web' if name=='web' else 'api']:return False
                if name=='web' and c['State'].get('Health',{}).get('Status')!='healthy':return False
                if name=='api':
                    if c['Mounts']:return False
                else:
                    mounts=[m for m in c['HostConfig'].get('Mounts',[]) if m['Target']=='/srv/tusd-data']
                    if len(mounts)!=1 or mounts[0]['Source']!='cloud-deepria-uploads' or mounts[0]['VolumeOptions']['Subpath']!='deepria-cloud/uploads' or bool(mounts[0].get('ReadOnly',False))!=(name=='web'):return False
                if name=='verify-uploads' and c['Config']['User']!='1000:1000':return False
            ready=decode(command(['docker','exec','web-'+PROJECT,'wget','-q','-O','-','-T','10','http://127.0.0.1:8080/api/ready']))
            if ready.get('status')!='ready' or self.public_json('/api/ready').get('status')!='ready':return False
            if release:
                web=self.public_json('/version.json');api=self.public_json('/api/version')
                if web.get('revision')!=release['commit'] or api.get('revision')!=release['commit'] or web.get('pwa_version')!=release['pwa_version']:return False
            for path in ('/api/files','/api/folders','/api/tasks'):
                status=command(['curl','--max-time','10','--silent','--show-error','--output','/dev/null','--write-out','%{http_code}',PUBLIC+path],timeout=15)
                if status!=b'401':return False
            return True
        except (GuardError,ValueError,KeyError,subprocess.TimeoutExpired):return False

class Controller:
    def __init__(self,platform,config,state,save):self.p=platform;self.config=config;self.state=state;self.save_callback=save
    def save(self,**values):
        self.state.update(values);self.state['updated_at']=int(time.time());self.save_callback(self.state)
    def schema_guard(self,release):
        if release['database_contract']!=self.config['database_contract'] or release['schema']!=self.config['schema'] or self.p.actual_schema()!=release['schema']:raise GuardError('Database contract changed: manual schema/grant rollout required')
    def queue(self,pins,expected,release,phase,previous):
        pending={'phase':phase,'release':release,'previous':previous,'pins':pins,'activity':None,'started_at':int(time.time())}
        self.save(phase='submitting',pending=pending)
        # A lost queue response is never retried automatically.
        result=self.p.coolify('deploy',pins=pins,expected_pins=expected,compose_contract=self.config['compose_contract'])
        activity=result.get('activity')
        if type(activity) is not int or activity<=0:raise GuardError('Missing Coolify activity; inspect before retry')
        pending['activity']=activity;self.save(phase=phase,pending=pending)
    def observe(self):
        pending=self.state['pending']
        if not pending.get('activity'):raise GuardError('Uncertain deployment submission; inspect Coolify before retry')
        self.schema_guard(pending['release'])
        result=self.p.coolify('status',activity=pending['activity']);status=result.get('status')
        if status in ('queued','in_progress'):
            if time.time()-pending['started_at']>900:raise GuardError('Deployment activity overdue; inspect Coolify before retry')
            return
        if status=='finished' and self.p.runtime(pending['pins'],pending['release'] if pending['phase']=='deploying' else pending['previous'].get('release')):
            if pending['phase']=='deploying':
                self.save(phase='verified',current={'pins':pending['pins'],'release':pending['release']},pending=None,last_error=None)
            else:self.save(phase='rolled_back',current=pending['previous'],pending=None,last_error='New release failed; previous images restored')
            return
        if status=='finished':
            if 'finished_seen_at' not in pending:
                pending['finished_seen_at']=int(time.time());self.save(pending=pending)
            if time.time()-pending['finished_seen_at']<180:return
        if status not in ('finished','error','failed','killed','cancelled','closed'):raise GuardError('Unknown Coolify activity state')
        if pending['phase']=='rolling_back':raise GuardError('Rollback could not be verified; inspect Coolify')
        self.save(rejected=pending['release']['commit'])
        self.queue(pending['previous']['pins'],pending['pins'],pending['release'],'rolling_back',pending['previous'])
    def tick(self):
        if self.state.get('pending'):return self.observe()
        if time.time()<self.state.get('next_check_at',0):return
        head=self.p.head()
        if self.state.get('rejected')==head:return
        current=self.state.get('current')
        if current and current.get('release',{}).get('commit')==head:
            if self.state.get('phase')!='verified':self.save(phase='verified',last_error=None)
            return
        release=self.p.release(head)
        if release is None:
            self.save(phase='waiting_for_ci',target=head,last_error=None);return
        validate(release,head)
        self.schema_guard(release)
        try:self.p.verify_ci(release)
        except NotReady:self.save(phase='waiting_for_ci',target=head);return
        snapshot=self.p.coolify('inspect')
        if snapshot['compose_contract']!=self.config['compose_contract']:raise GuardError('Compose configuration changed; review before deployment')
        if snapshot.get('busy'):self.save(phase='waiting_for_coolify',target=head);return
        if not self.p.runtime(snapshot['pins'],current.get('release') if current else None):raise GuardError('Current runtime is not a healthy deployment baseline')
        if current and current['pins']!=snapshot['pins']:raise GuardError('Manual image change detected; review baseline')
        try:self.p.backup_guard()
        except NotReady:self.save(phase='waiting_for_backup',target=head);return
        self.p.pull(release);self.schema_guard(release)
        try:self.p.backup_guard()
        except NotReady:self.save(phase='waiting_for_backup',target=head);return
        if self.p.head()!=head:self.save(phase='superseded',target=head);return
        previous=current or {'pins':snapshot['pins']}
        self.queue({'api_image':release['api_image'],'web_image':release['web_image']},snapshot['pins'],release,'deploying',previous)

def main():
    parser=argparse.ArgumentParser();parser.add_argument('--status',action='store_true');parser.add_argument('--probe',action='store_true');args=parser.parse_args()
    if os.geteuid()!=0 or socket.gethostname()!='web-platform':raise GuardError('Run on VM105 root@web-platform')
    os.umask(0o077)
    config=decode((BASE/'config.json').read_bytes())
    if args.probe:
        p=Platform();snapshot=p.coolify('inspect')
        if snapshot['busy'] or snapshot['compose_contract']!=config['compose_contract'] or p.actual_schema()!=config['schema'] or not p.runtime(snapshot['pins']):raise GuardError('Baseline probe failed')
        p.backup_guard();print('CD baseline probe passed; no deployment requested');return
    STATE.mkdir(mode=0o700,exist_ok=True)
    with (STATE/'lock').open('a') as lock:
        try:fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        except BlockingIOError:return
        path=STATE/'status.json';state=decode(path.read_bytes()) if path.exists() else {}
        if args.status:print(json.dumps(state,indent=2));return
        controller=Controller(Platform(),config,state,lambda value:write_json(path,value))
        try:controller.tick()
        except Exception as error:
            # Never serialize subprocess output, environment, config or HTTP bodies.
            controller.save(phase='needs_review' if state.get('pending') else 'blocked',next_check_at=int(time.time())+120,last_error=str(error) if isinstance(error,GuardError) else type(error).__name__)
            print('Cloud CD blocked: '+controller.state['last_error'],flush=True);raise SystemExit(1) from None
        print('Cloud CD: '+controller.state.get('phase','idle'),flush=True)

if __name__=='__main__':main()
