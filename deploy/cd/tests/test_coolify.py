import base64
import json
import os
from pathlib import Path
import shutil
import subprocess
import unittest

class CoolifyContract(unittest.TestCase):
    def test_php_mount_identity_and_fingerprint_guards(self):
        source=(Path(__file__).resolve().parents[1]/'coolify.php').read_text()
        functions=source[source.index('function validPin'):source.index('\ntry {')]
        api='ghcr.io/deepria/cloud-deepria-api@sha256:'+'1'*64
        web='ghcr.io/deepria/cloud-deepria-web@sha256:'+'2'*64
        mount={'type':'volume','source':'uploads-data','target':'/srv/tusd-data','volume':{'subpath':'deepria-cloud/uploads'}}
        fixture={'services':{'api':{'image':api},'web':{'image':web,'volumes':[{**mount,'read_only':True}]},'verify-uploads':{'image':api,'user':'1000:1000','volumes':[mount]},'tusd':{'image':'tusproject/tusd:v2.10.1@sha256:7b1c552a8b42f4b36cb01f2a3bd49f82ab078b2eefd191459e716141dd50376c','volumes':[mount]}},'volumes':{'uploads-data':{'external':True,'name':'cloud-deepria-uploads'}}}
        setup=json.dumps(fixture,separators=(',',':'))
        program='''<?php
        function parseDockerComposeYaml(string $raw):array {global $fixture;return $fixture;}
        '''+functions+'''
        $base=json_decode(base64_decode('''+repr(base64.b64encode(setup.encode()).decode())+'''),true);
        $fixture=$base;$raw=$base['services']['api']['image']."\\n".$base['services']['web']['image'];
        $original=inspectCompose($raw);
        foreach (['web_rw','worker_user','api_mount','foreign_pin','foreign_volume','extra_service'] as $case) {
            $fixture=$base;
            if($case==='web_rw')$fixture['services']['web']['volumes'][0]['read_only']=false;
            if($case==='worker_user')$fixture['services']['verify-uploads']['user']='0:0';
            if($case==='api_mount')$fixture['services']['api']['volumes']=['/host:/host'];
            if($case==='foreign_pin')$fixture['services']['api']['image']='evil:latest';
            if($case==='foreign_volume')$fixture['volumes']['uploads-data']['name']='other';
            if($case==='extra_service')$fixture['services']['extra']=[];
            try {inspectCompose($raw);throw new RuntimeException('Guard accepted '.$case);}catch(LogicException $e){}
        }
        $fixture=$base;$nextApi='ghcr.io/deepria/cloud-deepria-api@sha256:'.str_repeat('3',64);$nextWeb='ghcr.io/deepria/cloud-deepria-web@sha256:'.str_repeat('4',64);
        $next=str_replace([$base['services']['api']['image'],$base['services']['web']['image']],[$nextApi,$nextWeb],$raw);
        $fixture['services']['api']['image']=$nextApi;$fixture['services']['verify-uploads']['image']=$nextApi;$fixture['services']['web']['image']=$nextWeb;
        if(inspectCompose($next)['compose_contract']!==$original['compose_contract'])throw new RuntimeException('Image-only fingerprint changed');
        echo "Coolify PHP contract guards passed\\n";
        '''
        if shutil.which('php'):command=['php']
        else:
            command=['docker']
            if os.environ.get('CD_TEST_DOCKER_CONTEXT'):command+=['--context',os.environ['CD_TEST_DOCKER_CONTEXT']]
            command+=['run','--rm','-i','php@sha256:150f2510d8d74a01a9dffa2fcaf1ec59050b9b8d6cf5c29ffa32b668f4fa0f01','php']
        result=subprocess.run(command,input=program.encode(),capture_output=True,timeout=60)
        self.assertEqual(result.returncode,0,result.stderr.decode(errors='replace'))
        self.assertIn(b'Coolify PHP contract guards passed',result.stdout)

if __name__=='__main__':unittest.main()
