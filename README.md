# NitroPDF Ultra Lite 1.4.0

Leitor de PDF para Linux escrito em Rust. Abre páginas sob demanda, pesquisa texto e permite preencher formulários simples. Funciona em X11 ou XWayland sem depender de Cairo, QPDF, Poppler ou MuPDF.

[**Baixar para Linux x86-64**](https://github.com/FelipeSeiji/nitropdf-ultra-lite/releases/download/1.4.0/NitroPDF-1.4.0-linux-x86_64.tar.gz) · [Notas da versão](https://github.com/FelipeSeiji/nitropdf-ultra-lite/releases/tag/1.4.0) · [Medições e testes](VALIDACAO.md) · [Licença AGPL](LICENSE)

## Novidades da 1.4.0

- Use `/` para pesquisar, `R` para avançar entre ocorrências e `Esc` para cancelar. Arraste sobre o texto e pressione `Ctrl+C` para copiar.
- Retome a leitura na última página, navegue pelos marcadores e links internos ou ative a rolagem contínua com `V`.
- Pressione `T` para girar, `D` para inverter as cores ou `F11` para entrar em tela cheia.
- Se uma página falhar, use o menu de recuperação para voltar, avançar ou salvar as alterações pendentes.
- O cache de JPEG evita decodificações repetidas durante a rolagem. O limite padrão é de 8 MiB.

## Instalar e executar

Baixe o pacote acima e abra o terminal na pasta do download. No Debian 13, use as bibliotecas indicadas em [dependencias.txt](dependencias.txt), KDialog para os diálogos, fonts-urw-base35 e fonts-dejavu-core.

```sh
tar -xzf NitroPDF-1.4.0-linux-x86_64.tar.gz
cd nitropdf-ultra-lite
sha256sum -c SHA256SUMS
./nitropdf
```


## Abrir um PDF

Em Debian 13 x86-64 com X11 ou XWayland, execute `./nitropdf arquivo.pdf`. Para começar com zoom de 384 dpi, execute `./nitropdf -r 384 arquivo.pdf`. Sem caminho de arquivo, o KDialog abre um seletor. O programa não modifica os padrões do sistema.

| Tecla | Ação |
|---|---|
| F1 | Ajuda |
| F2 | Preencher os campos de texto e caixas de seleção da página |
| F3 | Salvar em novo arquivo |
| PgUp e PgDown | Voltar ou avançar uma página |
| Setas e roda | Rolar |
| +, − ou Ctrl com roda | Ajustar zoom |
| F e 0 | Ajustar à janela e restaurar 96 dpi |
| G, Home e End | Ir para página, início ou fim |
| / e R | Pesquisar e avançar para a próxima ocorrência |
| Esc | Cancelar busca, remover destaque ou sair |
| Q | Sair |
| Arrastar e Ctrl+C | Selecionar texto e copiar enquanto a janela permanece aberta |
| Ctrl+A | Selecionar o texto da página atual |
| B | Marcadores do documento |
| Clique | Seguir um link interno compatível |
| D | Inverter as cores da página, inclusive imagens |
| T | Girar 90° no sentido horário |
| V | Alternar rolagem contínua com prévia da página seguinte |
| F11 | Alternar tela cheia em gerenciadores compatíveis com EWMH |
| Ctrl+P | Enviar o arquivo original inteiro à impressora padrão após confirmar |

A impressão usa `lp` (cups-client). Para imprimir alterações, salve e abra a cópia. O leitor bloqueia a impressão de documentos protegidos ou com alterações pendentes. A rotação e a inversão de cores são apenas visuais.

## Memória e privacidade

O cache LRU de JPEG retém até 8 MiB de dados decodificados por padrão na página em exibição. Ajuste com `NITRO_CACHE_MB=0`, `4`, `8` ou `16`. Imagens maiores ainda podem exigir memória temporária. O índice de texto guarda até 2 MiB em cache. Nenhum desses valores limita o consumo total do processo.

Ao sair normalmente, o leitor guarda página, deslocamentos e resolução em `$XDG_STATE_HOME/nitropdf` ou `~/.local/state/nitropdf`, usando um identificador derivado do caminho e dos metadados. Não registra documentos protegidos. Use `NITRO_HISTORY=0 ./nitropdf arquivo.pdf` para ignorar o histórico e impedir novas gravações.

## Recuperação e formulários

Se o carregamento ou a pintura falhar, o menu permite voltar, pular a página, salvar alterações, abrir o original em modo integral ou sair. Se o original mudar durante a leitura sob demanda, o salvamento pode ser bloqueado. A cópia temporária é sincronizada e publicada por link físico no mesmo diretório. Escolha um sistema de arquivos com suporte a links físicos e um nome livre. Confirmar um campo de texto vazio apaga seu valor.


F2 apresenta os campos compatíveis em sequência. Cancele para pular um campo. Use 1 ou 0 nas caixas de seleção. A versão grava cópias com nome novo e não sobrescreve o original. Confira os campos em outro leitor antes de usar um formulário preenchido. Não use a edição em documentos assinados.

## Navegação

Sem histórico, o leitor inicia em 96 dpi. Pressione F para ajustar a página à janela ou 0 para restaurar o zoom padrão. Use `-r` para escolher a resolução de abertura.

O leitor agrupa entradas consecutivas iguais, com até 64 comandos por lote. A espera inicial é de até 4 ms. Em sequências rápidas o orçamento por lote sobe para até 24 ms. Uma tecla diferente encerra o lote. A rolagem recalcula as faixas expostas e respeita a borda entre páginas. A imagem final usa a mesma qualidade de uma navegação isolada.

O preenchimento direto em Rust atende retângulos opacos alinhados à grade de pixels, sem máscaras, recortes ou modos especiais. O restante segue pelo tiny-skia. O leitor descarta imagens fora da janela antes de decodificá-las. JPEGs usam a escala de decodificação mais próxima que cobre a resolução de exibição, até 1/8 da dimensão original. A redução pode alterar detalhes finos. Flate simples segue por linhas.

## Leitura sob demanda

Por padrão, `./nitropdf arquivo.pdf` consulta o índice no fim do arquivo, percorre a árvore de páginas e carrega os objetos da primeira página. Ao navegar, o leitor libera os objetos da página anterior antes de carregar a próxima. A busca mantém a página exibida e consulta uma página adicional por vez. O título indica o modo ativo.

O uso de memória depende do índice, dos recursos compartilhados e da complexidade da página. Em PDFs sem criptografia, imagens elegíveis a partir de 32 KiB são lidas pelo descritor original. Máscaras, fluxos de objetos compactados e recursos complexos ainda podem exigir memória adicional. Mantenha o arquivo original inalterado durante a leitura.

Use `./nitropdf --compat arquivo.pdf` para índices híbridos ou arquivos que falhem no modo sob demanda. Esse modo lê o arquivo inteiro. Para combinar com zoom, use `./nitropdf --compat -r 384 arquivo.pdf`.

### PDFs protegidos

Abra o arquivo normalmente. Se necessário, o KDialog solicita a senha. O leitor autentica a senha com o lopdf e decifra os objetos conforme a página é acessada, sem criar uma cópia descriptografada em disco. Imagens protegidas ficam na memória junto com os recursos da página. PDFs protegidos continuam em modo somente leitura.

### Formulários

F2 edita os campos compatíveis da página atual. As alterações permanecem em memória ao navegar. F3 cria uma cópia com nome novo. No modo sob demanda, o leitor copia a origem em blocos de 64 KiB e acrescenta uma revisão com os campos alterados e as referências atualizadas. O arquivo original permanece intacto. No modo integral, o leitor regrava o documento completo.

**Privacidade.** O salvamento incremental preserva o conteúdo anterior, inclusive valores antigos dos campos. Não use essa função para remover dados confidenciais ou ocultar informações antes de compartilhar um documento.

## Implementação

- **incremental.rs** mantém os campos alterados e escreve uma revisão incremental sem carregar o PDF inteiro.
- **demand.rs** resolve tabelas e fluxos de referências cruzadas, objetos compactados e recursos da página usando leituras posicionais.
- **engine.rs** interpreta as operações gráficas, desenha caracteres, gerencia imagens e transforma grupos vetoriais de luminosidade ou alfa em máscaras. O tratamento de fontes Type 0 contempla Identity-H com índices de glifos e tabelas de larguras CID. As imagens podem ter máscara de cinza de 8 bits. O motor lê imagens e máscaras Flate simples por linha até a última linha necessária. Máscaras sem compressão usam os dados originais sem cópia. Para máscaras com filtros combinados ou DecodeParms, a decodificação continua integral.
- **expand.rs** expande Form XObjects com matrizes, caixas de contorno e recursos locais. Impõe limites de profundidade, quantidade de grupos e operações.
- **reader.rs** trabalha com rotação em múltiplos de 90°, busca, anotações básicas e campos AcroForm. O salvamento atualiza os valores e pede ao leitor que regenere a aparência dos campos.
- **vector.rs** interpreta curvas, recortes, transparência e modos de mesclagem com tiny-skia 0.11.4 no próprio buffer X11. Os campos usam contornos de DejaVu Sans lidos com ttf-parser. A ausência de fonts-dejavu-core pode deixar os valores dos campos invisíveis. A ponte C em bridge.c liga o programa a X11, MIT-SHM, FreeType e diálogos. O código Rust usa lopdf 0.42 para ler e gravar objetos, flate2 e jpeg-decoder para imagens.
- **protected.rs** no modo integral usa as APIs de leitura e autenticação de lopdf em Rust. O arquivo é lido do disco uma vez. Se precisar de senha, o programa solicita pelo KDialog e reprocessa os dados em memória a cada tentativa, sem gravar uma cópia descriptografada em disco. A cobertura de documentos protegidos depende dos formatos aceitos pela biblioteca. Os documentos protegidos abrem em modo de leitura.

## Limitações desta versão

A pesquisa no modo sob demanda extrai o texto em uma thread separada. No modo integral, o cancelamento é verificado entre páginas. O progresso aparece no título da janela. A seleção usa a ordem de desenho, com estimativas para espaços e linhas. O índice é limitado a 200 mil unidades por página. Fontes com mapeamento incompleto, múltiplas colunas e ligaduras podem produzir texto ou posições imprecisos. Não há OCR. A cópia X11 usa UTF-8, até 240 kB por seleção, enquanto o leitor está ativo.

Os marcadores e links aceitam destinos diretos, ações GoTo locais e nomes simples no dicionário Dests. O menu percorre até mil itens. Destinos em árvores de nomes complexas não são resolvidos. O salto vai até a página. A rolagem contínua mostra até duas páginas e usa a largura da atual. Em páginas de tamanhos diferentes a prévia pode ser cortada. F suspende a prévia. Para selecionar texto na página seguinte, avance até ela.

O motor inclui conversão CMYK aproximada para cores vetoriais e suporte básico a deslocamento vertical, espaçamento horizontal e ao operador de texto de aspas duplas. Não há gestão de perfis de cor.

## O que ainda é experimental

A versão não cobre todo o padrão PDF. Não executa JavaScript nem processa XFA ou valida assinaturas digitais. Não suporta todos os CMaps, fontes verticais, máscaras, padrões, gradientes, filtros de imagem ou combinações de recortes e texto. Anotações têm representação simplificada. Pode haver diferenças na aparência dos formulários. Não há garantia de que conteúdos desconhecidos sejam exibidos corretamente. Algumas páginas incompatíveis encerrarão a leitura com um aviso. Use documentos de confiança e mantenha outro leitor para conferir arquivos importantes.

## Compilar

Compilação validada com Rust 1.92, Cargo e GCC. No Debian, use pkg-config, libx11-dev, libxext-dev, libfreetype-dev e fonts-dejavu-core. Execute na pasta extraída.

```sh
cargo test --locked
sh build.sh
```

