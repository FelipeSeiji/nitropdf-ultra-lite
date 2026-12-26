# NitroPDF Ultra Lite 2.3.0 · Validação local

Comparei o novo executável com o binário publicado da 1.8.0, cuja soma SHA-256 confere com o manifesto da tag `1.8.0`, commit `739ab9429cef0c8f53be9f31f7969581b8b654bf`. Ambos foram executados na mesma máquina Debian 13 x86-64 com sessões gráficas isoladas. A compilação usou Rust 1.92, GCC, Cargo offline e o Cargo.lock incluído. Na ausência de alguns arquivos do pkg-config, usei os cabeçalhos locais e a vinculação alternativa do build.rs.

## Resultados

| Indicador | 1.8.0 | 2.3.0 | Meta |
|---|---:|---:|---:|
| Executável | 2.542.208 bytes | 2.665.288 bytes | Até 2.800.000 bytes |
| Abertura | 50,2 ms | 36,6 ms | Até 30 ms |
| Pico de memória residente, mediana do roteiro inicial | 16.932 KiB | 16.124 KiB | Até 16.384 KiB |
| CPU no roteiro inicial | 90,6 ms | 62,8 ms | Acompanhamento |
| CPU na rolagem dentro da página | 111,0 ms | 73,5 ms | Acompanhamento |
| CPU na rolagem entre páginas | 113,9 ms | 83,1 ms | Até 90 ms |
| Busca inicial em 300 páginas | 3.040 ms | 104 ms | Até 300 ms |
| Duas buscas seguintes na mesma janela | 3.043 e 3.061 ms | 32 e 32 ms | Acompanhamento |
| Testes automatizados aprovados | 26 | 70 | Pelo menos 60 |

A abertura melhorou cerca de 27%, mas ficou 6,6 ms acima da meta. A mediana de pico no roteiro inicial ficou em 15,75 MiB. Algumas execuções ultrapassaram 16 MiB. A meta de memória se refere à mediana desse roteiro. O uso aumenta com imagens grandes, OCR, miniaturas e exportações. O executável cresceu 123.080 bytes. As bibliotecas dinâmicas e ferramentas opcionais ficam fora desse tamanho.

## Método

Usei Xvfb, tela de 1.200 × 900 em 24 bits, janela inicial de 1.000 × 800 e histórico desativado. O roteiro de abertura mede até o título da primeira página, faz oito deslocamentos e salta ao fim. O pico de memória e a CPU abrangem todo o processo. Alternei a ordem dos executáveis em nove repetições de abertura e cinco por roteiro de rolagem. A tabela usa as medianas da rodada isolada `perfsolo`. A rodada `perffinal` inclui atividade simultânea de outros testes. Os tempos dependem da carga da máquina e do servidor gráfico.

O teste de busca `abfinal` usa 300 páginas sintéticas com uma ocorrência de “Sample” em cada uma. Um substituto do KDialog responde à pesquisa sem espera humana. A medição termina quando o título indica 300 ocorrências. As consultas seguintes usam a mesma palavra e a mesma janela. A 2.3.0 reaproveita layouts em memória. Os números não representam OCR nem pesquisa em digitalizações complexas.

O roteiro incluído usa Xvfb com a opção `-noreset` para manter o servidor entre execuções, como na rodada principal. A primeira reprodução, `replicated`, reiniciava a sessão gráfica entre processos, o que elevou os tempos de abertura dos dois leitores. A rodada `repeatfixed` já mantém o servidor. Na repetição, a 2.3.0 abriu em 37,3 ms, consumiu 84,8 ms de CPU entre páginas e concluiu a primeira busca em 138 ms. Incluí as duas no CSV para distinguir o tempo do leitor do efeito do reinício.

Os dados brutos estão em [MEDICOES.csv](MEDICOES.csv). Para repetir em Linux com GCC, Xvfb, xauth, cabeçalhos X11 e Python 3, execute na raiz do pacote com o caminho do leitor anterior.

```sh
cargo test --locked
./benchmarks/run.sh /caminho/1.8.0/nitropdf ./nitropdf
```

## Verificações funcionais

- Duas janelas abertas antes da primeira gravação criaram marcadores nas páginas 1 e 2. Ambos permaneceram no mesmo arquivo. Testei também oito gravações concorrentes, desfazer mantendo itens de outra janela, recuperação de gravação interrompida e migração do formato anterior.
- Cancelar a pesquisa com uma seleção ativa resultou em zero pixels diferentes antes e depois. A comparação entre rolagem parcial e redesenho completo de uma página Flate também resultou em zero pixels diferentes nos dois sentidos.
- Verifiquei Ctrl+F, a busca integral com `--compat`, navegação pelo histórico, Ctrl+O, abertura pelo protocolo Xdnd, zoom regional, barra, apresentação, miniaturas, visão dupla, seleção entre páginas e cópia.
- Testei OCR real com Tesseract e reconhecimento em lote. Para confirmar o cancelamento, substituí o Tesseract por um processo lento e verifiquei que Esc encerrou esse processo. No OCR regional, confirmei com um substituto que o recorte enviado era uma imagem de 471 × 763 em cinza e que o texto retornado podia ser copiado. A qualidade varia com a imagem e os idiomas.
- Exportei PNG e JPEG de 1.200 × 2.400, uma página isolada e um PDF de duas páginas contendo Text e Highlight. Conferi a contagem com pdfinfo e a remoção de um destino de link inválido. Reimportei o mesmo arquivo de notas duas vezes sem duplicação. O hash do PDF original permaneceu intacto.
- Testei edição de formulário, salvamento e impressão simulada com lp e lpstat locais. Nenhum trabalho foi enviado a uma impressora real. O fluxo recusou a impressão após a troca do arquivo aberto.
- O motor nativo foi exercitado com amostras em fixtures, incluindo JPEG 2000, CMYK, imagens de 1 bit, paleta RGB, fax G3 e G4, gradientes, estêncil, ToUnicode, glifos girados e recorte de texto. A página composta reuniu imagem, gradiente, transparência e texto inclinado sem Poppler.
- No Weston sem monitor, o registro Wayland confirmou o título do documento e a entrega de um buffer à superfície. A sessão foi encerrada por temporizador. A bateria interativa completa foi executada em X11. A validação não abrange todos os compositores, escalas de tela, gestos ou dispositivos físicos.

## Limites

A cobertura de PDF continua parcial. Gradientes compostos, texto com transformação complexa, CMaps, perfis de cor, máscaras e modos de mistura podem exigir Poppler. A interpolação opcional atua na horizontal. O cache de OCR é volátil. A identidade de notas não acompanha automaticamente cópias em outro sistema de arquivos. A incorporação escreve uma cópia, sem editar o original. A extração de páginas não garante a remoção de metadados ou de conteúdo indireto.
