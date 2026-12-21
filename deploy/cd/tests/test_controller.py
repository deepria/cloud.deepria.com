import copy
import json
from pathlib import Path
import sys
import unittest
import time
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from controller import Controller, GuardError, NotReady, PublicRedirects, decode
from release_manifest import validate, database_contract, schema

A='a'*40
PINS={'api_image':'ghcr.io/deepria/cloud-deepria-api@sha256:'+'1'*64,'web_image':'ghcr.io/deepria/cloud-deepria-web@sha256:'+'2'*64}
OLD={'api_image':'ghcr.io/deepria/cloud-deepria-api@sha256:'+'3'*64,'web_image':'ghcr.io/deepria/cloud-deepria-web@sha256:'+'4'*64}
ROWS=[{'version':202611260001,'checksum':'a'*96}]
def release():return {'format':1,'repository':'deepria/cloud.deepria.com','commit':A,**PINS,'schema':ROWS,'database_contract':'5'*64,'deployment_contract':1,'pwa_version':'6'*20,'ci_run_id':123}
class Fake:
    def __init__(self):
        self.sha=A;self.approved=release();self.rows=ROWS;self.pins=OLD.copy();self.contract='contract';self.busy=False;self.activity=0;self.status='queued';self.queue=[];self.pulls=[];self.before_queue=None;self.after_pull=None;self.lost=False;self.backup_busy=False;self.healthy=True
    def head(self):return self.sha
    def release(self,sha):return self.approved
    def verify_ci(self,release):pass
    def actual_schema(self):return self.rows
    def coolify(self,operation,**kw):
        if operation=='inspect':return {'pins':self.pins,'compose_contract':self.contract,'busy':self.busy}
        if operation=='status':return {'status':self.status}
        if self.before_queue:self.before_queue()
        self.queue.append(kw);self.pins=kw['pins'];self.activity+=1
        if self.lost:raise GuardError('Lost queue response')
        return {'activity':self.activity}
    def runtime(self,pins,release=None):return self.healthy
    def pull(self,value):
        self.pulls.append(value)
        if self.after_pull:self.after_pull()
    def backup_guard(self):
        if self.backup_busy:raise NotReady()
class Cases(unittest.TestCase):
    def setUp(self):
        self.p=Fake();self.state={};self.saved=[]
        self.c=Controller(self.p,{'schema':ROWS,'database_contract':'5'*64,'compose_contract':'contract'},self.state,lambda value:self.saved.append(copy.deepcopy(value)))
    def test_ci_and_backup_wait_do_not_mutate(self):
        self.p.approved=None;self.c.tick();self.assertEqual(self.state['phase'],'waiting_for_ci');self.assertFalse(self.p.queue)
        self.p.approved=release();self.p.backup_busy=True;self.c.tick();self.assertEqual(self.state['phase'],'waiting_for_backup');self.assertFalse(self.p.pulls);self.assertFalse(self.p.queue)
    def test_schema_grants_and_compose_gates(self):
        for field in ['schema','database_contract']:
            self.p.approved=release();self.p.approved[field]=[] if field=='schema' else '7'*64
            with self.assertRaises((GuardError,ValueError)):self.c.tick()
        self.p.approved=release();self.p.contract='changed'
        with self.assertRaises(GuardError):self.c.tick()
        self.assertFalse(self.p.pulls);self.assertFalse(self.p.queue)
    def test_approval_publication_in_progress_waits_without_mutation(self):
        def waiting(release):raise NotReady()
        self.p.verify_ci=waiting;self.c.tick()
        self.assertEqual(self.state['phase'],'waiting_for_ci');self.assertFalse(self.p.pulls);self.assertFalse(self.p.queue)
    def test_superseded_after_pull_does_not_deploy(self):
        self.p.after_pull=lambda:setattr(self.p,'sha','b'*40)
        self.c.tick();self.assertEqual(self.state['phase'],'superseded');self.assertFalse(self.p.queue)
    def test_persist_before_queue_restart_observation_and_success(self):
        self.p.before_queue=lambda:self.assertIsNone(self.saved[-1]['pending']['activity'])
        self.c.tick();self.assertEqual(len(self.p.queue),1);self.assertEqual(self.state['phase'],'deploying')
        self.c.tick();self.assertEqual(len(self.p.queue),1)
        self.p.status='finished';self.c.tick();self.assertEqual(self.state['phase'],'verified');self.assertIsNone(self.state['pending'])
        self.c.tick();self.assertEqual(len(self.p.queue),1)
    def test_health_grace_starts_after_coolify_finishes_even_for_slow_pulls(self):
        self.c.tick();self.p.status='finished';self.p.healthy=False
        self.state['pending']['started_at']=int(time.time())-500
        self.c.tick();self.assertEqual(len(self.p.queue),1)
        self.assertIn('finished_seen_at',self.state['pending'])
        self.state['pending']['finished_seen_at']=int(time.time())-181
        self.c.tick();self.assertEqual(len(self.p.queue),2);self.assertEqual(self.state['pending']['phase'],'rolling_back')
    def test_lost_queue_response_is_not_retried(self):
        self.p.lost=True
        with self.assertRaises(GuardError):self.c.tick()
        self.assertIsNone(self.state['pending']['activity'])
        with self.assertRaises(GuardError):self.c.tick()
        self.assertEqual(len(self.p.queue),1)
    def test_failure_rolls_back_then_rejects_same_sha(self):
        self.c.tick();self.p.status='failed';self.c.tick()
        self.assertEqual(self.state['rejected'],A);self.assertEqual(self.state['pending']['phase'],'rolling_back');self.assertEqual(self.p.queue[-1]['pins'],OLD)
        self.p.status='finished';self.c.tick();self.assertEqual(self.state['phase'],'rolled_back');self.assertEqual(self.state['current']['pins'],OLD)
        self.c.tick();self.assertEqual(len(self.p.queue),2)
    def test_rollback_or_unknown_status_never_loops(self):
        self.c.tick();self.p.status='unknown'
        with self.assertRaises(GuardError):self.c.tick()
        self.assertEqual(len(self.p.queue),1)
        self.p.status='failed';self.c.tick()
        with self.assertRaises(GuardError):self.c.tick()
        self.assertEqual(len(self.p.queue),2)
    def test_schema_change_during_pending_stops_without_rollback(self):
        self.c.tick();self.p.rows=[];self.p.status='failed'
        with self.assertRaises(GuardError):self.c.tick()
        self.assertEqual(len(self.p.queue),1)
    def test_unverified_ci_cannot_pull_or_deploy(self):
        def unapproved(release):raise GuardError('Unverified CI')
        self.p.verify_ci=unapproved
        with self.assertRaises(GuardError):self.c.tick()
        self.assertFalse(self.p.pulls);self.assertFalse(self.p.queue)
    def test_busy_or_unhealthy_baseline_stops(self):
        self.p.busy=True;self.c.tick();self.assertEqual(self.state['phase'],'waiting_for_coolify')
        self.p.busy=False;self.p.healthy=False
        with self.assertRaises(GuardError):self.c.tick()
        self.assertFalse(self.p.queue)
    def test_manual_pin_change_stops(self):
        self.state['current']={'pins':PINS,'release':release()};self.p.sha='b'*40;self.p.approved={**release(),'commit':'b'*40}
        with self.assertRaises(GuardError):self.c.tick()
        self.assertFalse(self.p.pulls)

class Validation(unittest.TestCase):
    def test_pinned_origin_protocol_and_order(self):
        validate(release(),A)
        for change in [{'api_image':'ghcr.io/attacker/api@sha256:'+'1'*64},{'web_image':'ghcr.io/deepria/cloud-deepria-web:latest'},{'commit':'b'*40},{'repository':'attacker/repo'},{'format':2},{'command':'rm -rf /'},{'schema':[{'version':1,'checksum':'nope'}]}]:
            with self.assertRaises((ValueError,TypeError)):validate({**release(),**change},A)
    def test_duplicate_json_and_external_redirect(self):
        with self.assertRaises(GuardError):decode('{"commit":"a","commit":"b"}')
        for url in ['http://github.com/x','https://169.254.169.254/x','https://github.com.evil.test/x','https://user:pass@github.com/x']:
            with self.assertRaises(GuardError):PublicRedirects().redirect_request(None,None,302,'',{},url)
    def test_real_database_fingerprint_and_schema(self):
        root=Path(__file__).resolve().parents[3]
        rows=schema(root);self.assertEqual(len(rows),10);self.assertEqual(rows[-1]['version'],202612210001)
        self.assertEqual(len(database_contract(root)),64)

if __name__=='__main__':unittest.main()
