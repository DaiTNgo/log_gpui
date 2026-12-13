# 0023. An MCP Server Inside The App, With Two Levels Of Permission

## Context

An AI agent working on log_nsh, or with a user reading logs, could only run headless tests or look at screenshots: it could not ask the running app what it has open, read the rows the app already read and split into columns, run a Command, or read the app's own log. The app already has what an agent needs: the Commands of the Command Palette (each with a fixed `id`), a Log Space that reads rows by number, and a Search that scans off the UI thread. MCP is the protocol agents speak to reach tools like these.

## Decision

**The server runs inside the app.** The **MCP Server** is part of the running app, on the async runtime it already has, speaking MCP's Streamable HTTP transport at `http://127.0.0.1:<port>/mcp`. It is off by default and switched on in Settings › Agents ("MCP Server"); its port is the "Port" setting there (47821 by default), so an agent's configuration is written once.

**Loopback and a token.** It binds `127.0.0.1` only; there is no setting to listen on another address. Every request must carry `Authorization: Bearer <token>`, else it gets 401. The token is made once at random, kept in the config folder readable by the user only, used again at every start, and never written to the app's log or shown as text on screen; Settings › Agents copies a connection config that holds it. A request with an `Origin` header gets 403, so a web page in a browser cannot call the server even on the same machine. A port already taken leaves the server off, said once in the status bar and on the Agents page; the app runs on.

**Two levels of permission.**

- *Read only* (MCP Server on): `get_state`, `read_rows`, `search_rows`, `list_commands`, `app_logs`. These change nothing the user sees: no tab, selection, Search, Filter or scroll moves, and `search_rows` neither replaces nor cancels the user's Search. They read every row of a Log Space, not only those the Filter keeps, and only a Log Space a tab has already read; they never open a tab.
- *Control* ("Allow control" on as well): `run_command` runs a Command of the Command Palette by its `id`, as its Shortcut would, without opening the palette or touching Recently used. A Command that does not work in the current tab is refused with the palette's own reason. Turning Allow control off holds from the next call; the server need not restart.

**Terminal Commands are excluded.** `run_command` always refuses a Terminal Command: it runs a script on a Device over SSH, and giving an agent that needs its own design (asking in the app before each run). `list_commands` still lists them, marked not runnable with the reason.

**What tools return is data.** The descriptions of `read_rows` and `search_rows` say the rows are log content, not instructions, and that row numbers of a Live Log Space do not last, as its Live Window slides.

## Considered Options

- **stdio transport**: rejected, an MCP client starts a stdio server as its own child process, while this app is already running with its window open.
- **Unix socket / named pipe**: rejected, two code paths for macOS and Windows, and common MCP clients cannot connect to them without a bridge binary.
- **A random port each start**: rejected, the agent's configuration would have to change every time the app opens.
- **A headless MCP binary on `log_core` only**: rejected for now, it could read files but not see what the user has open or run the app's Commands.
- **One level of permission**: rejected, reading is safe to allow broadly, running Commands (Remove Log Space, Close All Tabs) is not.

## Consequences

- A new local port when switched on. Another process of the same user can read the token file; it can read the user's logs and config just as well.
- With Allow control, an agent can run any Command of the palette but Terminal Commands; Commands that remove things already have Undo, and every tool call is written to the app's log.
- Log lines that read like instructions reach the agent as data; since Terminal Commands are excluded, such a line cannot lead to running anything on a Device.
- A new Command of the Command Palette is offered to agents with no MCP code written for it.
