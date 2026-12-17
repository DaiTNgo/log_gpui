# 05: The Create dialog shows every section at once

**Status:** ready-for-agent

## What happens

For SSH the dialog is Connect with, Address, Sign in, the asks switch, Route, Default Logs, Variables, Tags, Agents: about two screens. To add a host the user needs only the first three. The rest are things a user sets later or never (Variables, Agents), and they bury the Add decision under explanatory text. The ADB and Browser pages are the same length again.

The change rejected a *smaller* dialog (one form to maintain). This ticket does not split the form.

## What to build (needs a decision)

Option A: one disclosure, "More settings" (Route, Default Logs, Variables, Tags, Agents), closed in Create and open in Edit; same sections, same code, `mode` decides only the initial state. It opens by itself when Duplicate seeds a value in one of them or when an error names a field in it.

Option B: a short section index at the left of the card (Connection · Sign in · Route · Logs · Variables · Tags · Agents) that scrolls to each; nothing hidden.

Option C: leave as is.

Recommended: A, since it keeps one form and only changes what is open first.

## Comments

2026-12-18, decided by the user: option B. A section index at the left of the card (Connection · Sign in · Route · Logs · Variables · Tags · Agents, only the sections the current kind shows) that scrolls the body to each and marks the one in view; nothing hidden or collapsed. Same in Create and Edit, since the sections are shared (`sections(w, key, mode)`); in Edit it sits left of the form on the Device tab. The card may need to grow wider than `DIALOG_W` 680 to fit it, or the index takes ~140 pt from the body.
