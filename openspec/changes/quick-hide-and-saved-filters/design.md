## Context

_Trimmed on 2026-12-19 by `main-view-scope` (ADR-0040): this design now covers only completion from Search History. Its former decisions on Hide/Show from a cell, Saved Filters and an ADR-0036 are superseded by `main-view-scope` (Scope, `Hide …` / `Focus on …`, Saved Scopes)._

Search History (`history.rs`, `log_core::search_history`) keeps 20 entries per field, each a text plus its Regex Switch. Today its list opens only from the clock icon.

## Goals / Non-Goals

**Goals:**
- Completion from Search History while typing, without changing any key the fields already use.

**Non-Goals:**
- A dropdown that opens while typing.
- Any Filter or Scope change (see `main-view-scope`).

## Decisions

**1. Completion is ghost text, not a list.** The history list keeps its rule of opening only from its icon, and ↑/↓/Enter keep meaning previous/next Match and record. The newest entry with the same Regex Switch whose text starts with the typed text (compared in Unicode lowercase with the same helper Search uses) is drawn after the caret in `pal::TEXT_MUTED`. Tab and → at the end accept it. Esc hides it until the text changes. The field component needs a trailing "suffix" text drawn after the value; if nsh's `input()` has no such slot, the suffix is an absolutely placed text measured from the value's width (`text_metrics`). A dropdown that opens while typing was rejected: it would take over ↑/↓, which the Search spec gives to Match navigation.

## Risks / Trade-offs

- **The ghost suffix needs a field slot nsh may not have.** → Task 1.1 checks this first. The fallback is the measured overlay.
