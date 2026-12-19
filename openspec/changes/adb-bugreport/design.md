## Context

`adb bugreport <path>` (platform-tools) runs `bugreportz -p` on the device, reads its progress lines, then pulls the zip it names. The app already has, after `adb-files`: shell v2 with stdout apart, `sync:` pulls shown as Transfers into the Download folder (Settings, `~/Downloads` by default, `name (1).zip` for a taken name), and opening Archives beside themselves (ADR-0028).

## Goals / Non-Goals

**Goals:** a bug report from a connected phone into a Static Log Space in one press, with its progress, cancellable.

**Non-Goals:** parsing `dumpstate` sections into columns; a bug report from phones older than Android 7.

## Decisions

### 1. Do what `adb bugreport` does, through the server

Run `bugreportz -p` over shell v2 on the Device's transport. Lines: `BEGIN:<path>`, `PROGRESS:<n>/<total>`, `OK:<path>` or `FAIL:<reason>`. Progress is shown in the Device's tab as "Taking bug report… 42%", then the zip at `OK:` is pulled as a Transfer "Bug report pixel-7" into the Download folder, named `bugreport-<device>-<date>-<time>.zip` as the phone names it. Then it is opened as an Archive into a new Static Log Space named after the zip, with the `bugreport-*.txt` entry ticked and the rest listed.

Not running the `adb` program: the app runs it only to start a server and to pair (ADR-0033).

### 2. Cancel and one at a time

Cancel closes the shell (the phone's `dumpstate` stops) and pulls nothing. While one runs, Take bug report is greyed on that Device with "A bug report is being taken". Losing the device during it fails it with "pixel-7 was lost while taking the bug report"; it is not retried by itself.

### 3. Old phones

When `bugreportz -v` fails or the device lacks the `bugreportz` feature, the action fails with "pixel-7 cannot make a bug report zip (Android 7 or newer is needed)". The text-only `bugreport` stream of older phones is not offered.

### 4. Where

Tab: a button next to the Logcat panel ("Take bug report"). Devices dock: an item in the row's right-click menu, shown only for a connected ADB Device. Command Palette: "Take bug report" for the Device of the current Log Space. The agent tools (MCP) are not given it in this change.

## Risks / Trade-offs

- [Several minutes and up to hundreds of MB] → progress, a Transfer with its speed, and Cancel.
- [Personal data in the report] → it is the user's own phone and goes only to their Download folder; the app sends it nowhere.
- [Through an SSH Device, the zip crosses two hops] → as any pull; Transfers show speed.
