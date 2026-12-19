# 0025. Agents Work In An Agent Group And May Do What The User Can

## Context

The MCP Server (ADR-0023) lets an agent read rows and run a Command by its `id`. Three things kept an agent from doing real work in the app:

- `run_command` takes no arguments, so every Command that opens a dialog (Open Files…, Add Device…, Go to Time…, Select Theme…) is a dead end, and Filter, Bookmarks, Markers, columns, Devices, Log Formats and Settings can be neither read nor changed.
- Every Command acts on the tab shown. An agent looking into a log changes the user's screen, and the user changing tabs changes what the agent acts on.
- A Log Space has one tab, one Filter and one Search, so the agent and the user cannot look at one log in two ways.

The user wants an agent to be able to do everything in the app, and to look into a problem while the user goes on working in the same window.

## Decision

**An Agent Group per agent.** An agent opens an **Agent Group**: its own tabs, drawn together in the tab bar under the agent's name, as a browser draws a tab group. The group is a place to work beside the user, not a limit on what the agent may do. `open_group` gives the group's id and the agent sends it with its later calls; the server keeps no MCP session, so an agent that reconnects takes its group up again. The group stays, marked idle, when the agent disconnects, and is not kept across restarts. At most four groups of eight tabs each.

**An Agent Tab is a view of its own.** An **Agent Tab** has its own Search, Filter, Time Range, columns, selected line and Focus Tabs over the Log Space's shared lines, also on a Log Space the user has open. A tab is therefore known by (Log Space, file, view), no longer by (Log Space, file) alone, and "one tab per Log Space" becomes "one per group". The agent works in an Agent Tab without it being shown. The docks, the Bottom View's layout and the Inspector's place stay the window's.

**Every changing call names its target.** A call that changes something gives an Agent Tab's id, or `user` for the tab the user is looking at; with neither it is refused. An agent asked to look into something from the start works in its group; asked to change what the user is looking at, it says `user`.

**Three levels of permission, and within them everything.** Reading (MCP Server on), "Allow control", and "Allow devices" (connecting a Device, Transfers, Terminal Commands), the last one also needing "Agents may use this Device" ticked on the Device. An agent cannot turn any of these on. Within them it may do what the user can: Commands of the whole window, Settings, Theme, Keymap, and Pause, Clear, adding and removing files and changing the Log Format of any Log Space. This replaces ADR-0023's "Terminal Commands are excluded" and its two levels.

**No shell text of the agent's own.** On a Device an agent runs only a named Terminal Command. Log lines reach the agent as data and may read like instructions; a list of named commands the user wrote bounds what such a line can cause.

**Commands take arguments.** A Command that asks the user something declares the arguments it needs; `list_commands` gives them and `run_command` takes them. A test fails for a Command that opens a dialog and declares none, so a new feature cannot be left out of the MCP Server. A call returns when the work is done (a file read, a Device connected), not when it started.

**The user sees what was done to their things.** When an agent changes the user's tab or something shared (Clear, a file removed, a Highlight Rule), the status bar names the agent and what it did, with Undo where there is one. Bookmarks and Markers belong to lines, show in every view, and say which agent made them. A Log Space an agent made is an ordinary Log Space, marked as made by an agent, and stays until the user removes it.

**Watching.** The user clicks an Agent Tab to watch it, and may change it: the last change stands, there is no lock. "Follow agent" on the group's chip, off at first, makes the window follow the agent; with it off the app never changes the tab shown for an agent. "Apply to my view" copies an Agent Tab's Filter, Search and columns to the user's tab.

## Considered Options

- **A copy of the Log Space for the agent**: rejected, a copy reads every file a second time and opens a second connection to each Device, and what the agent marks would not show in the user's Log Space.
- **A view the user cannot see**: rejected, the user wants to watch the agent work.
- **The group as the limit of what the agent may change**: rejected by the user; the three switches are the limit, the group is for working side by side.
- **A default target** (the user's tab, or the agent's last tab): rejected, a wrong default changes the user's screen in the middle of the agent's own work.
- **Moving tabs into and out of a group**: left out for now. The user's Filter belongs to the Log Space and is saved, an Agent Tab's is not; "Apply to my view" gives the user the result without converting between the two.
- **Shell text on a Device**: rejected, one wrong command on a real Device cannot be undone.
- **A tool per feature** instead of Commands with arguments: rejected, thirty or more tools to keep in step with the app by hand.

## Consequences

- The work that computes Search, Filter and a Focus Tab's lines moves off the window's signals onto a view, so it runs for a tab that is not shown. The Search cancel counter and the writer of `spaces.json`, one each for the whole app today, are kept per view.
- An Agent Tab not shown follows rule 44 like the user's tabs: between calls it is a Warm or Dormant Tab, and it reads only while a call runs on it; an agent that must keep listening turns on Watch (`watch` of `open_tab`), within the same limit of three as the user (ADR-0026). Each view with a Filter costs memory by the line, which is why groups and tabs are capped.
- With Allow control an agent can Clear a Live Log Space or change Settings while the user looks elsewhere. The status bar's note and Undo are what the user has; Clear cannot be fully undone.
- The user's tab still forgets its selected line and scroll on a tab switch; only Agent Tabs keep the selected line.

- **Exception (ADR-0039, 2026-12-19):** the Log Terminal of a Terminal Log Space is out of the MCP server's reach. An agent may read its lines like any Log Space's, but no permission level lets it make a Terminal Log Space, type into a Log Terminal, start, restart or stop its commands, or read its history: a log line can read like an instruction, and a command on this computer cannot be undone. A test fails if a Command that touches the Log Terminal is registered.
