# Linux compatibility layer (fd table real, rest staging)

Credits: bugsappetit.

Goal: an OVSB-shaped system should feel familiar to Linux users and,
later, host Linux-style programs. Stage 2 is done: a real fd table
over ramfs in ovsb-L, proven in the VM, the C host build and QEMU
bare-metal. The rest is still the *interface surface* in staging.
It is not a Linux kernel, it does not run ELF binaries, it has no
glibc and no X. Ramfs content lives in static vectors: nothing
persists across reboot and no file can be created beyond the fixed
paths below.

## Implemented surface, proven in shell tests

| Area | Commands | Behaviour |
|---|---|---|
| Identity | `uname`, `uname -a`, `whoami`, `id`, `env` | staging values, labelled |
| Processes | `ps`, `sched` | simulated task table, cooperative model |
| Filesystem | `pwd`, `cd`, `ls`, `cat`, `mount`, `df` | ramfs files real (below); listings + `/proc` + `/dev` faces staging |
| Proc face | `cd proc`, `ls`, `cat /proc/cpuinfo` | model CPU/memory text |
| Dev face | `cd dev`, `ls` | `null zero tty fb0`, no drivers behind them |
| Kernel log face | `dmesg` | staging boot log lines |
| Network face | `ip` | `lo` model up, `eth0` down, no driver |
| Memory face | `free`, `mem`, `peek <a>` | simulated 65536-byte window |
| Time face | `ticks`, `uptime` | monotonic counter |

## Fd table over ramfs (stage 2, real)

Files: `/readme.txt` (also `readme.txt`, `/home/readme.txt`,
read-only), `/proc/cpuinfo` (read-only model text) and `/tmp/nota`
(also `nota`, writable, 128 bytes, created empty at boot, truncated
by opening with `w`). Eight concurrent fds, numbered 3-10 (0/1/2 are
the staging std streams). Each fd keeps its own offset and flags
(`r` read-only, `w` write-only + truncate, `rw` read/write).
There is no `lseek` yet: after writing through an `rw` fd the offset
sits at the end, so a read returns 0 EOF until reopened, exactly as
the offset semantics say.

Shell: `open <path> [r|w|rw]`, `read <fd> [n]`, `write <fd> <text>`,
`close <fd>`, `fds`. `cat` reads the same ramfs bytes; `cd tmp` +
`ls` shows the real `nota` size; `df` reports the real nota size.

Errno is honest, Linux numbers, never fake success: `-2 ENOENT`
unknown path, `-9 EBADF` invalid/closed fd or wrong direction,
`-13 EACCES` writing a read-only file, `-21 EISDIR` opening `/tmp`,
`-22 EINVAL` bad flags or missing syscall arguments, `-24 EMFILE`
ninth concurrent fd, `-28 ENOSPC` nota full.

## Syscalls

`syscalls` lists the x86_64 numbers; `syscall <n> [args]` runs:

| Number | Name | Behaviour |
|---|---|---|
| 0 | read | real: `syscall 0 <fd> [n]` reads ramfs via the fd table |
| 1 | write | real: `syscall 1 <fd> <text>` writes ramfs (fd 1/2 print, staging std) |
| 2 | open | real: `syscall 2 <path> [r|w|rw]` returns the new fd |
| 3 | close | real: `syscall 3 <fd>` |
| 39 | getpid | `1` (staging) |
| 60 | exit | message, shell stays (use `exit` command) |
| 63 | uname | `0`, Ovsb OSL 0.3 (staging) |
| other | — | `-38 ENOSYS`, explicitly not implemented |

ENOSYS honesty is the contract: unknown or unimplemented calls fail
loudly with the Linux errno, never fake success.

## Stages to real compatibility

1. Done: shell surface + proc/dev faces + syscall numbering model.
2. Done: fd table in ovsb-L (`open/read/write/close` over ramfs,
   per-fd offsets, errno returns), proven VM + C host + QEMU.
   Still fixed paths only; general path resolution and `lseek`
   are the open remainder of this stage.
3. Next: process model with real entry points per task, still
   cooperative, then timer-driven preemption in the QEMU runtime.
4. Later: ELF loader for static binaries behind the syscall gate,
   only after stage 2/3 proof; dynamic linking and glibc are out of
   scope until a real kernel port exists.
5. Deferred: plugging any of this into the Ovsb-Os core, only via
   `integration/ovsb-os/README.md` after approval.

## Proof

```sh
printf 'open /tmp/nota w\nwrite 3 hello-fd\nclose 3\nopen /tmp/nota r\nread 3 20\nread 3 5\nopen /nope r\nsyscall 999\nexit\n' | \
  python3 ovsb_l.py run examples/ovsb_osl.ovsb --profile os --stdin
python3 -m unittest discover -s tests -v   # fd tests included
python3 tools/qemu_os.py                   # same cycle typed in QEMU
```
