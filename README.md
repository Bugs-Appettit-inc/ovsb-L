# ovsb-L

Small language, standalone toolchain, validation artifacts.
Credits: bugsappetit.

Python-like surface in English (indentation, `def`, `:` blocks, `=`/`==`),
with ovsb particulars: typed `fix` Q16.16, `reserve`/`static` globals,
`register`/`mmio` memory-mapped registers, `repeat`/`bounded` bounded loops,
saturating `+|` `-|` `*|`, `only`/`gate <profile>:` compile-time blocks,
and `manual:`/`asm` layers.

```ovsb
def main():
    print("Hello, ovsb-L!\n")
```

## Fusion names

| Name | From | In ovsb-L |
|---|---|---|
| IndentFlow | Python | indentation blocks, `def/if/elif/else/while/for in range` |
| TypedCore | Rust/C | `x: int`, `-> fix`, checked types, no heap/GC |
| FixPoint | DSP/MCU | native `fix` Q16.16 arithmetic |
| SatMath | DSP | saturating `+|` `-|` `*|` (clamp, never wrap) |
| BoundedLoop | safety-critical | `repeat N:` / `bounded N:`, count fixed once |
| RegMap | bare-metal C | `register vga: int @ 0xB8000` / `mmio ...` |
| ProfileGate | build systems | `only os:` / `gate not mcu:` pruned at compile time |
| ManualLayer | asm | `manual:` silences bit warnings, `asm "..."` validated |
| StaticReserve | C | `reserve` / `static` globals, fixed `vec[N, T]` |

## Run

```sh
cargo build --release   # compiler is Rust, zero external crates
./target/release/ovsb-l check examples/hello.ovsb
./target/release/ovsb-l run examples/hello.ovsb
printf 'help\ninfo\nsum 40 2\nexit\n' | ./target/release/ovsb-l run examples/ovsb_osl.ovsb --profile os --stdin
./target/release/ovsb-l run examples/ball.ovsb --profile frame
./target/release/ovsb-l adapter --out build/math_adapter.ovsb --report build/math_adapter_report.json
cargo test --release
python3 tools/bench.py
python3 tools/qemu_os.py
make all
```

AOT lowering to C per profile:

```sh
./target/release/ovsb-l emit-c examples/ball.ovsb --profile frame --out build/ball.c
gcc -O2 -std=c11 -o build/ball build/ball.c && ./build/ball
```

## Ovsb OSL

`examples/ovsb_osl.ovsb` is the OVSB staging/validation terminal written in
ovsb-L: boot banner, `ovsb>` prompt, `help/info/uname/ps/sched/pwd/cd/ls/cat/mount/df/dmesg/syscalls/syscall/open/read/write/close/fds/echo/sum/fb/gui/vga/ip/ver/exit` (fd table real over ramfs; see docs/linux-compat.md).
It is not a copy of the OVSB kernel (no X, no fvwm, no drivers yet); it proves
boot, I/O and memory inspection in QEMU bare-metal via `tools/qemu_os.py`.

## Honest state

Proven: Rust compiler (lexer/parser/checker), deterministic VM, C lowering compiled with gcc
on host, interactive terminal via stdin, ball 3600 frames with repeated hash,
math adapter Q16.16/LUT, unique features (repeat/register/only/saturating)
in VM + C + QEMU OSL. Old syntaxes are rejected.
Not proven: real hardware, physical MCU, GPU. The `mcu` profile blocks
symbols and limits source; that is a build contract, not a board proof.

Docs in `docs/` — start at `docs/README.md` (tutorial, language
reference, unique features, toolchain, Ovsb OSL port stages,
Linux-compat staging model, QEMU proof, testing). This is the
separate ovsb-L repository, not the Ovsb-Os repository. Future
integration in `integration/ovsb-os/`, without touching the
Ovsb-Os core in this round.

## License

GPLv3. See `LICENSE`.
