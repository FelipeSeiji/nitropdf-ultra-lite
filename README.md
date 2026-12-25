# NitroPDF Ultra Lite 1.0.0

Leitor de PDF ultraleve para Linux em Rust, com busca, modo Eco e preenchimento de formulários simples. Funciona com X11 ou XWayland e dispensa Cairo, QPDF, Poppler e MuPDF.

[Baixar a versão 1.0.0 para Linux x86-64](https://github.com/FelipeSeiji/nitropdf-ultra-lite/releases/tag/v1.0.0) · [Resultados de desempenho](COMPARACAO.md) · [Licença AGPL](LICENSE)

## Instalar e executar

Baixe o arquivo `NitroPDF-1.0.0-linux-x86_64.tar.gz` da página da versão. No Debian 13, use as bibliotecas indicadas em [dependencias.txt](dependencias.txt), KDialog para os diálogos, fonts-urw-base35 e fonts-dejavu-core.

```sh
tar -xzf NitroPDF-1.0.0-linux-x86_64.tar.gz
cd nitropdf-ultra-lite
sha256sum -c SHA256SUMS
./nitropdf vetores.pdf
```

## Abrir um PDF

Em Debian 13 x86-64 com X11 ou XWayland, execute `./nitropdf arquivo.pdf`. Para começar no zoom usado na medição, execute `./nitropdf -r 384 arquivo.pdf`. Sem caminho de arquivo, o KDialog abre um seletor. O programa não modifica os padrões do sistema.

| Tecla | Ação |
|---|---|
| F1 | Ajuda |
| F2 | Preencher os campos de texto e caixas de seleção da página |
| F3 | Salvar em novo arquivo |
| PgUp e PgDown | Voltar ou avançar uma página |
| Setas e roda | Rolar |
| +, − ou Ctrl com roda | Ajustar zoom |
| F e 0 | Ajustar à janela e restaurar 96 dpi |
| C | Alternar escala de cinza |
| G, Home e End | Ir para página, início ou fim |
| / e R | Procurar texto por página e repetir |
| Esc ou Q | Sair |

F2 apresenta os campos compatíveis em sequência. Cancele para pular um campo. Use 1 ou 0 nas caixas de seleção. A versão grava cópias com nome novo e não sobrescreve o original. Confira os campos em outro leitor antes de usar um formulário preenchido. Não use a edição em documentos assinados.

## Economia de energia e navegação na 1.0.0

Ao detectar uma bateria em descarga no Linux, o leitor mostra Rust Eco no título e inicia com a página ajustada à janela. Use 0 para voltar a 96 dpi, F para alternar o ajuste ou -r para definir a resolução na abertura. A escolha manual de zoom tem prioridade até fechar o PDF. O modo muda ao receber eventos, com verificações espaçadas por pelo menos três segundos. Em repouso o leitor espera pelo X11 sem consultar a bateria periodicamente.

Para forçar o modo use `NITRO_ECO=1 ./nitropdf arquivo.pdf`. Para desativá-lo use `NITRO_ECO=0 ./nitropdf arquivo.pdf`. Não há alteração no perfil de energia do sistema.

O leitor agrupa entradas consecutivas iguais, com até 64 comandos por lote. A espera inicial é de até 4 ms ou 10 ms em Eco. Em sequências rápidas o orçamento por lote sobe para até 24 ms ou 48 ms em Eco. Uma tecla diferente encerra o lote. A rolagem recalcula as faixas expostas e respeita a borda entre páginas. A imagem final usa a mesma qualidade de uma navegação isolada.

O preenchimento direto em Rust atende retângulos opacos alinhados à grade de pixels, sem máscaras, recortes ou modos especiais. O restante segue pelo tiny-skia. O leitor descarta imagens fora da janela antes de decodificá-las. JPEGs usam a escala de decodificação mais próxima que cobre a resolução de exibição, até 1/8 da dimensão original. A redução pode alterar detalhes finos. Flate simples segue por linhas.

A leitura sob demanda é parcial. O lopdf ainda lê o arquivo inteiro ao abrir. Depois da análise, o leitor libera os dados de imagens elegíveis a partir de 32 KiB e usa o descritor original para reler os trechos necessários. Preserva em memória os fluxos protegidos, máscaras, imagens com DecodeParms e objetos sem posição confirmada. Mantenha o PDF original inalterado enquanto estiver aberto. Alterações nos metadados do arquivo podem interromper a leitura. Antes de salvar o leitor restaura as imagens, o que pode elevar o pico de memória.

## Implementação

- **engine.rs** interpreta as operações gráficas, desenha caracteres, gerencia imagens e transforma grupos vetoriais de luminosidade ou alfa em máscaras. O tratamento de fontes Type 0 contempla Identity-H com índices de glifos e tabelas de larguras CID. As imagens podem ter máscara de cinza de 8 bits. O motor continua lendo imagens Flate simples por linhas.
- **expand.rs** expande Form XObjects com matrizes, caixas de contorno e recursos locais. Impõe limites de profundidade, quantidade de grupos e operações.
- **reader.rs** trabalha com rotação em múltiplos de 90°, busca, anotações básicas e campos AcroForm. O salvamento atualiza os valores e pede ao leitor que regenere a aparência dos campos.
- **vector.rs** interpreta curvas, recortes, transparência e modos de mesclagem com tiny-skia 0.11.4 no próprio buffer X11. Os campos usam contornos de DejaVu Sans lidos com ttf-parser. A ausência de fonts-dejavu-core pode deixar os valores dos campos invisíveis. A ponte C em bridge.c liga o programa a X11, MIT-SHM, FreeType e diálogos. O código Rust usa lopdf 0.42 para ler e gravar objetos, flate2 e jpeg-decoder para imagens.
- **protected.rs** usa as APIs de leitura e autenticação de lopdf em Rust. O arquivo é lido do disco uma vez. Se precisar de senha, o programa solicita pelo KDialog e reprocessa os dados em memória a cada tentativa, sem gravar uma cópia descriptografada em disco. A cobertura de documentos protegidos depende dos formatos aceitos pela biblioteca. Os documentos protegidos abrem em modo de leitura. A senha da amostra protegido.pdf é `amostra`.

## O que ainda é experimental

A versão não cobre todo o padrão PDF. Não executa JavaScript nem processa XFA ou valida assinaturas digitais. Não suporta todos os CMaps, fontes verticais, máscaras, padrões, gradientes, filtros de imagem ou combinações de recortes e texto. Anotações têm representação simplificada. Pode haver diferenças na aparência dos formulários. Não há garantia de que conteúdos desconhecidos sejam exibidos corretamente. Algumas páginas incompatíveis encerrarão a leitura com um aviso. Use documentos de confiança e mantenha outro leitor para conferir arquivos importantes.

## Compilar e testar

Compilação validada com Rust 1.92, Cargo e GCC. No Debian, use libx11-dev, libxext-dev, libfreetype-dev e fonts-dejavu-core. Execute na pasta extraída.

```sh
sh build.sh
cargo test --release --locked
```

## Reproduzir a comparação

Os resultados de desempenho e capturas são históricos da versão 0.10, que serviu de base para a 1.0.0. Os scripts mantêm os rótulos originais.

Veja [resultados e método](COMPARACAO.md), [dados por execução](sistema.csv) e [testes](testes.txt). O ensaio requer uma sessão KDE com XWayland, Python 3, xwininfo, pgrep, Ghostscript, ImageMagick, shared-mime-info, MuPDF X11 e a versão 0.9. A 0.9 usa a compilação anterior. O teste abre e fecha janelas automaticamente e substitui a entrada de senha apenas para a amostra pública verificada. Execute em uma cópia da pasta para preservar os resultados fornecidos.

```sh
gcc driver.c -l:libX11.so.6 -o driver
pdf=/usr/share/doc/shared-mime-info/shared-mime-info-spec.pdf
gs -q -dSAFER -dBATCH -dNOPAUSE -sDEVICE=pdfimage24 -r144 -dLastPage=6 -sOutputFile=raster.pdf "$pdf"
python3 sistema.py ../NitroPDF09/nitropdf protegido.pdf "$pdf" raster.pdf vetores.pdf campos.pdf
python3 analisar.py
python3 energia.py ../NitroPDF09/nitropdf >energia.txt
python3 rapido.py ../NitroPDF09/nitropdf >rapido.txt
python3 resumo.py
python3 conferir.py ../NitroPDF09/nitropdf >pixels.txt
```

As montagens vetores.jpg, campos.jpg e protegido.jpg mostram trechos da primeira página de cada arquivo em MuPDF, NitroPDF 0.9 e NitroPDF 0.10, da esquerda para a direita. pixels.txt registra o erro absoluto médio das capturas das páginas 1 e 6, com valor normalizado entre parênteses. As linhas que começam com NitroPDF usam MuPDF como referência.


## Otimizações mantidas da 0.9

- O caminho MIT-SHM aloca o buffer privado apenas se o compartilhamento falhar. A reserva anterior podia consumir apenas espaço de endereço virtual.
- A composição usa a inicialização branca opaca já feita pelo leitor. A janela X11 de 24 bits ignora o byte alfa. Isso elimina duas passagens pela imagem.
- O motor reutiliza o vetor de operandos, libera fontes e recursos antes de descompactar a página seguinte e limita a capacidade retida depois de páginas com milhares de operações.
- Glifos totalmente transparentes ou opacos dispensam o cálculo de mistura. Campos fora da área visível dispensam a leitura da fonte. A rotação de 180° reaproveita o buffer da janela.
- O perfil release usa ThinLTO e uma unidade de geração de código. A compilação pode levar mais tempo.

## Teste de energia

O script energia.py usa os sensores current_now e voltage_now de BAT1 em descarga. Ele alterna as versões em ordem 0.9, 0.10, 0.10 e 0.9. Cada execução inclui dois segundos em repouso e 30 trocas em vetores.pdf, com 400 ms por troca. A cada cinco trocas verifica se a página esperada está visível. Cada leitura em watts resulta da corrente em microampères multiplicada pela tensão em microvolts e dividida por 10¹². O registro está em energia.csv.

O sensor inclui tela, atividade de fundo, CPU e demais componentes. As leituras podem sofrer atraso e repetir valores. As séries curtas permitem observar variação, sem estabelecer ganho de autonomia ou consumo exclusivo do aplicativo. Nenhuma configuração do sistema é alterada.


## Testes específicos

O arquivo jpeg.pdf foi criado por jpeg.py com seis imagens JPEG independentes de 2400 × 3200 pixels. O teste rapido.py executa três rodadas em cada versão, confirma a página 6 e a volta à primeira. Em vetores.pdf envia cinco PgDown juntos a 384 dpi. Em jpeg.pdf envia cinco comandos separados por 420 ms a 72 dpi. Usa o tempo da thread principal em /proc/PID/schedstat e o pico VmHWM do processo. Os resultados ficam em rapido.csv. O arquivo rapido.txt inclui verificações dos modos de energia, do caminho sem memória compartilhada e da rolagem com cinco setas para baixo. O teste de energia usa 384 dpi explícitos em ambas as versões e intervalos de 400 ms. Ele não reproduz o agrupamento rápido nem o zoom automático.
