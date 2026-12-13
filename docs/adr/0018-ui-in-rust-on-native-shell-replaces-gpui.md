# 0018. The UI Is Written in Rust on Native Shell, Replacing GPUI

## Context

The UI was built on GPUI (`gpui-pre`, `gpui-component`, `gpui-kit`), which draws everything itself. The app gets no native menus, text input, IME or accessibility from the OS, and every UI detail is built and kept by hand. About 39k of the 97k lines depend on GPUI.

Native Shell (nsh, v0.8.1) builds each view from the platform's own controls (AppKit, GTK 4, Win32) and can be written in TSX, in Rust, or both. A spike (`openspec/changes/migrate-to-native-shell/spike-results/`) measured:

- **TSX / `mixed`**: crossing JS to Rust costs little per call (0.04–0.14 µs) but building a 60-row batch with colour spans costs about 1 ms in QuickJS object creation. A TSX `<List>` grid needed about 37 ms per Page Down step (p99 46 ms). Rejected.
- **Pure Rust (`virtual_list`)**: 3,000,000 lines, headless p99 1.35 ms for Page Down and 3.5 ms for a jump. In a real window most runs stayed under 16.7 ms, with a few unexplained 20–44 ms hitches.
- The GPUI baseline exists only headless, and no like-for-like real-window comparison has been made yet.

## Decision

The whole UI moves to nsh, written entirely in Rust (template `rust`; no TSX, no QuickJS in the app). This was decided by the maintainer, ahead of the open verification items below. It replaces GPUI at the end of the migration.

- Row-level work (read, parse, Filter, Search, Highlight, count, histogram) runs in `log_core` on background threads. The UI only keeps visible rows and results.
- Screen state and commands live in `log_nsh`, next to the views that show them. `log_core` is the UI-free core: rows, parsing, Filter, Search, Highlight, Remote, Live and the saved workspace state, with no screen state of its own.
- `crates/log_nsh` is a second binary next to `log_gpui`, on the same data directory and session format. It replaces `log_gpui` when it meets every requirement in `openspec/specs/`.
- No embedding into the GPUI app: `gpui-pre` does not match nsh's `gpui-fast`.

## Considered Options

- **TSX or `mixed`**: rejected by the spike numbers above, and it adds a JS boundary and a second language.
- **Stay on GPUI**: rejected, it keeps the cost of hand-built text input, IME, menus and accessibility.
- **GPUI Fast or another Rust UI framework**: not evaluated.

## Consequences

- The build needs the `nsh` CLI. Linux needs GTK 4.14+ and glibc 2.39. The nsh binary is unsigned.
- nsh is pre-1.0 (v0.8.1 on 2026-12-04) and ships fast. Pin `nsh-*` to one version. Whether its backward-compatibility promise covers the Rust API is not documented; treat upgrades as work.
- UI hot reload (about 120 ms) is lost: changes rebuild the app.
- `russh` with RSA conflicts with `quickjs-jit-stdlib`, which the nsh CLI always pulls in. A decision is needed: patch it, drop RSA, or isolate SSH.
- Still unverified, tracked as tasks 1.8–1.12 and treated as risks to the migration, not as gates: real-window frame time against GPUI, the unexplained hitches, real Vietnamese IME, Windows and Linux builds, column resize, horizontal scroll by widest line, cross-row text selection, menus, dialogs and file drop, and `russh` authentication. If any of these proves unworkable in nsh, revisit this ADR.
- The core crate `log_core` has no GPUI or nsh dependency, which limits the blast radius of this choice.

## Amendment (2026-12-13)

The first version of this ADR put screen state in plain Rust view-models in `log_core::ui_model`, shared by the GPUI and nsh layers while both existed. `log_nsh` never used them: it keeps its own screen state. With `log_gpui` out of the workspace, `log_core::ui_model` (its view-models, port traits and tests) was removed (solid-kiss-refactor 02). `log_nsh` owns its screen state; `log_core` is the UI-free core.
