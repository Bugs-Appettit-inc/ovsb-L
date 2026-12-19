#!/usr/bin/env python3
import os, socket, subprocess, time, pathlib, shutil, json, hashlib
ROOT=pathlib.Path(__file__).resolve().parents[1]
OUT=pathlib.Path.home()/"workspace/your_files/ovsb-l-qemu"
BUILD=ROOT/"build/qemu"; BUILD.mkdir(parents=True,exist_ok=True); OUT.mkdir(parents=True,exist_ok=True)
def run(cmd,**kw):
    print('+',' '.join(map(str,cmd)),flush=True)
    return subprocess.run(cmd,check=True,text=True,capture_output=True,**kw)
# Regenerate C from the ovsb-L source, swap host runtime for bare-metal.
run(['python3',str(ROOT/'ovsb_l.py'),'emit-c',str(ROOT/'examples/ovsb_osl.ovsb'),'--profile','os','--out',str(BUILD/'ovsb_osl.c')])
gen=(BUILD/'ovsb_osl.c').read_text()
body=gen[gen.index('static int32_t line[64]'):gen.index('void kmain')]
src=(ROOT/'qemu/runtime.c').read_text()+body+'void kmain(void){runtime_init();ovsb_main();}\n'
(BUILD/'kernel.c').write_text(src)
run(['gcc','-m32','-ffreestanding','-fno-pie','-fno-stack-protector','-O2','-std=c11','-c',str(BUILD/'kernel.c'),'-o',str(BUILD/'kernel.o')])
run(['gcc','-m32','-ffreestanding','-fno-pie','-c',str(ROOT/'qemu/boot.S'),'-o',str(BUILD/'boot.o')])
run(['ld','-m','elf_i386','-T',str(ROOT/'qemu/linker.ld'),'-o',str(BUILD/'ovsb-osl.elf'),str(BUILD/'boot.o'),str(BUILD/'kernel.o')])
shutil.copy2(BUILD/'ovsb-osl.elf',OUT/'ovsb-osl.elf')

qemu=pathlib.Path.home()/"workspace/qemu-x86/usr/bin/qemu-system-x86_64"
env=os.environ.copy()
env['LD_LIBRARY_PATH']=str(pathlib.Path.home()/"workspace/qemu-x86/usr/lib/x86_64-linux-gnu")+":"+str(pathlib.Path.home()/"workspace/qemu-x86/lib/x86_64-linux-gnu")+":"+env.get('LD_LIBRARY_PATH','')
env['QEMU_MODULE_DIR']=str(pathlib.Path.home()/"workspace/qemu-x86/usr/lib/x86_64-linux-gnu/qemu")
env['__EGL_VENDOR_LIBRARY_DIRS']=str(pathlib.Path.home()/"workspace/qemu-x86/usr/share/glvnd/egl_vendor.d")
sock=BUILD/'monitor.sock'; sock.unlink(missing_ok=True)
serial=OUT/'qemu-osl-serial.log'; serial.unlink(missing_ok=True)
cmd=[str(qemu),'-L',str(pathlib.Path.home()/"workspace/qemu-x86/usr/share/qemu"),'-machine','pc','-cpu','qemu32','-m','64','-kernel',str(BUILD/'ovsb-osl.elf'),'-display','none','-serial',f'file:{serial}','-monitor',f'unix:{sock},server,nowait','-no-reboot']
print('+',' '.join(cmd),flush=True)
p=subprocess.Popen(cmd,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
for _ in range(100):
    if sock.exists():break
    time.sleep(.05)
s=socket.socket(socket.AF_UNIX);s.connect(str(sock));f=s.makefile('rwb',buffering=0)
def mon(c):
    print('monitor>',c);f.write((c+'\n').encode());time.sleep(.25)
    s.settimeout(.2)
    try:
        while True:
            d=s.recv(65536)
            if not d:break
    except Exception:pass
def shot(name):
    ppm=BUILD/(name+'.ppm');mon(f'screendump {ppm}');time.sleep(.4)
    png=OUT/(name+'.png');run(['ffmpeg','-y','-loglevel','error','-i',str(ppm),str(png)])
    return png
def typ(text):
    names={' ':'spc','\n':'ret','<':'shift-comma','>':'shift-dot','-':'minus','/':'slash'}
    for ch in text:
        mon('sendkey '+(names.get(ch,ch)));time.sleep(.08)
time.sleep(1.2);shots=[shot('qemu-osl-01-boot')]
for i,cmdline in enumerate(['help\n','open /tmp/nota w\n','write 3 hello-fd\n','close 3\n','open /tmp/nota r\n','read 3 20\n','syscall 999\n','ver\n'],2):
    typ(cmdline);time.sleep(.5);shots.append(shot(f'qemu-osl-{i:02d}-{cmdline.strip().split()[0]}'))
mon('quit');time.sleep(.5)
try:p.wait(timeout=3)
except Exception:p.kill()
meta={'kernel_bytes':(BUILD/'ovsb-osl.elf').stat().st_size,'kernel_sha256':hashlib.sha256((BUILD/'ovsb-osl.elf').read_bytes()).hexdigest(),'screenshots':[str(x) for x in shots],'serial':serial.read_text(errors='replace')}
(OUT/'qemu-osl-meta.json').write_text(json.dumps(meta,indent=2,ensure_ascii=False))
print(json.dumps(meta,indent=2,ensure_ascii=False))
