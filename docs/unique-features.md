# Unique features

Credits: bugsappetit.

Fusion names, so learners can talk about each idea precisely:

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

Each one is implemented and tested, not just named: saturating math
clamps at `2147483647`, `register` writes and reads back in VM and C,
`only os` appears only in the `os` profile, aliases
`bounded`/`mmio`/`gate`/`static` behave the same, and the OSL shell
uses `repeat`, `register`, `only` and saturating parse arithmetic in
QEMU. See `tests/test_ovsb_l.py`.
