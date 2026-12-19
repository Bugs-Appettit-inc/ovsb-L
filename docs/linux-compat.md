# Linux compatibility layer (staging model)

Credits: bugsappetit.

Goal: an OVSB-shaped system should feel familiar to Linux users and,
later, host Linux-style programs. This stage implements the
*interface surface* in ovsb-L staging and documents exactly where
real compatibility stops. It is not a Linux kernel, it does not run
ELF binaries and it has no glibc.

## Implemented surface, proven in shell tests

| Area | Commands | Behaviour |
|---|---|---|
| Identity | `uname`, `uname -a`, `whoami`, `id`, `env` | staging values, labelled |
| Processes | `ps`, `sched` | simulated task table, cooperative model |
| Filesystem face | `pwd`, `cd`, `ls`, `cat`, `mount`, `df` | static ramfs + `/proc` + `/dev` listings |
| Proc face | `cd proc`, `ls`, `cat /proc/cpuinfo` | model CPU/memory text |
| Dev face | `cd dev`, `ls` | `null zero tty fb0`, no drivers behind them |
| Kernel log face | `dmesg` | staging boot log lines |
| Network face | `ip` | `lo` model up, `eth0` down, no driver |
| Memory face | `free`, `mem`, `peek <a>` | simulated 65536-byte window |
| Time face | `ticks`, `uptime` | monotonic counter |

## Syscall model

`syscalls` lists the modelled x86_64 numbers; `syscall <n>` executes
the staging model:

| Number | Name | Staging return |
|---|---|---|
| 0 | read | `0` EOF model |
| 1 | write | `1` fd model |
| 2 | open | listed, returns ENOSYS when called |
| 3 | close | listed, returns ENOSYS when called |
| 39 | getpid | `1` |
| 60 | exit | message, shell stays (use `exit` command) |
| 63 | uname | `0`, Ovsb OSL 0.3 |
| other | — | `-38 ENOSYS`, explicitly not implemented |

ENOSYS honesty is the contract: unknown or unimplemented calls fail
loudly with the Linux errno, never fake success.

## Stages to real compatibility

1. Done: shell surface + proc/dev faces + syscall numbering model.
2. Next: fd table in ovsb-L (`open/read/write/close` over ramfs),
   errno returns, path resolution beyond the fixed directories.
3. Next: process model with real entry points per task, still
   cooperative, then timer-driven preemption in the QEMU runtime.
4. Later: ELF loader for static binaries behind the syscall gate,
   only after stage 2/3 proof; dynamic linking and glibc are out of
   scope until a real kernel port exists.
5. Deferred: plugging any of this into the Ovsb-Os core, only via
   `integration/ovsb-os/README.md` after approval.

## Proof

```sh
printf 'uname -a\nid\nenv\nmount\ndf\ndmesg\nsyscalls\nsyscall 39\nsyscall 999\nexit\n' | \
  python3 ovsb_l.py run examples/ovsb_osl.ovsb --profile os --stdin
```
