## 1. Prove the bug first

- [x] 1.1 `crates/log_nsh/tests/add_device_dialog.rs`: a first step on a fresh app (no Device, no Settings open): press the left dock's Add Device, expect a Device row or a form. Run it on today's code with `cargo test --test add_device_dialog`: it must fail. If it passes, the diagnosis in design.md Context is wrong: stop and say so before going on
- [x] 1.2 Read the failure: confirm the toast "Could not add a Device: Enter an address" (`BlankHost`) is what happens; note it in design.md Context

## 2. Device model (`device/mod.rs`, `device/store.rs`)

- [x] 2.1 `Device::set_kind(&mut self, kind)`: sets the kind and, when the port is the old kind's usual one (`Device::new("", old).port`), the new kind's usual one; unit tests: 22 → 5555 on ADB, 22 → 9222 on Browser, 2222 stays, Host and User keep their text
- [x] 2.2 `Store::copy_of(name) -> Device`: kind, address, user, sign-in, Jump Server, Tags, Default Logs, Variables; not `imported`, not Agents, `server_id = None`, name `free_name("<name> copy")`; saves nothing; covered by 7.3 (the store reads the config folder from the environment, so it is tested in `add_device_dialog`, not as a unit test)
- [x] 2.3 `Store::duplicate` has a caller left (`tests/device_variables.rs`): kept

## 3. Form split (`devices/settings.rs`)

- [x] 3.1 `FormMode { Edit, Create }` and `ADDING: &str = ""` with its comment (no saved Device can be named ""); `sections(w, key, d, mode)` holds Connect with … Agents; `form()` (Edit) = head + sections + Source + Remove, exactly as today; run `cargo test --test devices` to prove nothing moved
- [x] 3.2 `connect_with` calls `Device::set_kind`; for `ADDING` only built kinds are pickable
- [x] 3.3 `head`'s `changed`: `draft != seed` for `ADDING`, `saved != draft` for Edit
- [x] 3.4 `adb_section`'s discovery loop stops on `!form_shown(w, key)` (Edit: the Device's `rt.view == Settings`; Create: `w.dev.adding` is `Some`); the press on a found row fills the serial, and the Name only when it is empty (drop the "new-device" test of "is this Device new")
- [x] 3.5 `grep` every `w.dev.get(`, `rt_of(` and `rt_with(` in `settings.rs` and `browser.rs` for others that assume a saved Device; fix or note each
- [x] 3.6 Name field: a placeholder ("Name") and, in Create, focus on it when the dialog opens

## 4. State and the error line

- [x] 4.1 `Devices`: `adding: Signal<Option<Adding>>` (`Adding { seed: Device }`) and `form_error: Signal<Option<(String, String)>>`; any `edit` of that key's draft clears the error
- [x] 4.2 `settings::save` and Add show the `Err` on `form_error`, not `w.say`; Edit's head shows it beside Save
- [x] 4.3 `drafts` iterations that mean "unsaved edits of a Device" skip `ADDING` (check `devices/mod.rs`, `tab.rs`)

## 5. The dialog (`devices/add_dialog.rs`, `lib.rs`)

- [x] 5.1 `add_dialog::overlay(w)`: absolute layer, `BACKDROP_STRONG` view (`add-dialog-backdrop`), card `DIALOG_W`, fixed head ("Add Device"), scrolling body (`sections` in Create mode), fixed foot (error line `add-dialog-error`, Cancel `add-dialog-cancel`, Add `add-dialog-add`); mounted in `lib.rs` beside `picker_ui::picker_overlay`; reuse the picker's lengths, add a token only where one is new
- [x] 5.2 Keys: Esc = Cancel unless a popup of the form is open; Enter in one-line fields and ⌘/Ctrl+Enter = Add; Enter in Variables is a newline
- [x] 5.3 Backdrop press closes only when `draft == seed`; Esc and Cancel always close and remove the draft
- [x] 5.4 Add → `cmds::save_device(w, ADDING, &d, false)`; on `Ok` close, drop the draft, clear the dock filter if it would hide the row, set `just_added`, `w.say("Added <name>")`, no tab and no connect; on `Err` stay and show the line
- [x] 5.4a `Devices.just_added: Signal<Option<String>>`: set on Add, cleared about 1.5 s later by a task on the window's root (a later Add replaces it; closing the window ends it); `dock::row` paints the accent ground and left bar when `just_added == Some(name)` without making the tab shown; try to scroll the list so the row is in view (design decision 5) and note in design.md what was possible
- [x] 5.5 `devices::open_add_dialog(w)`: seeds `Device::new("", Ssh)` (Name empty), closes the Open picker and the Command Palette, and when already open only focuses Name

## 6. Entry points and Duplicate

- [x] 6.1 `add_device(w)` (and the left dock's, ▾ menu's, empty dock's, start page's button and `devices.add` without `name`) call `open_add_dialog`; `devices.add` with `name` is unchanged
- [x] 6.2 Start page and ▾ menu description: "SSH, ADB or Browser"
- [x] 6.3 `devices::duplicate(w, name)` opens the dialog with `Store::copy_of(name)` as seed and draft; nothing is saved until Add
- [x] 6.4 Remove the dead code: `add_device`'s placeholder save and `new-device` (gone with the rewrite of `add_device`; `Store::duplicate` stays for `tests/device_variables.rs`)

## 7. Tests (`cargo test --test <name>`, only these)

- [x] 7.1 `add_device_dialog.rs`, one app, in order: dialog opens from the dock button with nothing else open and nothing written; empty Host → the error line, dialog stays, files unchanged; SSH filled → Add: dialog closes, row in the dock with the accent (`dev-just-added` test id on it) that is gone after 1.5 s, "Added …", no tab, not connected, files hold it; a filter that hides the new row is cleared; Cancel and Esc save nothing and the next dialog is empty; backdrop closes an untouched dialog and not a changed one; name taken → its line
- [x] 7.2 same file: choose ADB with `FakeRemote` showing two devices: the list shows, a press fills the serial and the empty Name, a typed Name is kept; Pair with code… shows
- [x] 7.3 same file: Duplicate opens the dialog filled (`prod-2 copy`), Cancel adds nothing, Add adds it with no secret shared; a second Duplicate proposes another name
- [x] 7.4 same file: Settings of a saved Device with Host cleared → Save shows the line beside Save; SSH → ADB in the dialog and in Settings puts the port to 5555, and a typed 2222 stays
- [x] 7.5 `devices_adb.rs`: replace the step "Add Device offers ADB" so it closes the open Settings first, presses Add Device and waits for `add-dialog-add`, then picks ADB inside the dialog
- [x] 7.6 Run `cargo test --test devices --test devices_adb --test add_device_dialog` and the `device::` unit tests; no full suite
- [x] 7.7 Add and Connect (add-device-ux 12): foot button `add-dialog-add-connect` and ⌘/Ctrl+Shift+Enter save as Add then `devices::open`; `add_device_dialog.rs` covers a failed save, the button and the key
- [x] 7.8 Name on its own row (add-device-ux 06): above the address fields, no required mark; an empty Name takes `Device::default_name` (host, `browser-<port>`, ADB serial or address) made free by `Store::default_name` in `add_dialog::save`, whose result is the final name Add and Connect opens; the placeholder follows the draft (`name_hint`); Settings still refuses an emptied Name; `add_device_dialog.rs` covers each
- [x] 7.9 Section index (add-device-ux 05): `devices/form_index.rs` (`Nav`, `entries(kind)` is the one place that says which sections the index lists per kind; `settings::section` registers each section by title while `Nav::collect` runs the body); at the left of the card (`add-dialog-index-<label>`, the card is `DIALOG_W` + 140 and `max_w` 90% of the window) and of a Device's Settings (`set-index-<label>`); a click scrolls the body (`add-dialog-body`, `dev-settings-body`) with `ElementRef::scroll_to` from the section's `on_layout` frame, the section in view (the last whose top is at the top, the last one at the end) is `selected` in its accessibility state; `add_device_dialog.rs` covers the width, the entries per kind, the click and the scroll, `devices.rs` the Settings index
- [x] 7.10 Copy and placeholders (add-device-ux 10): the form's sections have a heading and no grey line (`settings::section`); `section_help` keeps one only for Variables (the `name = value` example, with that placeholder; the rule line shows only for a line not kept), Pair with code, Logcat and Remove, besides the Telnet and open-port warnings and the Wi-Fi port note; placeholders Host "10.0.0.5 or host.example.com" (Browser "127.0.0.1"), User = the local login, Browser Path = the program found or "Chrome or Edge not found"; the Browser's profile paragraph is the "About the profile" toggle under Open a browser; Serial and Telnet greyed with the hover "Not built yet"; `add_device_dialog.rs` asserts the Host placeholders
- [x] 7.11 New Jump Server under Route: the Route menu's "Add new Jump Server…" (`set-newjump-item`) opens a panel under Route (`devices/jump_new.rs`, `set-newjump-*`: Host, Port, User, Name, Sign in with Key file, "Add and use", Cancel) whose fields are a draft kept under `jump_new::KEY` in `w.dev.drafts` (so `settings::field_hint` and the key row serve both); Add and use saves an ordinary SSH Device at once (`cmds::save_device_from`, an empty Name takes the host, errors say why at the field) and sets it as the form's Jump Server draft; Esc closes the panel before the dialog; `device_jump_new.rs` covers the dialog and a saved Device's Settings

## 8. Wrap up

- [ ] 8.1 (needs the user: AGENTS.md forbids building or running the app here; the headless tests cover the layout, keys and saves) Look at the dialog once in the app (the GUI smoke of memory `project-gui-smoke-capture`): SSH and ADB fill, an error, Cancel; note anything that is not as the specs say
- [x] 8.2 `adb-logcat` task 7.2 was already ticked; its step is now real (7.5 above); its spec wording is left as it is
