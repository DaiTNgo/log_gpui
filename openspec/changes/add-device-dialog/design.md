## Context

What is there today (all under `crates/log_nsh/src/`):

- `devices::add_device` makes `Device::new("new-device", Ssh)` with an empty host, calls `Store::put`, reloads the list, opens the tab on `View::Settings`. `Store::put` for an SSH Device goes through `ServerStore::save` → `validate_all`, which refuses a blank host and a blank user (`log_core/src/remote/server.rs:348-352`). `add_device` then says "Could not add a Device: …" in a toast and returns before reloading or opening anything. So the button does nothing the user can see. (Reproduced 2026-12-17 by `tests/add_device_dialog.rs` on a fresh app: the screen shows only the toast "Could not add a Device: Enter an address", no form, no row.)
- The test `adb_devices_in_the_dock` presses `open-files` (the dock's Add Device) with the Settings of an ADB Device already open, then waits for `set-kind-adb`, which that page already shows. It proves nothing about Add Device.
- Device Settings (`devices/settings.rs`) is one form: `form(w, name)` → `body` = head (name · Settings, Revert / Save), Connect with, Address, Sign in and Route (SSH), Log command (Telnet), Browser section, ADB section (devices adb sees, Pair with code…, Logcat), Default Logs, Variables, Tags, Source, Agents, Remove. It edits a draft in `w.dev.drafts` keyed by the saved name; `draft(w, name)` falls back to `w.dev.get(name)`. `save` → `cmds::save_device(w, name, &d, false)`, which already copes with an `old_name` that is not saved (`w.dev.get` is `None`: no rename, `Store::put` creates it).
- The form reads the saved Device in three places: `head`'s `changed` (`w.dev.get(&name) != draft`), `connect_with` (a kind not built stays pickable if it is the saved one), and `adb_section`'s discovery loop, which ends when `w.dev.get(&name)` is `None` or the Device's `rt.view` is not `Settings`.
- `connect_with` only sets `d.kind = k`: the port stays what it was (22 after SSH → ADB), while `Device::new` and `devices.add` use the kind's usual port (22, 5555, 9222, 23).
- A modal card exists: the Open picker (`picker_ui::picker_overlay`, mounted in `lib.rs` beside the palette): an absolute layer, a `BACKDROP_STRONG` press-to-close view, a fixed-size card (`DIALOG_W` 680). The Device dock has an inline "Delete?" ask and a Quick Connect popup, neither a card.
- `devices.add` is `asks: true`: with `name` it saves directly (`apply_fields`, `save_device`); without, it calls `add_device`.
- The dock highlights a row only while that Device's tab is the page shown (`shown(w)`); it has no selection of its own and does not scroll to a row.

## Goals / Non-Goals

**Goals:**
- Add Device shows a form the user can fill in and that saves only when asked; a Device is never written half empty.
- Create and Edit are one form: a field, a section or a rule added to one is in the other.
- The reason a save fails is shown where the user is looking.
- A test that fails when Add Device does nothing.

**Non-Goals:**
- Edit as a dialog. Serial and Telnet (still "not built yet"). A new way to make a Device from the Open picker. Changes to Quick Connect or Import.
- A wizard or a first step that asks the type. Per-field inline errors (one line in the foot is enough for now).

## Decisions

### 1. One form, two frames

`form(w, name)` is split: the **sections** (Connect with … Agents) become `sections(w, key, d, mode)`, and two frames put them in place:

```
Edit  (Device tab, gear)                 Create  (dialog)
┌────────────────────────────┐           ┌───────────────────────────────┐
│ ⚙ pixel-7 · Settings       │           │ Add Device                    │  head: fixed
│        [error] Revert Save │           ├───────────────────────────────┤
├────────────────────────────┤           │ Connect with  SSH ADB Browser │
│ sections …                 │ scroll    │ sections …                    │  body: scrolls
│ Source (imported only)     │           │                               │
│ Remove                     │           ├───────────────────────────────┤
└────────────────────────────┘           │ [error]          Cancel  Add  │  foot: fixed
                                         └───────────────────────────────┘
```

`mode` is `Edit` or `Create`. It decides only: the head and the foot, whether Source and Remove show, and what Save / Add does. Nothing else in a section looks at it, so the two cannot drift.

*Alternative: a smaller dialog with just name, host, user and serial, the rest after Add in Settings.* Rejected by the user: Settings is the complete form and one place to maintain.

### 2. The new Device's draft lives under a key no Device can have

Sections read `draft(w, key)` and write `edit(w, key, …)`. For Create the key is the constant `ADDING = ""`. `Store::put` refuses a blank name, so no saved Device can have it, and `w.dev.get("")` is always `None`. The draft is seeded into `w.dev.drafts` when the dialog opens (`Device::new("", Ssh)` for Add, the copy for Duplicate) and removed when it closes. It is never in `w.dev.list` or in the files, so nothing else in the app (dock, palette, MCP `list_devices`) can see it.

The Name field is edited as today: the key stays, `d.name` changes. Add saves with `save_device(w, ADDING, &d, false)`: `old = None`, no rename, `Store::put("", d)`, which already checks that the name is not taken.

`Devices` gets `adding: Signal<Option<Adding>>` with `Adding { seed: Device }`. `seed` is what the draft started as, so "changed" is `draft != seed` for Create and `saved != draft` for Edit (that is what makes Revert and the backdrop rule agree).

*Alternative: save a placeholder Device and delete it on Cancel.* Rejected: it is what makes today's bug (the placeholder cannot be saved), it leaves rows in the dock and the files if the app quits, and agents would see it.

### 3. Three places that assume a saved Device change

- `changed` (head's Revert / Save): uses `seed` when the key is `ADDING`.
- `connect_with`: the "saved kind stays pickable" rule is about a saved Device; for `ADDING` nothing is saved, so only built kinds are pickable (Serial and Telnet stay greyed, as the user asked).
- `adb_section`'s discovery loop: its stop test becomes "the form is not shown any more" (`form_shown(w, key)`: for Edit the Device's `rt.view == Settings`; for Create `w.dev.adding` is `Some`). The adb tracker ends with the dialog as it ends with Settings.

### 4. The dialog is a layer, like the picker

`devices::add_dialog::overlay(w)` is mounted in `lib.rs` next to `picker_ui::picker_overlay`: an absolute layer, a `BACKDROP_STRONG` view, a card of `DIALOG_W = 680`, top `DIALOG_TOP`, max height the window's minus a margin; its body is the existing `scroll()`. It uses the picker's lengths where they are the same thing and does not copy them (`token-ok` only where one is new).

Keys, while the dialog is open (as `ask_delete` does, `When::Always`): Esc = Cancel; Enter in a one-line field and ⌘/Ctrl+Enter = Add. The Variables field is multi-line: Enter stays a newline there. Initial focus: Name.

Opening it closes the Open picker and the Command Palette if either is open. Opening it while it is already open does not seed again: it stays as it is (the backdrop already covers every button that opens it, so only a key can ask).

*Backdrop*: a press closes the dialog only if `draft == seed`; else it is ignored, so a slip does not lose a typed form. Esc and Cancel always close.

### 5. Add, and what follows

Add → `save_device`. On `Err(e)` the dialog stays and the foot says `e` (decision 6). On `Ok`: `w.dev.adding.set(None)`, drafts cleaned, `w.say("Added <name>")`. It opens no tab and does not connect (the user double-clicks as for any Device).

The dock has no selection other than the tab shown, and no scroll-to. So the new row gets a short accent instead (decided with the user): `Devices.just_added: Signal<Option<String>>` is set to the new name on Add and cleared about 1.5 s later by a timer task on the window's root (as the toast's timeout is); a later Add replaces it. `dock::row` reads it where it reads `on`, and paints the row with the accent ground and left bar of a shown row, without making the tab shown. Add also clears the dock's filter when it would hide the new row, and scrolls the list so the row is in view (the list is a plain `scroll()`; this needs its offset set from the row's position, or the row's `scroll_to` if the kit has one: checked at implementation, and if neither is cheap the accent still shows on a row that is in view and the toast covers the rest).

### 6. One error line

`Devices.form_error: Signal<Option<(String, String)>>` — (key, text). `save` and Add set it from the `Err` instead of `w.say`; any edit of that key's draft clears it. Edit shows it in the head beside Save; Create in the foot beside Add. It reads `ServerError::message()` as it does now ("Enter an address", "Enter a user", "A Device is already called …").

### 7. Duplicate is a Create seeded from a Device

`Store::duplicate` saves. A new `Store::copy_of(name) -> Device` makes the same Device (kind, address, user, sign-in, Jump Server by name, Tags, Default Logs, Variables; not `imported`, not "Agents may use", not the Keychain secret; `server_id = None`; name `free_name("<name> copy")`) without saving. `devices::duplicate` opens the dialog with that as `seed` and draft. Add goes through `Store::put_from("", d, Some(from))`: a new Server (a new id, not imported, no remembered secret, so none is shared) that starts from the original Server's settings the form does not show (keepalive…), as `Store::duplicate` did; `Adding.from` carries the original's name. `Store::duplicate` stays for any caller that still saves at once (checked at implementation; removed if none).

### 8. A kind change puts the usual port back

`Device::set_kind(&mut self, kind)`: sets `kind`, and if `port == Device::new("", old).port` sets `port = Device::new("", kind).port`. `connect_with` calls it. `cmds::apply_fields` keeps its own rule (always the usual port unless `port` is given) since an agent's `kind` change names the target. Host and the other shared fields keep their text. It is a unit test on `Device`, not a UI one.

### 9. Entry points and `devices.add`

All five (left dock button, dock ▾ menu, empty dock, start page, Command Palette / shortcut `devices.add` with no `name`) call `devices::open_add_dialog(w)`. `devices.add` with `name` stays as it is. The description under the start page's and the menu's Add Device becomes "SSH, ADB or Browser".

### 10. Name and the devices adb sees

Name starts empty (the Name field gets a placeholder). A press on a device adb sees sets `adb_serial` and, if `name` is empty, the model as the Name (today it asks whether the Device is "new" from its default name). The "new-device" convention goes with `add_device`.

## Risks / Trade-offs

- [The form's sections were written for a saved Device, and others read `w.dev.get(key)` beyond the three found] → grep every `w.dev.get(` / `rt_of` in `settings.rs` and `browser.rs` when implementing; the Create test fills each kind's form, so a section that needs a saved Device shows at once.
- [Ending Esc on a dialog: Esc is also used by the form's own popups (Jump Server menu)] → a popup takes Esc first (as the Delete ask does); the dialog's Esc handler runs only when none is open.
- [`""` as a key in `w.dev.rt` and `drafts`] → `rt` is not touched for `ADDING` (no connection, no transfers); `drafts` is a plain map. Anything that iterates `drafts` as "unsaved edits of Devices" must skip it (checked in tasks).
- [The new test is slower than the old one] → one test file, one app, steps in order, as `devices_adb` does.
- [Adding a Device in the dialog while a Live Log Space or tab is open] → no effect on them: it only adds a row.

## Open Questions

- Whether the dock can scroll a row into view cheaply (decision 5); decided at implementation.
- Whether `Store::duplicate` has callers other than the dock's Duplicate (MCP, tests); decided at implementation.
