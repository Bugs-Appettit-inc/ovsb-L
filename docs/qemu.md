# QEMU bare-metal proof

Credits: bugsappetit.

`tools/qemu_os.py` regenerates C from `examples/ovsb_osl.ovsb` with
the `os` profile, swaps the host runtime for `qemu/runtime.c`
(VGA text at `0xB8000`, PS/2 keyboard polling, COM1 serial mirror,
scroll, simulated memory window seeded with a marker string), links
with `qemu/boot.S` + `qemu/linker.ld` as a Multiboot i386 kernel and
boots it in QEMU (`pc`, `qemu32`, 64 MB).

It types real commands through the QEMU monitor `sendkey`, captures
`screendump` screenshots per command and keeps the serial log.
Outputs land in `~/workspace/your_files/ovsb-l-qemu/`:
`qemu-osl-*.png`, `qemu-osl-serial.log`, `qemu-osl-meta.json`
(kernel bytes + sha256 + serial text) and `ovsb-osl.elf`.

The ball benchmark video is host-rendered from the 600 real states
emitted by the ovsb-L binary; it is not a QEMU framebuffer capture.
That distinction is kept in every report.

Limits: QEMU only. Real hardware, UEFI and physical MCU are not
proven. Ticks in the bare-metal runtime are a call counter, not a
hardware timer interrupt yet.
