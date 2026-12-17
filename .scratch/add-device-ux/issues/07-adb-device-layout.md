# 07: ADB: two alternatives as four fields; the list below what it fills

**Status:** needs-triage

## What happens (screenshots 3, 4)

- Name, Serial (USB), Address (Wi-Fi), Port are four equal fields. USB and Wi-Fi are alternatives, but nothing says "fill one"; Port 5555 is filled even for a USB device.
- "Devices adb sees", which fills these fields, comes *after* them. The natural first move (pick the phone) is the second thing on the page.
- A row of the list has no hover or picked state shown in the screenshot; after a press nothing marks which device the form now points at.
- Pair with code…: a full-width button that looks like an input. After a successful pair the Address/Port are not filled, and the hint explains that the connect port differs from the pairing port, leaving the user to find it.
- `adb` missing or the server down: the list shows the error, but no action (e.g. "Set adb path in Settings").

## What to build

- Order: Name, then "Devices adb sees" list first, the picked row marked (check + accent) and the form's serial/address shown as read-only summary under it; "Enter by hand" reveals USB serial **or** Wi-Fi address+port (a two-way switch), not both.
- Port only with Wi-Fi.
- Pair with code: a normal-width button. After `adb pair` succeeds, look for the device in mDNS (`adb mdns services`) and fill Address and Port with its connect endpoint; say so in the note.
- An error state with its fix as a link.
