# Add Device dialog: review (2026-12-18)

Status: needs-triage

Review of the OpenSpec change `add-device-dialog` (tasks 1–7 done, 8.1 GUI look still open) against six screenshots of the dialog (SSH top/bottom, ADB top/bottom, Browser top/bottom) and `crates/log_nsh/src/devices/settings.rs`, `add_dialog.rs`, `device/store.rs`.

The change fixed what it set out to fix (Add Device did nothing; Create and Edit are one form). What it did not look at: what the form asks, in what order, what it checks, and how long it is. The dialog is the Settings page put in a card, so every weakness of that page is now the first thing a new user sees.

## Findings in one line each

| # | What | Kind |
|---|---|---|
| 01 | ADB / Browser Devices save with nothing to reach; a bad port is silently 0 or 22 | bug |
| 02 | No Test for SSH and ADB (only Browser has one); nothing proves the form works before Add | missing |
| 03 | Route: one chip per SSH Device does not scale; the route line ends in "This Mac →" | bug + UX |
| 04 | Empty gaps reserved for notes (73 pt under Sign in, lines under Browser buttons); orphan "reconnects by itself" line | UX |
| 05 | The Create dialog shows every section at once → decided: section index at the left (B) | UX, ready-for-agent |
| 06 | Name sits under "Address"; an empty Name is an error instead of taking the host | UX |
| 07 | ADB: four fields for two alternatives (USB or Wi-Fi), the list that fills them is below them, the picked row is not marked, pairing does not fill the address | UX |
| 08 | Logcat "Default app": text leaks implementation, free text with no app list | UX |
| 09 | SSH: no `user@host:port` paste, no `~/.ssh/config` Host suggestions, no Browse for the key file | missing |
| 10 | Copy and placeholders: every section has a grey meta line; Variables placeholder looks filled; Chrome/Edge vs Chrome/Edge/Brave | UX |
| 11 | Agents: "Allow devices is off in Settings › Agents" is not a link | UX |
| 12 | After Add nothing offers the next step → decided: "Add and Connect" button (B) | UX, ready-for-agent |

Decisions already made that these tickets do not reopen: one form for Create and Edit (rejected: a smaller dialog), no wizard, Serial and Telnet stay greyed, Add opens no tab by default (12 asks only for an *offer*).
