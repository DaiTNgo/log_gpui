# 12: After Add nothing offers the next step

**Status:** ready-for-agent

## What happens

Add closes the dialog, flashes the row 1.5 s and says "Added lab-1" (decided: no tab, no connect). Almost every user adds a Device to use it next; they must now find the row and double-click it. Combined with ticket 02 (no Test), the first sign the form was wrong comes only then.

## What to build (needs a decision)

Option A: the status "Added lab-1" carries an action "Connect" (and "Open Files" for SSH / "Open Logcat" for ADB), for a few seconds.
Option B: the foot has "Add" and a secondary "Add and Connect" (⌘⇧Enter).
Option C: leave as decided.

Recommended: A: it keeps "Add opens nothing" and costs one click for the common case.

## Comments

2026-12-18, decided by the user: option B. The dialog's foot has Cancel, "Add and Connect" (secondary) and Add (primary, unchanged: no tab, no connect). "Add and Connect" saves exactly as Add (same checks, same error line, same dock accent and filter clearing), then connects as a double-click on the row does: opens the Device's tab and connects (SSH: Shell; ADB: Logcat; Browser: its tabs). Key: ⌘/Ctrl+Shift+Enter. A save that fails keeps the dialog open and connects nothing; a connect that fails after a good save leaves the Device saved and shows the failure in its tab, as a double-click would. This changes the spec scenario "Add thành công" only for the new button: plain Add still opens no tab.
