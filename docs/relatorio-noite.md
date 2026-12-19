# Relatorio da rodada noturna ovsb-L

Creditos: bugsappetit.

## Passou, com prova

- Toolchain standalone `ovsb_l.py`: lexer, parser, checker com warnings
  de bits, IR textual, VM deterministica, lowering C AOT por perfil,
  gerador de adaptadores.
- Adaptador `python.math`: `sin`/`cos`/`sqrt` em Q16.16/LUT
  (65 entradas, 260 bytes); 10 simbolos bloqueados com motivo em
  `build/math_adapter_report.json`.
- OS staging em ovsb-L: boot, prompt, `help/ticks/mem/echo/ver/exit`,
  comando desconhecido devolve prompt, EOF encerra.
- Bola: 3600 frames, dt fixo 0.0167, gravidade 220, restituicao 0.82,
  atrito, colisao nas paredes, repouso no chao, raster software
  160x120, frame final em `build/ball_frame3599.ppm`.
- Suite: 9 testes, todos verdes (suite Python da rodada).
- Lowering C dos tres exemplos compilado com gcc e executado no host.

## Metricas reais

Fonte: `logs/bench.json` (3 medicoes por item, mediana registrada,
host e Python no arquivo). Resumo da execucao registrada:

- hello: compile mediana 0.39 ms, run VM mediana 11.97 ms, binario C 16128 B.
- os_terminal: compile mediana 2.5 ms, run VM mediana 0.67 ms, binario C 16368 B.
- ball: compile mediana 2.89 ms, run VM mediana 106.99 ms, binario C 16160 B.
- ball framebuffer sha256:
  `2c67c8859373915974edc2d2c78a7d31474f00273886162bd117ae18de486d53`.
- ball saida final registrada: x=133.6787 y=112.0000 bounces=15.

Numeros variam por maquina; o arquivo de log e a fonte, nao este resumo.

## Falhas encontradas e corrigidas na rodada

- VM copiava o ambiente por bloco e atribuicao a variavel externa se
  perdia: terminal e bola travavam. Corrigido com ambiente unico por
  chamada; regressao coberta pelos testes de terminal e bola.
- Bola em repouso contava milhares de quiques de contato. Corrigido
  com estado de repouso no chao; quiques reais registrados: 15.
- CLI lia stdin mesmo sem pedido e travava em pipe aberto. Corrigido:
  leitura so com `--stdin` ou `--stdin-file`.

## Limites honestos

- Sem prova em hardware real, MCU fisico ou QEMU bare-metal.
- Bytecode binario ainda nao existe: VM roda AST verificada, IR e
  textual, AOT e via C.
- Sem heap, GC, strings dinamicas, threads ou excecoes na v0.
- `maquina` validada e no-op na VM/host; no alvo real exige revisao.
- Cache incremental agressivo nao implementado.

## Proximos passos

1. Bytecode binario + VM de pilha com mesmo hash de saida.
2. Shim de plataforma real e roteiro terminal/bola no alvo.
3. Cache de build e mais simbolos de adaptador com erro medido.
4. Integracao com Ovsb-Os somente pelo contrato em
   `integration/ovsb-os/`, apos aceite.

## Sintaxe redesenhada

A superficie deixou de imitar Rust: `rotina principal`, blocos com
`fim`, sem chaves/ponto-e-virgula, `var`/`reserva`, `se/entao/senao`,
`enquanto/repita`, `devolve`, atribuicao `<-`, igualdade `=` e
builtins em portugues. Exemplos, adaptador gerado e testes migrados;
a sintaxe antiga e rejeitada por teste.

## Atualizacao OSL + compatibilidade Linux (staging)

- Sintaxe final: ingles estilo Python (indentacao, `def`), nao a
  minuta em portugues descrita acima; sintaxes antigas rejeitadas.
- Ovsb OSL 0.3: shell com `uname/ps/sched/pwd/cd/ls/cat/mount/df/
  dmesg/syscalls/syscall/gui/ip`, modelos rotulados staging.
- QEMU bare-metal provado com screenshots e log serial
  (`tools/qemu_os.py`); hardware real segue nao provado.
- Detalhes: `docs/ovsb-osl-port.md`, `docs/linux-compat.md`,
  `docs/qemu.md`. Repo separado ovsb-L, nucleo Ovsb-Os intocado.

## Atualizacao etapa 2: tabela de fds real sobre ramfs

- `open/read/write/close` reais em ovsb-L (`examples/ovsb_osl.ovsb`):
  `/readme.txt` e `/proc/cpuinfo` somente leitura, `/tmp/nota`
  gravavel (128 bytes, truncada ao abrir com `w`), 8 fds (3-10),
  offset e flags por fd, errno Linux honesto (ENOENT/EBADF/EACCES/
  EISDIR/EINVAL/EMFILE/ENOSPC). Comandos `open/read/write/close/fds`;
  `cat`, `cd tmp`/`ls` e `df` leem o mesmo ramfs.
- Syscalls 0/1/2/3 ligadas a tabela (`syscall 2 <path> [r|w|rw]`,
  `syscall 1 <fd> <texto>`, `syscall 0 <fd> [n]`, `syscall 3 <fd>`);
  resto segue `-38 ENOSYS`, getpid/uname/exit seguem staging.
- Prova: 2 testes novos (ciclo escrever/fechar/reabrir/ler exato,
  offsets parciais, EOF, errno, EMFILE) — suite 16/16; `make all`
  verde com o ciclo no binario C host; QEMU bare-metal com os
  comandos digitados, screenshots e log serial atualizados em
  `~/workspace/your_files/ovsb-l-qemu/` (print do `read` conferido).
- Limites: caminhos fixos, sem `lseek`, sem criar arquivo novo, sem
  persistencia entre boots, sem kernel Linux/ELF/X real. Proximo:
  resolucao de caminho geral + `lseek`, depois modelo de processos.

Nota posterior: o compilador foi portado para Rust (`src/lib.rs` +
`src/main.rs`, zero crates externas, `cargo test --release` 16/16,
emit-C byte-identico ao da rodada). Este relatorio registra a
rodada original.
