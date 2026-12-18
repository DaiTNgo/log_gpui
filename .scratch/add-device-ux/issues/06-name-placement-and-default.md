# 06: Name sits under "Address"; an empty Name is an error

**Status:** needs-triage

## What happens

- Name is the first field of the "Address" section ("Where the app reaches this machine"), side by side with Host. It is the Device's label, not part of the address; in Browser it shares a row with Host and Port, three equal columns.
- Name starts empty (decided) and Add with an empty Name says "A Device needs a name". For SSH the obvious name is the host (or `user@host`); ADB already takes the model.

## What to build

- Name on its own row at the top of the body, under Connect with, full width, with its own label; the address fields below under "Address".
- On Add, an empty Name takes a default instead of an error: SSH/Telnet the host (`free_name` if taken), Browser `browser-<port>`, ADB the model or serial. The placeholder shows that default live ("10.0.0.5" in grey) so the user sees what Add will use.
- Keep: a typed Name is never replaced (spec scenario "Name đã gõ").
