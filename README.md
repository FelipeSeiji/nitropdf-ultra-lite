# NitroPDF Ultra Lite 1.8.0

Leitor de PDF em Rust para Linux x86-64, com X11 ou XWayland. O motor nativo abre páginas sob demanda. O leitor permite pesquisar, selecionar texto e preencher formulários simples.

[**Baixar NitroPDF 1.8.0 para Linux x86-64**](https://github.com/FelipeSeiji/nitropdf-ultra-lite/releases/download/1.8.0/NitroPDF-1.8.0-linux-x86_64.tar.gz) · [SHA-256 do pacote](https://github.com/FelipeSeiji/nitropdf-ultra-lite/releases/download/1.8.0/NitroPDF-1.8.0-linux-x86_64.tar.gz.sha256) · [Notas da versão](https://github.com/FelipeSeiji/nitropdf-ultra-lite/releases/tag/1.8.0)

## Novidades da 1.8.0

- Pesquise em segundo plano, acompanhe o contador de ocorrências e use `U` para ignorar acentos.
- Abra as miniaturas com `I`, veja duas páginas com `2` ou ajuste à largura com `W`.
- Selecione texto entre páginas e guarde marcadores, notas e destaques localmente.
- Escolha impressora e intervalo de páginas. Após salvar um formulário com F3, a impressão usa a cópia preenchida.
- Use o Tesseract para reconhecer texto e o Poppler para exibir páginas complexas. Ambos são opcionais.

No teste de rolagem entre páginas, o tempo mediano de CPU caiu de 367,4 ms para 112,5 ms em relação à versão 1.4.0. O ganho varia conforme o PDF e o equipamento.

[Resultados dos testes](VALIDACAO.md) · [Medições completas](MEDICOES.csv) · [Licença AGPL](LICENSE)

## Primeiros passos

Baixe o pacote e o arquivo SHA-256 acima na mesma pasta e abra o terminal nela. No Debian 13, instale as bibliotecas X11, Xext e FreeType, o KDialog e as fontes URW Base 35 e DejaVu. O programa usa uma tela de 24 bits. Não altera o leitor padrão do sistema.

```sh
sudo apt install libx11-6 libxext6 libfreetype6 kdialog fonts-urw-base35 fonts-dejavu-core
sha256sum -c NitroPDF-1.8.0-linux-x86_64.tar.gz.sha256
tar -xzf NitroPDF-1.8.0-linux-x86_64.tar.gz
cd nitropdf-ultra-lite
sha256sum -c SHA256SUMS
./nitropdf
```

Para abrir um PDF diretamente, use `./nitropdf arquivo.pdf`. A opção `-r 192` define a resolução inicial em dpi. Use `./nitropdf --compat arquivo.pdf` se o índice não abrir sob demanda. Esse modo carrega o documento integralmente e usa mais memória, especialmente durante a pesquisa.

## Atalhos

| Controle | Ação |
|---|---|
| F1 | Mostrar a ajuda |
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

O OCR é opcional. No Debian, instale `tesseract-ocr` e `tesseract-ocr-por`. Pressione O e aguarde o reconhecimento local. Ctrl+C copia o texto reconhecido e / permite pesquisá-lo. O resultado é mantido em memória para a última página reconhecida. A operação pode interromper a interação enquanto o Tesseract trabalha. Para outros idiomas, instale os dados correspondentes e use, por exemplo, `NITRO_OCR_LANG=por+eng ./nitropdf arquivo.pdf`.

## Formulários e impressão

F2 percorre os campos de texto e caixas de seleção compatíveis. Cancelar pula um campo. Confirmar o texto vazio apaga o valor. Use 1 ou 0 para caixas. F3 pede um nome livre e publica a cópia após sincronizar o arquivo temporário. A publicação usa renomeação sem substituição no Linux e tenta um link físico quando necessário. Se o arquivo original mudou, o salvamento sob demanda pode ser bloqueado.

**A gravação incremental mantém os valores antigos nos bytes do PDF.** Não use essa operação para ocultar dados confidenciais. Verifique os resultados em outro leitor e evite editar documentos assinados. A aparência dos campos depende do leitor de destino.

Para imprimir, instale `cups-client` e configure a impressora. Ctrl+P oferece a impressora padrão e as filas detectadas, a página atual, o arquivo inteiro ou intervalos como `1,3-5`. Após F3, imprime a última cópia salva nessa sessão. Confira o caminho, a impressora e o intervalo antes de digitar IMPRIMIR. O leitor verifica a identidade e os metadados do arquivo antes e depois de preparar uma cópia temporária anônima. A pasta temporária precisa aceitar O_TMPFILE e ter espaço livre. O programa envia o PDF ao CUPS sem a inversão de cores, a rotação manual ou as anotações locais.

## Privacidade, notas e recarga

Marcadores pessoais, notas e destaques são locais. Não são incorporados ao PDF. O leitor guarda esses itens em texto simples em arquivos .notes e a posição de leitura em outro arquivo, sob `$XDG_STATE_HOME/nitropdf` ou `~/.local/state/nitropdf`. A identificação usa caminho, tamanho e data de modificação. Mover ou alterar o PDF pode desvincular os itens. O histórico restaura posição, zoom, ajuste, rotação, cores, rolagem contínua, visão dupla e preferência de acentos. Use `NITRO_HISTORY=0` para manter os itens pessoais somente na sessão. O conteúdo copiado fica disponível pelo X11 enquanto o leitor está aberto, até 240 kB por seleção.

A recarga automática é opcional. Ative com L ou `NITRO_RELOAD=1`. Se houver um formulário alterado ou uma cópia salva na sessão, a recarga automática é suspensa. F5 volta ao original quando não há edição pendente.

PDFs protegidos usam o suporte do lopdf e abrem somente para leitura. O leitor desativa histórico em disco, impressão, OCR e renderização externa nesses documentos.

## Compatibilidade gráfica opcional

O motor nativo funciona sem Poppler. Para ampliar a cobertura de JPEG 2000, imagens de 1 bit, gradientes, transparências, máscaras, fontes, texto inclinado e cores CMYK ou ICC, instale `poppler-utils`. A cobertura depende da versão e da configuração dessas ferramentas.

```sh
NITRO_FALLBACK=1 ./nitropdf arquivo.pdf
NITRO_POPPLER=1 ./nitropdf arquivo.pdf
```

A primeira opção usa ferramentas externas quando a preparação nativa falha e as dimensões estão disponíveis. A segunda solicita a renderização externa em todas as páginas. O arquivo é passado pela entrada padrão a pdftoppm e pdftotext. Esse modo pode ser mais lento. As páginas exibidas por esse caminho não permitem edição de campos. A opção --compat trata a leitura do arquivo e pode ser combinada com essas variáveis.

O leitor é experimental. Não executa JavaScript, não processa XFA nem valida assinaturas. Os links aceitam destinos internos diretos, GoTo e nomes simples em Dests. Páginas, anotações, CMaps e recursos complexos podem ser omitidos ou aparecer de forma diferente. Use arquivos confiáveis e confira documentos importantes em outro leitor.

## Desempenho

O modo sob demanda compartilha o cache de JPEG entre páginas, reutiliza fontes, glifos e operações preparadas, mantém uma página adjacente elegível na transição e atualiza as faixas expostas. A rotação usa blocos de 32 pixels. A descompressão Flate pode continuar da linha anterior em fluxos simples residentes de até 512 KiB. O cache de JPEG aceita `NITRO_CACHE_MB=0`, `4`, `8` ou `16` com padrão de 8 MiB. Os caches de fontes e de texto têm orçamentos separados. Esses valores não limitam a memória total do processo.

## Compilação

Com Rust 1.92, Cargo, GCC, pkg-config, libx11-dev, libxext-dev, libfreetype-dev e as fontes acima, execute na pasta do projeto antes de substituir o executável distribuído.

```sh
cargo test --locked
sh build.sh
```

O manifesto SHA256SUMS corresponde ao binário distribuído. Uma recompilação local pode produzir outro hash.
