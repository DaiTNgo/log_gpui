## Agent skills

### Issue tracker

Issues and PRDs are tracked as local markdown files in `.scratch/`. See `docs/agents/issue-tracker.md`.

### Triage labels

Standard canonical triage labels (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context layout using root `CONTEXT.md` and `docs/adr/`. See `docs/agents/domain.md`.

## Build

Never run `cargo build` (nor `cargo check`/`cargo run` just to see if it compiles): it can block the machine and take very long. To check a change, run only the tests related to it (`cargo test --test <name>`), which compile what they need.
