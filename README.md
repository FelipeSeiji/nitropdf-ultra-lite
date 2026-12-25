# NitroPDF Ultra Lite 1.0.0

Leitor de PDF ultraleve para Linux em Rust, com busca e preenchimento de formulários simples. Funciona com X11 ou XWayland e dispensa Cairo, QPDF, Poppler e MuPDF.

[Baixar a versão 1.0.0 para Linux x86-64](https://github.com/FelipeSeiji/nitropdf-ultra-lite/releases/tag/1.0.0) · [Licença AGPL](LICENSE)

## Instalar e executar

Baixe o arquivo `NitroPDF-1.0.0-linux-x86_64.tar.gz` da página da versão. No Debian 13, use as bibliotecas indicadas em [dependencias.txt](dependencias.txt), KDialog para os diálogos, fonts-urw-base35 e fonts-dejavu-core.

```sh
tar -xzf NitroPDF-1.0.0-linux-x86_64.tar.gz
cd nitropdf-ultra-lite
sha256sum -c SHA256SUMS
./nitropdf
```

A versão publicada anteriormente pode não ter leitura sob demanda. Para usar o código atual, compile com `sh build.sh` ou use o pacote com leitura sob demanda.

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
| / e R | Procurar texto por página e repetir |
| Esc ou Q | Sair |

F2 apresenta os campos compatíveis em sequência. Cancele para pular um campo. Use 1 ou 0 nas caixas de seleção. A versão grava cópias com nome novo e não sobrescreve o original. Confira os campos em outro leitor antes de usar um formulário preenchido. Não use a edição em documentos assinados.

## Navegação

O leitor inicia em 96 dpi. Pressione F para ajustar a página à janela ou 0 para restaurar o zoom padrão. Use `-r` para escolher a resolução de abertura.

O leitor agrupa entradas consecutivas iguais, com até 64 comandos por lote. A espera inicial é de até 4 ms. Em sequências rápidas o orçamento por lote sobe para até 24 ms. Uma tecla diferente encerra o lote. A rolagem recalcula as faixas expostas e respeita a borda entre páginas. A imagem final usa a mesma qualidade de uma navegação isolada.

O preenchimento direto em Rust atende retângulos opacos alinhados à grade de pixels, sem máscaras, recortes ou modos especiais. O restante segue pelo tiny-skia. O leitor descarta imagens fora da janela antes de decodificá-las. JPEGs usam a escala de decodificação mais próxima que cobre a resolução de exibição, até 1/8 da dimensão original. A redução pode alterar detalhes finos. Flate simples segue por linhas.

## Leitura sob demanda

Por padrão, `./nitropdf arquivo.pdf` consulta o índice no fim do arquivo, percorre a árvore de páginas e carrega os objetos da primeira página. Ao navegar, o leitor libera os objetos da página anterior antes de carregar a próxima. A busca mantém a página exibida e consulta uma página adicional por vez. O título indica o modo ativo.

O uso de memória depende do índice, dos recursos compartilhados e da complexidade da página. Em PDFs sem criptografia, imagens elegíveis a partir de 32 KiB são lidas pelo descritor original. Máscaras, fluxos de objetos compactados e recursos complexos ainda podem exigir memória adicional. Mantenha o arquivo original inalterado durante a leitura.

Use `./nitropdf --compat arquivo.pdf` para índices híbridos ou arquivos que falhem no modo sob demanda. Esse modo lê o arquivo inteiro. Para combinar com zoom, use `./nitropdf --compat -r 384 arquivo.pdf`.

### PDFs protegidos

Abra o arquivo normalmente. Se necessário, o KDialog solicita a senha. O leitor autentica a senha com o lopdf e decifra os objetos conforme a página é acessada, sem criar uma cópia descriptografada em disco. Imagens protegidas ficam na memória junto com os recursos da página. PDFs protegidos continuam em modo somente leitura.

### Formulários

F2 edita os campos compatíveis da página atual. As alterações permanecem em memória ao navegar. F3 cria uma cópia com nome novo. O leitor copia a origem em blocos de 64 KiB e acrescenta uma revisão com os campos alterados e as referências atualizadas. O arquivo original permanece intacto. Cada cópia ocupa o tamanho do original mais a revisão.

**Privacidade.** O salvamento incremental preserva o conteúdo anterior, inclusive valores antigos dos campos. Não use essa função para remover dados confidenciais ou ocultar informações antes de compartilhar um documento.

## Implementação

- **incremental.rs** mantém os campos alterados e escreve uma revisão incremental sem carregar o PDF inteiro.
- **demand.rs** resolve tabelas e fluxos de referências cruzadas, objetos compactados e recursos da página usando leituras posicionais.
- **engine.rs** interpreta as operações gráficas, desenha caracteres, gerencia imagens e transforma grupos vetoriais de luminosidade ou alfa em máscaras. O tratamento de fontes Type 0 contempla Identity-H com índices de glifos e tabelas de larguras CID. As imagens podem ter máscara de cinza de 8 bits. O motor lê imagens e máscaras Flate simples por linha até a última linha necessária. Máscaras sem compressão usam os dados originais sem cópia. Para máscaras com filtros combinados ou DecodeParms, a decodificação continua integral.
- **expand.rs** expande Form XObjects com matrizes, caixas de contorno e recursos locais. Impõe limites de profundidade, quantidade de grupos e operações.
- **reader.rs** trabalha com rotação em múltiplos de 90°, busca, anotações básicas e campos AcroForm. O salvamento atualiza os valores e pede ao leitor que regenere a aparência dos campos.
- **vector.rs** interpreta curvas, recortes, transparência e modos de mesclagem com tiny-skia 0.11.4 no próprio buffer X11. Os campos usam contornos de DejaVu Sans lidos com ttf-parser. A ausência de fonts-dejavu-core pode deixar os valores dos campos invisíveis. A ponte C em bridge.c liga o programa a X11, MIT-SHM, FreeType e diálogos. O código Rust usa lopdf 0.42 para ler e gravar objetos, flate2 e jpeg-decoder para imagens.
- **protected.rs** no modo integral usa as APIs de leitura e autenticação de lopdf em Rust. O arquivo é lido do disco uma vez. Se precisar de senha, o programa solicita pelo KDialog e reprocessa os dados em memória a cada tentativa, sem gravar uma cópia descriptografada em disco. A cobertura de documentos protegidos depende dos formatos aceitos pela biblioteca. Os documentos protegidos abrem em modo de leitura.

## O que ainda é experimental

A versão não cobre todo o padrão PDF. Não executa JavaScript nem processa XFA ou valida assinaturas digitais. Não suporta todos os CMaps, fontes verticais, máscaras, padrões, gradientes, filtros de imagem ou combinações de recortes e texto. Anotações têm representação simplificada. Pode haver diferenças na aparência dos formulários. Não há garantia de que conteúdos desconhecidos sejam exibidos corretamente. Algumas páginas incompatíveis encerrarão a leitura com um aviso. Use documentos de confiança e mantenha outro leitor para conferir arquivos importantes.

## Compilar

Compilação validada com Rust 1.92, Cargo e GCC. No Debian, use libx11-dev, libxext-dev, libfreetype-dev e fonts-dejavu-core. Execute na pasta extraída.

```sh
sh build.sh
```

