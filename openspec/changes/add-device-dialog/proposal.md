## Why

Pressing Add Device does nothing visible. `devices::add_device` saves a new SSH Device with an empty host and user, `ServerStore::validate_all` refuses it (`BlankHost`, `BlankUser`), and the only sign is a short toast, with no tab and no row. The existing headless test `adb_devices_in_the_dock` does not catch it: it presses Add Device while an ADB Device's Settings is already open, so the `set-kind-adb` it waits for is the old page's.

The way to add a Device is also scattered. An SSH Device can be made by Quick Connect (needs a path, inside the Open picker) or by importing `~/.ssh/config`, never by filling in its address on purpose. An ADB Device is made from the devices adb sees, which sit in Device Settings, on a Device that has to exist first. The Settings form is the complete place to describe a Device, so creating and editing should be the same form.

## What Changes

- **Add Device opens a dialog** over the window, in the style of the Open picker: backdrop, one centered card (about 680 pt wide), a scrolling body with a fixed head and foot. Every entry point opens it: the left dock's button, the dock's ▾ menu, the empty dock, the start page and the Command Palette.
- **The dialog is the Device Settings form.** Create and Edit share one form component. Edit stays on the Device tab (gear, Save / Revert). Create hosts the same form in the dialog, headed "Add Device", with Cancel and Add, without Remove and without Source / Refresh. SSH is chosen when it opens and "Connect with" changes the kind in place; the devices adb sees, Pair with code… and the Browser's Open a browser and Test work in it.
- **Nothing is saved until Add.** The draft of a new Device is not in the Devices list or in `servers.json` / `devices.json`. Add saves it, closes the dialog, shows the Device's row in the dock with an accent for about 1.5 s (clearing the dock's filter if it hides the row) and says "Added <name>"; it opens no tab and does not connect.
- **Errors are shown where the user is looking.** A line in the foot, beside Save / Add, says why a Device cannot be saved ("Enter an address"). Device Settings gets the same line in place of a toast.
- **Duplicate goes through the dialog**, filled from the Device it copies (`<name> copy`), and saves only on Add.
- **Esc and Cancel drop the draft; a press on the backdrop does so only while nothing was changed.** Enter in a one-line field and ⌘/Ctrl+Enter add; focus starts on Name.
- **Name starts empty.** Pressing a device adb sees fills the serial and, only if Name is empty, the Name.
- **Changing "Connect with" puts the port back to the new kind's usual one** (22, 5555, 9222) while the port still holds the old kind's usual one. This is a fix to Edit as well: today SSH → ADB leaves 22.
- **Serial and Telnet stay greyed "not built yet".** The line under Add Device on the start page and in the ▾ menu says "SSH, ADB or Browser".
- `devices.add` with a `name` (an agent or a script) still saves straight away without the dialog; without it, it opens the dialog.
- A new headless test, `add_device_dialog`, and a fixed "Add Device offers ADB" step in `devices_adb`.

Out of scope: Edit as a dialog; Serial and Telnet; making a Device from a device adb sees in the Open picker (it stays one step: Follow logcat); Quick Connect and Import (they stay as they are).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `device-connection`: a new requirement for the Add Device dialog (what opens it, what the form holds, when it saves, how it closes, where errors show); "Chọn Connection Type trong tab Device" says a kind change resets the usual port; "Menu chuột phải của dòng Device" says Duplicate opens the dialog filled and saves on Add instead of saving at once.

## Impact

- `crates/log_nsh/src/devices/mod.rs` (`add_device`, `duplicate`, the draft of a Device not yet saved), `devices/settings.rs` (the form takes a mode, Create or Edit; the foot with its error line; port reset; the ADB discovery that stops when `w.dev.get(name)` is empty), `devices/cmds.rs` (`devices.add` without `name`; `save_device` already accepts a Device not yet saved), `devices/dock.rs`, `left_dock.rs`, `start.rs` (the entry points and the description line), `lib.rs` (the dialog layer beside `picker_ui::picker_overlay`).
- Tests: new `crates/log_nsh/tests/add_device_dialog.rs`; `tests/devices_adb.rs` step "Add Device offers ADB".
- Specs: `openspec/specs/device-connection` by delta. The wording of the open change `adb-logcat` ("người dùng bấm Add Device và mở Connect with") stays true, since the dialog has Connect with, so that change needs no edit; its tasks 7.2 is the step `devices_adb` fixes here.
- No ADR: the behaviour is in the interface and easy to reverse.
