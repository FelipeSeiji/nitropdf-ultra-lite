"""Append targeted tests to the output from analisar.py."""
import csv,statistics as st
from pathlib import Path
rows=list(csv.DictReader(open('rapido.csv')))
assert len(rows)==12
energy=list(csv.DictReader(open('energia.csv')))
with open('COMPARACAO.md','a') as f:
 def pr(s): print(s,file=f)
 pr('''
## Navegação rápida e decodificação de JPEGs

Medianas de três rodadas por versão. O tempo de CPU cobre a thread principal do leitor durante cinco avanços. RSS medido na sexta página, pico desde a abertura. Não inclui o ambiente gráfico nesta tabela.

| Ensaio | Versão | CPU (ms) | RSS (MiB) | Pico (MiB) |
|---|---|---:|---:|---:|''')
 for doc,kind in [('vetores.pdf','Cinco PgDown juntos, 384 dpi'),('jpeg.pdf','Cinco PgDown espaçados, 72 dpi')]:
  for v in ['0.9','0.10']:
   group=[r for r in rows if r['arquivo']==doc and r['versao']==v]
   assert len(group)==3
   pr(f'| {kind} | {v} | '+' | '.join(f'{st.median(float(r[k]) for r in group):.2f}'.replace('.',',') for k in ['cpu_5_avancos_ms','rss_6_MiB','pico_MiB'])+' |')
 pr('''
No primeiro caso, a 0.10 pode pular desenhos intermediários. No segundo, cada página é mostrada. Os JPEGs de 2400 × 3200 são reduzidos pelo decodificador para o tamanho de exibição. Os dois leitores devem chegar à página 6 e voltar à primeira. A captura após cinco setas para baixo juntas foi comparada à da 0.9 após cinco eventos espaçados. Consulte [testes de navegação](rapido.txt) e [resultados individuais](rapido.csv).

## Descarga da bateria

O sensor BAT1 cobre todo o computador. Quatro séries de 12 segundos com 30 trocas por série, na ordem 0.9, 0.10, 0.10 e 0.9. O zoom foi fixado em 384 dpi, com 400 ms entre trocas. As séries curtas não permitem atribuir uma diferença de autonomia ao aplicativo. Consulte [leituras](energia.csv).

| Versão | Série inicial (W) | Série final (W) | Média (W) |
|---|---:|---:|---:|''')
 for v in ['0.9','0.10']:
  series=[]
  for i in ['1','2','3','4']:
   vals=[r['potencia_notebook_W'] for r in energy if r['versao']==v and r['rodada']==i]
   if len(vals)==15 and all(vals):series.append(st.mean(map(float,vals)))
  if len(series)==2:pr('| '+v+' | '+' | '.join(f'{n:.2f}'.replace('.',',') for n in series+[st.mean(series)])+' |')
  else:pr('| '+v+' | dados incompletos | — | — |')
