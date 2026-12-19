# Toolchain

Credits: bugsappetit.

Written in Rust, zero external crates: `src/lib.rs` (lexer, parser,
checker with bit warnings, textual IR, deterministic VM, C AOT
lowering per profile, adapter generator) plus `src/main.rs` (CLI).
Build once with `cargo build --release`; the binary is
`target/release/ovsb-l`. For AOT proof, gcc is also used.

## CLI

```sh
cargo build --release
./target/release/ovsb-l check  examples/hello.ovsb [--profile host]
./target/release/ovsb-l run    examples/hello.ovsb [--profile os] [--stdin|--stdin-file f]
./target/release/ovsb-l ir     examples/hello.ovsb
./target/release/ovsb-l emit-c examples/ball.ovsb --profile frame --out build/ball.c
./target/release/ovsb-l adapter --out build/math_adapter.ovsb \
                          --report build/math_adapter_report.json
```

`run` only reads stdin when `--stdin` or `--stdin-file` is given, so
pipelines never block waiting for input nobody asked for.

## Profiles

| Profile | Entry symbol | Blocked | Source limit |
|---|---|---|---|
| `host` | `main` | none | 10 MB |
| `desktop` | `main` | none | 10 MB |
| `os` | `kmain` | none | 2 MB |
| `frame` | `frame_loop` | `read_char` | 2 MB |
| `mcu` | `reset_handler` | text `print`, `fb_set`, `fb_clear` | 256 KB |

"Written once, runs everywhere" means stable source and semantics
with per-profile lowering and symbol blocking, not one universal
runtime. A symbol that does not fit the profile is a compile error.

## Pipeline

lexer (INDENT/DEDENT) -> parser -> checker (types, arity, profile
gates, bit warnings) -> textual IR -> deterministic VM for fast
tests, or C lowering for AOT. Incremental cache does not exist yet;
measured compile times are in `logs/bench.json`.

## Makefile

```sh
make all    # adapter + hello + os + ball + tests + bench
make test   # cargo test suite (16 tests)
make bench  # measured metrics into logs/bench.json
```
