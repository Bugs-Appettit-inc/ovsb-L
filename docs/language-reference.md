# Language reference

Credits: bugsappetit.

## Surface

English, Python-like: indentation blocks, `def`, `:` after block
headers, `=` assignment, `==`/`!=` comparison, `and`/`or`/`not`,
`True`/`False`, `#` comments, one statement per line. Old syntaxes
(Rust-like braces and the Portuguese keyword draft) are rejected by
tests; they are not aliases.

```ovsb
def main():
    print("Hello, ovsb-L!\n")
```

## Types

| Type | Meaning |
|---|---|
| `int` | signed 32-bit integer |
| `fix` | Q16.16 fixed point, stored in 32 bits |
| `bool` | `True` / `False` |
| `void` | no return value |
| `str` | string literal, only for `print` in v0 |
| `vec[N, T]` | fixed-size static vector |

Declarations: `x: int = 1`, `x: fix = 1.5`, inferred `x = 1`.
Function: `def name(a: int) -> int:`; no arrow means `void`.
Entry point is always `def main():`; the profile maps it to the real
entry symbol (`main`, `kmain`, `reset_handler`, `frame_loop`).

## Globals and registers

```ovsb
reserve line: vec[64, int]
reserve line_len: int = 0
register vga_text: int @ 0xB8000
```

`reserve` (alias `static`) is static storage, zero-initialised.
`register` (alias `mmio`) names a memory-mapped address; reads and
writes go to that address in C lowering and to sparse simulated
memory in the VM.

## Control flow

`if`/`elif`/`else`, `while`, `for i in range(a, b)`, `repeat N:`
(alias `bounded N:`), `break`, `continue`, `return`, `pass`.
`repeat` evaluates its count once and runs exactly that many times.

## Operators

Arithmetic `+ - * / %`, saturating `+| -| *|`, comparison
`< > <= >= == !=`, logic `and or not`, bitwise `& | ^ ~ << >>`.
Saturating operators clamp to the int32 range instead of wrapping;
they also apply to `fix`. Division by a literal zero is a compile
error; other division follows the VM/C semantics documented in
[architecture](arquitetura.md).

## Profile gates and manual layer

```ovsb
only os:
    print("os only\n")
gate not mcu:
    print("not on mcu\n")
manual:
    x = x << 40
asm "nop"
```

`only`/`gate` blocks are pruned at compile time per profile.
Assisted layer warnings cover suspicious shifts, out-of-range
literals and unaligned `mem_peek`; the program still runs with
defined semantics. `manual:` silences bit warnings and the author
takes the risk. `asm` only accepts validated mnemonics
(`nop`, `ret`, `cli`, `sti`, `hlt`); anything else fails immediately.
In VM/host, validated `asm` is a documented no-op.

## Builtins

| Builtin | Meaning |
|---|---|
| `print(x)` | dispatch by type: str, int, fix |
| `print_char(c)` | one character code |
| `read_char()` | next input byte, `-1` on EOF |
| `ticks()` | monotonic counter |
| `mem_peek(a)` / `mem_poke(a, v)` | simulated memory window |
| `fb_clear(v)` / `fb_set(x, y, v)` | software framebuffer 160x120 |
| `fb_w()` / `fb_h()` | framebuffer size |
| `exit(code)` | stop with code |
| `fix_from_int(v)` / `int_from_fix(v)` | conversions |

Profile blocking: `mcu` blocks `print` of text, `fb_set`, `fb_clear`;
`frame` blocks `read_char`. Blocked symbols are compile errors,
never silent stubs.

## Limits of v0

No heap, GC, objects, closures, generics, exceptions, threads,
dynamic strings or imports. One file, one `main`. These are design
choices for small targets, recorded in [discussion](discussao.md).
