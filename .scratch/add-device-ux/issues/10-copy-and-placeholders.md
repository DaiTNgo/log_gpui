# 10: Copy and placeholders

**Status:** needs-triage

## What happens

Every section has a grey line, most saying how the page works rather than what to do. Together they make the dialog read like documentation. Specific ones:

- Connect with: "The rest of the page follows the choice." (the page shows it).
- Default Logs: "A glob that matches nothing still shows." (unclear to whom and where).
- Variables: placeholder `log_dir = /srv/api/logs` in monospace looks like a filled value (screenshots 2, 4); the rule line ("a name is letters, digits, - and _, and not args, device, user or only digits") is shown always, though it only matters on a mistake (the not-kept lines already say it then).
- Browser program: "Chrome or Edge"; Test: "Chrome, Edge or Brave". Pick one list.
- Browser: Host empty means 127.0.0.1, said in the help, not shown in the field; Path empty means "the one found", not shown either.
- The profile paragraph (Chrome 136, --user-data-dir) is a block of grey text between two buttons.
- Serial and Telnet greyed with no reason visible in the dialog.
- Host and User have no placeholder.

## What to build

- Drop meta lines; keep a help line only where it tells the user something they would otherwise get wrong (Telnet warning, open-port warning, Wi-Fi port vs pairing port).
- Variables: placeholder `name = value` (and the example in the help), rule line only when a line is not kept.
- Placeholders: Host "10.0.0.5 or host.example.com", User = local login, Browser Host "127.0.0.1", Browser Path = the path found (or "Chrome not found").
- The profile note: a small "About the profile" disclosure under Open a browser.
- Serial/Telnet: hover text "Not built yet".
