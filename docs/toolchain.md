# Toolchain

Credits: bugsappetit.

Standalone, one file: `ovsb_l.py` (lexer, parser, checker with bit
warnings, textual IR, deterministic VM, C AOT lowering per profile,
adapter generator). No dependencies beyond Python 3 and, for AOT
proof, gcc.

## CLI

```sh
python3 ovsb_l.py check  examples/hello.ovsb [--profile host]
python3 ovsb_l.py run    examples/hello.ovsb [--profile os] [--stdin|--stdin-file f]
python3 ovsb_l.py ir     examples/hello.ovsb
python3 ovsb_l.py emit-c examples/ball.ovsb --profile frame --out build/ball.c
python3 ovsb_l.py adapter --out build/math_adapter.ovsb \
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
make test   # unittest suite
make bench  # measured metrics into logs/bench.json
```
