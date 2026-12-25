"""Compare equal page turns in ABBA order. BAT1 covers the whole computer."""
import os,sys,time,csv,subprocess as sp,re
from pathlib import Path
from statistics import mean
bat=Path('/sys/class/power_supply/BAT1')
def watts():
 if (bat/'status').read_text().strip()!='Discharging':return ''
 return int((bat/'current_now').read_text())*int((bat/'voltage_now').read_text())/1e12
def cpu(pid):
 stat=Path(f'/proc/{pid}/stat').read_text().rsplit(')',1)[1].split()
 return sum(map(int,stat[11:13]))/os.sysconf('SC_CLK_TCK')
def windows():return sp.check_output(['xwininfo','-root','-tree'],text=True).splitlines()
with open('energia.csv','w') as f:
 writer=csv.writer(f)
 writer.writerow(['rodada','versao','segundo','potencia_notebook_W','cpu_acumulada_leitor_s'])
 for i,exe in enumerate([sys.argv[1],'./nitropdf','./nitropdf',sys.argv[1]]):
  version='0.10' if exe=='./nitropdf' else '0.9'
  old={l.split()[0] for l in windows() if l.strip().startswith('0x')}
  p=sp.Popen([exe,'-r','384','vetores.pdf'])
  try:
   time.sleep(.7)
   w=next(l.split()[0] for l in windows() if 'vetores.pdf' in l and l.split()[0] not in old and 'NitroPDF' in l)
   sp.check_call(['./driver',w]);time.sleep(.4)
   t=cpu(p.pid);time.sleep(2)
   print(i,version,'idle CPU s',round(cpu(p.pid)-t,3),flush=True)
   t=cpu(p.pid);start=time.monotonic();samples=[]
   for j in range(30):
    sp.check_call(['./driver',w,'Next' if j%10<5 else 'Prior'])
    time.sleep(max(0,start+(j+1)*.4-time.monotonic()))
    if j%5==4:
     page=6 if j%10==4 else 1
     assert any(l.strip().startswith(w+' ') and re.search(fr'\b{page}\s*/',l) for l in windows())
    if j%2==1:
     val=watts()
     writer.writerow([i+1,version,round(time.monotonic()-start,2),val,round(cpu(p.pid)-t,3)])
     if val!='':samples.append(val)
   print(version,'W',round(mean(samples),2) if len(samples)==15 else 'n/a','CPU s',round(cpu(p.pid)-t,3),flush=True)
   f.flush()
  finally:p.terminate();p.wait()
