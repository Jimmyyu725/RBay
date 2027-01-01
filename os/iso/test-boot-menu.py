#!/usr/bin/env python3
"""Capture the real firmware menu in QEMU. No writable disk and no network."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("image", type=Path)
parser.add_argument("firmware",choices=["bios","x64","aa64"])
parser.add_argument("media",choices=["cd","usb"])
parser.add_argument("screenshot",type=Path)
parser.add_argument("--wait",type=int,default=25)
parser.add_argument("--enter",type=int,default=0,help="press Enter and capture the first question after N seconds")
args=parser.parse_args()
if not args.image.is_file() or args.image.is_symlink() or args.screenshot.exists():
    parser.error('provide regular input and a new screenshot path')
if args.screenshot.suffix != '.png':
    parser.error('expected a PNG screenshot')
arm=args.firmware=='aa64'
with tempfile.TemporaryDirectory(dir=args.screenshot.resolve().parent) as temp:
    work=Path(temp)
    if arm:
        vm=['qemu-system-aarch64','-M','virt','-cpu','max','-bios','/usr/share/qemu-efi-aarch64/QEMU_EFI.fd',
            '-device','virtio-gpu-pci','-device','virtio-scsi-pci,id=cdh']
    else:
        vm=['qemu-system-x86_64','-M','pc','-cpu','qemu64','-vga','std']
        if args.firmware=='x64':
            shutil.copyfile('/usr/share/OVMF/OVMF_VARS_4M.fd',work/'vars.fd')
            vm+=['-drive','if=pflash,format=raw,unit=0,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd',
                 '-drive',f'if=pflash,format=raw,unit=1,file={work}/vars.fd']
    # ARM virt has no default PS/2 keyboard. Without an explicit input
    # device, a captured GRUB menu need not react to the Enter key.
    if arm or args.media=='usb':
        vm+=['-device','qemu-xhci,id=xhci']
    if arm:
        vm+=['-device','usb-kbd,bus=xhci.0']
    with (work/'media.iso').open('xb') as out, args.image.open('rb') as src:
        shutil.copyfileobj(src,out)
    vm+=['-accel','tcg,thread=single','-m','896','-display','none','-nic','none','-qmp','stdio',
         '-no-reboot','-drive',f'file={work}/media.iso,format=raw,if=none,id=media,readonly=on']
    if args.media=='usb':
        vm+=['-device','usb-storage,bus=xhci.0,drive=media,bootindex=1']
    else:
        bus='scsi-cd,bus=cdh.0' if arm else 'ide-cd'
        vm+=['-device',f'{bus},drive=media,bootindex=1']
    process=subprocess.Popen(vm,stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
    def request(name, **args):
        process.stdin.write(json.dumps({'execute':name,'arguments':args})+'\n')
        process.stdin.flush()
        while True:
            answer=json.loads(process.stdout.readline())
            if 'error' in answer:
                raise RuntimeError(answer['error'])
            if 'return' in answer:
                return answer['return']
    try:
        assert 'QMP' in json.loads(process.stdout.readline())
        request('qmp_capabilities')
        time.sleep(args.wait)
        request('screendump',filename=str(work/'menu.png'),format='png')
        with args.screenshot.open('xb') as output:
            output.write((work/'menu.png').read_bytes())
        if args.enter:
            request('send-key',keys=[{'type':'qcode','data':'ret'}])
            time.sleep(args.enter)
            request('screendump',filename=str(work/'prompt.png'),format='png')
            prompt=args.screenshot.with_suffix('.prompt.png')
            with prompt.open('xb') as output:
                output.write((work/'prompt.png').read_bytes())
            if prompt.read_bytes() == args.screenshot.read_bytes():
                raise RuntimeError('No screen change after Enter')
        request('quit')
        assert process.wait(timeout=10)==0
        print(f'{args.firmware} / {args.media}: {args.screenshot}')
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
