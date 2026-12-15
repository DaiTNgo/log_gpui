# 04: The center `dynamic` reads `w.page` and `w.tabs` and builds the pages in tracked scope

**Status:** ready-for-agent

**Blocked by:** None

## What happens

`lib.rs:284`:

```rust
dynamic(move || match w.page.get() {
    Some(p) => page::page_view(w, p),
    None if w.tabs.with(|v| v.is_empty()) => start::start_page(w),
    None => log_view(..)
})
```

It reads `w.page` and (when the page is `None`) `w.tabs`, and the builders run **inside** the tracked body, so any signal they read directly also subscribes it. A re-run makes the whole log view again: view bar (Search and Go-to inputs lose focus), the grid list (scroll offset), the horizontal scroll, and the Bottom View.

Triggers beyond a real page change:

- `activate()` (`state.rs` ~826-830) always does `page.set(None)`. An equal value is skipped, so a page-less click is fine, but closing or reordering a *background* tab writes `w.tabs`, which subscribes through `tabs.with(is_empty)`.
- Whatever `page_view`'s targets (settings, log_format_ui, `devices::tab::center`, `commands::tab::page`) read directly in their bodies. Not read yet: each is a chance for a signal to rebuild a whole page.

Related, lower (`lib.rs:306-312`): the status bar and right dock `dynamic`s read `devices::shown(w)` = a plain read of `w.page`. They run again whenever the *page* changes (Log ↔ Settings / Device / Format / Command), not only when the Device changes, and rebuild the whole right dock each time. Not on a switch between two Log tabs (page stays `None`).

## What to build

```rust
let center = computed(move || match w.page.get() {
    Some(p) => Center::Page(p),
    None if w.tabs.with(|v| v.is_empty()) => Center::Start,
    None => Center::Log,
});
dynamic(move || match center.get() { … => untracked(|| builder(w)) })
```

and the same for `devices::shown`: a shared `Memo<Option<String>>`. `lib.rs:307` and `:341` already wrap bodies in `untracked`; do the same here.

## Done when

- [ ] A test: Log tab shown; close a background tab; the view bar's Search field is the same node (and a scroll offset stays).
- [ ] A real page change still shows the page.
- [ ] Only the related tests run (`log_space_tabs`, `view_navigation`, `settings`).
