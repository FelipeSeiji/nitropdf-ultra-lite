"""Linux X11 test for the included fixtures only. Never supply private passwords."""
import csv,hashlib,os,re,subprocess as sp,sys,tempfile,time
from pathlib import Path
def pid(name):return int(sp.check_output(['pgrep','-x',name]).split()[0])
servers=[pid('Xwayland'),pid('kwin_wayland')]
def cpu(ids):
 return [int(a[11])+int(a[12]) for i in ids for a in [Path(f'/proc/{i}/stat').read_text().rsplit(')',1)[1].split()]]
def ram(ids):
 return [int(re.search(r'VmRSS:\s+(\d+)',Path(f'/proc/{i}/status').read_text())[1])/1024 for i in ids]
def win():
 return sp.check_output(['xwininfo','-root','-tree'],text=True).splitlines()
def diff(a,b):return [(j-i)*1000/os.sysconf('SC_CLK_TCK') for i,j in zip(a,b)]
def measure(name,exe,file):
 before={l.split()[0] for l in win() if l.strip().startswith('0x')}
 env=os.environ.copy()
 args=[exe,'-r','384']
 protected=file.endswith('protegido.pdf')
 if protected:
  assert hashlib.sha256(Path(file).read_bytes()).hexdigest()=='5629670908d03c71719c319797df83fc2741d9021bf3a6d2006143626425f49f'
  if name=='MuPDF':args+=['-p','amostra']
  else:env['PATH']=tmp+':'+env['PATH']
 base=ram(servers)
 initial=[0]+cpu(servers)
 p=sp.Popen(args+[file],env=env)
 ids=[p.pid]+servers
 try:
  time.sleep(.55)
  w=next(l.split()[0] for l in win() if os.path.basename(file) in l and l.split()[0] not in before and ('"MuPDF"' in l or '"NitroPDF"' in l))
  sp.check_call(['./driver',w]);time.sleep(.25)
  assert any(l.strip().startswith(w+' ') and '1000x800' in l and 'dpi' in l for l in win())
  a=cpu(ids); first=ram(ids);t=time.monotonic();time.sleep(.30)
  b=cpu(ids);dt=time.monotonic()-t
  idle=[round(i/dt,2) for i in diff(a,b)]
  t=time.monotonic()
  for i in range(5):
   sp.check_call(['./driver',w,'Next']);time.sleep(.62 if file.endswith('campos.pdf') else .38 if file.endswith('raster.pdf') else .29)
  c=cpu(ids);elapsed=time.monotonic()-t
  end=ram(ids)
  maps=Path(f'/proc/{p.pid}/maps').read_text()
  assert not re.search('lib(poppler|mupdf|nitrocompat|qpdf|cairo)',maps)
  peak=int(re.search(r'VmHWM:\s+(\d+)',Path(f'/proc/{p.pid}/status').read_text())[1])/1024
  line=next(l for l in win() if l.strip().startswith(w+' '))
  assert re.search(r'\b6\s*/',line) and '1000x800' in line,line
  return [*base,*end,*idle,*diff(b,c),round(elapsed,3),*first,*diff(initial,a),peak]
 finally:p.terminate();p.wait();time.sleep(.12)
apps=[('0.9',sys.argv[1]),('0.10','./nitropdf')]
with tempfile.TemporaryDirectory() as tmp,open('sistema.csv','w') as f:
 helper=Path(tmp)/'kdialog'
 helper.write_text('#!/bin/sh\n[ "$1" = "--password" ] || exit 1\necho amostra\n')
 helper.chmod(0o700)
 out=csv.writer(f);out.writerow('pdf rodada app base_X base_K rss_leitor rss_X rss_K repouso_leitor_ms_s repouso_X_ms_s repouso_K_ms_s cpu_leitor_ms cpu_X_ms cpu_K_ms segundos inicial_leitor_MiB inicial_X_MiB inicial_K_MiB abertura_leitor_ms abertura_X_ms abertura_K_ms pico_MiB'.split())
 for r in range(3):
  for file in sys.argv[2:]:
   for name,exe in apps[r%2:]+apps[:r%2]:
    for attempt in range(3):
     try:
      row=[os.path.basename(file),r+1,name,*measure(name,exe,file)];break
     except (AssertionError,StopIteration,RuntimeError) as error:
      print('Rodada descartada',file,name,error,flush=True)
      if attempt==2:raise
    out.writerow(row);f.flush()
