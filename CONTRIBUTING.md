# Contributing to ovsb-L

Credits: bugsappetit.

This is the separate ovsb-L repository, not the Ovsb-Os repository.
Do not modify the Ovsb-Os core from here; integration is deferred
behind `integration/ovsb-os/README.md`.

- Learn from `docs/README.md` in order.
- Every behaviour change needs a test in `tests/test_ovsb_l.py`.
- Simulated/staging output must label itself simulated/staging.
- Unimplemented compatibility returns ENOSYS, never fake success.
- Run `make all` and, for OS changes, `python3 tools/qemu_os.py`
  before claiming proof. QEMU proof is not real-hardware proof.
- License: GPLv3, see `LICENSE`.
