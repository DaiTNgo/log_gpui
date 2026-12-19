# 05: SSH: port forwarding (tunnels)

**Status:** needs-triage

## What happens

- `docs/research/remote-session-connection-types.md`: almost every SSH-centred tool (MobaXterm, PuTTY, SecureCRT, Xshell, Termius, Tabby, WindTerm) has local, remote and dynamic port forwarding. log_nsh has none (`connection-type-coverage-vs-log-nsh.md` §1).
- ADR-0033 names one use specific to log_nsh: an SSH tunnel to a remote adb server, so an ADB Device can use a phone plugged into another machine.
- A browser's debugging port on a remote machine (Browser Device) is a second use of the same kind. [Inference]

## Decide first

- Is it a general tunnel list on the SSH form (like other tools), or only the tunnels log_nsh needs, made by the ADB or Browser Device that uses them ("reach adb through SSH Device X")? The second fits a log reader better and keeps the SSH form small.
- The app would then listen on a local port: lifecycle (when it opens and closes), port clashes, and whether only localhost is allowed.
- Write an ADR before building.

## What to build (once decided)

- To be written after the decision.
