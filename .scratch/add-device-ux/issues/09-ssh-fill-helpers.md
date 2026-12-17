# 09: SSH: no paste of user@host:port, no ~/.ssh/config suggestions, no Browse for the key

**Status:** needs-triage

## What happens

- Users copy `deploy@10.20.4.12:2222` or `ssh -p 2222 deploy@host` from chats and docs. Pasting it in Host keeps the whole text as the host.
- Import from `~/.ssh/config` exists in the dock, but the dialog does not use the config at all: typing a Host alias the config knows fills nothing (user, port, IdentityFile, ProxyJump).
- Key file is a text field: no Browse…, no list of `~/.ssh/id_*`.
- User is empty: the local login name is the usual answer and could be the placeholder (and used when left empty, as `ssh` does), or at least suggested.

## What to build

- Host field: a paste (or typed text) of `user@host[:port]` or an `ssh …` command splits into User, Host, Port; say "Filled user and port from the address" once.
- Host field suggestions from `~/.ssh/config` Host entries; picking one fills user, port, key, Jump Server (when it names a Device) and sets Source like Import does.
- Key file: Browse… (file dialog starting at `~/.ssh`) and a menu of the `~/.ssh/id_*` that have a `.pub`.
- User placeholder = local login name. Whether an empty User means that name (as OpenSSH) is a decision; today `validate_all` refuses it.
