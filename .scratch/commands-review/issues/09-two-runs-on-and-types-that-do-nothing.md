# 09: Two different "Runs on", and Connection Type boxes that do nothing

**What to build:** A user can tell at a glance where a command may run, and every box they can tick changes something.

**Blocked by:** None

**Status:** resolved

Found by reading the code at 6766d54 (UX review, nothing run in the app).

- A Command Set has "Runs on" = Devices or `#tags` (Commands dock, Set menu). A command now also has "Runs on" = Connection Types (`commands/tab.rs` `run_rules`, label "Runs on"). Same words, two meanings, two places; the error texts differ too ("Prod-ops runs only on prod-1, prod-2" vs "/x runs only on ADB Devices").
- The type row offers SSH, ADB, Serial, Telnet, but only SSH can run commands (`Device::supported()`). Ticking ADB alone makes a command that runs nowhere ("no such Device to run on"); ticking SSH alone is the same as ticking none. The caption "None ticked: every type that runs commands (SSH for now)" asks the user to know that.

Smallest fix: show the type row only when more than one Connection Type can run commands (today: never), or offer only those types; call it "Connection Types" (the glossary's word), not "Runs on".

- [ ] One meaning per label: "Runs on" is the Devices; the types row has its own name
- [ ] No box that cannot change where it runs

## Comments

2026-12-15, agent: merged in c7c5d2be. The command's row is "Connection Types" (only a Set's Devices are "Runs on"), offers only types that run commands (`Kind::runs_commands`), and is hidden while only SSH can. A file whose `types` name only types that cannot run says "it runs nowhere" in the row's place, with Clear; the run error says the same.
Left open: with mixed types (`["ssh","adb"]`) the "runs only on" text still names ADB.
