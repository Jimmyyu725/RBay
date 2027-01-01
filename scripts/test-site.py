#!/usr/bin/env python3
"""Authorization, configuration and persistence against the real loopback agent."""
import json
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest
import socket

shared = runpy.run_path(str(Path(__file__).with_name('test-workspace.py')))
AGENT, TARGET, TOKEN, server, settings = [shared[n] for n in ['AGENT', 'TARGET', 'TOKEN', 'server', 'settings']]
ACCESS = '/api/admin/access'
SESSION = '/api/session'
FILES = '/api/files?path='


def edit(api, revision, status=200, **change):
    return api.request('POST', ACCESS, status, {'revision': revision, 'edit': change})


def invite(api, name='sam', level='read', revision=0):
    response = edit(api, revision, action='invite', name=name, pool='team', access=level)
    assert response['revision'] == revision + 1
    return response['token']


class Site(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(dir=TARGET)
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        self.site = root/'state'
        self.team = root/'team'
        self.archive = root/'archive'
        for directory in (self.site, self.team, self.archive, self.team/'Public'):
            directory.mkdir(mode=0o700)
        for directory in (self.team, self.archive):
            (directory/'note').write_text(directory.name)
        self.pools = [
            {'id': 'team', 'path': 'team', 'name': 'Team', 'writable': True, 'shared': 'Public'},
            {'id': 'archive', 'path': str(self.archive), 'name': '档案'},
        ]
        self.manifest = self.site/'pools.json'
        self.manifest.write_text(json.dumps(self.pools))
        self.opts = dict(RBAY_SITE=str(self.site), RBAY_FILES_WRITE='1', RBAY_WEB='1')

    def must_fail(self, **options):
        with socket.socket() as sock:
            sock.bind(('127.0.0.1', 0))
            port = sock.getsockname()[1]
        r = subprocess.run([AGENT], env=settings(port, dict(self.opts, **options)),
                           capture_output=True, timeout=6)
        self.assertNotEqual(r.returncode, 0)
        self.assertNotIn(TOKEN.encode(), r.stderr)
        self.assertNotIn(b'listening on', r.stderr)

    def test_invalid_sites_and_competing_instances(self):
        self.must_fail(RBAY_FILES_ROOT=str(self.team))
        self.site.chmod(0o755)
        self.must_fail()
        self.site.chmod(0o700)
        with server(**self.opts):
            self.must_fail()
        (self.team/'Alias').symlink_to(self.archive)
        for change in (dict(id='archive'), dict(path='archive'), dict(path=str(self.site.parent)),
                       dict(path=str(self.archive/'..')), dict(shared='Alias'), dict(shared='..'),
                       dict(path=str(self.site)), dict(path='/'), dict(mount=True), dict(unexpected=1)):
            self.manifest.write_text(json.dumps([dict(self.pools[0], **change), self.pools[1]]))
            self.must_fail()
        self.manifest.write_text(json.dumps(self.pools))
        (self.site/'access.json').symlink_to(self.archive/'note')
        self.must_fail()

    def test_selection_policy_and_pinned_directories(self):
        with server(**self.opts) as api:
            for path in (SESSION, ACCESS):
                api.request('GET', path, 401, token=None)
            api.request('GET', FILES, 400)
            api.request('GET', FILES, 404, pool='unknown')
            api.request('POST', '/api/files/folder', 403, {'path': 'notallowed'}, pool='archive')
            for pool in ['team', 'archive']:
                self.assertEqual(api.request('GET', '/api/files/download?path=note', pool=pool), pool.encode())
            for endpoint, data in [('move', {'from':'Public','to':'another'}), ('trash',{'path':'Public'})]:
                api.request('POST','/api/files/'+endpoint,403,data,pool='team')
            api.request('POST', '/api/files/upload?path=Public/ok', 201, b'complete',pool='team')
            self.assertEqual((self.team/'Public/ok').read_bytes(), b'complete')
            policy = {'warnPercent': 55, 'reserveMib': 0}
            api.request('PUT', '/api/storage/policy', 200, policy, pool='team')
            self.assertEqual(api.request('GET','/api/storage',pool='team')['workspace']['policy'],policy)
            self.assertEqual(api.request('GET','/api/storage',pool='archive')['workspace']['policy']['warnPercent'],85)
            self.assertFalse((self.archive/'.rbay').exists())
            with socket.create_connection(('127.0.0.1', api.port), timeout=3) as conn:
                conn.sendall(('GET '+FILES+' HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer '+TOKEN+
                              '\r\nX-RBay-Pool: team\r\nX-RBay-Pool: archive\r\n\r\n').encode())
                self.assertTrue(conn.recv(128).startswith(b'HTTP/1.1 400'))

    def test_issued_token_is_scoped_persistent_and_revocable(self):
        with server(**self.opts) as api:
            key = invite(api)
            assert len(key) == 67 and key.startswith('rb_')
            assert key not in (self.site/'access.json').read_text()
            assert (self.site/'access.json').stat().st_mode & 0o077 == 0
            public = api.request('GET', ACCESS)
            assert key not in str(public) and 'digest' not in str(public)
            session = api.request('GET', SESSION, token=key)
            self.assertFalse(session['admin'])
            self.assertEqual([p['id'] for p in session['pools']], ['team'])
            self.assertFalse(session['pools'][0]['workspace']['writable'])
            self.assertNotIn(str(self.team),str(session))
            for path in ('/metrics/live','/metrics/history','/metrics/traffic','/storage.json','/api/storage',
                         '/api/services',ACCESS,'/api/containers/fake/stop','/future'):
                api.request('GET', path, 403, token=key)
            api.request('GET', FILES, 403, token=key)
            api.request('GET', FILES, 403, token=key, pool='archive')
            api.request('POST', ACCESS, 403, {}, token=key)
            for method, path in shared['PATHS']:
                if method != 'GET':
                    api.request(method,path,403,{},token=key,pool='team')
            api.request('GET', FILES, 200, token=key, pool='team')
            edit(api, 0, 409, action='revoke',name='sam')
            edit(api, 1, 403, action='grant',name='sam',pool='archive',access='write')
            edit(api, 1, action='grant',name='sam',pool='team',access='write')
            api.request('POST', '/api/files/upload?path=created', 201, b'owned', token=key, pool='team')
            api.request('PUT','/api/storage/policy',403,{'warnPercent':23,'reserveMib':0},token=key,pool='team')
            edit(api, 2, action='grant',name='sam',pool='archive',access='read')
        with server(**self.opts) as api:
            session=api.request('GET', SESSION, token=key)
            self.assertEqual(len(session['pools']),2)
            claim = api.request('POST','/api/files/trash',200,{'path':'created'},token=key,pool='team')
            api.request('POST','/api/files/restore',403,{'id':claim['id']},token=key,pool='archive')
            api.request('POST','/api/files/restore',204,{'id':claim['id']},token=key,pool='team')
            edit(api,3,action='grant',name='sam',pool='team',access='none')
            api.request('GET', FILES, 403, token=key,pool='team')
            edit(api,4,action='revoke',name='sam')
            api.request('GET',SESSION,401,token=key)
        with server(**self.opts) as api:
            api.request('GET',SESSION,401,token=key)

    def test_share_plans_and_downgrade(self):
        with server(**self.opts) as api:
            for proto, subject in [('smb','root'),('smb','admin\nwrite list = bad'),('nfs','*'),
                                   ('nfs','192.168.1.1/24'),('nfs','192.168.1.42(rw)')]:
                edit(api,0,400,action='share',protocol=proto,subject=subject,pool='team',access='read')
            edit(api,0,400,action='share',protocol='smb',subject='alice',pool='archive',access='read')
            for i,(proto,principal,access) in enumerate([('smb','alice','write'),('smb','reader','read'),('nfs','127.0.0.1','write')]):
                edit(api,i,action='share',protocol=proto,subject=principal,pool='team',access=access)
            preview = api.request('GET',ACCESS)['preview']
            self.assertIn('valid users = alice reader', preview['smb'])
            self.assertIn('write list = alice\n', preview['smb'])
            self.assertIn('127.0.0.1(rw,sync,secure,subtree_check,root_squash,all_squash',preview['nfs'])
            key=invite(api, level='write', revision=3)
        with server(**dict(self.opts,RBAY_FILES_WRITE='0')) as api:
            cfg = api.request('GET',ACCESS)['preview']
            self.assertIn('127.0.0.1(ro,',cfg['nfs'])
            self.assertNotIn('write list = alice',cfg['smb'])
            api.request('POST','/api/files/folder',403,{'path':'no'},token=key,pool='team')
            edit(api,4,action='share',protocol='nfs',subject='127.0.0.1',pool='team',access='none')
            self.assertEqual(api.request('GET',ACCESS)['preview']['nfs'],'')
            (self.team/'Public').rename(self.team/'old')
            (self.team/'Public').mkdir()
            api.request('GET',ACCESS,403)
        self.must_fail()

    def test_pool_reassignment_does_not_reuse_grants(self):
        with server(**self.opts) as api:
            invite(api)
        self.team.rename(self.team.parent/'former')
        (self.team/'Public').mkdir(parents=True)
        self.must_fail()


if __name__=='__main__':
    unittest.main(verbosity=2)
