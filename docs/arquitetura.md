# Arquitetura ovsb-L

Creditos: bugsappetit.

## Decisao central

Escrito uma vez nao significa runtime igual em tudo. Significa fonte e
semantica estaveis, com lowering por perfil:

- `host`/`desktop`: entrypoint gerado `main` chamando `main`, builtins completos.
- `os`: entrypoint gerado `kmain` chamando `main`.
- `mcu`: entrypoint gerado `reset_handler`, simbolos pesados bloqueados,
  fonte limitada a 262144 bytes nesta rodada.
- `frame`: entrypoint gerado `frame_loop`, sem `read_char`.

Pipeline: lexer -> parser -> checker com warnings de bits -> IR textual
(`ir`) -> VM deterministica para teste rapido ou lowering C AOT.
Cache incremental agressivo ainda nao existe; build atual e rapido o
bastante nos exemplos medidos em `logs/bench.json`, sem inventar numero.

## Linguagem

Superficie estilo Python, em ingles: indentacao, `def`, blocos com `:`,
`=` atribuicao, `==`/`!=`, `and/or/not`, `True/False`, comentario `#`.
Particularidades ovsb: categorias `int`, `fix` Q16.16, `bool`, `void`, `str`,
`vec[N, T]`; `reserve`/`static` globais; `register`/`mmio` registrador
mapeado em memoria; `repeat`/`bounded N:` loop limitado; aritmetica
saturante `+|` `-|` `*|`; `only`/`gate <perfil>:` bloco de compilacao;
`manual:`/`asm` camada manual.

```ovsb
def fib(n: int) -> int:
    if n < 2:
        return n
    return fib(n - 1) + fib(n - 2)

def main():
    x: int = fib(15)
    x = x + 1
    print(x)
```

Builtins: `print` (despacha pela categoria), `print_char`, `read_char`, `ticks`,
`mem_peek`, `mem_poke`, `fb_clear`, `fb_set`, `fb_w`, `fb_h`, `exit`,
`fix_from_int`, `int_from_fix`.
Strings sao literais para `print`; nao ha heap nem GC nesta rodada.
Isso e deliberado: MCU de poucos KB nao sustenta GC generacional nem
runtime dinamico; quem precisa de texto dinamico usa `vec[N, int]`.

Nomes da juncao: IndentFlow (Python), TypedCore (Rust/C), FixPoint e
SatMath (DSP), BoundedLoop (safety), RegMap (bare-metal), ProfileGate
(build), ManualLayer (asm), StaticReserve (C). Tabela no README.

## Warnings e camada manual

Camada assistida: shift literal >= 32, literal fora de int e `mem_peek`
desalinhado geram warning e o programa segue com semantica definida
(mascara de shift, truncamento).
Camada manual: bloco `manual:` silencia warnings de bits; `asm "..."`
so aceita mnemonicos validados (`nop`, `ret`, `cli`, `sti`, `hlt`) e
qualquer outro falha na validacao imediata. Dentro de `manual`, o autor
assume risco de bug interno/UB no alvo real; na VM e no host, `asm`
validado e no-op documentado.

## Memoria e ABI

Sem heap. Globais e vec estaticos; pilha de chamadas da VM/host.
`fix` e int Q16.16: soma/subtracao diretas, produto com
deslocamento de 16 bits via 64 bits intermediarios, divisao com
escala de 16 bits. Memoria simulada de 65536 bytes para `mem_peek/mem_poke`
na validacao; no alvo real, o adaptador de plataforma decide o mapa.
Framebuffer software 160x120, pixel `int`, sem driver de GPU.

## Trade-offs registrados

- Java-style everywhere colide com MCU: resolvido com perfis e bloqueio
  de simbolos em tempo de build, nao com runtime universal.
- `main` unico colide com kernel/jogo: resolvido mapeando entrypoint
  por perfil no lowering.
- Precisao `python.math`: rebaixamento explicito Q16.16/LUT com erro
  de quantizacao; simbolos sem lowering seguro sao bloqueados e
  relatados, nunca emulados em silencio.
- Fallback: se lowering C nao serve ao alvo, a VM e o caminho de teste;
  se simbolo nao cabe no perfil, erro de compilacao, nao stub vazio.
