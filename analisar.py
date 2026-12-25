from statistics import median
import csv,collections
groups=collections.defaultdict(list)
for f,r,name,*vals in list(csv.reader(open('sistema.csv')))[1:]:
 bx,bk,a,x,k,ia,ix,ik,ca,cx,ck,t,ra,rx,rk,aa,ax,ak,lib=map(float,vals)
 groups[f,name].append([a,x,k,a+x+k,a+x+k-bx-bk,ca,cx,ck,ca+cx+ck,ia+ix+ik,t,ra,rx,rk,ra+rx+rk,aa,ax,ak,aa+ax+ak,lib])
def fmt(x):
 return f'{x:.2f}'.replace('.',',')
with open('COMPARACAO.md','w') as out:
 def pr(*v):print(*v,file=out)
 pr('# NitroPDF 0.10 e 0.9\n')
 pr('Cada linha mostra as medianas de três execuções independentes. Os totais são calculados por execução antes da mediana. Por isso podem diferir da soma das colunas.\n')
 for doc in dict.fromkeys(g[0] for g in groups):
  pr('##', doc)
  for label,head,indices in [('Memória RSS na página 6, em MiB','Leitor | XWayland | KWin | Soma bruta | Acréscimo sobre o desktop',range(5)),('Tempo de CPU para cinco avanços, em ms','Leitor | XWayland | KWin | Soma bruta | Repouso (ms/s) | Duração (s)',range(5,11)),('RSS após abertura, em MiB','Leitor | XWayland | KWin | Soma bruta',range(11,15)),('CPU na abertura e ajuste de janela, em ms','Leitor | XWayland | KWin | Soma bruta',range(15,19))]:
   pr('\n###',label,'\n')
   pr('| Versão |',head,'|')
   pr('|---|'+'---:|'*len(indices))
   for (f,n),rows in groups.items():
    if f==doc:
     assert len(rows)==3
     pr('|',n,'|',' | '.join(fmt(median(row[i] for row in rows)) for i in indices),'|')
  pr()
 pr('''## Como interpretar

O teste usa Debian 13 x86-64, janela de 1.000 × 800 e 384 dpi. O arquivo de texto é shared-mime-info-spec.pdf. O segundo documento contém as seis primeiras páginas convertidas em imagens a 144 dpi. Todos os programas receberam cinco PgDown com 290 ms entre eventos (380 ms no rasterizado e 620 ms em campos.pdf). A ferramenta confirmou a página 6 e o tamanho da janela. A ordem das versões variou entre rodadas.

A soma bruta inclui o leitor e os processos XWayland e kwin_wayland inteiros, que também atendem às demais janelas. O acréscimo subtrai o RSS dos dois processos gráficos antes da abertura. O RSS pode contar páginas compartilhadas mais de uma vez. O acesso ao PSS do KWin estava bloqueado. O pico do leitor é VmHWM até a sexta página, incluindo a abertura. A medição não inclui VRAM.

A CPU vem dos tempos de usuário e sistema de todas as threads de cada processo em /proc/PID/stat, com resolução de 10 ms. A coluna de repouso mostra a taxa conjunta durante 300 ms com o leitor aberto e sem navegação. Não subtraí esse ruído dos totais. Variações pequenas não estabelecem vantagem consistente. O teste mede a troca de páginas em zoom alto. Não mede o tempo necessário para ler a página inteira.

A amostra protegido.pdf contém seis páginas e usa a senha pública de teste amostra. A senha foi fornecida por um substituto temporário do diálogo KDialog, restrito ao processo de teste dos NitroPDF e a esse arquivo verificado por SHA-256. O tempo de digitação humana e a CPU do diálogo não entram nas medições. A abertura inclui o ajuste da janela nos primeiros 800 ms aproximadamente. O tempo de CPU é o tempo efetivo de processamento acumulado, e não a duração da espera.

O mapa de memória de cada processo foi lido na página 6. Os testes rejeitaram qualquer uso de libcairo, libqpdf, libpoppler, libnitrocompat ou libmupdf pelos dois leitores. A CPU da etapa de navegação não inclui a autenticação. Ambos os NitroPDF foram compilados com Rust 1.92. A versão 0.9 usa tiny-skia e ttf-parser.''')
with open('COMPARACAO.md','a') as out:
 pr('\n## Resumo dos cinco documentos\n')
 pr('Média das cinco medianas, com o mesmo peso por PDF. A RAM é o RSS na sexta página. A CPU de navegação cobre cinco avanços. Os totais incluem XWayland e KWin.\n')
 pr('| Versão | RAM leitor (MiB) | Pico leitor (MiB) | RAM total (MiB) | Acréscimo (MiB) | CPU de abertura total (ms) | CPU do leitor na navegação (ms) | CPU total na navegação (ms) |')
 pr('|---|---:|---:|---:|---:|---:|---:|---:|')
 for name in ('0.9','0.10'):
  sets=[v for (_,n),v in groups.items() if n==name]
  assert len(sets)==5
  pr('|',name,'|',' | '.join(fmt(sum(median(r[i] for r in rows) for rows in sets)/5) for i in [0,19,3,4,18,5,8]),'|')
