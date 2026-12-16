#!/usr/bin/env python3
"""Read-only PWA artifact/header checks against the isolated Compose web service."""
import json
import os
import re
import struct
from urllib.request import urlopen

origin = 'http://127.0.0.1:' + os.environ.get('WEB_PORT', '8080')
def read(path):
    with urlopen(origin + path, timeout=15) as response:
        assert response.status == 200
        return response.headers, response.read()

headers, source = read('/sw.js')
assert 'no-cache' in headers['Cache-Control']
assert headers['Service-Worker-Allowed'] == '/'
assert 'javascript' in headers['Content-Type']
worker = source.decode()
assert re.search(r'const VERSION = "[0-9a-f]{20}"', worker)
paths = json.loads(re.search(r'const ASSETS = (\[.*\])', worker)[1])
assert '/offline.html' in paths and '/manifest.webmanifest' in paths
assert not any(path.startswith(('/api', '/uploads', '/internal', '/_protected')) or path == '/index.html' for path in paths)
for path in paths:
    assert path in ('/offline.html', '/manifest.webmanifest', '/favicon.svg') or path.startswith(('/assets/', '/icons/'))
    read(path)
headers, body = read('/manifest.webmanifest')
assert 'application/manifest+json' in headers['Content-Type']
assert 'no-cache' in headers['Cache-Control']
manifest = json.loads(body)
assert manifest['id'] == '/' and manifest['scope'] == '/' and manifest['start_url'] == '/memos'
assert manifest['display'] == 'standalone'
for icon in manifest['icons']:
    _, payload = read(icon['src'])
    assert payload[:8] == b'\x89PNG\r\n\x1a\n'
    width, height = struct.unpack('>II', payload[16:24])
    assert icon['sizes'] == f'{width}x{height}'
assert any(icon['purpose'] == 'maskable' for icon in manifest['icons'])
headers, version_body = read('/version.json')
assert 'no-store' in headers['Cache-Control']
version = json.loads(version_body)
assert version['revision'] == os.environ.get('APP_REVISION', 'development')
assert version['pwa_version'] == re.search(r'const VERSION = \"([a-f0-9]{20})\"', worker)[1]
api_headers, api_version = read('/api/version')
assert 'no-store' in api_headers['Cache-Control']
assert json.loads(api_version)['revision'] == version['revision']
headers, html = read('/index.html')
assert 'no-cache' in headers['Cache-Control']
assert b'rel="manifest"' in html and b'apple-touch-icon' in html
_, offline = read('/offline.html')
assert '인터넷 연결을 확인'.encode() in offline
assert b'/api/' not in offline and b'localStorage' not in offline
print('PWA assets OK: manifest/icons, worker scope/MIME/cache headers, public-only precache and generic offline help')
