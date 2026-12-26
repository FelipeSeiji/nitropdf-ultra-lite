# NitroPDF Ultra Lite 1.8.0 · Validação local

Comparei o executável Linux x86-64 da tag 1.4.0 (commit 4ca07334b27bdc9609d5b563ef0328bfb5112a84) com o binário otimizado da versão 1.8.0. Compilei com Rust 1.92 e GCC, Cargo em modo offline e dependências fixadas no Cargo.lock. Como o ambiente não tinha todos os metadados do pkg-config, o build usou os cabeçalhos locais e a alternativa de vinculação do build.rs.

## Medianas no mesmo ambiente

| Indicador | 1.4.0 | 1.8.0 | Meta para 1.8.0 |
|---|---:|---:|---:|
| Tamanho do executável | 2.423.648 bytes | 2.542.208 bytes | Até 2.700.000 bytes |
| Abertura no roteiro de referência | 31,9 ms | 32,7 ms | Até 45 ms |
| Pico de memória residente no roteiro de referência | 17.144 KiB | 17.116 KiB | Até 18 MiB |
| CPU no roteiro de referência | 66,4 ms | 68,4 ms | Acompanhamento |
| CPU na rolagem dentro da página | 81,7 ms | 77,4 ms | Acompanhamento |
| CPU na transição entre páginas | 367,4 ms | 112,5 ms | Abaixo de 160 ms |
| Testes unitários e de regressão | 4 | 26 | Pelo menos 20 |

O custo de CPU no cenário de transição caiu 69,4%. O ganho se concentra na divisão entre páginas. O executável cresceu 118.560 bytes. A abertura e a CPU do roteiro curto tiveram pequenas altas. Não é possível concluir que todos os documentos ficarão mais rápidos.

### Método

Usei Xvfb em 1200 × 900 × 24, janela de 1000 × 800, resolução inicial de 96 dpi, histórico desligado, cache padrão e uma conexão persistente ao servidor X11. Alternei a ordem dos dois binários a cada repetição. O PDF sintético tem duas páginas de 600 × 1200 pontos. A primeira contém um JPEG RGB de 1200 × 1800 em degradê e a segunda contém duas linhas de texto Helvetica.

- Referência, nove execuções por versão. Iniciar o processo, esperar o título da primeira página, enviar oito teclas para baixo com intervalo de 32 ms, ir para a última página e sair.
- Rolagem interna, cinco execuções por versão. Ativar V, aguardar 100 ms, descer oito vezes e alternar para cima e para baixo quatro vezes. Intervalo de 95 ms por movimento.
- Transição, cinco execuções por versão. Mesmo procedimento, invertendo a ordem dos quatro pares de movimentos para atravessar a divisão entre as páginas.

Medi a abertura por relógio monotônico até a primeira identificação da página no título. Medi o tempo de CPU do processo pela soma dos tempos de usuário e sistema e o pico de memória pelo RSS máximo retornado por wait4. Os dados brutos estão em MEDICOES.csv. As pausas fixas não medem quadros por segundo. Os resultados não incluem o custo de processos externos como OCR e Poppler.

## Verificações funcionais

- Os 26 testes passaram. Cobrem cache, salvamento sem sobrescrita, identidade do arquivo, intervalos, histórico, notas, coordenadas, colunas, busca, seleção e leitura do formato PPM.
- Em X11 isolado, verifiquei seleção entre duas páginas, duplo clique, cópia por outro cliente, destaques, rotação por coordenadas, ajuste à janela, retomada de posição e marcador, recarga automática, miniaturas, visão dupla e busca durante redimensionamento.
- Com uma imagem Flate sintética, as capturas após rolar para baixo e para cima coincidiram pixel a pixel com as respectivas repinturas integrais.
- Com Poppler opcional, conferi visualmente uma página com JPEG 2000, imagem de 1 bit, degradê, perfil ICC, CMYK, transparência e texto inclinado. A cópia retornou “Teste inclinado”. Não houve validação colorimétrica nem cobertura de todos os CMaps, máscaras ou tipos de fonte.
- Com Tesseract 5.5 e dados de português, reconheci as duas linhas de uma página de teste. A qualidade de digitalizações reais pode variar.
- Simulei as respostas do KDialog, a fila e o receptor lp. Uma substituição do PDF interrompeu a impressão. Depois de editar um campo e salvar, a fila fictícia recebeu exatamente a cópia gravada, com a impressora e o intervalo configurados. Não houve impressão física nem validação com KDE completo.
- A rolagem contínua e a seleção cruzada abrangem duas páginas visíveis. Notas e destaques são dados pessoais separados. O mecanismo de compatibilidade externa precisa de poppler-utils. A pesquisa integral pode duplicar parte do documento em memória. O limite do cache de imagens não é um teto para o processo.
