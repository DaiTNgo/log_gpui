# 03: SSH: ready-made Log Commands (journalctl, docker, kubectl, tail)

**Status:** needs-triage

## What happens

- The research (`docs/research/connection-type-coverage-vs-log-nsh.md` §3.1, `log-access-paths-by-connection-type.md`) finds that `journalctl -f`, `docker logs -f`, `kubectl logs -f` and `tail -F` are the most common ways to read logs over SSH. They already work in log_nsh, but only as a Remote Command typed by hand. ADR-0027 names `kubectl logs -f` as a typical Remote Command.
- The note calls this the cheapest gain: it needs no new protocol code.

## What to build

- Where an SSH Device's Default Logs (or the Remote Command entry) takes a command, offer templates that fill in the text:
  - `journalctl -f -n 1000 -u {unit}`
  - `docker logs -f --tail 1000 {container}`
  - `kubectl logs -f --tail=1000 {pod}`
  - `tail -F {path}`
- Placeholders use the existing Device Variables syntax. A template is text only: nothing runs until the user starts it (ADR-0027).

## Open questions (triage)

- Should templates live in the Default Logs editor, in the Remote Command entry, or in both?
- Should `journalctl -o json` get a built-in Log Format at the same time, or as its own ticket?
