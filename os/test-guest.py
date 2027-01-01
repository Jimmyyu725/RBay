"""Guest-only acceptance test. Run on a new QEMU overlay with test-boot.sh."""
from pathlib import Path
import http.client
import json
import os
import re
import subprocess
import sys

mode, current, *args = sys.argv[1:]
assert os.getuid() == 0 and Path('/etc/rbay-image').is_file()
assert Path('/var/lib/cloud/data/instance-id').read_text().strip().startswith('rbay-')
env = Path('/etc/rbay/agent.env')
assert env.stat().st_mode & 0o777 == 0o600 and env.stat().st_uid == 0
token = re.fullmatch(r'RBAY_TOKEN=([a-f0-9]{64})\n',env.read_text())[1]
assert subprocess.check_output(['systemctl','show','rbay-agent','-p','User','--value']).strip()==b'rbay'
assert not any('0.0.0.0:8791' in s or '[::]:8791' in s for s in subprocess.check_output(['ss','-lnt'],text=True).splitlines())


def request(method, path, status=200, data=None, key=token):
    c=http.client.HTTPConnection('127.0.0.1',8791,timeout=10)
    headers = {} if not key else {'Authorization':'Bearer '+key}
    if path.startswith('/api/files'):
        headers['X-RBay-Pool']='data'
    if isinstance(data,dict):
        headers['Content-Type']='application/json'
        data=json.dumps(data)
    try:
        c.request(method,path,data,headers)
        r=c.getresponse()
        body=r.read()
        assert r.status==status,(method,path,r.status)
        assert token.encode() not in body
        return json.loads(body) if 'application/json' in r.getheader('Content-Type','') else body
    finally:
        c.close()


def check(version):
    session=request('GET','/api/session')
    assert session['admin'] and session['site'] and session['version']==version
    assert session['pools'][0]['id']=='data'
    assert session['pools'][0]['workspace']['writable']
    assert request('GET','/api/files/download?path=probe.txt')==b'kept through recovery'
    assert env.read_text()=='RBAY_TOKEN='+token+'\n'
    print('RBay',version,'authenticated, storage writable, token and file intact',flush=True)


def ctl(*args,fail=False):
    command=['/usr/local/sbin/rbayctl',*args]
    r=subprocess.run(command,capture_output=True,timeout=140,text=True)
    assert token not in (r.stdout+r.stderr)
    assert (r.returncode!=0)==fail,(command[1],r.returncode,r.stderr[:150])
    return dict(s.split('=',1) for s in r.stdout.splitlines() if '=' in s)


if mode=='first':
    assert b'ui.js' in request('GET','/console/',key=None)
    request('GET','/api/session',401,key=None)
    request('POST','/api/files/upload?path=probe.txt',201,b'kept through recovery')
    check(current)
    access='/api/admin/access'
    backup=ctl('backup')['backup']
    issued=request('POST',access,200,{'revision':0,'edit':{'action':'invite','name':'probe','pool':'data','access':'read'}})['token']
    assert not request('GET','/api/session',key=issued)['admin']
    assert ctl('restore',backup)['state']=='healthy'
    request('GET','/api/session',401,key=issued)
    check(current)
    print('Private configuration backup/restore OK; later member removed, user data preserved')
elif mode=='upgrade':
    new,sha=args
    binary=str(Path('upgrade').resolve())
    old=ctl('status')['current']
    ctl('upgrade',binary,'0'*64,fail=True)
    assert ctl('status')['current']==old
    assert ctl('upgrade',binary,sha)['current']==sha
    check(new)
    assert ctl('rollback')['current']==old
    check(current)
    assert ctl('upgrade',binary,sha)['current']==sha
    import hashlib
    failed='/usr/bin/false'
    ctl('upgrade',failed,hashlib.sha256(Path(failed).read_bytes()).hexdigest(),fail=True)
    assert ctl('status')['current']==sha
    check(new)
    print('Wrong checksum rejected; real upgrade, rollback and rejected unhealthy release verified')
else:
    raise ValueError('bad phase')
