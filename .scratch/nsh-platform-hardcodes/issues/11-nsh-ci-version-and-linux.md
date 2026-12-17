# 11: nsh CI checks the wrong nsh version and has no Linux job

Status: ready-for-human (workflow written; waits for its first run on GitHub)

**Problem:** `.github/workflows/nsh.yml` is how Windows and Linux would be shown to work, and today it
cannot:

- `NSH_VERSION: v0.9.0`, but `crates/log_nsh/Cargo.toml` pins every `nsh-*` crate to `=0.10.0`. The
  "Check nsh version" step would fail, or install a CLI that does not match the crates.
- Both jobs are `continue-on-error: true`, and the Windows job has never run, so a broken Windows build
  never turns anything red.
- There is no Linux job for log_nsh at all (`ci.yml` covers log_core only, and marks Linux
  experimental).

Decision (2026-12-18): keep each OS's own conventions, and have the three behave the same otherwise;
that needs CI on all three.

**What to build:**
- `NSH_VERSION` to `v0.10.0`, and a note (or a check step) that it must equal the `nsh-*` pins.
- An `nsh-linux` job (`ubuntu-latest`, the system libraries `ci.yml` already installs), best-effort at first.
- After the first green run of each job, remove its `continue-on-error`.

Needs a human: running on GitHub's runners and reading the first results.

- [x] `NSH_VERSION` equals the `nsh-*` pin in `crates/log_nsh/Cargo.toml`
- [x] nsh jobs exist for macOS, Windows and Linux
- [ ] macOS and Windows jobs green once, then `continue-on-error` removed

## Comments

2026-12-18 — workflow changed, not run on GitHub yet. `NSH_VERSION: v0.10.0`; new `nsh-pin` job (hard fail) compares it with every `nsh-*` pin in `crates/log_nsh/Cargo.toml` (logic tried locally: 0.10.0 passes, 0.9.0 fails); new `nsh-linux` job, best effort, with GTK 4 + Pango + the ci.yml libraries (a guess until the first run). Left for a human: push, read the first runs of macOS, Windows and Linux, add missing Linux packages, then remove `continue-on-error` from each job that is green.
