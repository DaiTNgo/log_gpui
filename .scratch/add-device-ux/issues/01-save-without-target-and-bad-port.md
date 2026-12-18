# 01: ADB and Browser Devices save with nothing to reach; a bad port is silently 0 or 22

**Status:** needs-triage

## What happens

- `Store::put_from` (`device/store.rs:119`) checks only the name for a non-SSH Device. An ADB Device with neither Serial nor Address, and a Browser Device with port 0, are saved. The error appears only later, at Connect, far from the form.
- Every Port field parses with `s.trim().parse().unwrap_or(0)` (`settings.rs` `address`). Typing "22a", "70000" or clearing the field gives 0. For SSH `put_from` then writes 22 (`if d.port == 0 { 22 }`), so the user's typo is replaced without a word; for ADB and Browser 0 is saved.
- The field shows what was typed while the draft holds 0, so the form and what Add saves differ.
- Nothing marks which fields are required; the user learns it one error at a time ("Enter an address", then "Enter a user").

## What to build

- Validation per kind in one place used by Save and Add: SSH host + user (as now); ADB serial **or** address; Browser port 1–65535; every Port 1–65535 and digits only ("Port is a number from 1 to 65535").
- Required fields carry a mark in the label (e.g. "Host *" or a "Required" hint) for the current kind.
- Keep the single error line (design decision 6), but also outline the field it names in the error color, so the eye goes to it.

## Tests

`add_device_dialog`: ADB with neither serial nor address → line, nothing saved; Port "70000" → line; SSH port cleared → line (not 22 saved).
