# 05: Device sign-in prompt: any `w.dev.rt` write wipes what was typed

**Status:** ready-for-agent

**Blocked by:** None (it helps if 06 lands too: fewer writes)

## What happens

`devices/tab.rs:160` `sign_in`, the `ask` `dynamic`:

```rust
let rt = devs.rt_of(&n);            // clones the whole Rt: tracks the whole w.dev.rt map
…
let answer = signal(rt.answer);     // a NEW signal on every run
… input().value(answer).on_change(|s| answer.set(s))   // typing sets only this local signal
set_timeout(30ms, || field.focus());
```

`rt.answer` is never written while typing, so any `w.dev.rt` write while a password or one-time-code prompt shows (a transfer chunk, a 1.5 s cwd tick, a connect step of another Device) runs the body again: the typed text is gone and the field is focused again.

Callers: the Live overlay (`live/ui.rs:415`), the picker connect card (`live/picker.rs:474`), the Commands result (`commands/tab.rs:364`). In the picker it is worse: `connecting()` reads `rt_of` inside the `picker_list` `dynamic`, so the whole card is rebuilt too (`live/picker.rs:489-519`, `:441-446`).

## What to build

Gate the form with a `computed` of `(host_key, ask)` (`PartialEq`), build the body inside `untracked`, so a write that does not change the question does not run it. `steps` (the progress lines) get their own memo. In the picker, a memo of "needs the connecting card" (conn, error, ask, host_key) replaces the `rt_of` read.

## Done when

- [ ] A test: a Device with a prompt shown, text typed into `dev-answer`, then `w.dev.rt` written for another Device; the text and focus stay.
- [ ] A new question (another prompt) still shows a fresh field.
- [ ] Only the related tests run (`devices`, `live_sign_in`).
