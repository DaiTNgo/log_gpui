# Log Viewer Domain

Log viewer canvas, virtualized log streaming, and spatial grid layout.

## Language

### Spaces

**Project**:
The top-level investigation unit the user switches between. It holds Log Spaces and never shares state with other Projects.
_Avoid_: Workspace.

**Log Space**:
What one open makes inside a Project: the file, or the files opened together (several picked at once, a folder, a glob, or what is followed from a Device), shown as one canvas whose rows from all its files are interleaved by timestamp. It is exactly one of a Static Log Space or a Live Log Space. Its name, and each of its files' names, is suggested when opening and can be edited before adding or renamed later; a name already taken gets a number (payments 2, app 2.log). A file's name is how it shows in the list; its path is separate. There is no empty Log Space and no folder of Log Spaces: the list is flat, a one-file Log Space is one row, and a Log Space of several files has a chevron with its files one level below. Files can be added or removed later; removing the last one removes the Log Space. It stays in the sidebar when its tabs are closed and across restarts, with its files, Highlight Rules, Bookmarks, Scope and Filter (not its Search or Focus Tabs), until the user removes it; removing asks nothing and can be undone.
_Avoid_: Log File Space, file space, folder, New Log Space (there is no empty one to create).

**Source File**:
The file inside a Log Space that a row came from.
_Avoid_: Origin, input.

**File View**:
A single file of a Log Space opened on its own, showing only that file's rows.
_Avoid_: File tab, single view.

**Pinned Tab**:
A tab of the tab strip kept at its start. It moves in front of the other tabs, shows a pin in place of the close button, and stays when Close Others, Close to the Left/Right or Close All run and when `⌘W` is pressed on it; clicking its pin closes it. Like every tab, it is kept across restarts. The right-click menu of a tab also copies the path of a File View's file, shows it in Finder, and shows its Log Space in the sidebar.
_Avoid_: frozen tab, sticky tab.

**Source Column**:
The column in a Log Space's Parsed View that names each row's Source File, right after TIMESTAMP, in a Log Space of two files or more only. It is pinnable and filterable. Whether it shows, in the Main View and the Bottom View alike, is its switch in the Columns section, kept by the Log Space; a new Log Space takes it from the "Source Column" setting, which also sets it in any Log Space whose switch was never changed (ADR-0021).
_Avoid_: File column, origin column.

**Log Name Column**:
The column in a Log Space's Parsed View, right after the Source Column, that names each row's log: its Source File's name without a rotation suffix and then a compression suffix, by the rule that tells a Rotated File (`message.0` and `message.1` are both `message`, `db.log.1.gz` is `db.log`). What stands before the file name (a folder, `<server>:`) is kept, so the same name on two Devices is two logs. It is filterable and pinnable, hidden until turned on by its switch in the Columns section, which the Log Space keeps and which shows it in the Canvas and the Bottom View alike; a Filter on it holds while it is hidden. A File View has none.
_Avoid_: Stream, Stream Column (that is a Remote Command's stdout/stderr), file family, base name.

**Settings**:
The tab where every app-wide setting is changed, opened by the gear in the title bar or ⌘,. Its pages are Appearance, Log view, Live & remote, Memory, Agents, Keymap, Log Formats and Terminal commands. A change applies at once and is kept; a changed value can be put back to its default.
_Avoid_: Preferences, options, config window.

**Data Font**:
The font of the log rows and of all monospace text, and the size of the log rows, both set on the Appearance page of Settings (Data Font: a family name as installed on this computer, empty or not found: the IBM Plex Mono the app brings; Data Font Size: 8 to 32 pt). Rows grow in height with the size, columns in width. The UI text (IBM Plex Sans) and the Terminal keep their own font.
_Avoid_: Text size, editor font.


**Keymap**:
Which Shortcut runs which Command of the Command Palette, changed on the Keymap page of Settings and kept in `keymap.json` as the changed Commands only. A Command can have several Shortcuts; giving one a Shortcut another Command had moves it, and a default Shortcut the user already gave to another Command stays with that one (a new default never takes a key back). The jumps have one letter by default, ⇧ for the other way: `u` Bookmark, `w` Warning, `r` Break. A Shortcut without ⌘ or ⌥ works only while no text field has the cursor; a focused Log Terminal counts as one (`r` typed there goes to the running program, and in the Main View `r` keeps jumping to the next Break). The Fixed Keys (Esc, the arrow keys, ⌘C, ⌘1–⌘9, ⌘Tab) cannot be taken. The Focus Window keeps its own fixed keys.
_Avoid_: Keybindings, hotkeys.

**Command Palette**:
The floating box, opened with ⌘K, that runs any Command by typing words of its name. It shows only the Commands that work in the current tab, each with its Shortcut.
_Avoid_: Command bar, action menu.

**MCP Server**:
The server inside the running app that lets an AI agent (Claude Code or another MCP client) see what the app has open, read and search the rows of a Log Space, list the Commands of the Command Palette and read the app's own log. It is off until switched on in Settings › Agents, listens on `127.0.0.1` only at the port set there, and answers only requests that carry the app's token, never one sent by a web page. It has three levels of permission, each a switch only the user turns on: reading (MCP Server on), "Allow control" (running Commands, with their arguments, and changing Filter, Search, Settings and Log Spaces) and "Allow devices" (connecting a Device, Transfers and Terminal Commands, only on a Device ticked "Agents may use this Device"). Within the switches an agent may do whatever the user can, but for one thing: on a Device it runs only a named Terminal Command, never shell text of its own. Reading never changes what the user sees. Every call that changes something names what it acts on: an Agent Tab, or `user` for the tab the user is looking at (ADR-0023, ADR-0025).
_Avoid_: API, remote control, plugin, agent (that is the client, not the server).

**Agent Group**:
The tabs one agent works in, drawn together in the tab bar under the agent's name and one colour, and folded into one chip that spins while the agent works. It is a place to work beside the user, not a limit on what the agent may do: the agent looks into a problem there while the user goes on in their own tabs. An agent opens it through the MCP Server and names it in its later calls, so it takes it up again after reconnecting. It stays, marked idle, when the agent disconnects, until the user closes it; it is not kept across restarts. At most four at once, of eight tabs each. Its "Follow agent" switch, off at first, makes the window show whichever Agent Tab the agent last acted on; with it off the app never changes the tab shown for an agent.
_Avoid_: Agent session, agent window, sandbox, workspace.

**Agent Tab**:
A tab of an Agent Group: a view of a Log Space that is the agent's own, with its own Search, Filter, Time Range, Highlight Rules (at first as the user's Log Space has them: following the same Highlight Template, or a copy of its own list), columns, selected line and Focus Tabs, also when the user has a tab on the same Log Space. It shows the same lines as the user's tab (those arriving in a Live Log Space too) and reads no file again. The docks, the Bottom View's layout and the Inspector's place are the window's, not the tab's. The agent works in it without it being shown; the user may click it to watch, and may change it, the last change standing. "Apply to my view" copies its Filter, Search, Highlight Rules and columns to the user's tab of that Log Space. What an agent marks is not the tab's: Bookmarks and Markers belong to lines, show in every view and say which agent made them.
_Avoid_: Agent view, shadow tab, background tab.

**Static Log Space**:
A Log Space that is a fixed import of local files (Unpacked Files among them) or Remote Copies. It shows its local files as they are on disk and reads one again when it changes; it has no Live/Pause, Follow or Generation. It is made by choosing "Static" on the New Log Space switch, or by dropping files on the window with no dialog open: it is then created at once and named after the first file.
_Avoid_: Imported Log Space, imported space, snapshot space, read-only space.

**Archive**:
A `.zip`, `.tar` or `.tar.gz`/`.tgz` file, or a lone file packed by gzip, zstd, xz or bzip2, on this computer, dropped or picked like a log file. It is never added itself: opening it unpacks it beside itself (into a folder named after it, or, for a lone packed file, as that file without its suffix) and opens its Unpacked Files in a Static Log Space named after it. Only the entries picked are unpacked; an Archive inside it is unpacked as a file, not opened. Recognized by its first bytes, not its extension. A packed file downloaded from a Device is not an Archive. Recent remembers the Archive, not its Unpacked Files.
_Avoid_: Compressed file, bundle.

**Unpacked File**:
A local file the app wrote beside an Archive when opening it, keeping its name and folders from inside the Archive; when the Archive's folder cannot be written, it goes to the app's own folder instead and the app says where. It is the user's: shown, read and removed like any local file, never overwritten (a name taken gets ` (2)`) and never deleted by the app. The app remembers which Archive it came from only to use it again when that Archive (unchanged) is opened again, and to count it once when it is opened together with its Archive.
_Avoid_: Archive Entry, extracted file, archive cache.

**Live Log Space**:
A Log Space that follows files as they are written, on one timeline: Remote Files, Live Globs and Remote Commands on one or several Devices, and Local Live Files on This Computer (a place that only reads files, with a Clock Offset as a Device has), mixed freely. Each source carries its own Device, and the Log Space keeps, for each Device, its connection and its Clock Offset. A Device that drops or reconnects does so alone: only its files get the Break. Its Sources list says where each file comes from. Its files are read-only and keep receiving new lines while one of its tabs is the open tab; leaving the tab stops them but keeps the connection to the Device, unless the tab has Watch on or the Log Space has a Remote Command or a Browser Console tab (those keep reading while a tab of it is open). It is made by choosing "Live" on the New Log Space switch.
_Avoid_: Remote Log Space, remote space, tail space, SSH space, server space, remote tab.

**Local Live File**:
A local file in a Live Log Space, followed on This Computer: picked with the Open dialog of the system with Follow on, or named in "Follow output of a program…", where it may not exist yet (the tab waits for it). It has Generations and a Live Window like a Remote File, but no Clear: following starts at about its last Live Window lines, which are held in memory, and the oldest leave once the window is full. One with no recognised timestamp gets an Arrival Time. A file that starts with a UTF-16 byte order mark is not read: the app says "This file is UTF-16" and how to write it again as UTF-8.
_Avoid_: Tailed file, local remote.

**This Computer**:
The machine the app runs on, named by its operating system ("This Mac", "This PC"; "This Computer" on Linux). It is a place that reads files and runs what the user types into a Log Terminal, not a Device: it has no Connection Type, Settings, tab, Device Shell, Device Variables or Terminal, and no row in the Devices dock; its files are opened or followed from the Open picker (Open Files), in its this-computer section with the Open/Follow switch. The app runs on it only the commands the user types into a Log Terminal (ADR-0039, which supersedes ADR-0032 for them): nothing else, and nothing by itself. "Terminal…", another entry of that section, makes a Terminal Log Space. "Follow a browser…", another entry, takes the URL of a web app and follows its Chrome or Edge console in one step (it uses or saves a Device Browser, "Browser on This Mac", at `127.0.0.1:9222`, opens the browser or a tab there, and adds a URL Pattern such as `localhost:3000/*` to a Live Log Space). "Follow output of a program…", an entry of that section, shows a sample command for the system that writes a program's output to a file (`<your command> 2>&1 | tee -a <file>`; a UTF-8 form for Windows) and follows that file; the app never runs the sample. The user runs the program in their own terminal, or in a Terminal Log Space.
_Avoid_: Local Device, localhost, local machine, Local Command (removed: a Log Terminal runs what the user types, one command at a time; no command is saved as a source).

**Terminal Log Space**:
A Live Log Space of This Computer whose source is a Log Terminal, made at once, with no question and in the home folder, by "Terminal…" in the this-computer section of the Open picker. Its name is the command it runs ("npm run dev"), changed when another command starts, kept while the shell is idle, "Terminal" before the first command, and never changed by the app once the user renamed it. Its lines are the output of the commands typed into the Log Terminal; each command is a Run and a Generation, with a Break "▶ <command> · <folder>" above it and a Break "exit 0", "exit <n>" or "stopped · exit 130" at its end. Stopping a command never removes lines; only Clear does, with Undo. Its lines are kept on disk for this run of the app only and the Live Window caps them, dropping the oldest Runs whole; a restart empties it. It may also follow Local Live Files ("Add source…"); it has exactly one Log Terminal, and "Terminal…" always makes a new Log Space. It follows no Device and has no Bottom View Terminal. An agent reads its lines but can neither make one nor type into its Log Terminal (ADR-0025's exception, ADR-0039).
_Avoid_: Local terminal space, command space, shell space.

**Log Terminal**:
The source of a Terminal Log Space: one shell of the user (their login shell, or PowerShell on Windows) in a pty on This Computer, started in the home folder with the app's own shell integration (OSC 133 marks) and reading the user's rc files as always. A "Terminal" button on the top bar, where a Live Log Space has Sources, opens a panel that drops over the top of the Main View (an exception to "nothing floats over the window", chosen on purpose) in a normal size and a maximized one; it stays open until the button or ⌃` collapses it, and collapsed it blinks while the program waits for input. The panel never shows the log: it shows the prompt and the line being typed (the input of the Terminal, ↑ ↓ history of 100 lines, Tab completion, pinned chips), the state of the running command, the unfinished last line the program printed (`Password:`), and Stop. While a command runs every key goes straight to the program (⌃C, `r`, `y`, Enter) except Esc, the ⌘ shortcuts and ⌃`; ⌃Z is refused. Only the output between the marks becomes lines: ANSI codes are removed, a `\r` keeps the last form of a line, and a full-screen program (`vim`, `htop`) is not logged. A shell that gives no marks runs each line on its own. Nothing starts by itself; closing the last tab of its Log Space or quitting stops the shell and its command at once, without asking.
_Avoid_: Terminal (that is the Bottom View group of a Device), console, shell tab, Local Command.

**Arrival Time**:
The time given to a line of a Local Live File being followed, or of a Log Terminal, that has no recognised timestamp (a Log Terminal's line gets it when the line is completed, exact to the read): each new line gets the time the app read it, and the lines already in the file when Follow started get the Follow start time. The text of the line is unchanged. It orders the line on the timeline and serves Time Range, Go to Time and Time Delta; its TIMESTAMP cell shows it in muted italics and the file carries the flag "Arrival time" instead of "No timestamps". It is decided once per Generation at its first batch: if that batch has a recognised timestamp, the Generation keeps the old rule (a line without one is a Continuation Line of the line above), and no line of it gets an Arrival Time. It is kept while the tab goes Dormant and goes when the last tab of the Log Space closes. It is good to about 250 ms, since the file is polled, and a batch shares one time.
_Avoid_: Received time, read time, ingestion time, wall clock.

**Remote Command**:
A command run on an SSH Device whose output, stdout and stderr, is read in a Live Log Space like a file that is being written, shown as `<device>$ <command>`. It runs with no terminal and nothing typed into it; each execution is a Run.
_Avoid_: Remote script, Terminal Command (that is an action run from the Terminal), Log Command (that is Telnet's).

**Run**:
One stretch of a log that starts at a line and ends where the next one starts. A Remote Command's execution is one, from its start to its exit: a new Run starts a new Generation, except one resumed by time after the connection came back. A command typed into a Log Terminal is one too, from its start to its exit. In Compare a Run is cut from a Log Space by a Start Keyword (see Compare), whatever the Log Space is.
_Avoid_: Execution, process, session.

**Remote File**:
A file on a Device, in a Live Log Space, named by its server and its path on that server. A Remote File is either added by its path or brought in by a Live Glob. Edit… changes its path, Device or Starting Time in place: it keeps its place in the Log Space and its File View. Only the Starting Time changing reads the same file again and keeps its Markers; another path or Device makes it another file, so its lines and Markers go.
_Avoid_: SSH file, server log.

**Rotated File**:
A file on a Device that holds an earlier Generation of a Remote File: it sits in the same folder and is recognised by its name (`<name>.<N>`, `<name>-<YYYYMMDD>`, `<name>-<YYYY-MM-DD>`, with or without a `.gz`, `.bz2`, `.xz` or `.zst` suffix). A Rotated File is not a Remote File of its own: it shows as the Generations above the current file.
_Avoid_: Backup file, old log, archive log.

**Rotation Chain**:
The files of a Static Log Space whose names mark them as rotations of one file: `<name>.<N>`, with or without a compression suffix, or `<name>-<YYYYMMDD>` and `<name>-<YYYY-MM-DD>` (the same name rules as a Rotated File). By default the highest number is the oldest, as in logrotate; the direction of the numbering is set per Log Space. In Auto order a Rotation Chain is read file after file, oldest first, and then merged by time with the other files. In the file list it is dragged as one block. It is a notion of the Static Log Space: on a Device the same files are Rotated Files, shown as Generations.
_Avoid_: Log set, rotation group, Generation (that is a stretch of lines of one live file).

**Remote Copy**:
The content of a Remote File and the Rotated Files chosen, read whole once into the app's data folder and added to a Static Log Space as `<server>:<path>`. A Remote Copy is static and read-only: it does not follow the file on the Device until the user chooses Reload.
_Avoid_: Download, snapshot, cached file.

**Copy as one file**:
An action of a Live Log Space that writes every line its Live Window holds, in the order shown (the Filter does not count; lines outside the Scope were never kept, so they are not in it), Continuation Lines included, to one file `<Log Space name>-<YYYYMMDD-HHMMSS>.log` in the `copies` folder of the app's data folder, and opens it as a new Static Log Space with the same Scope. The text of each line is unchanged and nothing is added to it, so any editor reads the file. A hidden companion `<same>.log.sources` records the Source File of each line; when the app opens a `.log` that has a companion with one entry per line, the Source Column names the original Source Files and the Row Order is File, so the rows keep the order they were copied in. Without its companion the file opens as one plain file. It is written off the UI thread, with progress in the status bar.
_Avoid_: Export, Save as, Save output (that writes what one Remote Command printed), Snapshot.

**Live Glob**:
A glob on one Device, kept by a Live Log Space, whose matching files are the space's Remote Files, including files that appear after it was added. The glob may only be in the file name. Edit… changes its pattern, folder or Device in place: files that still match go on untouched, files that stop matching are removed (not Gone), new matches are added, and the dialog previews `+N files · −M files · K kept` first.
_Avoid_: Wildcard, watch, pattern, auto-add.

**Sources**:
The list of where a Live Log Space gets its lines, opened from the top bar of its tab: each Remote File, Live Glob and Remote Command, with its name, its Device, its path or command, the state of the Device's connection and the Device's Clock Offset. Each has a tick, which is the Scope's condition on that source: unticked, its lines are not kept (they leave the Main View and the Bottom View, and new ones are dropped as they come); ticked again, a Remote File is read again, while a Remote Command or other one-way stream only keeps its new lines. "Add source…" opens the file picker with this Log Space chosen. The top-bar button reads "2 of 3" while some are unticked. A switch "Times as in the file" is here too (see Clock Offset).
_Avoid_: Inputs, feeds, streams (a Stream is the output channel of a Remote Command).

**Clock Offset**:
A number of milliseconds the user sets for one Device in one Live Log Space (not for the Device itself), 0 by default, in steps of 100 ms from −1 hour to +1 hour, kept with the Log Space across restarts. The time of every line from that Device is its time in the file plus the offset for ordering on the timeline, Time Range, Go to Time and Time Delta; the time parsed in the Line Index is never changed. The TIMESTAMP cell of an adjusted line shows the adjusted time with the offset (`10:42:07.180 +1.20s`), and the switch "Times as in the file" in Sources shows and orders the lines by the original times, keeping the offsets. The app never sets or changes an offset by itself (L8). It shows, and it orders the rows, only when the Row Order is Time. ⌘Z undoes the last change.
_Avoid_: Time shift, skew correction, timezone (an offset beyond an hour is a timezone, out of scope), auto-sync.

**Row Order**:
A setting of each Log Space that decides how its rows are ordered: **Received** (a Live Log Space only: the lines in the order the app got them, the way `tail -f` and logcat show them; a tick's lines are sorted by their own time and then added at the end, so a build only adds rows at the end or drops them from the front), **Time** (merged by timestamp), **File** (one file after another, each in its own line order, in the order of the files of the Log Space) and **Auto** (a Static Log Space only: each Rotation Chain in File order, merged by Time with the other files). A Live Log Space starts in Received and a Static Log Space in Auto (ADR-0036). It is kept with the Log Space across restarts. The app records the order lines arrived in even in Time, so the user can switch back and forth; switching keeps the line being read and the selected line. Clock Offset shows and applies only in Time (the values set are kept). Received is the order of arrival of lines to the app, not an **Arrival Time**: Arrival Time is a time given to one line that has none of its own, and the Row Order of a Log Space does not give any line a time.
_Avoid_: Sort order, Sort by, ordering mode, Receive order.

**Late Line**:
A line, not a Continuation Line, whose own time is earlier than the newest time among the rows above it, so it shows out of time order: a Device that lags, or a clock that went back. Its TIMESTAMP cell is muted with ↩ and a tooltip says how late it is. It is shown in every Row Order that is not Time. Where rows are not in time order, Time Gap skips Late Lines, the Inspector's Time band shows negative values, Go to time goes to the first row from the top whose time is at or after the target, and the first and last time of the Log Space are its real minimum and maximum. A Late Line only says the time went backwards; it does not tell a line written late from a wrong clock.
_Avoid_: Out-of-order line, Delayed line, Straggler.

**Stopped Live Glob**:
A Live Glob the user has stopped watching: the files it already brought keep reading live, but it adds no new matching files until the user resumes it. Stopping is not Pause: lines keep arriving.
_Avoid_: Paused glob, frozen glob, disabled glob.

**Gone**:
The state of a Remote File that came from a Live Glob and no longer exists on its Device, or of a Browser Console tab that was closed. Its lines stay until the Log Space's last tab is closed; it is not brought back when the Log Space is opened again.
_Avoid_: Deleted, missing, stale.

**Recent Paths**:
The paths and Live Globs last added from one Device, offered again in the file picker. Kept per Device for the whole app.
_Avoid_: History, favorites, Bookmark (that keeps lines of a log).

**Recent Opens**:
What the user lately opened or followed through the file picker, local or remote, each with the files, Devices and Log Space it went into. One click on a Recent Open does the same again; changing it first goes through the picker.
_Avoid_: History, Recent Paths (those are per Device, offered while browsing one).

**Connect**:
What a double click on a Device in the Devices list does, as `ssh` does for a server: the app signs in and opens the Device's tab, for SSH with Device Files beside a Device Shell, as a terminal app does (ADB too once its Device Files are built; until then an ADB Device's tab shows what to read: its Logcat, with its buffers and app, and a command box); for Serial the port and for Telnet its Log Command, each to Follow; for Browser the list of the browser's tabs, to tick and Follow or to match with a URL Pattern. Connecting reads no log by itself; the user then picks what to read. A Device that asks a Sign-in Prompt asks it while connecting.
_Avoid_: Follow Device (its old one-click action, gone), open, attach.

**Device Files**:
What a connected SSH or ADB Device holds, shown in its tab: the folders and files at a path (with Logcat listed first for ADB). Only those two Connection Types have Device Files. The user ticks files or types a path, a glob or a command, chooses a Log Space (a new Live Log Space named after the Device, or one already open), and Follows them there, or opens a Remote Copy. Over SSH and ADB it also moves files both ways (see Transfer), makes folders, renames and deletes.
_Avoid_: Remote browser, SFTP panel, file manager.

**Device Shell**:
A plain shell on a connected SSH or ADB Device in its tab: `ssh` for SSH, `adb shell` for ADB. Only those two Connection Types have one. What it prints is not a log and goes into no Log Space. Over SSH, Device Files can follow the Device Shell's folder.
_Avoid_: Terminal (that belongs to a Live Log Space and makes log lines on purpose; its `!` lines have a shell of their own on the Device, apart from the Device Shell, shown as lines), console, session.

**Transfer**:
Copying a file between this computer and a Device: an upload into the folder shown in Device Files (by button or by dropping files on it), or a download to `~/Downloads` or a chosen folder. Over ADB these are `adb push` and `adb pull`, and an APK can be installed. Transfers of a Device are listed with their progress, until cleared, in the Transfers panel of the Device tab's right dock. A downloaded file is an ordinary local file; it is not a Remote Copy.
_Avoid_: Sync, SFTP job.

**Live Window**:
The newest lines a Remote File, Remote Command, Browser Console tab or Local Live File holds, up to a set number of lines, so a tab followed for days uses no more memory than when it started; only lines inside the Scope are held and counted. Lines older than the window are no longer shown; only a Remote File's can be read again, by Open in full.
_Avoid_: Buffer, cache, history limit.

**Remote Cache**:
Where the lines a Remote File or Remote Command received, inside the Scope (lines outside it are never written), are kept on the user's disk while a tab shows it, read through a Line Index like a local file. It lets the text stay out of memory and lets a Dormant Tab show its lines again at once. It goes when the file leaves its Log Space, when no tab of that Log Space is open, and when the app quits; it is never a saved copy (that is a Remote Copy).
_Avoid_: Mirror, download, local copy.

**Device**:
The saved details for reaching one machine, or a program on it such as a browser, by one Connection Type; what its tab offers depends on that type. Over SSH: address, port, user, how to sign in (key, password, or ssh-agent (SSH_AUTH_SOCK, 1Password, Secretive, a chosen socket; on Windows System/1Password mean the OpenSSH agent pipe and Pageant is also offered), optionally followed by questions the server asks such as a one-time code), and optionally a Jump Server. Over ADB it keeps the device's serial, its address and port for Wi-Fi, and the Logcat buffers a new Logcat starts with; the app a new Logcat reads is its Device Variable `package`. Over Serial, Telnet or Browser it keeps what that type needs (see Connection Type). A Device may carry tags and Device Variables. Devices are shared by every Project and listed flat, by name, with nothing nested under them; a filter by name, address, Connection Type or tag finds one. In that list a click opens the Device's tab on its Settings, a double click Connects, and a right click opens its menu: Duplicate (a new Device with the same settings, named "<name> copy", opened on its Settings; a saved password or passphrase is not copied), Copy address, and Delete Device… (asked on the row, as Device Settings' Remove asks, with the same result). Nothing in that menu connects or disconnects.
_Avoid_: Server (its old name), host, machine, connection, remote, SSH profile, session, Device Group (removed: Devices are not foldered).

**Connection Type**:
How the app reaches a Device; each Device has exactly one. SSH reads files and runs Remote Commands on a machine. ADB reaches an Android phone, tablet, TV box or emulator over USB or over Wi-Fi (Wireless debugging), reads its Logcat and its files. Serial reads a Serial Stream from a port. Telnet signs in with a user and password sent unencrypted and runs a Log Command. Browser reaches a Chromium browser (Chrome, Edge, Brave) at the `host:port` of its debugging port and reads the Browser Console of its tabs; the browser is started by the user with that port open, or by the app with a profile of its own, kept between runs; quitting the app leaves that browser open.
_Avoid_: Protocol, transport, session type.

**Logcat**:
The log an Android Device keeps through ADB, read live from the buffers ticked for it (main, system, crash, events, radio), optionally only for one app, chosen where the Logcat is followed and kept by it (the Device's `package` is only the default). It reads one app by the app's uid, so its lines go on after the app crashes and starts again. Each line keeps its own time (with its year, on the Device's clock), level, tag, process id and thread id. It is followed from the Open picker's Android devices (one step: the Device is saved if new, connected and followed) or from the Device's tab, sits in a Live Log Space like a Remote Command, and after a lost connection goes on from the time of its last line, with a Break.
_Avoid_: Android log, adb log.

**Browser Console**:
What the tabs of a Browser Device write to their console, read live: `console` calls, uncaught errors and rejected promises, and the browser's own messages (network failures, CSP, deprecations). Network requests are not part of it. Each browser tab is one source, with its frames and dedicated workers, named `<device> › <host/path>` from its URL when it was followed; going to another page keeps the source and draws a Break. When the app opens again or the browser comes back, each source finds its tab again by URL and waits, keeping its lines, until one is open. Each line keeps its own time, level and `file:line`, and an error's stack is its Continuation Lines.
_Avoid_: Console (alone), DevTools log, JS log.

**URL Pattern**:
A pattern on the URLs of a Browser Device's tabs, such as `localhost:3000/*`, kept by a Live Log Space: every tab whose URL matches is read as a Browser Console source, including tabs opened after it was added.
_Avoid_: Live Glob (that matches files), tab filter, URL filter.

**Serial Stream**:
Whatever a Serial Device prints on its port (port, baud rate, data bits, parity, stop bits, flow control), cut into lines. A line with no time of its own gets the time it arrived. Only one app can read a port at a time.
_Avoid_: UART log, console output, COM log.

**Log Command**:
The command a Telnet Device runs after signing in, such as `logread -f`, whose output is the log. It is the command Device Files offers first; another can be typed.
_Avoid_: Startup command, tail command.

**Quick Connect**:
Adding a Remote File by typing `user@host[:port]:/path` in one field. It reuses a matching SSH Device or saves a new one. Typed without a path, it opens the file picker at `/var/log/` on that Device.
_Avoid_: Ad-hoc connection, temporary server.

**Sign-in Prompt**:
A question the server asks while signing in (keyboard-interactive), such as a password or a one-time code, shown to the user as asked. Answers are never stored.
_Avoid_: 2FA dialog, OTP box.

**Jump Server**:
A Device that the app connects through to reach another Device that is not directly reachable. It is always a saved SSH Device, chosen under Route in the form of the Device that goes through it; the form's Route menu also offers "Add new Jump Server…", a small panel (host, port, user, name, how to sign in) that saves the new SSH Device at once and chooses it, so the user need not leave the form to Add it first. The new Device is an ordinary Device; the choice is a draft of the form like the rest, kept by its Save or Add.
_Avoid_: Bastion, proxy, jump host.

### Live

**Follow**:
A view switch that keeps the newest line in sight: while it is on, the view scrolls to each new line as it arrives. Turning it off leaves the view where it is while new lines keep arriving.
_Avoid_: Tail, auto-scroll, stick to bottom.

**Pause**:
A switch that stops a Log Space from taking in new lines from its files. While paused, the view, Filter and Bottom View do not change.
_Avoid_: Freeze, stop, tail off.

**Watch**:
A switch on a Live Log Space's tab, from its menu or the status bar, that keeps the tab reading while another tab is shown, instead of stopping as a tab left does. A tab with Watch is never Warm or Dormant, shows the Watch sign, and counts the new lines of LEVEL ERROR and above (whatever its Filter) since it was last seen, in red beside the sign. At most 3 tabs have Watch at once; it is kept with the tab across restarts and goes when the tab closes. A Live Log Space with a Remote Command or a Browser Console tab reads this way on its own, shows the same sign, has no switch and is not counted in the 3.
_Avoid_: Background, keep alive, pin, follow in background.

**New Lines Sign**:
The mark on a Live tab left without Watch, saying one of its files grew since it was left. It is learned from the files' sizes alone, every few seconds, never by reading a line, and goes when the tab is seen. A tab shows one sign at most: Compare, then Watch, then New Lines, then the Live dot.
_Avoid_: Unread badge, notification dot, activity indicator.

**Break**:
A labelled divider drawn between two rows where a file's lines stop being continuous, such as when the file was rotated or truncated, or the connection to its Device was lost and regained, or a browser tab reloaded or went to another page. It is not a row: it has no line number, is never a Match, never passes or fails Filter, and is never copied.
_Avoid_: Gap row, separator line, marker.

**Generation**:
The stretch of a live file's lines between two rotation or truncation Breaks. Line numbers start again at 1 in each Generation, matching the file on disk or on its Device, and a line is known by its Generation and line number. The older Generations of a Remote File can also be read from its Rotated Files on the Device; the Generation just before the current file is the newest Rotated File. Those of a Local Live File stay readable after it is rotated or replaced, until its tab goes Dormant.
_Avoid_: Segment, epoch, rotation.

**Starting Time**:
Where reading a Remote File begins, instead of its last lines: a time on the clock of the file, or a span such as `1h` counted back from the newest line of the file.
_Avoid_: Since, offset, time filter (a Time Range is a Filter; the Starting Time decides which lines are read at all).

**Terminal**:
The one Terminal of a Live Log Space that follows an SSH or ADB Device, a group of the Bottom View that only such a Log Space has and that holds exactly one Terminal (none is added), opened with ⌃`, for causing log lines while reading them, in the manner of an agent CLI rather than a raw shell. A Static Log Space, a Live Log Space of local files only, and a Terminal Log Space (its Log Terminal is another thing), and one that follows only a Device without a Device Shell (Serial, Telnet, Browser) have none: no tab, ⌃` opens nothing, and the Command Palette offers none of its commands. A line starting with `/` runs a Terminal Command; a line starting with `!` runs a shell command on the Terminal's Device (the Log Space's only Device, or the one chosen as rule 52 says), whose name the prompt shows ("prod-2 ›", faint with "(offline)" while the connection is lost). Every `!` line on one Device runs in the Terminal's own shell there, one per Log Space and Device: the user's login shell, started with its rc file on a terminal of its own (as the Device Shell is), so its folder, variables, `export`, `source`, aliases and functions stay from one command to the next; the prompt says its folder ("prod-2 ~/app ›"). While a command runs, the prompt names its program ("docker ›") and Enter sends what is typed to it as its input (a `!` typed first is dropped, `!!` sends one): the Device's terminal echoes it, a password not, and it is never kept in ↑↓. The console stays a list of lines, so full-screen programs and jobs in the background are for the Device Shell. The shell lives until the Log Space is closed or goes Dormant, or the app quits; nothing of it is written to a file, and its history file on the Device is not written. A shell that died (the connection lost, `exit`) is started again by the next `!` line in the folder it was in, and the console says its variables and aliases were lost. Stop is a ⌃C on that terminal; a command that ignores it 2 seconds gets the shell killed, to be started again. A login shell that is not POSIX (fish, csh) has none: each line runs on its own, and the console says so once. Terminal Commands never run in it (rule 52). Tab on a `!` line completes its last word from the Device, in that shell when it is free: a command's name (its aliases and functions too) where one goes, else a file's; one name is put whole, several put what they share and open a list. After each, its result line names the lines the command caused in the Log Space ("12 new lines in api-prod"); a press on that count shows the first of them still held as the current line. A right click on the console offers Copy (while text is selected), Copy all and Clear. The lines typed are recalled with ↑ ↓ during this run of the app only and never written to a file. Like every group of the Bottom View it is in the first column by default and can be put in another column or opened in a window of its own; on a Log Space without a Device its split half is not drawn and its own window says there is nothing to run commands on, and it comes back to its place on a Log Space that has one.
_Avoid_: Shell, console, SSH session, Remote Command (that is a source of log lines), Log Terminal (that is the source of a Terminal Log Space).

**Terminal Command**:
A named action run from the Terminal with `/` and its arguments, such as `/launch home` or `/restart api`, each with its own Shortcut. It comes from one of three places: built into the app (`/launch`, `/bookmark`, `/clear`, `/help`), whose names no other command can take (one that tries is not read, and the Commands dock says why; a Project changes what `/launch` runs with its `launch` script instead), the user's own (kept with the app, in every Project), or the Project's (`.logviewer/commands.toml`, shared by whoever opens the Project); of the same name, the Project's hides a Command Set's, which hides the user's. It is written once and runs on a Device, never on this computer: the one a Live Log Space follows, or in one of several the Device of the selected line (rule 52); its script is sent over that Device's connection each time and never installed on the Device. It names the Connection Types it runs on and is not offered on a Device of another type. It may use its arguments and Device Variables, ask before running, and be pinned to the Terminal's input row; a pinned one runs on a click, and a right click offers Run, Edit… (the Commands dock and the command; not for a built-in) and Unpin. Its Shortcut runs it from anywhere in a Log Space that has a Terminal, without taking the focus from where the user is reading; where no Terminal is, its Shortcut runs it in its Commands tab, as a double click in the Commands dock does. The Command Palette offers it too.
It is also run from where it is managed, needing no Log Space open: in the Commands dock a click opens it in its Commands tab to edit it and a double click runs it there, as a Device's row in the Devices dock. Run that way it runs on a Device chosen for it, never on the Device of the Log Space shown: the one Device it can run on (those saved whose Connection Type runs commands, within its Command Set's Devices), else the one picked from a "Run on" list, connected ones first, asked on every double click (Esc runs nothing); none says why. A Device not connected is connected first, without opening its tab or its Shell, its Sign-in Prompt and host key asked where the command runs; closing the Commands tab lets go of that connection when nothing else uses it. What it prints shows only in the result view of its Commands tab, never in a Device's Shell or a Log Space's Terminal. The Commands tab has two views, as a Device's tab: the form that edits it, and the result view (the command, its Device, where it is, Run again and Stop, then each step's command line and what it printed; Copy, Copy all). The tab keeps its Device and the values typed last for Run again, for this run of the app. The values it takes are asked in the result view; a step that only has a meaning in a Log Space's Terminal (`/bookmark`, `/clear`, `/help`) is skipped with a note; a step that fails stops the rest.
_Avoid_: Slash command, macro, alias, Device script, remote script (it lives in the app, not on the Device).

**Device Variable**:
A named value kept with one Device, such as `log_dir = /srv/api/logs`, that a Terminal Command uses so that one script serves Devices that differ only in such values. Along with them a command can use the Device's name and user.
_Avoid_: Environment variable (that is the Device's own shell), per-Device script, Device-specific command.

**Command Set**:
A named file of Terminal Commands, used in the Projects chosen for it and run on the Devices chosen for it (none chosen: every Device). "My commands" is in every Project; the Project's own `.logviewer/commands.toml` is in that Project only. Managed in the Commands dock; a click on a command edits it in its Commands tab, a double click runs it there. Run from there, a command of a Set limited to some Devices is offered only those.
_Avoid_: Command group, command library, profile.

**Full Read Limit**:
The most lines one Open in full reads, one value for the whole app.
_Avoid_: Max lines, cap.

### Views

**Line Index**:
What the app keeps of a file instead of its text: where each line starts and, per line, its timestamp, level, Parent Line, Generation and the values of its filterable columns. A line's text is read again from the file when it is shown.
_Avoid_: Cache, buffer, preload.

**Indexing**:
Reading a file for the first time to build its Line Index, in the background with progress and able to be stopped; the lines indexed so far can already be used.
_Avoid_: Loading, parsing, import.

**Index Cache**:
A file's Line Index kept on the user's disk after Indexing, when Indexing took a second or more or the file is 64 MB or more, so the next open of the same file, read with the same Log Format and Detected Fields, takes it instead of Indexing the file again and indexes only what was written since. It is taken only while the file is still the one indexed (same identity, size, first and last bytes); a file replaced, cut shorter or rewritten is indexed from the start. It has a limit (1 GB by default, the files of the open tabs always kept) and a switch in Settings; it goes with its Log Space and, at start, when no saved Log Space reads the file or it was not opened for 14 days. Deleting it is always safe. A view never reads it: the Line Index in memory is built from it, then kept up to date as Indexing would.
_Avoid_: Index file, persisted index, saved index.

**Scan**:
Reading the text of every line again in the background for something that needs it (Search, a Custom Value, a new Detected Field, another Log Format), with progress and results that show as they are found.
_Avoid_: Search job, background search.

**Dormant Tab**:
A tab whose lines are not read: not yet since the app opened (the tabs open at quit come back Dormant, but for the one shown), or let go when the user left it and it no longer fit in the Warm Tab Budget. It keeps its Filter, Focus Tabs, Search Expression, place, Markers and Bookmarks (Focus Tabs and Search Expression for the run of the app only), and is read again when chosen; its Remote Files show the lines in their Remote Cache at once and read only what is new. A Live Log Space that also follows a Local Live File, a Browser Console or a Logcat lets all its lines go when it becomes Dormant and follows its sources again when chosen.
_Avoid_: Unloaded tab, sleeping tab, lazy tab.

**Warm Tab**:
A tab the user just left whose files keep their Line Index in memory, within the Warm Tab Budget. It reads nothing until chosen again; then it shows at once and reads only what was written to its files meanwhile. Past the budget the tab left longest ago becomes a Dormant Tab. Its Remote Files keep their Line Index over their Remote Cache, their sources Paused.
_Avoid_: Cached tab, background tab, kept tab.

**Warm Tab Budget**:
The most memory every Warm Tab may keep, one value for the whole app (512 MB by default). Off (0) makes a tab Dormant as soon as it is left.
_Avoid_: Tab cache size, memory limit.

**Parsed View**:
The one view of a log, the Unified Canvas: its lines split into the columns of the Log Format the Log Space reads with (Auto-detect's TIMESTAMP, LEVEL, MODULE, MESSAGE when there is none), with Search, Markers and Highlight Rules. It always shows every kept line (every line inside the Scope; ADR-0040), and the columns switched on in the Columns section, the same ones in the same order as the Bottom View below it: the format's columns in its order, Source right after TIMESTAMP, Detected Fields switched on, MESSAGE last (TIMESTAMP and MESSAGE always; Source only for a Log Space of two or more files, Stream only for a Log Space with a Remote Command; a column the format does not have never; ADR-0022), scrolling sideways when they do not fit; Filter narrows only the Bottom View below it (ADR-0021, ADR-0040). There is no other view of the lines (ADR-0018).
_Avoid_: Raw View, table view, grid view.

### Marking

**Marker**:
A color the user puts by hand on text they selected within one cell of one line of one file (any cell: TIMESTAMP, LEVEL, MODULE, a field, MESSAGE; or the Inspector), so it stands out when reading or in a screenshot. It sits on the characters of the stored line, so the Inspector paints the same ones. It never spans lines: a stretch of lines is kept as a Bookmark. Selecting text never opens anything: `M` paints it in the color used last (`M` again changes to the next color), "Mark here" in the Selection Menu paints it in a chosen color, and "Color…" there or Color Selection (⌘⇧H) opens the color bar.
_Avoid_: Tag, annotation, Bookmark (that keeps whole lines).

**Line Selection**:
Whole lines selected by clicking or dragging in the Gutter of the view or the Bottom View (Shift extends, ⌘ adds). It is apart from selecting text in a cell, the only other kind of selection (text never runs from one cell or line into another): it is for copying lines (⌘C when no text is selected) and making Bookmarks, never for colors or Filter. A right click on a line outside it replaces it with that line, without Undo.
_Avoid_: Row selection, multi-select.

**Bookmark**:
One or more lines of a Log Space kept together with a note, as proof of what happened, in an order the user arranges. Made from a Line Selection with `B`, the `+` the Gutter shows on hover, or the Line Menu; lines can be added later and single lines removed. The lines of the Bookmarks show a bar in the Gutter. Its card shows its lines as stored (whatever columns show), a click on one goes to it, and its time is followed by how long its lines span (Δt). A line that left the Live Window, or that a narrowed Scope dropped, stays in it as "no longer held"; a line outside the Scope is not kept, so it cannot be bookmarked.
_Avoid_: Evidence, clip, Marker (that colors text).

**Target Bookmark**:
The Bookmark that `B` and the Gutter's `+` add lines to instead of making a new one, set with "+ Add lines" on its card and ended with Done or Esc. While set, a strip under the Search field names it.
_Avoid_: Active bookmark, current bookmark.

**Bookmarks Tab**:
A tab of the Bottom View holding one list of the Log Space's Bookmarks as cards, each with its note, file and lines; from it they are reordered, edited, moved to another list ("Move to ▸"), copied as Markdown or exported. A Log Space can have several, each its own list, named by the user or Bookmarks, Bookmarks 2, …; a new one starts empty. Closing a list moves its Bookmarks to the first list left.
_Avoid_: Evidence tab, bookmark panel.

**Line Menu**:
The right-click menu on a line where no text is selected under the pointer: on the Line Selection when the line is in it, else on that line alone (which becomes the Line Selection). It has Copy line / Copy N lines, Bookmark, and an "Add to Bookmark" submenu (the Bookmark used last first, with `⇧B`; absent while the Log Space has none); on a cell of a Filterable Column with a value (not a Continuation Line's `_`), also `Hide <column> “<value>”` (the Scope) and `Focus on <column> “<value>”` (the Filter, Show; opens the Bottom View), each reading "Stop hiding …" / "Stop focusing on …" when already so. Never colors or Log Format….
_Avoid_: Gutter menu, row menu.

**Selection Menu**:
The right-click menu on text selected in one cell, in the Parsed View, the Bottom View or the Inspector. It offers Copy, "Mark here" (`M`), "Highlight everywhere" (`H`) and "Color…", then removing the Marker or Text Highlight the selection is on. A selection over several lines in the Inspector offers Copy only. On text selected in a MESSAGE cell of the Main View or the Bottom View it also offers `Hide lines containing “…”` (the Scope's Message card) and `Focus on lines containing “…”` (the Filter's). It never makes a Highlight Rule: that is made in the right dock. A right click on a cell with nothing selected opens the Line Menu.
_Avoid_: Cell menu, context menu.

**Level Marker**:
The symbol the app puts automatically in the Gutter of error and warning lines. It is not a Marker and the user cannot set or remove it.
_Avoid_: Passive marker, auto marker.

**Highlight Rule**:
A condition paired with a color: a value of one column (`LEVEL = ERROR`) or a Search Expression over the whole line (`timeout && payment`). Rows that meet it are shown in that color, in the Parsed View and the Bottom View, for as long as the rule is on. Each Log Space has its own list, kept across restarts: it follows a Highlight Template until it is changed from it, and switching a rule on or off is the Log Space's own and does not change it from its Template. Rules are copied and pasted between Log Spaces as text, one rule a line. When several rules meet a row, the one higher in the list wins; dragging a rule's row reorders them. A rule is edited in place (a double click on its condition; Enter keeps it, Esc leaves it as it was), recolored from its swatch, switched off without being deleted, or removed with its ×; editing, recoloring, reordering and removing can be undone. A rule on a column the Log Space shown has not paints nothing there and shows dimmed, with why. The list shows no count of the rows a rule paints.
_Avoid_: Marker, color rule, keyword highlight.

**Highlight Template**:
A named list of Highlight Rules kept under one Log Format (or under Auto-detect), for the whole app, that a Log Space reading with that format follows (its Log Space's Log Format, or with one file the File's Own Log Format; a Source File Shown Alone uses the Log Space's list). It holds no on/off: its rules are all on, and which are off stays the Log Space's own. Following it, the Log Space shows the Template's rules as they are now; adding, removing, editing, recoloring or reordering a rule there changes it from its Template (marked ●), after which it keeps its own list and is told when the Template changes; a changed list that becomes the same as its Template again (on/off aside) follows it again. A changed Log Space can go back to its Template, save into it (changing every Log Space that follows it; undoable), or save as a new Template. One Template of a format may be its default (★), which a Log Space opened later follows. Templates are renamed, deleted (undoable; the Log Spaces following it keep its rules as their own) and made default in Settings ▸ Log Formats; their rules are changed only from a Log Space, never by an agent.
_Avoid_: Highlight Set, preset, profile, theme.

**Text Highlight**:
A stretch of text and a color, kept by the Project: every place in any line where that text appears, ignoring letter case, gets that color behind it, in every view and every Log Space of the Project, new live lines included. Made from "Highlight everywhere" in the Selection Menu, or the color bar of a selection with "Everywhere" (or Alt+click), recolored and removed from the Selection Menu of any place it paints; removing it removes it everywhere. A Marker shows one place the user found; a Text Highlight helps find every place.
_Avoid_: Keyword highlight, quick highlight, Marker.

**Value Color**:
The text color the app gives each value of an identifier column in the Parsed View and the Bottom View, worked out from the value itself, so the same value always has the same color in every file and every session. Every column has one except the timestamp, message/payload and level columns and columns of numbers, booleans or JSON. The user cannot change or switch it per column or value, only turn Value Colors off for the whole app. It colors text, never a background, and gives way to the text color chosen for a Marker or Text Highlight under it.
_Avoid_: Hash color, auto color, identifier highlight.

**Highlight Palette**:
The fixed set of colors offered for Markers, Text Highlights and Highlight Rules, each hue in several shades, next to a free color picker.
_Avoid_: Color list, swatches.

**Syntax Color**:
The color of the text of a log line by kind of token: timestamp, level, module, number, quoted string, identifier (UUID, IPv4, URL), the key of `key=value`, stack trace and `Caused by:`. It paints text color only, never a background, in the Bottom View, the Inspector and the message cell of the Parsed View (whose other cells keep their own colors). Fixed per theme, not chosen by the user. One app-wide setting, on by default and kept across restarts. Markers, Highlight Rules and Search Matches paint over it.
_Avoid_: Syntax highlighting, token colors, Highlight Rule.

### Lines

**Continuation Line**:
A stored line with no timestamp of its own that comes after a line with one, such as a stack trace line. It is its own row; its cells other than the message show a muted `_`, while Filter and Highlight Rules use the values of its Parent Line.
_Avoid_: Sub line, child line, stack line.

**Chunk**:
A Parent Line that holds only a piece of one record, because the program that wrote it limits how long a line may be. It repeats the line's header (timestamp, level, span id) and carries the next piece of the record's text. The Chunks of one record always come one right after another, with no other line between them.
_Avoid_: Continuation Line (that has no timestamp of its own), part, fragment, split line.

**Chunked Record**:
One record put back together from its Chunks, in order, by the Reader Plugin that reads the file (ADR-0037), so a text cut in the middle (a JSON object, `k=v` pairs) is read whole. Its line is that of its first Chunk; a Chunk missing or out of order is counted, not hidden.
_Avoid_: Merged line, joined span (a Span Start and its Span End are two records, joined by the Assembler after each is read).

**Parent Line**:
The nearest line above a Continuation Line that has its own timestamp.
_Avoid_: Head line, main line.

**Time Gap**:
A thin rule along the top edge of a Main View row, with a label such as "+12.4 s" starting in the Gutter, drawn when the line comes more than the Time Gap setting (5 s by default; 0 turns it off) after the nearest line above it in the view that has its own timestamp. Continuation Lines never have one and are passed over when looking up; a row under a Break has none, since the Break explains the quiet. It is not a row: it has no line number, does not change the row's height, is never a Match, never copied, and has no effect on Filter. Unlike a Break, it says nothing about the file, only about the time between two lines shown. The Bottom View does not draw it.
_Avoid_: Gap row, pause marker, delta row.

### Canvas, Search and Filter

**Overview Ruler**:
The strip beside the Main View's vertical scroll bar, under the Column Header, that shows where in the whole file things are, to decide where to look. Four lanes, left to right: Highlight (only the Highlight Rules pinned to it, at most three, in gray), Level (Error red, Warn amber), Match (the Search's, only while it has Matches) and Marker (a thin stripe on each line with one). The first three are drawn by how much a stretch holds (steps of darkness against the fullest stretch of the lane, a lone line still faintly visible); a Marker is a point, whole, on top. It covers the kept lines (the Scope), has one stretch per 2 px of its height and follows the Filter like Matches do; so do the error and warning counts of the status bar, and pressing one of them goes to the next of those rows (filter a MODULE and they say how many errors it has). The user's own colors (a rule's, a Marker's) are not on it. There is no Bookmark on it: the Bookmarks Tab lists those.
_Avoid_: Minimap (that draws the text), scroll marks.

**Ruler Lens**:
The picture that shows to the left of the Overview Ruler while the pointer is on it: the rows around the pointer drawn larger, to see whether a place is worth jumping to before pressing. Over a stretch of more than 300 rows it draws the ruler's four lanes again over 30 small stretches, in the ruler's neutral colors; over 300 rows or fewer it draws one strip per row as the Main View does, in the user's own colors (the rule's tint, the Level bar, the Marker, the Match). It shows no count and no legend; its only texts are two places in time: the time at the pointer and, with a red dot, the time of the first Error of the stretch it draws when it has one (the line instead when the log has no times): the first error is usually the nearest to the cause. ⌥ + wheel makes the stretch smaller or larger. It is never a list of anything and is gone when the pointer leaves or the thumb is dragged.
_Avoid_: Minimap, magnifier, tooltip, preview.

**Column Header**:
The top-anchored label area of a data column providing title identification and resize handling. The Main View and the Bottom View each have one, with the same columns, named as the Log Format names them. Its right-click menu has "Hide column" (not on TIMESTAMP or MESSAGE, which always show), undone with ⌘Z, and "Columns…"; while columns are switched off, "+N hidden" at its end opens the Columns section. A column is never renamed there (ADR-0021).
_Avoid_: Column title, table header.

**Gutter**:
The leftmost margin of the Main View and of the Bottom View, displaying line numbers and row markers. It never scrolls sideways: the columns scroll under it, so line numbers stay in view while a long MESSAGE is read. It is the only part of a view that stays put; no column is pinned. While the columns are scrolled sideways, a soft shadow on its right edge says some are hidden under it. Clicking or dragging in it makes a Line Selection; a bar in it marks lines that are in a Bookmark.
_Avoid_: Margin, line number bar.

**Unified Canvas**:
The continuous scrollable rendering surface holding every column, scrolled sideways as one by a single full-width horizontal scrollbar; no column is pinned. It shows the columns switched on in the Columns section, the same as the Bottom View; TIMESTAMP and MESSAGE always show (ADR-0021).
_Avoid_: Split pane, dual grid.

**Dynamic Column Width**:
A computed column width derived from the maximum character length of ingested field values and scaled by monospace character advance width, protected from collapse by a minimal `min_width` safety floor with no arbitrary maximum. A column follows it until the user sets its width with the Column Resize Handle. An Auto column only grows: it widens when a longer value comes (Live, indexing) and does not narrow again, not even after Clear, until the next Auto-fit. A width set by hand scales with the font size (Text Size, Density) so it holds about the same number of characters. A cell narrower than its text ends in "…"; MESSAGE is never cut. There is no mode that fits all columns to the window width.
_Avoid_: Fixed width, hardcoded width.

**Column Resize Handle**:
The interactive boundary at the right edge of a Column Header: dragging it shows a guide line over the view (the header and rows stand still) and sets the column's width once, on release; Esc during the drag cancels it. Double-clicking it returns the column to Auto-fit; "Columns: Auto-fit All" (and "Auto-fit all columns" in the Column Header's menu) does it for every column (ADR-0027). Every column has one except MESSAGE, which is always as wide as its longest value. A width set by hand holds even when longer values come, until Auto-fit is chosen again. It is one width per column for the Main View and the Bottom View together, kept with the Log Space across restarts and while the column is hidden. ⌘Z does not undo it; Auto-fit is the way back.
_Avoid_: Divider, column split.

**Auto-fit**:
The automatic calculation of a column's width to match its longest ingested content based on monospace character advance width, floored by `min_width`. It reads the longest value counted when the Log Space was indexed; it reads no lines again.
_Avoid_: Best fit, auto size.

**Search**:
Finding and jumping between log lines that match a Search Expression. Search never changes which lines the view shows; it marks Matches across the whole view (every kept line), moves the selection between them, and narrows the Bottom View together with Filter. A Log Space has one Search (with its Regex Switch), shared by all its Focus Tabs; it is kept while the user moves between tabs of Log Spaces in one run of the app, and is empty again when the Log Space's tab is closed and opened again or the app restarts (Search History, shared by the whole app, brings it back).
_Avoid_: Query.

**Search Expression**:
What the user types into Search: Search Terms combined with `&&`, `||` and parentheses. With the Regex Switch on, the field holds one regex instead. There is one per Log Space; switching Focus Tabs never changes it.
_Avoid_: Search query, query language.

**Regex Switch**:
The `.*` button in the Search field that makes the whole field one regex, matched case-insensitively against the whole raw line, instead of a Search Expression. It belongs to the Focus Tab and keeps the text when switched (ADR-0019).
_Avoid_: Regex mode, advanced search.

**Search Term**:
A Phrase that must appear in the raw line for the term to match.
_Avoid_: Keyword, token.

**Phrase**:
One or more words typed next to each other with no operator between them, matched in order as a single unit. Optionally written in double quotes to match characters that would otherwise read as operators or parentheses.
_Avoid_: String, literal.

**Match**:
A log line of the view whose raw line satisfies the Search Expression, with every Phrase occurrence in it highlighted. Each distinct Phrase is colored by its own hue, however `||`, `&&` and parentheses join it to the others (`error && "error code"` has two colors, `a && b || c` three), and a Phrase repeated in the expression is one color. The hue is generated, not chosen: it comes from a hash of the Phrase, case-folded, so the same Phrase has the same color in every tab and every session, in Search and in Focus Find, and nothing is stored unless the user chose a hue for the Phrase (right-click the Phrase in a search field: a grid of colors; the color picked is kept exactly, as `#RRGGBB`, in every theme, and painted stronger than a generated one so it reads as the one chosen; a hue chosen earlier is kept as a hue, with lightness and saturation still fixed per theme); that choice is kept in the workspace state and holds on every surface. Hovering a color in that menu previews it without keeping it. Hues closer than about 30 degrees are pushed apart in order of appearance (past about 12 distinct Phrases closeness is accepted); lightness and saturation are fixed per light/dark theme. Where occurrences of two Phrases overlap, the longer Phrase's color wins. The Current Match shows the same colors, stronger, plus an outline. The colors are not part of the Highlight Rules palette. With the Regex Switch on, every match of the regex has one hue. Filter does not affect Matches; a Match may be a line the Bottom View does not list.
_Avoid_: Hit, result.

**Filter**:
Narrowing the kept lines that the Bottom View (the Focus) lists, by the values of their columns, in the Parsed View only; it never narrows the Main View, and it is not the Scope (which decides which lines are kept; ADR-0040). Columns and their values are detected from the kept lines, and the user picks values to show or hide; MESSAGE takes typed texts only (its Message card). It lives only in the Filter section of the context sidebar, under the hint "Narrows only the Focus below. The Main View keeps every kept line."; nothing above the view shows it, since the view always shows every kept line. A Line Menu's `Focus on …` writes it too. Outside that section only a chip in the status bar says "Filter" (or "Filter paused"), with no number, and opens it. The section shows no counts: how many lines pass is read in the Focus Tab's Find bar. Pausing it keeps the conditions but lets every line into the Bottom View until it is applied again or a condition changes; pausing is not remembered. A Log Space keeps its Filter and Time Range, also with its tabs closed and across restarts; so does a File View (ADR-0040, reversing ADR-0030's "the Filter is not kept"). Search is not kept. "Clear all" removes every condition and the Time Range at once, keeping the columns in the section; ⌘Z takes it back.
_Avoid_: Query, view.

**Scope**:
Which lines of a Log Space (or a File View) are kept, decided when each line is read (ADR-0040). Its conditions are values of Filterable Columns shown or hidden (the Value State rules), typed texts in its Message card, and the Sources ticks; it has no Time Range. A line outside it, with its Continuation Lines, is dropped and stored nowhere: not in the Line Index, the Live Window, the Remote Cache or memory. The Main View shows every kept line; Filter, Search, Bookmarks, Compare and the MCP tools see only kept lines. Widening it reads re-readable sources again (local files, Local Live Files, archives, Remote Files); one-way streams (Logcat, Remote Command, Terminal Log Space, Browser Console) only keep new lines from then on. Narrowing drops held lines at once, without asking; the toast says how many. It lives in the Scope section of the context sidebar, above Filter, under the hint "Lines outside the Scope are not kept…", and a Line Menu's `Hide …` writes it. Kept with the Log Space across restarts and applied before the first line is read. Show all lines turns it off from then on (not kept over a restart). Each change is one ⌘Z step, which restores the condition but not lines of one-way streams.
_Avoid_: Global filter, main filter, ingest filter, Quick Hide.

**Scope Chip**:
The chip on the Main View's view bar while the Scope has conditions: "Scope · 3 hidden · 18 204 lines dropped" (or "Scope off"), counting the values, texts and unticked sources and the lines dropped since the view was loaded. Pressing it opens the Scope section.
_Avoid_: Scope badge, filter chip (that is the Filter's, in the status bar).

**Saved Scope**:
A named copy of a Scope's column and MESSAGE conditions (not its Sources ticks), kept for the whole app under one Log Format, as a Highlight Template is. Saved, applied (replacing the Scope's conditions, with ⌘Z), overwritten, renamed and deleted from the Scope section's header. One per format may be the default (★): a new Log Space reading with that format starts with it from its first line. Agents never change Saved Scopes.
_Avoid_: Saved Filter, preset, profile.

**Main View**:
The upper part of a log tab: its view bar and the log itself, the overview of every kept line (the lines inside the Scope). The Filter and Search never narrow it. Everything under it is the Bottom View.
_Avoid_: canvas area, editor.

**Bottom View**:
The pane under the Main View, as wide as it and between the left and right docks, whose tabs are its parts, in groups: one or more Focus Tabs, one or more Bookmarks lists, then, in a Live Log Space only, exactly one Terminal, exactly one Inspector, and, in a Log Space with telemetry only, the OpenTelemetry group (these three are never added). Tabs show their names only; the open group of each column (all Focus Tabs, all Bookmarks lists, the Terminal or the Inspector) has one set of actions shared by its tabs: + (Focus Tab and Bookmarks only), the place icon, Copy and ⋯ (Bookmarks only; a Focus Tab's other actions are in its tab's right-click menu); its groups are always there (the Terminal only in a Live Log Space, the OpenTelemetry group only in one with telemetry); a Focus Tab or Bookmarks list can be closed only while its group has another tab. It is a row of one to five equal columns (ADR-0034), remembered for the whole app with each column's groups in order, its open group and its width: by default one column holds every group. Each column is a tab row of its own over its open group; with two columns or more each is an island, and every column but the last has a splitter on its right edge (the last fills the rest; a new column, or a double click on a splitter, gives every column an equal share, and no column gets narrower than what its groups need: Focus Tab 360, OpenTelemetry 440, Bookmarks 260, Inspector and Terminal 220). A group moves whole and sits in one column, or in a window of its own that leaves a chip in the first column's tab row to bring it back; a column left with no group goes away. Nothing floats over the window. One column at a time is the one the user works in: the one last pressed in or opened; only its open tab sits on white with the accent line, the others' open tabs keep a darker name only. The place icon (a maximize sign that resizes nothing), on the open group of each column, and a right click on a tab offer Split Left and Split Right (a new column beside the group's own; dimmed while it is alone there), Move to ▸ each other column, and Open in new window. Dragging the place icon changes nothing until the drop but shows where it would go: on its own column's tab row the boxes slide to the new order; on another column's tab row an accent frame covers that column with an insertion line (no word, no edge bands), and the drop puts the group there; in the left or right edge band of any column's body "Split left" or "Split right" covers the half it would take, and the drop makes a new column beside that one; the middle of a body is a dead zone; Esc leaves the layout as it was. It shows one tab of each column at a time. It is hidden whenever a Log Space is opened (new, opened again, or after the app starts); it shows by itself once per opening, on the first Search or the first Filter condition the user adds (a Filter put back from before does not count), and not again once it did or once the user showed or hid it. ⌘J and its button on the status bar show and hide it at any time; ⌘I, ⌃` and New Focus Tab open it on their part. Whether it shows is kept per Log Space while moving between tabs, never across a reopen or restart; hidden, it takes no room at all, and a part in its own window stays open. Every Focus Tab lists only the lines passing both Filter and the Log Space's Search Expression (then, with its Find Filter on, only those its Focus Find finds). Each line shows the columns switched on in the Columns section (the same ones as the Main View above it, in the same order: built-in, from Log Format, then Detected; ADR-0021), with its line number in a Gutter that makes Line Selections as the view's does. An empty Search Expression or an empty Filter sets no limit; when both are empty the pane is empty. Its current line and the view's selection always follow each other. It shows Markers, Level Markers and the Gutter bar of Bookmarks, and keeps up with tailed lines.
_Avoid_: Focus Pane, Focus Panel, Match Pane, Filter Log, result pane, search results.

**Focus Window**:
A window of its own that one part of the Bottom View (the open Focus Tab, the open Bookmarks list, the Terminal or the Inspector) can be moved into with "Open in new window", to be made larger or put on another screen. It always follows the view open in the main window, and stays open while the Bottom View is hidden. Closing it, choosing "Back to tab", or pressing the part's chip in the tab row returns the part to its tab.
_Avoid_: Popup, second window, detached pane.

**Search Highlight**:
Whether the Bottom View paints Search Matches, switched only in Settings › Log view (and by its Keymap command); the Focus Find bar has no switch for it. Off, the Bottom View only lists the lines Search and Filter select, with nothing of the Search painted. One app-wide setting for every Focus Tab, on by default and kept across restarts. It never changes the view's painting, Highlight Rules, Focus Find or Syntax Color.
_Avoid_: Match paint toggle, pane highlighting.

**Focus Tab**:
A tab of the Bottom View listing the kept lines that pass the Log Space's Filter and Search, plus the kept lines of its Bookmarks (muted, "Kept by Bookmark N", counted apart as "+M bookmarked"), looked through with its own Focus Find and Find Filter; all Focus Tabs of a Log Space list the same lines before their Find Filter. A lone Focus Tab shows no number; from two on each shows one (1, 2, 3, …): a new tab takes the next number after the highest, numbers are not reused while two or more are open, and the one left alone is number 1 again. A new tab starts with an empty Focus Find and the Find Filter off; Duplicate copies both. Its name has a funnel while its Find Filter is on and its Focus Find is not empty. While there are two or more, hovering a tab shows × to close it; its right-click menu has Duplicate tab, Close tab, Bookmark all lines, Export lines… and where to place it; no key closes a Focus Tab (⌘W closes the Log Space's tab), and it has no ⋯ and no "Open in new tab". Its Find bar always says a number: the lines it lists with an empty Focus Find ("1 204 lines", "1 line"), the find ↑↓ is on among all of them with the Find Filter off ("3 of 41"), or the lines the Find Filter kept among those listed ("41 of 1 204 lines"). Empty, it says why: "Search above or add a Filter to list lines here" (no Search and no Filter condition), "No line passes the Filter and Search", or "Find matches none of the N lines" with a button turning the Find Filter off. In a Live Log Space it keeps the newest line in sight while its last row shows, whatever the Main View's Follow, and stays where it is once scrolled up. A Focus Tab in a window of its own is titled by the Search Expression, with " · " and its Focus Find while its Find Filter is on (the Log Space's name when there is no Search). Focus Tabs live for the session only: a Log Space opens again with exactly one. The last remaining Focus Tab cannot be closed.
_Avoid_: Search tab, result tab.

**Focus Find**:
Finding and jumping between the lines a Focus Tab already lists, written like a Search Expression, or as one regex with its own Regex Switch. ⌘F puts the keyboard in its field while the keyboard is in the Bottom View (a row of a Focus Tab, or the field, was the last thing used; Keymap command `focus_pane.find`, "Focus Find: Focus the Find Field"), and selects what the field holds when it is already there; elsewhere ⌘F is Search's. On its own it never narrows the Focus Tab (the Find Filter does), and its finds are marked only in the Bottom View.
_Avoid_: Pane search, sub-search.

**Search History**:
The conditions used last in a find field, kept for the whole app (every Log Space, every Focus Tab) and across restarts in `history.tsv`: one history for the Search field and a separate one for Focus Find. Each keeps the 20 newest entries, newest first; an entry is the text and its Regex Switch, so the same text with and without Regex is two entries, and using one again moves it to the top. An entry is written when Enter or ⇧Enter is pressed in the field, or when the field loses the keyboard focus, and only for a non-blank, valid Search Expression (a valid regex with Regex on), never while typing. The list opens only from the clock icon in the field (or the Keymap commands "Search: Show History" and "Focus Find: Show History", no Shortcut by default); using an entry puts its text and Regex in the field and runs it at once, leaving the Find Filter as it is. Each entry has a × and the list ends with "Clear history", which empties only that field's history.
_Avoid_: Recent searches, saved search, autocomplete.

**Compare**:
A tab of its own, beside a Log Space's tab and a File View, that sets two Runs side by side like git diff (ADR-0036). Each side is a Log Space (the same one for both by default), a Start Keyword and one of the Runs that keyword makes there; it opens from "Compare…" in the right-click menu of a Log Space on the sidebar and of its tab, and from the Command Palette ("Compare: New…"). Lines are matched in order by Source File and message with UUIDs, hex of eight characters or more, numbers with their unit and times blanked out; a line on one side only is red, a value that differs is yellow, and three or more equal rows in a row fold into one. The top line says "Differs from +Δt" (the first difference), N and ⇧N go to the next and previous difference, "Only differences" hides the equal rows, ⏎ opens the line in its Log Space's tab (reused) and leaves Compare open, and "Swap sides" turns it around. A difference is a block of lines on one side only or a matched pair whose LEVEL differs; a value that differs is never one. Each side is the kept lines of its Run that pass the Filter of its Log Space, at most 10,000; a Live side is the lines it had when the tab opened, and "New lines · Update" reads them again. It has no row on the sidebar, is kept across restarts, closes when a Log Space it uses is removed and comes back when that is undone. Comparing two requests of one log written by several at once (needs a Follow ID), more than two sides and editing logs are out.
_Avoid_: Diff, Split view, Side by side.

**Start Keyword**:
What the user types in Compare to cut a Log Space into Runs: every line that matches it starts a Run, which ends just before the next match or at the last line; the lines before the first match belong to no Run. Typed like Search (case-insensitive over the whole raw line, a regex with the Regex Switch on). Both sides share one by default and either can be changed; the last one used in a Log Space is filled in next time. There is no end keyword.
_Avoid_: Delimiter, Run marker, boundary.

**Find Filter**:
A mode of Focus Find, switched on and off per Focus Tab with the funnel in the find bar or the Keymap command `focus_pane.toggle_find_filter`: while on and the find text is not empty, the Bottom View lists only the lines Focus Find finds among those Search and Filter selected, including lines appended later; the Find bar says how many of the listed lines it kept, and the tab's name has a funnel. With empty find text it narrows nothing. It is never remembered over a reopen: the app or the Log Space opens again with one Focus Tab, its find text empty and its Find Filter off.
_Avoid_: Pane filter, find-only mode.

**Inspector**:
A part of the Bottom View that always shows the whole stored text of the current line, with its Continuation Lines; clicking a line changes it, and ⌘I opens and closes it. It is in the first column of the Bottom View by default and can be put in another column or opened in a window of its own, never floating; where it is is remembered. It is the only place a line is read exactly as stored, all at once: it shows the whole block, the Parent Line and every Continuation Line of it, with the current line's row tinted when the block has two lines or more. Its Pretty switch (off by default, one app-wide setting kept across restarts; also the Command "Inspector: Toggle Pretty") shows the first JSON object or array of each line indented, one key or element a row; it only changes how the line looks: nothing of the stored text is changed or reordered, and copying gives the stored text without the breaks and indent. Above that text, the Time band says how long the current line (a Continuation Line: its Parent Line) comes after the line above it, the line above of the same MODULE, the line above of the same Source File (a Log Space of two files or more), and the first line (a Static Log Space) or the last Break (a Live one); each row is a press away from the line it measures from. The band is not part of the line's text: selecting and copying the text never takes it.
_Avoid_: Details, fields panel, Raw View.

**Go to Time**:
Moving the view to a moment, typed in the Go to time field beside Search (⌃G puts the cursor there; also in the Command Palette; Keymap command `navigate.go_to_time`) and confirmed with Enter. A time that cannot be read, or that falls outside the view, marks the field red and goes nowhere; Undo goes back to the line before the jump. It takes any form a log line has, a time of day such as `10:05` on the day of the current line, or a span back from the newest line such as `-15m` (L25). It lands on the first row at or after that moment, even when no line has exactly that time, and that row becomes the current line of the open Focus Tab, as a Search jump does. A time outside the view is refused with the view's time span. There is no going to a line number: people pass each other times, not line numbers, and a Log Space has no single numbering.
_Avoid_: Go to Line (removed), jump to line, goto, seek.

**Filterable Column**:
A detected column the user may filter on, in the Filter or the Scope: it has at most 1000 distinct values, and it is not `timestamp` or `message`/payload (MESSAGE has its own Message card, which takes typed texts only). A column with more than 1000 distinct values is shown dimmed as unavailable, with "too many values" (no number) and the reason.
_Avoid_: Facet, filter field.

**Distinct Count**:
The number of different values a column holds in the loaded file, shown next to the column when the user chooses a column to filter on.
_Avoid_: Cardinality, unique count.

**Filter Value**:
A value taken from the loaded file and shown as a checkbox under its Filterable Column. Ticking it matches rows whose value in that column equals it. Values are listed most frequent first, with no count shown. Values that differ only by letter case are one Filter Value, shown in their most frequent form; values that differ by diacritics stay separate.
_Avoid_: Option, facet value.

**Custom Value**:
A text the user types under a Filterable Column with "Add value", or in a Message card (of the Filter or the Scope). It matches rows whose value in that column (for MESSAGE, the message of the Parent Line) contains the text, Unicode case-insensitively, without regex.
_Avoid_: Manual value, free text.

**Value State**:
What one Filter Value or Custom Value does in its column: off, Show (rows that meet it may pass) or Hide (rows that meet it never pass). Its checkbox steps Off → Show → Hide → Off; a Custom Value is added as Show and goes away after Hide. One column may show some values and hide others (ADR-0024).
_Avoid_: Hide Mode, exclude, negate.

**Time Range**:
A From/To bound on the `timestamp` column, typed in any time form the app can read from log lines. An empty bound means no limit on that side. It is the only way to filter on `timestamp`.
_Avoid_: Date filter, time slider.

**Field Column**:
A column of the Parsed View besides TIMESTAMP, LEVEL, MODULE and MESSAGE that shows a named field read from the line: a JSON key, a field of a Log Format, or a Detected Field turned on. Its cell is a stretch of the line's text.
_Avoid_: Custom column, extra column, dynamic column. A column made from a stretch of text is made by editing a Log Format.

**Coverage**:
The share of Parent Lines that have a value in a column, over the lines the view holds.
_Avoid_: Fill rate, match rate.

**Log Format**:
A named template describing a whole line with Format Tokens, shared by the whole app. It is chosen as a Log Space's Log Format, a Source File's Log Format or a File's Own Log Format, or applies on its own by a file name glob. Its columns are the columns of the Parsed View. It may name a Reader Plugin that reads its lines as telemetry.
_Avoid_: Grok, parser, profile, schema.

**Telemetry Mapping** (retired):
The rules a Log Format once held to read its lines as OpenTelemetry records without code (ADR-0035). Retired for Reader Plugins (ADR-0037): a mapping saved by an older version is ignored and dropped on the next save.
_Avoid_: Using it for a Reader Plugin's settings.

**Reader Plugin**:
Code the user writes and installs that reads the lines of one log format as telemetry (ADR-0037): given lines with where each comes from, it gives spans, span starts and ends, and log records, each naming every line it was read from, what went wrong (field, reason, line), and the lines it still holds for the next ones. It is chosen through a Log Format, which names it (with its settings) as the reader of its lines, so a file reads with the plugin of whatever Log Format it reads with; a plugin never picks files itself. It runs sandboxed, seeing only the lines the app gives it, and keeps its state while the Telemetry Model lives. The Assembler and the OpenTelemetry group read what it gives as they read any record.
_Avoid_: Converter, adapter (the code-in-the-app option ADR-0035 rejected), parser (that is a Log Format), extension, script.

**Telemetry Model**:
The spans and log records of a Log Space read by its Reader Plugins (or the OTLP reader), put together: a span's start and end joined, each Trace's tree built, log records attached to their span. Built in the background the first time the OpenTelemetry group shows, and kept up with a Live Log Space; it keeps only what the trace list and the waterfall draw and where each record's line is, and reads a span's attributes again from its line when it is chosen. Lines a reader took but could not read are counted by field and reason, not hidden.
_Avoid_: Database, index (that is the Line Index), DuckDB.

**Trace**:
The spans that share one trace id, as a tree by their parent span ids. A trace whose root span is in no file read has a made-up root, "(missing root span)"; spans whose parent is in no file read go under "Spans whose parent was not found". A span that starts before its parent is marked as clock skew.
_Avoid_: Request, transaction, call tree.

**Span**:
One timed operation of a Trace: its name, service, kind, status, start and end (an open span has no end yet), attributes, events, and the line (or the start and end lines) it was read from. A log record with its trace id and span id belongs to it and shows as a dot on its bar.
_Avoid_: Event (that is a point in time inside a span), operation, step.

**OpenTelemetry group**:
The group of the Bottom View that only a Log Space with telemetry has (a file whose Log Format names a Reader Plugin, or that is OTLP), holding one tab, Traces: the trace list (filter by trace id, root span name or service, "Errors only"; sort by start, duration or errors), the waterfall of the chosen trace, and the chosen span's details. Choosing a span or a log dot moves the Main View to its line; choosing a line of a span or of one of its log records in the Main View shows that span. Three splitters (between the list and the waterfall, on the details' left edge, between the span names and their bars) set the parts' widths once let go, as a Column Resize Handle does, kept for the whole app; the waterfall always keeps 240, so in a narrow column the details lie over its right edge. Like every group it sits in a column or a window of its own; on a Log Space with no telemetry it is not drawn, and "OpenTelemetry: Show Traces" says why.
_Avoid_: OTel View, trace viewer, APM.

**Log Space's Log Format**:
The Log Format a Log Space of two files or more reads every line of every file with, kept by the Log Space (taken from its first file at first); never the files' own (ADR-0022). Picking it asks, when some Source File reads alone with another format, whether to also make it every Source File's Log Format.
_Avoid_: Parent format, every.

**Source File's Log Format**:
The Log Format one Source File reads with in that Log Space when it is Shown Alone, kept by the Log Space; when it has none, the File's Own Log Format is used (ADR-0029).
_Avoid_: Child format, file format (alone).

**File's Own Log Format**:
The Log Format a file reads with app-wide, kept by its path: in a Log Space of that file only, and when it is Shown Alone in a Log Space that gives it no Source File's Log Format. It wins over the globs.
_Avoid_: Own format (alone), default format.

**Shown Alone**:
A Source File of a Log Space of several files, opened from its row in the sidebar so the view holds only its lines, still inside that Log Space.
_Avoid_: Viewed individually, child view, part view.

**Format Token**:
A named pattern in a Log Format, such as `TIMESTAMP` or `IP`, written `%{TOKEN:field}`.
_Avoid_: Placeholder, macro.

**Auto-detect**:
How a line is read when no Log Format applies to it: JSON and the built-in layouts.
_Avoid_: Default parser.

**Detected Field**:
A field the app finds in lines on its own (a JSON key, or a `key=value` pair in MESSAGE), listed in the *Detected* group of the Columns section with a switch, off by default, the one most lines hold on top (no count shown). A `key=value` field is read only while its switch is on; on, it shows in the Main View and the Bottom View alike (ADR-0015, ADR-0021).
_Avoid_: Suggested column, auto column.

**Side Panel**:
One of the panels in the right dock of a tab, which runs the full height of the window like the left dock: Filter, Columns and Highlights in a log tab; Device Files and Transfers in a Device tab, whose middle is its Device Shell as a log tab's middle is its log. A row of buttons at the foot of the dock, in line with the status bar, picks the panel shown; exactly one shows at a time. The dock is hidden by a button in that row and shown again by one at the right end of the status bar, which is there only while the dock is hidden. Hiding the dock or switching panels changes nothing in them; a Filter that is on stays shown in the status bar.
_Avoid_: Context sidebar, section, tab, inspector panel.

**Columns** (a Side Panel):
The one place to show or hide columns, with one switch per column for the Main View and the Bottom View both (Source, Stream and the Log Name Column included; Detected Fields are off by default), kept by the Log Space across restarts. TIMESTAMP and MESSAGE are listed with no switch: they always show. Each column is a switch and nothing else: columns are not reordered (both views keep the order by source) and not renamed, and the Log Format is chosen and edited from the sidebar's "Log Format…". Hiding a column only stops drawing it: Filter, Highlight Rules, Search and Value Colors give the same results (ADR-0021).
_Avoid_: Column manager, view panel.

## Rules & Constraints

**Live**

L1. **Pause Is Per Log Space**: Pause stops every file of the Log Space at once; there is no per-file pause. Resuming takes in every line written while paused, so nothing is skipped.
L2. **Follow Tracks The Scroll**: Scrolling away from the newest line turns Follow off; scrolling back to it turns Follow on.
L3. **Live Starts Fresh**: A Live Log Space always opens following and not paused, at its newest lines; Follow and Pause are not remembered. A Static Log Space has neither. A Static Log Space made by Open in full opens at the first line read.
L4. **Remote Opens At The End**: A Remote File opened in Live starts at its end: it shows no line it already had, only the lines written from then on, and reads no older line in the background. Older lines come only when the user asks: Load more reads them, just above the first line that came live, and the Break above the oldest line says older lines are still on the Device. A Starting Time chosen by the user reads the lines since that time first, then fills its Live Window back to that time while it stays readable and live. Once the file is held from its first line, Load more goes on into its Rotated Files, newest first, each read above as an earlier Generation (no choice in the picker, decided 2026-12-15); otherwise Rotated Files are read only by Open in full. Every load stays inside the Live Window. In Live, line numbers count the lines held, starting at 1 with the first line that came; Load more numbers them again from its oldest line. A Local Live File still starts with about its last Live Window of lines (decided 2026-12-13).
L5. **Rotation Keeps History**: When a file is rotated, truncated or deleted, the lines already read stay, a Break is drawn, and reading continues in the new file as a new Generation, waiting for it to appear if needed. A Marker belongs to one line of one Generation.
L6. **Reconnect Without Loss**: A lost connection is retried by itself and reading resumes where it stopped, with a Break marking the outage. After a long outage the app stops retrying and waits for the user, and a Device that needs Sign-in Prompts is not retried by itself at all (L17).
L7. **Live Status In The Status Bar**: The connection state of a Live Log Space, and the Follow and Pause switches, are shown in the status bar only.
L8. **Clocks Are Adjusted Only By The User**: There is no automatic adjustment: the app never guesses, sets or changes the offset between the clocks of Devices, and does no timezone correction. Times from different Devices are compared as written in their files plus the Clock Offset the user set for each Device in that Live Log Space (0 until set); see ADR-0031.
L9. **Readable Without Elevation**: A Remote File is read with the Device's own user. A file that user cannot read shows a permission error; the app never asks for elevated rights.
L10. **Live Is A Window, Not An Archive**: A Live Log Space may stay connected for as long as the user likes, but holds only the Live Window of each Remote File; the oldest lines leave as new ones arrive. What it received stays in its Remote Cache only while an open tab shows the file: closing that tab or quitting the app lets it go, and nothing is kept for the next time the app opens. To read a Remote File in full, the user uses Open in full to make a Remote Copy, or downloads the file to keep it in a folder of their own.
L11. **Paths May Not Exist Yet**: A Remote File or Live Glob may be added before any file exists; it waits and starts reading when a file appears. A Device that cannot be reached or a folder that does not exist is refused when adding.
L12. **Leaving The Window**: A line that leaves the Live Window loses its Marker, stops counting toward Filter Values, and a Break at the top of the view says older lines have left. A Filter Value with no lines left disappears unless it is ticked. A Focus Tab whose current line left moves to the oldest line still held.
L13. **Window Per Remote File**: The Live Window size is one app-wide setting applied to each Remote File (and each Remote Command and Browser Console tab) separately, so a busy file never pushes a quiet file's lines out. A Local Live File has its own Live Window too, and has no Clear.
L14. **Download To Keep**: A Remote File, or every Remote File of a Live Log Space at once, can be downloaded to a chosen folder and then opened as a new Static Log Space. By default only the current file is downloaded; the user may tick Rotated Files to take along, and they are kept as they are, compressed ones included.
L15. **Devices In Use Stay**: A Device cannot be deleted while a Live Log Space or another Device's Jump Server uses it; the app lists what uses it instead.
L16. **Config Is Imported, Not Followed**: Devices can be imported from `~/.ssh/config` and refreshed on request; the app never reads it while connecting, and an imported Device is an ordinary Device the user can edit. When the file names hosts that are not saved yet, the Devices list offers to import them; dismissing the offer imports nothing, and Import stays in the Devices menu.
L17. **Sign-in Prompts Need The User**: Answers to Sign-in Prompts are never stored. A Device that needs them is never reconnected by itself — after a lost connection or on reopening a Project it waits for the user to press Connect.
L18. **Quick Connect Saves A Device**: A Remote File always belongs to a saved Device. Quick Connect reuses the Device matching the typed user, host and port (or the typed Device name) and otherwise saves a new one when the file is added.
L19. **Agent Keys Stay In The Agent**: With ssh-agent sign-in the app never sees or stores the private key; it only asks the agent to sign.
L20. **Globs Stay Live**: A Live Glob keeps adding the files that come to match it while the Log Space is open and when it is reopened. A matching file is never added twice; a Rotated File is never added as its own Remote File, since it is an earlier Generation of the file it belongs to (see Rotated File); a file already read under another name is never read again; and a file removed by the user is not added again by its Live Glob unless the user adds that exact path again. How many files one Live Glob reads at once and how often its folder is checked are app-wide settings. Each file it brings has its own Live Window (L13).
L21. **Gone Is Not An Error**: A file of a Live Glob that disappears from its Device becomes Gone: its lines stay, a Break is drawn, and it does not count toward the worst state in the status bar. If a file appears again at the same path it continues as a new Generation (L5).
L22. **(Removed 2026-12-15)**: "One Device Per Live Log Space" no longer holds: a Live Log Space may follow several Devices and this computer (ADR-0031). The number is kept so the other rules' references stay.
L23. **Stopping A Glob Keeps Its Files**: A Live Glob can be stopped and resumed. While stopped, its files keep reading live and can still become Gone, but no new matching file is added. Resuming checks the folder at once and reads files that appeared meanwhile from their start, within the Live Window. A stopped Live Glob stays stopped when the Project is reopened, and reopens only the files it already had that still exist.

L24. **Rotated Files Are Earlier Generations**: The Rotated Files of a Remote File show as Generations above the current file, never as Source Files of their own. Their order is by time of last write, the newest nearest the current file. When a Remote File has been read to its first line and the Live Window has room, the newest Rotated File is read on automatically if it is not compressed; an older one, or a compressed one, is read only by Open in full. Open in full reads no Rotated File the user did not tick.
L25. **Starting Time Uses The File's Clock**: A Starting Time is compared with the times as written in the file. A span such as `1h` is counted back from the newest line of the file, not from the clock of this machine or of the Device (L8).
L26. **Full Read Never Cuts Silently**: Open in full reads no more than the Full Read Limit. When the estimate is above it the app asks before reading; when the real count reaches it during the read the app stops and draws a Break "stopped at Full Read Limit".
L27. **A Device Keeps No List Of Logs**: A Device keeps how to reach it, not which files to read. What to read is chosen each time, in Device Files or the file picker. Changing a Device's settings never changes a Live Log Space that already reads it until it reconnects.
L28. **Connecting Reads Nothing**: Only Follow (in Device Files or the file picker) and a click on a Recent Open start reading. Nothing else starts following by itself: not connecting, not opening a Device's tab, not changing a Device's Connection Type or settings. Following what a Live Log Space already follows opens that Live Log Space instead of making another.
L29. **Closing The Device Tab Disconnects**: The Devices list says only what each Device is: its Connection Type's icon with a dot for its connection, its name, its short address. A click opens the Device's tab on its settings and connects nothing; a double click opens it and connects. There is no Disconnect: closing the Device's tab ends its shell and files and cancels connecting. A Live Log Space reading that Device keeps the connection until it is closed too, as the last tab that shows files of a Device ends the connection (44).

**Canvas, Search and Filter**

4. **Unified Scrolling**: The horizontal scrollbar always spans the full viewport width. Every column scrolls sideways with the others; none is pinned (sticky columns were dropped, superseding ADR-0001).
4a. **Columns Line Up**: In a view, each column starts and ends at the same horizontal position on every row and right under its Column Header, whatever its text holds (wide characters, emoji, right-to-left text, tabs). Text longer than its column never pushes the next column. The Main View and the Bottom View each line up on their own.
5. **No Word Wrap**: The canvas operates strictly in unconstrained horizontal mode (`ListHorizontalSizingBehavior::Unconstrained`). Word wrap is permanently deprecated.
6. **Open Dynamic Sizing with Hitbox Safety Floor**: Columns auto-size to fit their longest content without any arbitrary `max_width` ceiling, unless the user set a width by hand. A cell narrower than its text ends it with "…" (a Column Header's name too); MESSAGE is never cut. A minimal `min_width` safety floor (~36–48px) strictly protects the interactive hitbox so columns cannot be collapsed into an unclickable zero-width state.
7. **Search Is Line-Wide**: A Search Expression matches against the whole raw line, never against a single column or field. Hiding a column does not change what matches. Each shown cell paints the Matches it holds; a Match line whose Matches are all in hidden columns (or in text no column shows) has a mark in the Gutter whose tooltip names those columns.
8. **Search Is Case-Insensitive**: There is no match-case option. Case is folded per Unicode (e.g. `Đ` matches `đ`).
8a. **Search Is Diacritic-Sensitive**: Diacritics are never ignored. `lỗi` matches only `lỗi`, and `loi` does not match `lỗi`. Composed and decomposed forms of the same character match each other. Filter string comparisons follow the same Unicode rules.
9. **Search Expressions Have No Regex Or Negation**: Only `&&`, `||` and parentheses combine Search Terms. `&&` binds tighter than `||`. The Regex Switch (in Search and in Focus Find) makes the whole field one regex instead; the two never mix in one field, and there is no negation either way (ADR-0019).
10. **Phrase Whitespace**: Any run of whitespace in the raw line satisfies a space between words of a Phrase.
11. **Bare Adjacency Is A Phrase**: Words next to each other without an operator form one Phrase. A Phrase directly followed by a parenthesised group, or the reverse, is a syntax error.
11a. **Switching Focus Tab Moves The View**: Each Focus Tab remembers its current line, which is its current Focus Find when there is one. Opening a Focus Tab jumps the view to that line.
12. **Invalid Expression Keeps Last Matches**: While the typed Search Expression is incomplete or invalid, the Matches from the last valid expression stay shown and an error indicator appears beside the field.
13. **Filter Combination**: Within one column a row passes when it meets one of the shown values (or the column shows none) and none of the hidden ones; shown values combine with OR. Across columns, and with the Time Range, they combine with AND.
14. **Filter Has No Regex**: Filter matches by equality (Filter Value) or contains (Custom Value) only.
15. **Filter Counts Ignore Other Filters**: A column's Filter Values and their row counts never change because other filters are applied. They count the lines the view holds: counted as the file is read (the values read so far show while Indexing goes on), new values appended unticked and counts grown as lines arrive, and counts shrunk as lines leave a Live Window. A column that grows past 1000 distinct values keeps the conditions already set but accepts no new ones.
16. **Search Counts Only Filtered Lines**: In the Parsed View, only lines that pass Filter count as Matches. The Match count, next/previous, the overview ruler, the highlights in the view and the Bottom View all use this one set.
17. **No View Panel, No Quick Settings**: There is no View panel and no Quick Settings next to Search. Column pinning stays on the Column Header and column width stays adjustable by drag and Auto-fit. Density lives in Settings › Log view (and the Command Palette). Showing and hiding columns lives in the Columns panel, one switch for the Main View and the Bottom View both, Source included (the Column Header's "Hide column" and "+N hidden" lead there; ADR-0021), and Log Formats are edited from "Log Format…".
18. **Missing Value Never Matches**: A row with no value in a column never matches any Filter Value or Custom Value of that column. It is hidden while the column shows values, and stays visible while the column only hides values. There is no "(empty)" value.
19. **Continuation Lines Inherit**: A Continuation Line takes the timestamp, level, module and every other value of its Parent Line, so Filter, Time Range and Highlight Rules treat it like its Parent Line; it passes Filter when its Parent Line does. Its own text stays its message. Filter counts and Level Markers count only the Parent Line. Lines before the first timestamp have no Parent Line and are always shown. Times are compared in the file's own clock, with no timezone conversion.
20. **Filter And Scope Per View, Marker Per Line**: A Log Space's Filter and Scope are shared by all its files, and each File View has its own; both are remembered automatically and restored when reopened, also across restarts. A Marker belongs to one line of one file and shows wherever that line is shown; removing the file from the Log Space removes its Markers. Bookmarks are remembered per view in the same way. Search and the Focus Tabs, with their Focus Finds, are per view too but kept only while the app runs and the view's tab stays open. There are no project-level saved presets.
21. **One Verb Per Layer From A Cell**: The only shortcuts from a cell are `Hide …` (writes the Scope) and `Focus on …` (writes the Filter); the conditions themselves are shown and edited only in their sections. A cell's context menu may also offer "Highlight rows where…", which creates an ordinary Highlight Rule managed with all the others, and "Log Format…", which opens the Log Format editor on the cell's file with one of its lines as the sample.
22. **Interleave By Timestamp**: A Log Space's rows are ordered by timestamp across files. Equal timestamps keep the order of files in the Log Space, then line order. Continuation lines stay with their parent row. Lines before a file's first timestamp take that first timestamp. A file with no timestamps goes after all other rows and is flagged.
23. **Columns Are United By Name**: A Log Space's columns are the union of columns detected in its files, matched by name. Field Columns from JSON, Log Formats and Detected Fields are united by field name too.
24. **Space Kinds Never Mix**: A Static Log Space only gains local files by import (opening an Archive adds its Unpacked Files to a Static one only), and Remote Copies by Open in full; a Live Log Space only gains local files, Remote Files, Live Globs, Remote Commands and Browser Console tabs, never Remote Copies.
25. **Files Are Read-Only**: The app never changes a local file, an Archive or a Remote File. Removing it from a Log Space leaves it untouched on disk or on its server. Opening an Archive writes what is inside it beside it, never over a file already there, and the app never deletes what it wrote: those files are the user's. A Remote Copy is static too: it does not follow the Remote File when it changes, until the user chooses Reload. Removing a Remote Copy from a Log Space deletes its content from the app's data folder.
26. **No Editor**: The app never edits a log and holds no text the user typed as one. (Retired: Scratch Log Space, scratch files, editing in the Raw View; ADR-0018.)
27. **Logs Come From Files Or Devices**: Lines enter the app only by opening files (Static Log Space) or by connecting to a Device (Live Log Space). (Retired: Save As of a scratch file.)
28. **Log Space Names Are Unique Per Project**: A Log Space needs a non-blank name not used by another Log Space in the same Project.
29. **One File Order Per Log Space**: A Log Space's files are ordered either by when they were added or by name. The same order is used in the sidebar and for breaking timestamp ties.
30. **Parsed Text Is Stored Text**: Every cell in the Parsed View that comes from the line (all but the Gutter, the Source Column and the `_` of a Continuation Line) shows exactly the characters of that line as stored. The app may read meaning from a value (a level, a time) to sort, filter or place Level Markers, but never rewrites the text it shows.
31. **No Marker Panel**: There is no list or panel of Markers. Markers are found by reading, or by the stripe each leaves on the Overview Ruler (a neutral one: its color shows in the Ruler Lens over a few rows, not on the ruler), and are changed or removed from the marked text itself. The Bookmarks Tab lists Bookmarks, never Markers.
32. **Marker Over Highlight**: A Marker's color always shows above any Highlight Rule color. Between Highlight Rules, the rule higher in the list wins.
33. **Highlight Rules Belong To The Project**: Highlight Rules are shared by every Log Space in a Project, remembered automatically, and each can be switched off without being deleted. They apply in the Parsed View and the Bottom View.
34. **One Row Per Stored Line**: Every stored line is its own row in the Parsed View, continuation lines included, so line numbers match the file. A continuation line fills only the `message` column.
35. **Selection Is Stored Text**: A selection in the Parsed View may run across cells and rows, and copying it gives the stored text of the selected range. Copying from the Bottom View gives only the lines it lists.
36. **Regex Reads Columns And Search**: Regex is used in Log Formats, to decide which stretch of text a cell takes, and in Search and Focus Find while their Regex Switch is on. Filter has no regex (rule 14). (Retired: Extraction Rules. Rules saved by an older version are ignored and dropped on the next save.)
37. **No Column Renaming**: A column always shows its own name; there is no alias. (Retired: Column Labels. A label saved by an older version is ignored.)
38. **One Value Per Field Per Line**: When several sources give a value for the same field name on a line, the value is taken in this order: fixed column or JSON, then Log Format, then Detected Fields.
39. **Unmatched Lines Lose Nothing**: A line that a Log Format does not match is still one row, keeps its text in MESSAGE, and only leaves empty the cells that could not be read.
40. **Invalid Patterns Keep Last Preview**: While the template of a Log Format is invalid, the Preview keeps the result of the last valid one. The error shows only once the user stops typing or leaves the field.
41. **A Jump Never Narrows**: Go to Time, next/previous Match and next/previous error only move the current line. They never change Search, Filter, the Time Range or which lines the view and the Bottom View show, and what is typed in the Go to bar is not remembered.
42. **Reading Never Blocks**: Opening a file, Search, a Filter or Highlight Rule Custom Value, a new Detected Field and another Log Format all run in the background with progress; results show as they come, and the view can always be read and scrolled.
43. **Text Stays On Disk**: The app never holds the text of every line in memory: only the lines shown and a small set around them. A Remote File's lines are on disk in its Remote Cache (L10). A Local Live File holds the lines of its Live Window in memory, bounded like any Live Window (`.scratch/devices-review/issues/16`).
44. **Only The Open Tab Reads**: When the app opens only the chosen tab is read; every other tab is a Dormant Tab. Only the open tab reads: a tab the user leaves stops reading at once, but for two kinds that keep reading while open: a Live tab with Watch on, and a Live Log Space with a Remote Command, a Browser Console tab, or a Log Terminal whose command runs (stopping one loses its lines: there is no file to catch up from) (ADR-0026, ADR-0039). An idle Log Terminal follows the rule: its tab going Dormant ends the shell, which starts again in the same folder at the next line. Its Line Indexes stay in memory as a Warm Tab while they fit in the Warm Tab Budget, the tab left longest ago going Dormant first; a Dormant Tab reads its files again when chosen (a Remote File from its Remote Cache, then only what is new on the Device). Closing the last tab that shows files of a Device ends the connection to it.
45. **Syntax Color Sits Lowest**: Text is painted, from the top, by a Marker, a Highlight Rule, a Search Match, a Text Highlight, Syntax Color or a Value Color (they color different cells), then the default color. A higher paint covers a lower one only over the characters (or cell) it covers. Turning off Search Highlight or Syntax Color changes nothing about the other, nor about which lines Match. Only the lines on screen are tokenized, and at most their first 4096 bytes.
46. **Lines And Text Are Selected Apart**: The Gutter makes a Line Selection; a drag in cells selects text. Selecting either opens nothing. Line Selections are for copying lines and Bookmarks; selected text, inside one cell, is for copying, Markers and Text Highlights.
47. **A Marker Stays In One Line**: A Marker never spans lines. Marking a stretch of several lines is done by making them a Bookmark.
48. **One Key Per Mark**: `M` puts a Marker on the selected text in the color used last, and `M` again changes it to the next color; `H` makes a Text Highlight of it; `B` makes a Bookmark of the Line Selection, or adds it to the Target Bookmark when one is set; `⇧B` adds it to the Bookmark used last.
49. **Bookmarks Are Undone, Not Confirmed**: Making, changing and removing a Bookmark asks nothing; the status bar offers Undo (⌘Z) for a moment.
50. **A Bookmark Keeps Lines, Not Copies**: A Bookmark holds lines of its Log Space by file, Generation and line number, like a Marker, and shows them as stored. A line that leaves a Live Window stays in the Bookmark as "no longer held": its number, no text, nothing copies it. A line whose file is removed from the Log Space leaves the Bookmark.
51. **Bookmarks From The Bottom View**: A Bookmark made from a Focus Tab starts with the tab's Search and Filter as its note. "Bookmark all lines" on a Focus Tab makes one Bookmark of every line it lists.
52. **One Script, Every Device**: A Terminal Command is written once, in the app or the Project, and never copied to a Device. What differs between Devices goes into Device Variables, not into a second copy of the command. A Terminal Command never runs on this computer. Run in the Terminal of a Live Log Space of one Device it never asks where to run (local files beside that Device do not count as a place); of two or more Devices it runs on the Device of the selected line, and asks which Device when no line is selected or the line is of a local file, remembering the answer for that Terminal until a line of another Device is selected. A Live Log Space of local files only has no Terminal. Run from where it is managed, it asks only when more than one Device can run it.
