#!/usr/bin/env python3
"""Exercise the real HTTP boundary on loopback and a private disposable directory."""
from contextlib import contextmanager
from http.client import HTTPConnection
from pathlib import Path
from urllib.parse import urlencode
import json
import os
import secrets
import socket
import subprocess
import tempfile
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / 'target'
AGENT = ROOT / 'agent/target/debug/rbay-agent'
TOKEN = secrets.token_hex(32)
TARGET.mkdir(exist_ok=True)
PATHS = [
    ('GET', '/api/storage'), ('GET', '/api/files?path='),
    ('GET', '/api/files/download?path=hello'), ('POST','/api/files/folder'),
    ('POST','/api/files/move'), ('POST','/api/files/trash'), ('GET','/api/files/trash'),
    ('POST','/api/files/restore'), ('POST','/api/files/upload?path=new'),
    ('PUT','/api/storage/policy')
]


class Server:
    def __init__(self, port):
        self.port = port

    def request(self, method, path, status=200, data=None, token=TOKEN, pool=None):
        headers = {} if token is None else {'Authorization':'Bearer '+token}
        if pool is not None:
            headers["X-RBay-Pool"] = pool
        if isinstance(data,dict):
            headers['Content-Type']='application/json'
            data=json.dumps(data)
        conn=HTTPConnection('127.0.0.1',self.port,timeout=10)
        try:
            conn.request(method,path,data,headers)
            r=conn.getresponse()
            body=r.read()
            assert r.status==status, (method,path,r.status,status)
            assert TOKEN.encode() not in body
            assert r.getheader('Cache-Control')=='no-store'
            if 'application/json' in r.getheader('Content-Type',''):
                return json.loads(body)
            if '/download?' in path and r.status==200:
                assert r.getheader('Content-Disposition')=='attachment'
                assert r.getheader('X-Content-Type-Options')=='nosniff'
            return body
        finally:
            conn.close()


def settings(port,opts):
    env={k:v for k,v in os.environ.items() if not k.startswith('RBAY_')}
    return dict(env,RBAY_PORT=str(port),RBAY_TOKEN=TOKEN,**opts)


@contextmanager
def server(**opts):
    with socket.socket() as sock:
        sock.bind(('127.0.0.1',0))
        port=sock.getsockname()[1]
    with tempfile.TemporaryFile(dir=TARGET) as log:
        child=subprocess.Popen([AGENT],cwd=ROOT,env=settings(port,opts),stderr=log)
        try:
            deadline=time.monotonic()+20
            while True:
                if child.poll() is not None or time.monotonic()>deadline:
                    raise RuntimeError('agent startup failed')
                if f'listening on http://127.0.0.1:{port}'.encode() in os.pread(log.fileno(),4096,0):
                    break
                time.sleep(.05)
            yield Server(port)
        finally:
            child.terminate()
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
                raise
            log.seek(0)
            assert TOKEN.encode() not in log.read()


class Workspace(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory(dir=TARGET)
        self.addCleanup(self.tmp.cleanup)
        self.root=Path(self.tmp.name)
        self.opt={'RBAY_FILES_ROOT':str(self.root),'RBAY_WEB':'1'}

    def test_default_off_and_invalid_switches(self):
        for opts in [{'RBAY_FILES_WRITE':'1'}, {'RBAY_FILES_ROOT':'/'}, {'RBAY_FILES_ROOT':'.'},
                     {'RBAY_WEB':'true'}, {'RBAY_FILES_WRITE':'other'}]:
            reply=subprocess.run([AGENT],env=settings(17891,opts),timeout=5,capture_output=True)
            self.assertNotEqual(reply.returncode,0)
            self.assertNotIn(TOKEN.encode(),reply.stderr)
        with server() as api:
            api.request('GET','/console/',401,token=None)
            api.request('GET','/console/',404)
            api.request('GET','/api/files?path=',404)
            details=api.request('GET','/api/storage')
            self.assertIsNone(details['workspace'])
            self.assertIn('volumes', details)
            self.assertNotIn('volumes', api.request('GET','/storage.json'))
            self.assertNotIn('web',api.request('GET','/metrics/live')['info'])

    def test_no_auth_no_data_and_readonly(self):
        (self.root/'hello').write_bytes(b'hello')
        with server(**self.opt) as api:
            for method,path in PATHS:
                api.request(method,path,401,token=None)
                api.request(method,path,401,token='wrong-token')
            live=api.request('GET','/metrics/live')
            self.assertIs(live['info']['web'],True)
            shell=api.request('GET','/console/',token=None)
            self.assertNotIn(live['info']['host'].encode(),shell)
            self.assertIn(b'ui.js',shell)
            self.assertEqual(len(api.request('GET','/console/locales.json',token=None)['languages']),13)
            self.assertEqual(api.request('GET','/api/files/download?path=hello'),b'hello')
            self.assertFalse(api.request('GET','/api/storage')['workspace']['writable'])
            for endpoint,data in [('folder',{'path':'new'}), ('move',{'from':'hello','to':'new'}),
                                  ('trash',{'path':'hello'}), ('restore',{'id':'nothing'}),
                                  ('upload?path=new',b'test')]:
                api.request('POST','/api/files/'+endpoint,403,data)
            api.request('PUT','/api/storage/policy',403,{'warnPercent':80,'reserveMib':5})
        self.assertEqual(list(self.root.iterdir()),[self.root/'hello'])

    def test_full_round_trip_and_policy_restart(self):
        writable=dict(self.opt,RBAY_FILES_WRITE='1')
        with server(**writable) as api:
            path='相册/May #1+2.bin'
            query=urlencode({'path':path})
            data=bytes(range(256))*4097
            api.request('POST','/api/files/folder',201,{'path':'相册'})
            api.request('POST','/api/files/upload?'+query,201,data)
            api.request('POST','/api/files/upload?'+query,409,b'no')
            result=api.request('GET','/api/files?'+urlencode({'path':'相册'}))
            self.assertEqual(result['entries'][0]['bytes'],len(data))
            self.assertEqual(api.request('GET','/api/files/download?'+query),data)
            api.request('POST','/api/files/move',204,{'from':path,'to':'new'})
            item=api.request('POST','/api/files/trash',200,{'path':'new'})
            self.assertEqual(api.request('GET','/api/files/trash'),[item])
            self.assertFalse((self.root/'new').exists())
            api.request('POST','/api/files/upload?path=new',201,b'keep')
            api.request('POST','/api/files/restore',409,{'id':item['id']})
            self.assertEqual((self.root/'new').read_bytes(),b'keep')
            api.request('POST','/api/files/move',204,{'from':'new','to':'another'})
            api.request('POST','/api/files/restore',204,{'id':item['id']})
            self.assertEqual((self.root/'new').read_bytes(),data)
            self.assertEqual(api.request('GET','/api/files/trash'),[])
            self.assertFalse(any(x['name'].startswith('.') for x in api.request('GET','/api/files?path=')['entries']))
            api.request('PUT','/api/storage/policy',400,{'warnPercent':100,'reserveMib':1})
            policy={'warnPercent':70,'reserveMib':1<<30}
            self.assertEqual(api.request('PUT','/api/storage/policy',200,policy)['policy'],policy)
        with server(**writable) as api:
            self.assertEqual(api.request('GET','/api/storage')['workspace']['policy'],policy)
            api.request('POST','/api/files/upload?path=full',507,b'not written')
            self.assertFalse((self.root/'full').exists())

    def test_writer_serialization_and_size_limit(self):
        with server(**self.opt, RBAY_FILES_WRITE='1') as api:
            def put(conn, name, size):
                conn.putrequest("POST", "/api/files/upload?path=" + name)
                conn.putheader("Authorization", "Bearer " + TOKEN)
                conn.putheader("Content-Length", str(size))
                conn.endheaders()

            conn = HTTPConnection("127.0.0.1", api.port, timeout=5)
            try:
                put(conn, "oversize", 1024**3 + 1)
                self.assertEqual(conn.getresponse().status, 413)
            finally:
                conn.close()
            conn = HTTPConnection("127.0.0.1", api.port, timeout=5)
            try:
                put(conn, "first", 4)
                conn.send(b"ab")
                deadline = time.monotonic() + 4
                while not list(self.root.glob("*.part")) and time.monotonic() < deadline:
                    time.sleep(.02)
                self.assertTrue(list(self.root.glob("*.part")))
                self.assertEqual(api.request("GET", "/api/files?path=")["entries"], [])
                api.request("POST", "/api/files/folder", 409, {"path": "blocked"})
                api.request("PUT", "/api/storage/policy", 409, {"warnPercent": 78, "reserveMib": 1})
                conn.send(b"cd")
                self.assertEqual(conn.getresponse().status, 201)
            finally:
                conn.close()
            self.assertEqual((self.root/"first").read_bytes(), b"abcd")
            self.assertEqual(list(self.root.iterdir()), [self.root/"first"])
            api.request("POST", "/api/files/folder", 201, {"path": "ready"})

    def test_path_constraints_and_incomplete_upload(self):
        with server(**self.opt,RBAY_FILES_WRITE='1') as api:
            for path in ('..','/absolute','x//y','a/../b','file\x00.txt','.rbay','x\\y'):
                api.request('GET','/api/files?'+urlencode({'path':path}),400)
            (self.root/'shortcut').symlink_to(self.root.parent)
            self.assertEqual(api.request('GET','/api/files?path=')['entries'],[])
            with socket.create_connection(('127.0.0.1',api.port),timeout=5) as c:
                c.sendall(('POST /api/files/upload?path=unfinished HTTP/1.1\r\nHost: localhost\r\n'
                    'Authorization: Bearer '+TOKEN+'\r\nContent-Length: 1024\r\n\r\nhalf').encode())
                time.sleep(.1)
            deadline=time.monotonic()+5
            while list(self.root.glob('*.part')) and time.monotonic()<deadline: time.sleep(.04)
            self.assertFalse((self.root/'unfinished').exists())
            self.assertFalse(list(self.root.glob('*.part')))
            api.request('POST','/api/files/upload?path=finished',201,b'')


if __name__ == '__main__':
    unittest.main(verbosity=2)
