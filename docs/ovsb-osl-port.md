# Ovsb OSL port — OVSB staging in ovsb-L

Credits: bugsappetit.

`examples/ovsb_osl.ovsb` is the OVSB staging/validation system
written in ovsb-L, in this separate ovsb-L repository. It is not a
copy of the OVSB kernel and it does not modify the Ovsb-Os core.
Integration into Ovsb-Os stays deferred behind
`integration/ovsb-os/README.md` until approved.

## Stages

| Stage | What | State |
|---|---|---|
| 0 | Language + toolchain standalone | proven, tests green |
| 1 | Boot banner, prompt, shell commands | proven VM + C + QEMU |
| 2 | Memory window, ticks, VGA register | proven VM + QEMU |
| 3 | Task table + cooperative sched model | staging model, labelled simulated |
| 4 | Static ramfs listing, `pwd/cd/ls/cat` | staging model |
| 5 | Linux-compat surface (see linux-compat.md) | staging model, ENOSYS honest |
| 6 | Software framebuffer + gui window drawing | proven drawing, no X/compositor |
| 7 | QEMU bare-metal: VGA text, PS/2 keyboard, serial | proven, screenshots + serial log |
| 8 | Real OVSB kernel, drivers, X/fvwm, network | not ported, not claimed |
| 9 | Plug into Ovsb-Os core | deferred, contract only |

## Commands

```text
help info uname whoami id env ticks uptime mem free peek <a>
ps sched pwd cd <dir> ls cat <file> mount df dmesg syscalls syscall <n>
echo <text> sum <a> <b> fb gui vga ip clear ver exit halt
```

Unknown commands return to the prompt. EOF ends the shell cleanly.
Backspace edits the line. The line buffer is a fixed
`vec[64, int]`; there is no heap anywhere in the shell.

## What is real and what is a model

Real: the shell itself, parsing, arithmetic, ticks counter, memory
window reads, VGA text output and PS/2 keyboard polling in the QEMU
runtime, serial mirror, framebuffer array drawing.
Model, labelled in its own output: task table states, scheduler
( cooperative round-robin demo, no preemption), ramfs contents,
`/proc` and `/dev` listings, mount/df numbers, network interfaces,
Linux syscall returns. Nothing simulated is presented as a driver.

## Proof

```sh
printf 'help\nuname -a\nps\nsched\ncd proc\nls\ncat /proc/cpuinfo\nsyscall 39\nexit\n' | \
  python3 ovsb_l.py run examples/ovsb_osl.ovsb --profile os --stdin
python3 tools/qemu_os.py   # boot + typed commands + screenshots + serial
python3 -m unittest discover -s tests -v
```
