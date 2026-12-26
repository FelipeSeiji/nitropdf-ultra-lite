# NitroPDF Ultra Lite 1.4.0 · Validação local

A versão reúne as mudanças propostas para as etapas de 1.1.1 a 1.4.0. A base foi o pacote Linux x86-64 da versão 1.1.0. O SHA-256 do executável original conferiu com o manifesto fornecido. O projeto foi compilado com Rust 1.92, Cargo em modo offline, GCC e o Cargo.lock incluído. O ambiente usou a alternativa de compilação com cabeçalhos locais por falta de metadados completos do pkg-config.

## Medições

Medianas de nove execuções de cada binário, em três blocos alternados de três execuções por versão. Xvfb em 1200 × 900, profundidade 24, janela inicial de 1000 × 800, histórico desligado e cache padrão. O PDF sintético tem duas páginas de 600 × 1200 pontos. A primeira contém um JPEG RGB de 1200 × 1800 pixels em degradê. A segunda tem texto em Helvetica.

| Medida | 1.1.0 | 1.4.0 |
|---|---:|---:|
| Abertura até o título indicar a primeira página | 45,5 ms | 46,3 ms |
| Tempo total do roteiro | 321,0 ms | 321,6 ms |
| CPU do processo, usuário e sistema | 385,9 ms | 85,6 ms |
| Pico de memória residente | 16.940 KiB | 17.208 KiB |
| Executável | 2.290.688 bytes | 2.423.648 bytes |

O roteiro inicia o leitor, aguarda o título da primeira página, envia oito teclas para baixo com intervalos programados de 32 ms, envia End, aguarda a segunda página e sai. Tempo de parede medido com relógio monotônico, CPU e pico de RSS via wait4. A CPU soma o trabalho de todas as threads e pode exceder o tempo de parede. O roteiro com pausas fixas mede custo de processamento durante a rolagem, sem determinar a taxa máxima de quadros.

Neste exemplo o consumo de CPU caiu 77,8%. A abertura e o tempo total ficaram próximos, com aumento de 268 KiB no pico de memória. Os resultados dependem do PDF, do tamanho das imagens e do sistema. Uma imagem acima do limite de cache pode precisar de nova decodificação.

## Verificações

- Na validação local, passaram quatro testes da base e quatro novos testes de regressão. O repositório mantém os quatro novos testes. Incluem regressões de gravação interrompida, descarte LRU, pesquisa, seleção, rotação, links e retorno após erro.
- Em X11 isolado, conferi destaques em duas alturas, rotação, inversão, transição entre páginas, marcador, link, cancelamento com Esc e restauração de posição. Outro cliente X11 recebeu o trecho selecionado e o texto completo da página.
- Simulei as respostas do KDialog. Após preencher um campo, a página seguinte falhou de propósito. Salvei no menu de recuperação, voltei à página anterior e verifiquei o valor na cópia. Ao reabri-la e limpar o campo, a revisão nova continha o valor vazio. O conteúdo anterior permanece nos bytes da revisão antiga.
- Um receptor X11 confirmou o pedido de tela cheia. Um substituto local do comando lp recebeu uma cópia byte a byte do PDF após confirmação. Não houve impressão física. A exibição de tela cheia pelo gerenciador de janelas e os diálogos reais do KDE ainda precisam de validação em uma sessão gráfica normal.
- Consulte README.md para atalhos, limites do índice e cache, privacidade e formatos experimentais.
