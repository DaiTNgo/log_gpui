# 11: A check that keeps literals out

**What to build:** A test (or a script CI runs) that fails when a UI file of `log_nsh` has a literal length, text size, weight, radius or hex color outside `kit.rs`, so the tokens stay applied after 05 to 10.

**Blocked by:** none (starts as a ratchet)

**Status:** claimed

- [ ] The check counts, per file, `px(<number>)` other than 0 and 1, `FontWeight(<number>)` and `0xRRGGBB` outside tests
- [ ] It starts with today's counts as the ceiling per file (a ratchet): a file may go down, never up; a file at 0 stays at 0
- [ ] A line can opt out with a short marker and a reason
- [ ] It runs in `nsh test` and in `.github/workflows/nsh.yml`
