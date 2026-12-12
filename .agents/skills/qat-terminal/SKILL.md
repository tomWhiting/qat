---
name: qat-terminal
description: Diagnose or test qat pager interactions, PTY ownership, live input, screen rendering and terminal restoration through the executable.
---

# Exercise the foreground reader

Use the [session contract](../../../docs/session.md) for eligibility and
ownership. Reproduce with the smallest public key trace. Check the actual
path entered, including redirected output, fit or forced paging as relevant.

- Use `tests/pager.py` and its `pager.suite` helper. The child owns a private
  foreground PTY. Send keys to its master and pipe document bytes separately.
  Wait for observed frame or process transitions. Read the reconstructed
  screen when unchanged rows may survive a repaint.
- Check the selected source byte or field, exact visible rows and style,
  diagnostics, exit, terminal settings and child cleanup independently.
  Exercise a broken case that the oracle must reject. A timeout detects a
  hang. It cannot establish readiness.
- Register a new suite in both [the test runner](../../../tests/pager.rs)
  and [the release recipe](../../../justfile). Run `just release-pty` for
  ordinary controlling-device coverage. If only duplicated stdout works,
  identify the untested device path. Cross-linking leaves native PTY
  behaviour open.
