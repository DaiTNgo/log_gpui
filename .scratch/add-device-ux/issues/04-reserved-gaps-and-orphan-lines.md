# 04: Empty gaps reserved for notes; orphan lines

**Status:** needs-triage

## What happens

To avoid layout shift (memory: no shift on hover/tab switch), several notes keep a fixed height even when short or empty:

- `SIGN_IN_NOTE_H = 73` under Sign in: with ssh-agent the note is one line, so ~45 pt of nothing sits above the switch (screenshot 1).
- `NOTE_H` lines under Open a browser, Test, Pair with code: empty until pressed, so the Browser page has blank bands (screenshots 5, 6).
- "After a lost connection it reconnects by itself." stands alone under the switch, reads as a stray statement, not as the result of the switch.
- The body scrolls with no sign that more is below: the "Logcat" heading is cut by the foot in screenshot 3, with no fade or divider shadow.

## What to build

- Sign-in note: reserve the height of the tallest *one-line* note; the Key file field is a field, it may push (the user chose it). Or put the three notes in one line under the segments and the Key field below it.
- Button result notes: put the result on the same row, right of the button (`[Test]  Signed in as pi`), so no empty line is reserved.
- The reconnect line: make it the switch's second line when on ("…never reconnects by itself"), and drop the "off" sentence (reconnecting is the normal case and needs no words).
- A top/bottom fade or a shadow on the foot's divider while the body can scroll further.
