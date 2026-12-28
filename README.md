# NitroPDF Ultra Lite 2.4.5

## Renderização adaptativa em 2.4.5

O leitor ajusta a altura das faixas de renderização local no X11 conforme a memória disponível e a pressão de CPU. Eventos consecutivos de exposição e tamanho são agrupados.

## Seletor local

Ao abrir sem argumentos, nitropdf-plus usa o seletor X11 nitro-dialog instalado em ~/.local/bin. O código e as instruções estão no [NitroArch](https://github.com/FelipeSeiji/nitroarch-ultra-lite/blob/main/dialog.c). O KDialog continua disponível se o seletor não estiver instalado e também é usado por outros diálogos do leitor.


## Complemento opcional

Requer o NitroPDF em `~/.local/bin`, KDialog e `mupdf-tools`. Para EPUB, XPS, OXPS e CBZ, o `mutool` cria um PDF temporário para leitura. Para conservar edições, use F3 para gravar em outro local. Não altera o documento original. PDFs abrem diretamente. Para reconhecimento de texto instale tesseract-ocr, tesseract-ocr-por e tesseract-ocr-eng. Use a tecla O no leitor.

Depois de instalar o programa principal, execute na raiz do repositório:

```sh
install -Dm755 nitropdf-plus "$HOME/.local/bin/nitropdf-plus"
```


Leitor de PDF em Rust para Linux x86-64. Abre páginas sob demanda e permite pesquisar, marcar, preencher formulários e exportar cópias.

[Versões publicadas](https://github.com/FelipeSeiji/nitropdf-ultra-lite/releases) · [Licença AGPL](LICENSE)

## Versão 2.4.3

Após dois segundos sem entrada, a janela libera dados temporários de renderização, miniaturas, páginas adjacentes e layouts de pesquisa. Mantém o documento, as alterações, o histórico de desfazer, as marcações, os resultados de OCR e a imagem visível. As fontes são preparadas novamente quando necessário. O leitor espera os trabalhos em segundo plano terminarem e não faz essa limpeza durante a recarga automática.

No Linux, o leitor pede ao kernel que recupere páginas de código e dados somente de leitura do próprio executável. Também descarta mapeamentos residentes de trechos imutáveis de algumas bibliotecas no processo. As mesmas páginas podem permanecer na RAM quando usadas por outros programas ou no cache de arquivos. O comportamento depende do kernel, da instalação e do número de janelas. Ao retomar, o sistema pode reler páginas do disco. O consumo aumenta novamente durante o uso.

Para imagens JPEG baseline JFIF grandes, opacas e sem interpolação, o leitor pode desenhar os blocos diretamente na página com tjpgd-rs. A reprodução de cores e a amostragem podem variar em relação à 2.4.1. O decodificador geral continua disponível para outros formatos e efeitos. Para ampliar o cache JPEG, execute `NITRO_CACHE_MB=8 ./nitropdf arquivo.pdf`. A grade de miniaturas pode precisar ser redesenhada ao expor a janela.

## Integração

O código do leitor é escrito em Rust. A integração com o sistema está em `src/platform/`. O projeto não compila arquivos C. As declarações Rust com `extern "C"` usam a convenção de chamada das bibliotecas nativas do Linux. X11, Xext e FreeType são carregadas ao iniciar. SDL2, libtiff e OpenJPEG são carregadas sob demanda. O leitor ainda precisa dessas bibliotecas para as respectivas funções.

A leitura de JPEG e a exportação de PNG e JPEG usam bibliotecas Rust. Pode haver pequenas diferenças de cor, de amostragem em níveis intermediários de zoom e de compressão em relação à versão 2.3.0. Parte da implementação de JPEG se baseia no trabalho do Independent JPEG Group.

## Compilar e abrir

Na raiz do repositório, use Rust estável com Cargo e um linker para Linux x86-64. As declarações das bibliotecas nativas já estão em `src/platform/`. No Debian 13, instale as dependências e compile o leitor.

```sh
sudo apt install libx11-6 libxext6 libfreetype6 libtiff6 libopenjp2-7 libsdl2-2.0-0 kdialog fonts-urw-base35 fonts-dejavu-core
sh build.sh
./nitropdf
```

O script executa `cargo build --release --locked` e copia o executável para a raiz. Ele não altera o leitor padrão.

Use `./nitropdf arquivo.pdf` para abrir um arquivo e `./nitropdf -r 192 arquivo.pdf` para escolher a resolução inicial. Se o índice não abrir sob demanda, experimente `./nitropdf --compat arquivo.pdf`. Esse modo carrega o documento inteiro. As buscas compartilham o documento em memória.

O padrão é X11 ou XWayland com profundidade de 24 bits quando `DISPLAY` está disponível. Use `NITRO_WAYLAND=1 ./nitropdf arquivo.pdf` para escolher Wayland diretamente. Se houver apenas `WAYLAND_DISPLAY`, essa escolha é automática. Defina `NITRO_WAYLAND=0` para forçar X11. O KDialog fornece os diálogos externos.

## Atalhos

| Controle | Ação |
|---|---|
| F1 / botão direito | Ajuda ou menu de comandos |
| Ctrl+O / Ctrl+R | Abrir PDF em outra janela ou escolher um dos 12 documentos recentes |
| Arrastar um PDF para a janela | Abrir o arquivo local em nova janela |
| [ / ] | Voltar ou avançar no histórico de páginas |
| Ctrl+B / F9 | Alternar barra de ferramentas ou apresentação |
| Shift+S / Z | Alternar sépia ou arrastar para ampliar uma região |
| Ctrl+F | Pesquisar ao digitar. Enter encerra a digitação. Esc cancela |
| Ctrl+Z / Ctrl+Y | Desfazer ou refazer operações de notas, destaques e marcadores |
| Ctrl+E / Ctrl+I | Exportar ou importar notas de um arquivo .notes |
| Shift+O / Shift+X | OCR por intervalo ou numa região desenhada com o mouse |
| N / P ou PgDown / PgUp | Avançar ou voltar uma página |
| G, Home, End | Ir para página, início ou fim |
| Setas ou roda | Rolar |
| Arrastar com o botão central | Mover a página |
| Ctrl + roda | Ampliar ou reduzir mantendo o ponto sob o cursor quando os limites permitirem |
| +, −, 0 | Ampliar, reduzir ou voltar a 96 dpi |
| F / W | Ajustar à janela ou à largura |
| V | Alternar rolagem contínua |
| I / 2 | Mostrar até nove miniaturas ou duas páginas lado a lado |
| D / T / F11 | Inverter cores, girar 90° ou alternar tela cheia |
| B / clique em link | Abrir sumário ou seguir destino interno |
| / | Pesquisar e exibir progresso e contador no título |
| R / Shift+R | Próxima ocorrência ou anterior |
| U | Alternar a busca sem acentos antes de iniciar uma nova pesquisa |
| Arrastar / duplo clique | Selecionar trecho ou palavra |
| Ctrl+A / Ctrl+C | Selecionar a página ou copiar o trecho |
| M / A / H | Criar marcador pessoal, escrever nota ou destacar seleção |
| J | Consultar, abrir ou remover itens pessoais |
| O | Reconhecer texto na página atual com Tesseract |
| F2 / F3 | Editar campos ou gravar uma nova cópia |
| Ctrl+P | Escolher impressora e páginas |
| F5 / L | Reabrir o original ou alternar recarga automática |
| Esc / Q | Cancelar a operação atual ou sair |

Na visão de duas páginas ou de miniaturas use N/P para mudar de grupo, clique para abrir uma página e use Esc para voltar. A barra na base indica o avanço no documento. A rolagem contínua mostra até duas páginas, com a largura da atual. Para selecionar entre páginas, arraste do texto de uma página até a outra enquanto ambas estão visíveis. O destaque permanente é aplicado em uma página por vez.

## Pesquisa e reconhecimento

A busca percorre o documento em segundo plano a partir da página atual. O contador pode mudar enquanto outras páginas são processadas. O resultado ativo fica laranja e os demais aparecem em amarelo. Esc descarta a busca. Um trabalho de extração já iniciado pode terminar em segundo plano. A leitura de colunas usa uma heurística para dois blocos alinhados. A ordem de leitura de tabelas, ligaduras, textos verticais ou fontes com mapeamento incompleto pode ser imprecisa. O índice admite até 500 mil unidades por página e avisa no título sobre páginas incompletas.

O OCR é opcional. No Debian, instale `tesseract-ocr` e `tesseract-ocr-por`. Pressione O para a página atual. Shift+O pede a última página e o idioma, como `por` ou `por+eng`. Em lotes de várias páginas, o leitor reaproveita o texto que já existe. Shift+X reconhece a região arrastada na página atual. Esc solicita o cancelamento. O progresso aparece no título.

Ctrl+C copia a seleção e / pesquisa o texto. O resultado regional substitui o texto pesquisável daquela página na sessão. O cache de OCR reserva até 16 MiB para resultados anteriores, podendo manter um único resultado maior. Use `NITRO_OCR_CACHE=0` para manter apenas o último e `NITRO_OCR_LANG=eng` para escolher outro idioma instalado. O OCR não cria uma camada de texto no PDF.

## Exportação

Ctrl+E oferece PNG ou JPEG da página renderizada, extração de páginas, cópia PDF com anotações e arquivo .notes. Use um nome de saída livre. A imagem respeita a rotação, com até 144 dpi e 4.800 pixels no lado maior. Filtros da interface e notas locais ficam fora da imagem.

Para extrair, informe algo como `1-3,5`. As páginas saem na ordem original, sem repetições. O procedimento pode manter metadados, formulários e outros recursos do documento. Evite usá-lo para remover dados sensíveis. Na cópia anotada, marcadores e notas sem seleção viram comentários. Trechos marcados viram destaques com comentário. Confira o resultado em um leitor que exiba anotações PDF. As exportações em PDF carregam o documento completo em memória.

## Formulários e impressão

F2 percorre os campos de texto e caixas de seleção compatíveis. Cancelar pula um campo. Confirmar o texto vazio apaga o valor. Use 1 ou 0 para caixas. F3 pede um nome livre e publica a cópia após sincronizar o arquivo temporário. A publicação usa renomeação sem substituição no Linux e tenta um link físico quando necessário. Se o arquivo original mudou, o salvamento sob demanda pode ser bloqueado.

**A gravação incremental mantém os valores antigos nos bytes do PDF.** Não use essa operação para ocultar dados confidenciais. Verifique os resultados em outro leitor e evite editar documentos assinados. A aparência dos campos depende do leitor de destino.

Para imprimir, instale `cups-client` e configure a impressora. Ctrl+P oferece a impressora padrão e as filas detectadas, a página atual, o arquivo inteiro ou intervalos como `1,3-5`. Após F3, imprime a última cópia salva nessa sessão. Confira o caminho, a impressora e o intervalo antes de digitar IMPRIMIR. O leitor verifica a identidade e os metadados do arquivo antes e depois de preparar uma cópia temporária anônima. A pasta temporária precisa aceitar O_TMPFILE e ter espaço livre. O programa envia o PDF ao CUPS sem a inversão de cores, a rotação manual ou as anotações locais.

## Privacidade, notas e recarga

Notas e destaques ficam em texto simples em arquivos .notes. O leitor só incorpora esses itens a uma cópia PDF quando você solicita a exportação. A posição de leitura e os caminhos recentes ficam em arquivos separados sob `$XDG_STATE_HOME/nitropdf` ou `~/.local/state/nitropdf`. Use `NITRO_HISTORY=0` para manter os dados pessoais apenas na sessão.

Ao gravar, o leitor bloqueia o arquivo de controle, relê os itens e aplica a mudança pelo identificador. J atualiza a lista manualmente. O histórico de desfazer pertence à janela. Se houver uma gravação interrompida, a próxima abertura recupera a etapa finalizada e descarta a etapa incompleta na próxima escrita.

Em sistemas que informam a data de criação, a identificação combina dispositivo, inode e criação. Renomear no mesmo sistema de arquivos conserva as notas. Substituir ou copiar o PDF pode gerar uma nova identidade. Sem data de criação, vale a chave anterior baseada em caminho, tamanho e modificação. Abra o PDF no local original antes de movê-lo para migrar as notas da 1.8.0. Use Ctrl+E e Ctrl+I para transferi-las entre cópias. Confira os números das páginas após alterações. A área de transferência aceita até 8 MiB por seleção e depende da sessão gráfica.

A recarga automática é opcional. Ative com L ou `NITRO_RELOAD=1`. Se houver um formulário alterado ou uma cópia salva na sessão, a recarga automática é suspensa. F5 volta ao original quando não há edição pendente.

PDFs protegidos usam o suporte do lopdf e abrem somente para leitura. O leitor desativa histórico em disco, impressão, OCR e renderização externa nesses documentos.

## Compatibilidade gráfica opcional

O motor local aceita imagens monocromáticas e indexadas RGB, CCITT G3 e G4 com libtiff, JPEG CMYK e JPEG 2000 simples de 8 bits com OpenJPEG. Inclui gradientes lineares e radiais RGB de função tipo 2, máscaras de estêncil, recorte de texto e transformações de glifos. Para a suavização horizontal, use `NITRO_INTERPOLATE=1` ou `0`. Sem essa variável, vale o sinalizador Interpolate da imagem.

O suporte é parcial. Perfis ICC complexos, conversão CMYK, máscaras, fontes CID, texto inclinado, padrões e gradientes compostos podem divergir do original. Para ampliar a compatibilidade, instale `poppler-utils` e use uma das opções abaixo.

```sh
NITRO_FALLBACK=1 ./nitropdf arquivo.pdf
NITRO_POPPLER=1 ./nitropdf arquivo.pdf
```

A primeira opção usa ferramentas externas quando a preparação nativa falha e as dimensões estão disponíveis. A segunda solicita a renderização externa em todas as páginas. O arquivo é passado pela entrada padrão a pdftoppm e pdftotext. Esse modo pode ser mais lento. As páginas exibidas por esse caminho não permitem edição de campos. A opção --compat trata a leitura do arquivo e pode ser combinada com essas variáveis.

O leitor é experimental. Não executa JavaScript, não processa XFA nem valida assinaturas. Os links aceitam destinos internos diretos, GoTo e nomes simples em Dests. Páginas, anotações, CMaps e recursos complexos podem ser omitidos ou aparecer de forma diferente. Use arquivos confiáveis e confira documentos importantes em outro leitor.

A cobertura de PDF continua parcial. Gradientes compostos, texto com transformação complexa, CMaps, perfis de cor, máscaras e modos de mistura podem exigir Poppler. A interpolação opcional atua na horizontal. O cache de OCR é volátil. A identidade de notas não acompanha automaticamente cópias em outro sistema de arquivos. A incorporação escreve uma cópia, sem editar o original. A extração de páginas não garante a remoção de metadados ou de conteúdo indireto.

## Desempenho

O modo sob demanda compartilha o cache de JPEG entre páginas, reutiliza fontes, glifos e operações preparadas, mantém uma página adjacente elegível na transição e atualiza as faixas expostas. A rotação de 90° ou 270° reutiliza a imagem e precisa de um bit auxiliar por pixel. A descompressão Flate pode continuar da linha anterior em fluxos simples residentes de até 512 KiB. O cache de JPEG aceita `NITRO_CACHE_MB=0`, `4`, `8` ou `16` com padrão de 512 KiB quando a variável está ausente. Os caches de fontes e de texto têm orçamentos separados. Esses valores não limitam a memória total do processo. A pesquisa mantém até 8 MiB de layouts e 4.096 páginas. As miniaturas e a visão dupla compartilham um cache de 512 KiB. A rolagem reaproveita faixas recentes de até 128 linhas dentro de 384 KiB.
