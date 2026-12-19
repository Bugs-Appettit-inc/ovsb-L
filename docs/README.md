# ovsb-L documentation

Credits: bugsappetit.

This repository is the separate ovsb-L repository. It is not the
Ovsb-Os repository and nothing here modifies the Ovsb-Os core.
The Ovsb OSL staging port lives here until integration is approved;
see `integration/ovsb-os/README.md` for the deferred plug-in contract.

## Learn in order

1. [Tutorial](tutorial.md) — first programs, step by step.
2. [Language reference](language-reference.md) — syntax, types, builtins.
3. [Unique features](unique-features.md) — `fix`, saturating math,
   `repeat`, `register`, `only`, `manual`.
4. [Toolchain](toolchain.md) — CLI, profiles, C lowering, adapters.
5. [Adapters](adaptadores.md) — generated shims and blocked symbols.
6. [Architecture](arquitetura.md) — pipeline, memory, ABI, trade-offs.
7. [Targets and tests](alvos-e-testes.md) — profile matrix and proof.
8. [Ovsb OSL port](ovsb-osl-port.md) — OVSB staging port, stage by stage.
9. [Linux compatibility](linux-compat.md) — POSIX-like shell surface,
   `/proc`, `/dev`, syscall model, and what is not implemented.
10. [QEMU](qemu.md) — bare-metal boot, screenshots, serial log.
11. [Testing and benchmark](testing-benchmark.md) — commands and metrics.
12. [Discussion decisions](discussao.md) — why the design converged here.
13. [Night report](relatorio-noite.md) — measured results and limits.

## Quick proof

```sh
make all
printf 'help\nuname -a\nps\nls\nsyscall 39\nexit\n' | \
  ./target/release/ovsb-l run examples/ovsb_osl.ovsb --profile os --stdin
python3 tools/qemu_os.py
```

Honest state: VM, C lowering on host and QEMU bare-metal staging are
proven. Real hardware, physical MCU, GPU, X/fvwm, real drivers, ELF
loading and glibc are not proven and are not claimed.
