"""Runs on X11 only. Compare bursts, individual scrolls and default battery behaviour."""
import subprocess as sp,os,csv,re,time,sys,tempfile
from pathlib import Path
from contextlib import contextmanager
def windows():return sp.check_output(['xwininfo','-root','-tree'],text=True).splitlines()
@contextmanager
def launch(exe,file,dpi=None,**extra):
 before={l.split()[0] for l in windows() if l.strip().startswith('0x')}
 env=os.environ.copy();env.pop('NITRO_ECO',None);env.update(extra)
 p=sp.Popen([exe]+(['-r',str(dpi)] if dpi else [])+[file],env=env)
 try:
  time.sleep(.9)
  w=next(l.split()[0] for l in windows() if file in l and 'NitroPDF' in l and l.split()[0] not in before)
  def key(*args):sp.check_call(['./driver',w,*map(str,args)])
  def title():return next(l for l in windows() if l.strip().startswith(w+' '))
  key();time.sleep(.25)
  yield p.pid,w,key,title
 finally:
  p.terminate();p.wait()
def cpu(pid):return int(Path(f'/proc/{pid}/schedstat').read_text().split()[0])/1e6
def mem(pid,field):
 return int(re.search(field+r':\s+(\d+)',Path(f'/proc/{pid}/status').read_text())[1])/1024
old=sys.argv[1];new='./nitropdf'
for env in [{},{'NITRO_ECO':'0'},{'NITRO_ECO':'1','NITRO_NO_SHM':'1'}]:
 with launch(new,'vetores.pdf',**env) as (_,_,key,title):
  print(env,title().strip(),flush=True)
  if env: assert (('74 dpi' in title())== (env['NITRO_ECO']=='1'))
  key('0');time.sleep(.3);assert '96 dpi' in title()
with tempfile.TemporaryDirectory() as td:
 for i,exe in enumerate([old,new]):
  with launch(exe,'vetores.pdf',384) as (_,w,key,title):
   assert '384 dpi' in title()
   if i:key('Down',5)
   else:
    for _ in range(5):key('Down');time.sleep(.22)
   time.sleep(.5)
   sp.check_call(['import','-window',w,Path(td)/f'{i}.png'])
 result=sp.run(['compare','-metric','AE',Path(td)/'0.png',Path(td)/'1.png','null:'],capture_output=True)
 print('Down x5 AE',result.stderr.decode(),flush=True)
with open('rapido.csv','w') as f:
 out=csv.writer(f);out.writerow(['arquivo','versao','rodada','dpi','cpu_5_avancos_ms','rss_6_MiB','pico_MiB'])
 for doc,dpi in [('vetores.pdf',384),('jpeg.pdf',72)]:
  for r in range(3):
   for exe in ([old,new] if r%2==0 else [new,old]):
    with launch(exe,doc,dpi) as (pid,w,key,title):
     t=cpu(pid)
     if doc=='vetores.pdf':key('Next',5);time.sleep(.85)
     else:
      for _ in range(5):key('Next');time.sleep(.42)
     elapsed=cpu(pid)-t
     assert re.search(r'\b6\s*/',title()),title()
     out.writerow([doc,'0.9' if exe==old else '0.10',r+1,dpi,round(elapsed,2),round(mem(pid,'VmRSS'),2),round(mem(pid,'VmHWM'),2)]);f.flush()
     key('Prior',5);time.sleep(.85)
     assert re.search(r'\b1\s*/',title()),title()
