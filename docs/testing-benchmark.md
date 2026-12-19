# Testing and benchmark

Credits: bugsappetit.

```sh
python3 -m unittest discover -s tests -v
make all
python3 tools/bench.py
python3 tools/bench_visual.py
python3 tools/qemu_os.py
```

Coverage: hello/fib/fix, Python-like surface, unique features and
aliases, bit warnings, `manual:`/`asm` validation, error cases,
old syntaxes rejected, MCU symbol blocking, math adapter values,
OSL shell commands including the Linux-compat surface, ball
determinism over 3 runs with non-empty framebuffer, and C lowering
of hello/ball/OSL compiled with gcc and executed.

Metrics are measured, never invented: `logs/bench.json` records host,
Python version, median compile/run times, C binary sizes and the
ball framebuffer hash. Numbers vary by machine; the log file is the
source, summaries in docs are snapshots.
