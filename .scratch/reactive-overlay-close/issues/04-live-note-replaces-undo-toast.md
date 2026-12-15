# 04: A Live note replaces an Undo toast

**Status:** resolved (branch claude/rocl-04-live-notes)

**Blocked by:** None

## What happens

There is one toast (`w.toast`). `state.rs` `toast_for`: any new note replaces the one shown ("unless another note comes first"). `live::take_in` calls `w.say(s)` for each `said` line of a batch (`live/held.rs` ~613: a file's connection status or problem).

So: remove a Log Space (toast "… removed" with Undo), and a Live note in the same seconds ("connection lost", "back") replaces it. The Undo button is gone; ⌘Z still works, but nothing says so.

This is by design today, so it needs a decision first.

## Options

1. Keep it as is.
2. A note without a button does not replace a toast with Undo (or with an action) while that one has time left; it waits, or it shows in the Live state chip only.
3. Live notes never go to the toast: the status bar's Live chip and the Breaks already show the connection.

## Done when

A decision here; then a ticket to build it.

## Comments

- 2026-12-14: Decision: option 3, Live notes never go to the toast.
  - Only one kind of Live note went there: a source's `Problem` (a connect error on retry, "resume not supported", "… may still be running on …", "no lines since …", "Starting Time: …", "compression not supported"). Chip and Breaks did not show these, so they move into the view rather than disappear:
    - while the connection is lost: why the last try failed, in the lost strip ("… trying again in 4 s (try 3 (auth failed)) …"), kept across tries (`Lost.why`, `FileInfo.why`);
    - otherwise: a Break where it happened, kept with the lines (joined to a Break already on that row).
  - Each Problem is also written to the app log (once per new reason while lost).
  - `LiveSpace.said` and its path through `tick_space` / `take_in` are gone; `apply` returns only whether rows changed.
  - Test: `live::held::tests::a_problem_shows_in_the_view_not_the_toast`.
