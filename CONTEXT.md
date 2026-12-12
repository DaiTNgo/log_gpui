# Log Viewer Domain

Log viewer canvas, virtualized log streaming, and spatial grid layout.

## Language

### Spaces

**Project**:
The top-level investigation unit the user switches between. It holds Log Spaces and never shares state with other Projects.
_Avoid_: Workspace.

**Log Space**:
A named group of log files inside a Project, opened as one canvas whose rows from all its files are interleaved by timestamp. It is exactly one of a Static Log Space or a Live Log Space, and files can be added or removed after it is created. It stays in the sidebar when its tabs are closed and across restarts, with its files, Filter, Highlights, Focus Tabs and Bookmarks, until the user removes it; removing asks nothing and can be undone.
_Avoid_: Log File Space, file space.

**Source File**:
The file inside a Log Space that a row came from.
_Avoid_: Origin, input.

**File View**:
A single file of a Log Space opened on its own, showing only that file's rows.
_Avoid_: File tab, single view.

**Pinned Tab**:
A tab of the tab strip kept at its start. It moves in front of the other tabs, shows a pin in place of the close button, and stays when Close Others, Close to the Left/Right or Close All run and when `⌘W` is pressed on it; clicking its pin closes it. Like every tab, it is kept across restarts. The right-click menu of a tab also copies the path of a File View's file, shows it in Finder, and shows its Log Space in the sidebar.
_Avoid_: Pin Toggle (that pins a column), frozen tab, sticky tab.

**Source Column**:
The column in a Log Space's Parsed View that names each row's Source File. It is pinnable and filterable. Whether it shows, in the Canvas and the Focus Pane alike, is its switch in the Columns section, kept by the Log Space; a new Log Space takes it from the "Source Column" setting, which also sets it in any Log Space whose switch was never changed (ADR-0021).
_Avoid_: File column, origin column.

**Log Name Column**:
The column in a Log Space's Parsed View, right after the Source Column, that names each row's log: its Source File's name without a rotation suffix and then a compression suffix, by the rule that tells a Rotated File (`message.0` and `message.1` are both `message`, `db.log.1.gz` is `db.log`). What stands before the file name (a folder, `<server>:`, `<archive> › `) is kept, so the same name on two Devices is two logs. It is filterable and pinnable, hidden until turned on by its switch in the Columns section, which the Log Space keeps and which shows it in the Canvas and the Focus Pane alike; a Filter on it holds while it is hidden. A File View has none.
_Avoid_: Stream, Stream Column (that is a Remote Command's stdout/stderr), file family, base name.

**Settings**:
The tab where every app-wide setting is changed, opened by the gear in the title bar or ⌘,. Its pages are Log view, Live & remote, Memory, Keymap, Log Formats and Terminal commands. A change applies at once and is kept; a changed value can be put back to its default.
_Avoid_: Preferences, options, config window.

**Quick Settings**:
The toolbar popover holding display switches for the open view, such as density.
_Avoid_: View panel, view options.

**Keymap**:
Which Shortcut runs which Command of the Command Palette, changed on the Keymap page of Settings and kept in `keymap.json` as the changed Commands only. A Command can have several Shortcuts; giving one a Shortcut another Command had moves it. A Shortcut without ⌘ or ⌥ works only while no text field has the cursor. The Fixed Keys (Esc, the arrow keys, ⌘C, ⌘1–⌘9, ⌘Tab) cannot be taken. The Focus Window keeps its own fixed keys.
_Avoid_: Keybindings, hotkeys.

**Command Palette**:
The floating box, opened with ⌘K, that runs any Command by typing words of its name. It shows only the Commands that work in the current tab, each with its Shortcut.
_Avoid_: Command bar, action menu.

**Static Log Space**:
A Log Space that is a fixed import of local files, Archive Entries or Remote Copies. It shows its local files as they are on disk and reads one again when it changes; it has no Live/Pause, Follow or Generation. It is made by choosing "Static" on the New Log Space switch, or by dropping files on the window with no dialog open: it is then created at once and named after the first file.
_Avoid_: Imported Log Space, imported space, snapshot space, read-only space.

**Archive**:
A `.zip`, `.tar`, `.tar.gz`/`.tgz` or single `.gz` file dropped or picked like a log file. It is never added itself: it stands for the Archive Entries inside it. Recognized by its first bytes, not its extension.
_Avoid_: Compressed file, bundle.

**Archive Entry**:
A text file inside an Archive, added to a Static Log Space and shown as `<archive name> › <path in archive>` (a lone `.gz` shows its name without `.gz`). It is unpacked once, in the background, to the app's archive cache and read from there like a local file; it is never read live.
_Avoid_: Extracted file, unpacked file.

**Live Log Space**:
A Log Space that follows files as they are written: Local Live Files and Remote Files on Devices reached over SSH, on one timeline. Its files are read-only and keep receiving new lines while one of its tabs is the open tab; leaving the tab stops them but keeps the connection to the Device. It is made by choosing "Live" on the New Log Space switch.
_Avoid_: Remote Log Space, remote space, tail space, SSH space, server space, remote tab.

**Local Live File**:
A local file in a Live Log Space. It has Generations like a Remote File, but no Live Window or Clear: it is read whole from disk.
_Avoid_: Tailed file, local remote.

**Remote File**:
A file on a Device, in a Live Log Space, named by its server and its path on that server. A Remote File is either added by its path or brought in by a Live Glob. Edit… changes its path, Device or Starting Time in place: it keeps its place in the Log Space and its File View. Only the Starting Time changing reads the same file again and keeps its Markers; another path or Device makes it another file, so its lines and Markers go.
_Avoid_: SSH file, server log.

**Rotated File**:
A file on a Device that holds an earlier Generation of a Remote File: it sits in the same folder and is recognised by its name (`<name>.<N>`, `<name>-<YYYYMMDD>`, `<name>-<YYYY-MM-DD>`, with or without a `.gz`, `.bz2`, `.xz` or `.zst` suffix). A Rotated File is not a Remote File of its own: it shows as the Generations above the current file.
_Avoid_: Backup file, old log, archive log.

**Remote Copy**:
The content of a Remote File and the Rotated Files chosen, read whole once into the app's data folder and added to a Static Log Space as `<server>:<path>`. A Remote Copy is static and read-only: it does not follow the file on the Device until the user chooses Reload.
_Avoid_: Download, snapshot, cached file.

**Live Glob**:
A glob on one Device, kept by a Live Log Space, whose matching files are the space's Remote Files, including files that appear after it was added. The glob may only be in the file name. Edit… changes its pattern, folder or Device in place: files that still match go on untouched, files that stop matching are removed (not Gone), new matches are added, and the dialog previews `+N files · −M files · K kept` first.
_Avoid_: Wildcard, watch, pattern, auto-add.

**Stopped Live Glob**:
A Live Glob the user has stopped watching: the files it already brought keep reading live, but it adds no new matching files until the user resumes it. Stopping is not Pause: lines keep arriving.
_Avoid_: Paused glob, frozen glob, disabled glob.

**Gone**:
The state of a Remote File that came from a Live Glob and no longer exists on its Device. Its lines stay until the Log Space's last tab is closed; it is not brought back when the Log Space is opened again.
_Avoid_: Deleted, missing, stale.

**Recent Paths**:
The paths and Live Globs last added from one Device, offered again in the file picker. Kept per Device for the whole app.
_Avoid_: History, favorites, Bookmark (that keeps lines of a log).

**Recent Opens**:
What the user lately opened or followed through the file picker, local or remote, each with the files, Devices and Log Space it went into. One click on a Recent Open does the same again; changing it first goes through the picker.
_Avoid_: History, Recent Paths (those are per Device, offered while browsing one).

**Follow Device**:
The one-click action on a Device that starts reading it in a new Live Log Space named after the Device, or opens the Live Log Space that already reads exactly that. What it reads depends on the Connection Type: over SSH, the files of the newest Recent Open on that Device (none yet opens the file picker at that Device instead); over ADB, its logcat; over Serial, its Serial Stream; over Telnet, its Log Command. Its menu also offers the other ways to read that Device (other files, one app's logcat, another command) or adding to a Live Log Space that already exists.
_Avoid_: Auto-follow, connect (connecting alone follows nothing).

**Live Window**:
The newest lines a Remote File holds, up to a set number of lines. A Local Live File has none. Lines older than the window are no longer shown; only Open in full reads them.
_Avoid_: Buffer, cache, history limit.

**Remote Cache**:
Where the lines a Remote File or Remote Command received are kept on the user's disk while a tab shows it, read through a Line Index like a local file. It lets the text stay out of memory and lets a Dormant Tab show its lines again at once. It goes when no open tab shows the file and when the app quits; it is never a saved copy (that is a Remote Copy).
_Avoid_: Mirror, download, local copy.

**Device**:
The saved details for reaching one machine, by one Connection Type. Over SSH: address, port, user, how to sign in (key, password, or ssh-agent (SSH_AUTH_SOCK, 1Password, Secretive, a chosen socket; on Windows System/1Password mean the OpenSSH agent pipe and Pageant is also offered), optionally followed by questions the server asks such as a one-time code), and optionally a Jump Server. Over ADB, Serial or Telnet it keeps what that type needs (see Connection Type). A Device may belong to one Device Group and carry tags. Devices are shared by every Project.
_Avoid_: Server (its old name), host, machine, connection, remote, SSH profile, session.

**Device Group**:
A named heading that Devices are listed under in the Devices list and the Device chooser, such as `prod` or `staging`. A Device belongs to at most one.
_Avoid_: Folder, environment, cluster.

**Connection Type**:
How the app reaches a Device; each Device has exactly one. SSH reads files and runs Remote Commands on a machine. ADB reaches an Android phone, tablet, TV box or emulator over USB or over Wi-Fi (Wireless debugging), reads its Logcat and its files. Serial reads a Serial Stream from a port. Telnet signs in with a user and password sent unencrypted and runs a Log Command.
_Avoid_: Protocol, transport, session type.

**Logcat**:
The log an Android Device keeps through ADB, read live from the buffers the user ticks (main, system, crash, events, radio), optionally only for one app. Each line keeps its own time, level, tag and process.
_Avoid_: Android log, adb log.

**Serial Stream**:
Whatever a Serial Device prints on its port (port, baud rate, data bits, parity, stop bits, flow control), cut into lines. A line with no time of its own gets the time it arrived. Only one app can read a port at a time.
_Avoid_: UART log, console output, COM log.

**Log Command**:
The command a Telnet Device runs after signing in, such as `logread -f`, whose output is the log. Without one, Follow Device asks for a command.
_Avoid_: Startup command, tail command.

**Quick Connect**:
Adding a Remote File by typing `user@host[:port]:/path` in one field. It reuses a matching SSH Device or saves a new one. Typed without a path, it opens the file picker at `/var/log/` on that Device.
_Avoid_: Ad-hoc connection, temporary server.

**Sign-in Prompt**:
A question the server asks while signing in (keyboard-interactive), such as a password or a one-time code, shown to the user as asked. Answers are never stored.
_Avoid_: 2FA dialog, OTP box.

**Jump Server**:
A Device that the app connects through to reach another Device that is not directly reachable.
_Avoid_: Bastion, proxy, jump host.

### Live

**Follow**:
A view switch that keeps the newest line in sight: while it is on, the view scrolls to each new line as it arrives. Turning it off leaves the view where it is while new lines keep arriving.
_Avoid_: Tail, auto-scroll, stick to bottom.

**Pause**:
A switch that stops a Log Space from taking in new lines from its files. While paused, the view, Filter and Focus Pane do not change.
_Avoid_: Freeze, stop, tail off.

**Break**:
A labelled divider drawn between two rows where a file's lines stop being continuous, such as when the file was rotated or truncated, or the connection to its Device was lost and regained. It is not a row: it has no line number, is never a Match, never passes or fails Filter, and is never copied.
_Avoid_: Gap row, separator line, marker.

**Generation**:
The stretch of a live file's lines between two rotation or truncation Breaks. Line numbers start again at 1 in each Generation, matching the file on disk or on its Device, and a line is known by its Generation and line number. The older Generations of a Remote File can also be read from its Rotated Files on the Device; the Generation just before the current file is the newest Rotated File. Those of a Local Live File stay readable after it is rotated or replaced, until its tab goes Dormant.
_Avoid_: Segment, epoch, rotation.

**Starting Time**:
Where reading a Remote File begins, instead of its last lines: a time on the clock of the file, or a span such as `1h` counted back from the newest line of the file.
_Avoid_: Since, offset, time filter (a Time Range is a Filter; the Starting Time decides which lines are read at all).

**Terminal**:
A panel of a Live Log Space, opened from the status bar, for causing log lines while reading them, in the manner of an agent CLI rather than a raw shell. A line starting with `/` runs a Terminal Command; a line starting with `!` runs a shell command on the Log Space's chosen Device. After each, it names the lines the command caused in the Log Space. Like the Inspector it docks above the Focus Pane by default and can be dragged beside the Focus Pane, under the context sidebar, or to float.
_Avoid_: Shell, console, SSH session, Remote Command (that is a source of log lines).

**Terminal Command**:
A named action run from the Terminal with `/` and its arguments, such as `/launch home`, each with its own Shortcut: built into the app (`/launch`, `/bookmark`, `/server`, `/clear`, `/help`) or declared by the project in `.logviewer/commands.toml`.
_Avoid_: Slash command, macro, alias.

**Command Set**:
A named file of Terminal Commands, used in the Projects chosen for it and run on the Devices chosen for it (none chosen: every Device). "My commands" is in every Project; the Project's own `.logviewer/commands.toml` is in that Project only. Managed in the Commands dock; ✎ on a command edits it in a Commands tab.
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

**Scan**:
Reading the text of every line again in the background for something that needs it (Search, a Custom Value, a new Detected Field, another Log Format), with progress and results that show as they are found.
_Avoid_: Search job, background search.

**Dormant Tab**:
A tab whose lines are not read: not yet since the app opened (the tabs open at quit come back Dormant, but for the one shown), or let go when the user left it and it no longer fit in the Warm Tab Budget. It keeps its Filter, Focus Tabs, Search Expression, place, Markers and Bookmarks, and is read again when chosen; its Remote Files show the lines in their Remote Cache at once and read only what is new.
_Avoid_: Unloaded tab, sleeping tab, lazy tab.

**Warm Tab**:
A tab the user just left whose files keep their Line Index in memory, within the Warm Tab Budget. It reads nothing until chosen again; then it shows at once and reads only what was written to its files meanwhile. Past the budget the tab left longest ago becomes a Dormant Tab. Its Remote Files are never kept: they open again from their Remote Cache.
_Avoid_: Cached tab, background tab, kept tab.

**Warm Tab Budget**:
The most memory every Warm Tab may keep, one value for the whole app (512 MB by default). Off (0) makes a tab Dormant as soon as it is left.
_Avoid_: Tab cache size, memory limit.

**Parsed View**:
The one view of a log, the Unified Canvas: the file split into detected columns, with Search, Markers and Highlight Rules. It always shows every line, and the columns switched on in the Columns section, the same ones as the Focus Pane below it (TIMESTAMP and MESSAGE always; Source only for a Log Space of two or more files), scrolling sideways when they do not fit; Filter narrows only the Focus Pane (ADR-0021). There is no other view of the lines (ADR-0018).
_Avoid_: Raw View, table view, grid view.

### Marking

**Marker**:
A color the user puts by hand on text they selected within one cell of one line of one file (any cell: TIMESTAMP, LEVEL, MODULE, a field, MESSAGE; or the Inspector), so it stands out when reading or in a screenshot. It sits on the characters of the stored line, so the Inspector paints the same ones. It never spans lines: a stretch of lines is kept as a Bookmark. Selecting text never opens anything: `M` paints it in the color used last (`M` again changes to the next color), "Mark here" in the Selection Menu paints it in a chosen color, and "Color…" there or Color Selection (⌘⇧H) opens the color bar.
_Avoid_: Tag, annotation, Bookmark (that keeps whole lines).

**Line Selection**:
Whole lines selected by clicking or dragging in the Gutter of the view or the Focus Pane (Shift extends, ⌘ adds). It is apart from selecting text in a cell, the only other kind of selection (text never runs from one cell or line into another): it is for copying lines (⌘C when no text is selected) and making Bookmarks, never for colors or Filter. A right click on a line outside it replaces it with that line, without Undo.
_Avoid_: Row selection, multi-select.

**Bookmark**:
One or more lines of a Log Space kept together with a note, as proof of what happened, in an order the user arranges. Made from a Line Selection with `B`, the `+` the Gutter shows on hover, or the Line Menu; lines can be added later and single lines removed. The lines of the Bookmarks show a bar in the Gutter.
_Avoid_: Evidence, clip, Marker (that colors text).

**Target Bookmark**:
The Bookmark that `B` and the Gutter's `+` add lines to instead of making a new one, set with "+ Add lines" on its card and ended with Done or Esc. While set, a strip under the Search field names it.
_Avoid_: Active bookmark, current bookmark.

**Bookmarks Tab**:
The tab of the Focus Pane listing the Log Space's Bookmarks as cards, each with its note, file and lines; from it they are reordered, edited, copied as Markdown or exported.
_Avoid_: Evidence tab, bookmark panel.

**Line Menu**:
The right-click menu on a line where no text is selected under the pointer: on the Line Selection when the line is in it, else on that line alone (which becomes the Line Selection). It has Copy line / Copy N lines, Bookmark, and an "Add to Bookmark" submenu (the Bookmark used last first, with `⇧B`; absent while the Log Space has none). Never colors, Filter or Log Format….
_Avoid_: Gutter menu, row menu.

**Selection Menu**:
The right-click menu on text selected in one cell, in the Parsed View, the Focus Pane or the Inspector. It offers Copy, "Mark here" (`M`), "Highlight everywhere" (`H`) and "Color…", then removing the Marker or Text Highlight the selection is on. A selection over several lines in the Inspector offers Copy only. It never filters nor makes a Highlight Rule: those are made in the right dock. A right click on a cell with nothing selected opens the Line Menu.
_Avoid_: Cell menu, context menu.

**Level Marker**:
The symbol the app puts automatically in the Gutter of error and warning lines. It is not a Marker and the user cannot set or remove it.
_Avoid_: Passive marker, auto marker.

**Highlight Rule**:
A condition on the values of one column paired with a color. In the Parsed View, rows that meet it are shown in that color for as long as the rule is on.
_Avoid_: Marker, color rule, keyword highlight.

**Text Highlight**:
A stretch of text and a color, kept by the Project: every place in any line where that text appears, ignoring letter case, gets that color behind it, in every view and every Log Space of the Project, new live lines included. Made from "Highlight everywhere" in the Selection Menu, or the color bar of a selection with "Everywhere" (or Alt+click), recolored and removed from the Selection Menu of any place it paints; removing it removes it everywhere. A Marker shows one place the user found; a Text Highlight helps find every place.
_Avoid_: Keyword highlight, quick highlight, Marker.

**Value Color**:
The text color the app gives each value of an identifier column in the Parsed View and the Focus Pane, worked out from the value itself, so the same value always has the same color in every file and every session. Every column has one except the timestamp, message/payload and level columns and columns of numbers, booleans or JSON. The user cannot change or switch it per column or value, only turn Value Colors off for the whole app. It colors text, never a background, and gives way to the text color chosen for a Marker or Text Highlight under it.
_Avoid_: Hash color, auto color, identifier highlight.

**Highlight Palette**:
The fixed set of colors offered for Markers, Text Highlights and Highlight Rules, each hue in several shades, next to a free color picker.
_Avoid_: Color list, swatches.

**Syntax Color**:
The color of the text of a log line by kind of token: timestamp, level, module, number, quoted string, identifier (UUID, IPv4, URL), the key of `key=value`, stack trace and `Caused by:`. It paints text color only, never a background, in the Focus Pane, the Inspector and the message cell of the Parsed View (whose other cells keep their own colors). Fixed per theme, not chosen by the user. One app-wide setting, on by default and kept across restarts. Markers, Highlight Rules and Search Matches paint over it.
_Avoid_: Syntax highlighting, token colors, Highlight Rule.

### Lines

**Continuation Line**:
A stored line with no timestamp of its own that comes after a line with one, such as a stack trace line. It is its own row; its cells other than the message show a muted `_`, while Filter and Highlight Rules use the values of its Parent Line.
_Avoid_: Sub line, child line, stack line.

**Parent Line**:
The nearest line above a Continuation Line that has its own timestamp.
_Avoid_: Head line, main line.

**Time Gap**:
A thin rule along the top edge of a Main View row, with a label such as "+12.4 s" starting in the Gutter, drawn when the line comes more than the Time Gap setting (5 s by default; 0 turns it off) after the nearest line above it in the view that has its own timestamp. Continuation Lines never have one and are passed over when looking up; a row under a Break has none, since the Break explains the quiet. It is not a row: it has no line number, does not change the row's height, is never a Match, never copied, and has no effect on Filter. Unlike a Break, it says nothing about the file, only about the time between two lines shown. The Bottom View does not draw it.
_Avoid_: Gap row, pause marker, delta row.

### Canvas, Search and Filter

**Column Header**:
The top-anchored label area of a data column providing title identification, resize handling, and column-level controls (the Sticky Column pin). The Canvas and the Focus Pane each have one, with the same columns. Its right-click menu has "Hide column" (not on TIMESTAMP or MESSAGE, which always show), undone with ⌘Z, and "Columns…"; while columns are switched off, "+N hidden" at its end opens the Columns section. A column is never renamed there (ADR-0021).
_Avoid_: Column title, table header.

**Sticky Column**:
A data column that retains its natural position at `scroll_x = 0`, but remains anchored to the left margin (immediately adjacent to the Gutter or preceding sticky columns) when the table is scrolled horizontally.
_Avoid_: Frozen column, locked column, fixed column.

**Pin Toggle**:
The interactive affordance on a Column Header used to anchor or release a Sticky Column.
_Avoid_: Pin button, freeze switch.

**Pin Toggle State**:
- `Unpinned (Idle)`: Hidden to preserve content-as-hero minimalism.
- `Unpinned (Hover)`: Revealed with muted emphasis (`text_muted`) on Column Header hover.
- `Pinned (Active)`: Persistently visible with accent emphasis (`text_accent`).
- `Pinned (Hover)`: Indicated with release affordance (`PushPinSimpleSlash`) for unpinning.

**Gutter**:
The persistent non-scrolling leftmost margin displaying line numbers and row markers, permanently anchored by domain rule. Clicking or dragging in it makes a Line Selection; a bar in it marks lines that are in a Bookmark.
_Avoid_: Margin, line number bar.

**Unified Canvas**:
The continuous scrollable rendering surface encompassing both sticky and free-scrolling columns, governed by a single full-width horizontal scrollbar. It shows the columns switched on in the Columns section, the same as the Focus Pane; TIMESTAMP and MESSAGE always show (ADR-0021).
_Avoid_: Split pane, dual grid.

**Partition Divider**:
The visual boundary (subtle vertical border and scroll shadow) marking the rightmost edge of anchored columns when content scrolls underneath.
_Avoid_: Split line, separator.

**Dynamic Column Width**:
A computed column width derived from the maximum character length of ingested field values and scaled by monospace character advance width, protected from collapse by a minimal `min_width` safety floor with no arbitrary maximum.
_Avoid_: Fixed width, hardcoded width.

**Column Resize Handle**:
The interactive boundary between adjacent Column Headers that supports dragging to resize or double-clicking to trigger Auto-fit.
_Avoid_: Divider, column split.

**Auto-fit**:
The automatic calculation of a column's width to match its longest ingested content based on monospace character advance width, floored by `min_width`.
_Avoid_: Best fit, auto size.

**Search**:
Finding and jumping between log lines that match a Search Expression. Search never changes which lines the view shows; it marks Matches across the whole view, moves the selection between them, and narrows the Focus Pane together with Filter.
_Avoid_: Query.

**Search Expression**:
What the user types into Search: Search Terms combined with `&&`, `||` and parentheses. With the Regex Switch on, the field holds one regex instead.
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
A log line of the view whose raw line satisfies the Search Expression, with every Phrase occurrence in it highlighted. Each distinct Phrase is colored by its own hue, however `||`, `&&` and parentheses join it to the others (`error && "error code"` has two colors, `a && b || c` three), and a Phrase repeated in the expression is one color. The hue is generated, not chosen: it comes from a hash of the Phrase, case-folded, so the same Phrase has the same color in every tab and every session, in Search and in Focus Find, and nothing is stored unless the user chose a hue for the Phrase (right-click the Phrase in a search field: a grid of colors; the color picked is kept exactly, as `#RRGGBB`, in every theme, and painted stronger than a generated one so it reads as the one chosen; a hue chosen earlier is kept as a hue, with lightness and saturation still fixed per theme); that choice is kept in the workspace state and holds on every surface. Hovering a color in that menu previews it without keeping it. Hues closer than about 30 degrees are pushed apart in order of appearance (past about 12 distinct Phrases closeness is accepted); lightness and saturation are fixed per light/dark theme. Where occurrences of two Phrases overlap, the longer Phrase's color wins. The Current Match shows the same colors, stronger, plus an outline. The colors are not part of the Highlight Rules palette. With the Regex Switch on, every match of the regex has one hue. Filter does not affect Matches; a Match may be a line the Focus Pane does not list.
_Avoid_: Hit, result.

**Filter**:
Narrowing the lines of the Focus Pane by the values of the file's columns, in the Parsed View only. Columns and their values are detected when the file is loaded, and the user picks values to show or hide. The only place where the user asks about a specific column. It lives only in the Filter section of the context sidebar; nothing above the view shows it, since the view always shows every line. Pausing it keeps the conditions but lets every line into the Focus Pane until it is applied again or a condition changes; pausing is not remembered.
_Avoid_: Query, view.

**Focus Pane**:
The full-width pane under the view and both sidebars, holding one or more Focus Tabs and the Bookmarks Tab; it shows one of them at a time, never two. The open Focus Tab lists only the lines passing both Filter and its Search Expression. Each line shows the same columns as the Canvas above it, switched on in the Columns section, in the same order (built-in, from Log Format, then Detected; ADR-0021), with its line number in a Gutter that makes Line Selections as the view's does. An empty Search Expression or an empty Filter sets no limit; when both are empty the pane is empty. Its current line and the view's selection always follow each other. It shows Markers, Level Markers and the Gutter bar of Bookmarks, and keeps up with tailed lines.
_Avoid_: Match Pane, Filter Log, result pane, search results.

**Focus Window**:
A separate window the Focus Pane can be moved into, to be made larger or put on another screen. While it is open the Focus Pane exists only there, together with the Search field of the open Focus Tab. It always follows the view open in the main window, and closing it or choosing "Move back" returns the Focus Pane under the main window. It is not reopened after a restart.
_Avoid_: Popup, second window, detached pane.

**Search Highlight**:
Whether the Focus Pane paints Search Matches, switched by the pen in the Focus Find bar (also in Settings and the Keymap). Off, the Focus Pane only lists the lines Search and Filter select, with nothing of the Search painted. One app-wide setting for every Focus Tab, on by default and kept across restarts. It never changes the view's painting, Highlight Rules, Focus Find or Syntax Color.
_Avoid_: Match paint toggle, pane highlighting.

**Focus Tab**:
One numbered tab (1, 2, 3, …) of the Focus Pane with its own Search Expression and its own Focus Find. The Search field in the toolbar always edits the open Focus Tab's Search Expression, and only the open tab's Matches are marked in the view. Numbers are never reused while the tab is open, and a new tab takes the next number after the highest. The last remaining Focus Tab cannot be closed.
_Avoid_: Search tab, result tab.

**Focus Find**:
Finding and jumping between the lines a Focus Tab already lists, written like a Search Expression, or as one regex with its own Regex Switch. On its own it never narrows the Focus Tab (the Find Filter does), and its finds are marked only in the Focus Pane.
_Avoid_: Pane search, sub-search.

**Find Filter**:
A mode of Focus Find, switched on and off per Focus Tab with the funnel in the find bar or the Keymap command `focus_pane.toggle_find_filter`: while on and the find text is not empty, the Focus Pane lists only the lines Focus Find finds among those Search and Filter selected, including lines appended later; no count of lines is shown. With empty find text it narrows nothing. It is never remembered: it is off whenever the app or the Log Space opens again, while the find text is kept.
_Avoid_: Pane filter, find-only mode.

**Inspector**:
A panel that always shows the whole stored text of the current line, with its Continuation Lines; clicking a line changes it, and ⌘I or its button at the right of the status bar hides and shows it. It is docked below the view by default, and can be dragged to dock beside the Focus Pane or under the context sidebar, or to float anywhere; where it is is remembered. It is the only place a line is read exactly as stored, all at once. Above that text, the Time band says how long the current line (a Continuation Line: its Parent Line) comes after the line above it, the line above of the same MODULE, the line above of the same Source File (a Log Space of two files or more), and the first line (a Static Log Space) or the last Break (a Live one); each row is a press away from the line it measures from. The band is not part of the line's text: selecting and copying the text never takes it.
_Avoid_: Details, fields panel, Raw View.

**Go to Line**:
Moving the view to a line number of one file, typed into the Go to bar above the view (Keymap command `navigate.go_to_line`). The line becomes the current line of the open Focus Tab, as a Search jump does. The number is read in the current line's file, else the first file of the view, or in the file named before it as `file:line`; a number past the last line lands on the last line with a note. A time typed instead (any form a log line has, or a time of day such as `10:05` on the day of the current line) lands on the first row at or after it; a time outside the view is refused with the view's time span.
_Avoid_: Jump to line, goto.

**Filterable Column**:
A detected column the user may filter on: it has at most 1000 distinct values, and it is not `timestamp` or `message`/payload. A column with more than 1000 distinct values is shown as unavailable with its distinct count and the reason.
_Avoid_: Facet, filter field.

**Distinct Count**:
The number of different values a column holds in the loaded file, shown next to the column when the user chooses a column to filter on.
_Avoid_: Cardinality, unique count.

**Filter Value**:
A value taken from the loaded file and shown as a checkbox under its Filterable Column. Ticking it matches rows whose value in that column equals it. Values that differ only by letter case are one Filter Value, shown in their most frequent form with counts added together; values that differ by diacritics stay separate.
_Avoid_: Option, facet value.

**Custom Value**:
A text the user types under a Filterable Column with "Add value". It matches rows whose value in that column contains the text, Unicode case-insensitively, without regex.
_Avoid_: Manual value, free text.

**Hide Mode**:
A per-column switch that turns a column's Filter Values and Custom Values from "show only these" into "hide these".
_Avoid_: Exclude, negate.

**Time Range**:
A From/To bound on the `timestamp` column, typed in any time form the app can read from log lines, or set by dragging on the Time Histogram (which writes the same text in From and To). An empty bound means no limit on that side. It is the only way to filter on `timestamp`.
_Avoid_: Date filter, time slider.

**Time Histogram**:
The strip above the list of a view whose lines have times (Log Space, File View; not the Focus Pane or the Focus Window): one column per span of time counting the Parent Lines in it, Error/Fatal red, Warn orange, the rest grey. Under a Filter, all lines show dim and those passing it solid; a tick marks a column with a Match. A click jumps to the first line of the column; a drag sets the Time Range (ADR-0017). Lines with no time are not drawn, only counted in a label. Turned on and off for every view by the Histogram button.
_Avoid_: Timeline, sparkline, volume chart.

**Field Column**:
A column of the Parsed View besides TIMESTAMP, LEVEL, MODULE and MESSAGE that shows a named field read from the line: a JSON key, a field of a Log Format, or a Detected Field turned on. Its cell is a stretch of the line's text.
_Avoid_: Custom column, extra column, dynamic column. A column made from a stretch of text is made by editing a Log Format.

**Coverage**:
The share of Parent Lines that have a value in a column, over the lines the view holds.
_Avoid_: Fill rate, match rate.

**Log Format**:
A named template describing a whole line with Format Tokens, shared by the whole app. It is chosen for a Log Space or a Source File, or applies on its own by a file name glob.
_Avoid_: Grok, parser, profile, schema.

**Format Token**:
A named pattern in a Log Format, such as `TIMESTAMP` or `IP`, written `%{TOKEN:field}`.
_Avoid_: Placeholder, macro.

**Auto-detect**:
How a line is read when no Log Format applies to it: JSON and the built-in layouts.
_Avoid_: Default parser.

**Detected Field**:
A field the app finds in lines on its own (a JSON key, or a `key=value` pair in MESSAGE), listed in the *Detected* group of the Columns section with its line count and a switch, off by default. A `key=value` field is read only while its switch is on; on, it shows in the Canvas and the Focus Pane alike (ADR-0015, ADR-0021).
_Avoid_: Suggested column, auto column.

**Side Panel**:
One of Filter, Highlights and Columns in the column at the right of a view. Each is a tab there; one shows at a time, or two with Split (one above the other). Closed panels are reopened from "+" or from their button in the status bar.
_Avoid_: Context sidebar, section, inspector panel.

**Columns** (a Side Panel):
The one place to show or hide columns, with one switch per column for the Unified Canvas and the Focus Pane both (Source and Stream included; Detected Fields are off by default), kept by the Log Space across restarts. TIMESTAMP and MESSAGE are listed with no switch: they always show. Each column is a switch and nothing else: columns are not reordered (both views keep the order by source) and not renamed, and the Log Format is chosen and edited from the sidebar's "Log Format…". Hiding a column only stops drawing it: Filter, Highlight Rules, Search and Value Colors give the same results (ADR-0021).
_Avoid_: Column manager, view panel.

## Rules & Constraints

**Live**

L1. **Pause Is Per Log Space**: Pause stops every file of the Log Space at once; there is no per-file pause. Resuming takes in every line written while paused, so nothing is skipped.
L2. **Follow Tracks The Scroll**: Scrolling away from the newest line turns Follow off; scrolling back to it turns Follow on.
L3. **Live Starts Fresh**: A Live Log Space always opens following and not paused, at its newest lines; Follow and Pause are not remembered. A Static Log Space has neither. A Static Log Space made by Open in full opens at the first line read.
L4. **Remote Opens At The End**: A Remote File first shows its last lines at once, or the lines from its Starting Time when the user chose one, then fills its Live Window with older lines in the background while it stays readable and live, until the Live Window is full, the Starting Time is reached or the file ends. When there is room left, the newest Rotated File is read on if it is not compressed (L24); other Rotated Files are read only by Open in full. Every load stays inside the Live Window. Line numbers are always the line's real number in its Generation on its Device.
L5. **Rotation Keeps History**: When a file is rotated, truncated or deleted, the lines already read stay, a Break is drawn, and reading continues in the new file as a new Generation, waiting for it to appear if needed. A Marker belongs to one line of one Generation.
L6. **Reconnect Without Loss**: A lost connection is retried by itself and reading resumes where it stopped, with a Break marking the outage. After a long outage the app stops retrying and waits for the user, and a Device that needs Sign-in Prompts is not retried by itself at all (L17).
L7. **Live Status In The Status Bar**: The connection state of a Live Log Space, and the Follow and Pause switches, are shown in the status bar only.
L8. **Remote Clocks Are Not Adjusted**: Rule 19 holds across Devices: times from different Devices are compared as written, with no timezone or clock-skew correction.
L9. **Readable Without Elevation**: A Remote File is read with the Device's own user. A file that user cannot read shows a permission error; the app never asks for elevated rights.
L10. **Live Is A Window, Not An Archive**: A Live Log Space may stay connected for as long as the user likes, but holds only the Live Window of each Remote File; the oldest lines leave as new ones arrive. What it received stays in its Remote Cache only while an open tab shows the file: closing that tab or quitting the app lets it go, and nothing is kept for the next time the app opens. To read a Remote File in full, the user uses Open in full to make a Remote Copy, or downloads the file to keep it in a folder of their own.
L11. **Paths May Not Exist Yet**: A Remote File or Live Glob may be added before any file exists; it waits and starts reading when a file appears. A Device that cannot be reached or a folder that does not exist is refused when adding.
L12. **Leaving The Window**: A line that leaves the Live Window loses its Marker, stops counting toward Filter Values, and a Break at the top of the view says older lines have left. A Filter Value with no lines left disappears unless it is ticked. A Focus Tab whose current line left moves to the oldest line still held.
L13. **Window Per Remote File**: The Live Window size is one app-wide setting applied to each Remote File separately, so a busy file never pushes a quiet file's lines out. A Local Live File has no Live Window: it is read whole from disk, and Clear never drops its lines.
L14. **Download To Keep**: A Remote File, or every Remote File of a Live Log Space at once, can be downloaded to a chosen folder and then opened as a new Static Log Space. By default only the current file is downloaded; the user may tick Rotated Files to take along, and they are kept as they are, compressed ones included.
L15. **Devices In Use Stay**: A Device cannot be deleted while a Live Log Space or another Device's Jump Server uses it; the app lists what uses it instead.
L16. **Config Is Imported, Not Followed**: Devices can be imported from `~/.ssh/config` and refreshed on request; the app never reads it while connecting, and an imported Device is an ordinary Device the user can edit. When the file names hosts that are not saved yet, the Devices list offers to import them; dismissing the offer imports nothing, and Import stays in the Devices menu.
L17. **Sign-in Prompts Need The User**: Answers to Sign-in Prompts are never stored. A Device that needs them is never reconnected by itself — after a lost connection or on reopening a Project it waits for the user to press Connect.
L18. **Quick Connect Saves A Device**: A Remote File always belongs to a saved Device. Quick Connect reuses the Device matching the typed user, host and port (or the typed Device name) and otherwise saves a new one when the file is added.
L19. **Agent Keys Stay In The Agent**: With ssh-agent sign-in the app never sees or stores the private key; it only asks the agent to sign.
L20. **Globs Stay Live**: A Live Glob keeps adding the files that come to match it while the Log Space is open and when it is reopened. A matching file is never added twice; a Rotated File is never added as its own Remote File, since it is an earlier Generation of the file it belongs to (see Rotated File); a file already read under another name is never read again; and a file removed by the user is not added again by its Live Glob unless the user adds that exact path again. How many files one Live Glob reads at once and how often its folder is checked are app-wide settings. Each file it brings has its own Live Window (L13).
L21. **Gone Is Not An Error**: A file of a Live Glob that disappears from its Device becomes Gone: its lines stay, a Break is drawn, and it does not count toward the worst state in the status bar. If a file appears again at the same path it continues as a new Generation (L5).
L22. **One Pick, Many Devices**: A path or Live Glob picked once can be added on several Devices at once; each Device gets its own Remote File or Live Glob, named `<server>:<path>`.
L23. **Stopping A Glob Keeps Its Files**: A Live Glob can be stopped and resumed. While stopped, its files keep reading live and can still become Gone, but no new matching file is added. Resuming checks the folder at once and reads files that appeared meanwhile from their start, within the Live Window. A stopped Live Glob stays stopped when the Project is reopened, and reopens only the files it already had that still exist.

L24. **Rotated Files Are Earlier Generations**: The Rotated Files of a Remote File show as Generations above the current file, never as Source Files of their own. Their order is by time of last write, the newest nearest the current file. When a Remote File has been read to its first line and the Live Window has room, the newest Rotated File is read on automatically if it is not compressed; an older one, or a compressed one, is read only by Open in full. Open in full reads no Rotated File the user did not tick.
L25. **Starting Time Uses The File's Clock**: A Starting Time is compared with the times as written in the file. A span such as `1h` is counted back from the newest line of the file, not from the clock of this machine or of the Device (L8).
L26. **Full Read Never Cuts Silently**: Open in full reads no more than the Full Read Limit. When the estimate is above it the app asks before reading; when the real count reaches it during the read the app stops and draws a Break "stopped at Full Read Limit".
L27. **A Device Keeps No List Of Logs**: A Device keeps how to reach it, not which files to read. What Follow Device reads on an SSH Device comes from Recent Opens; the file picker opens at `/var/log/` with nothing ticked. Changing a Device's settings never changes a Live Log Space that already reads it until it reconnects.
L28. **One Click Means On Purpose**: Follow Device and a click on a Recent Open start reading at once, without a picker step, because the user asked for exactly that. Nothing else starts following by itself: not connecting, not opening a Device's tab, not changing a Device's Connection Type or settings. Following what a Live Log Space already follows opens that Live Log Space instead of making another.
L29. **Closing The Device Tab Disconnects**: The Devices list says only what each Device is: its Connection Type's icon with a dot for its connection, its name, its short address. A click opens the Device's tab on its settings and connects nothing; a double click opens it and connects. There is no Disconnect: closing the Device's tab ends its shell and files and cancels connecting. A Live Log Space reading that Device keeps the connection until it is closed too, as the last tab that shows files of a Device ends the connection (44).

**Canvas, Search and Filter**

1. **Default Pin State**: Only the Gutter is anchored by default. All data columns (`TIMESTAMP`, `LEVEL`, `MODULE`, `MESSAGE`) start in their unpinned state.
2. **Pinnability**: The Gutter is always anchored; MESSAGE can never be pinned. TIMESTAMP, LEVEL, MODULE, the Source Column and every Field Column can be pinned.
3. **Order Preservation**: Pinned columns always keep the view's column order (TIMESTAMP → LEVEL → MODULE → Source → Field Columns in the Focus Pane's order by source), whatever order they were pinned in.
4. **Unified Scrolling**: The horizontal scrollbar always spans the full viewport width. Toggling a pin never shifts or resizes the scrollbar element itself.
5. **No Word Wrap**: The canvas operates strictly in unconstrained horizontal mode (`ListHorizontalSizingBehavior::Unconstrained`). Word wrap is permanently deprecated.
6. **Open Dynamic Sizing with Hitbox Safety Floor**: Columns auto-size to fit their longest content without any arbitrary `max_width` ceiling. A minimal `min_width` safety floor (~36–48px) strictly protects the interactive hitbox so columns cannot be collapsed into an unclickable zero-width state.
7. **Search Is Line-Wide**: A Search Expression matches against the whole raw line, never against a single column or field. Hiding a column does not change what matches. Each shown cell paints the Matches it holds; a Match line whose Matches are all in hidden columns (or in text no column shows) has a mark in the Gutter whose tooltip names those columns.
8. **Search Is Case-Insensitive**: There is no match-case option. Case is folded per Unicode (e.g. `Đ` matches `đ`).
8a. **Search Is Diacritic-Sensitive**: Diacritics are never ignored. `lỗi` matches only `lỗi`, and `loi` does not match `lỗi`. Composed and decomposed forms of the same character match each other. Filter string comparisons follow the same Unicode rules.
9. **Search Expressions Have No Regex Or Negation**: Only `&&`, `||` and parentheses combine Search Terms. `&&` binds tighter than `||`. The Regex Switch (in Search and in Focus Find) makes the whole field one regex instead; the two never mix in one field, and there is no negation either way (ADR-0019).
10. **Phrase Whitespace**: Any run of whitespace in the raw line satisfies a space between words of a Phrase.
11. **Bare Adjacency Is A Phrase**: Words next to each other without an operator form one Phrase. A Phrase directly followed by a parenthesised group, or the reverse, is a syntax error.
11a. **Switching Focus Tab Moves The View**: Each Focus Tab remembers its current line, which is its current Focus Find when there is one. Opening a Focus Tab jumps the view to that line.
12. **Invalid Expression Keeps Last Matches**: While the typed Search Expression is incomplete or invalid, the Matches from the last valid expression stay shown and an error indicator appears beside the field.
13. **Filter Combination**: Within one column, Filter Values and Custom Values combine with OR; across columns, and with the Time Range, they combine with AND.
14. **Filter Has No Regex**: Filter matches by equality (Filter Value) or contains (Custom Value) only.
15. **Filter Counts Ignore Other Filters**: A column's Filter Values and their row counts never change because other filters are applied. They count the lines the view holds: counted as the file is read (the values read so far show while Indexing goes on), new values appended unticked and counts grown as lines arrive, and counts shrunk as lines leave a Live Window. A column that grows past 1000 distinct values keeps the conditions already set but accepts no new ones.
16. **Search Counts Only Filtered Lines**: In the Parsed View, only lines that pass Filter count as Matches. The Match count, next/previous, the overview ruler, the highlights in the view and the Focus Pane all use this one set.
17. **Quick Settings Only**: There is no View panel. Column pinning stays on the Column Header and column width stays adjustable by drag and Auto-fit. Quick Settings holds only display switches (density). Showing and hiding columns lives in the Columns section (one switch for the Canvas and the Focus Pane both; the Column Header's "Hide column" and "+N hidden" lead there), and Log Formats are edited from "Log Format…".
18. **Missing Value Never Matches**: A row with no value in a column never matches any Filter Value or Custom Value of that column. It is hidden when the column shows only the chosen values, and stays visible in Hide Mode. There is no "(empty)" value.
19. **Continuation Lines Inherit**: A Continuation Line takes the timestamp, level, module and every other value of its Parent Line, so Filter, Time Range and Highlight Rules treat it like its Parent Line; it passes Filter when its Parent Line does. Its own text stays its message. Filter counts and Level Markers count only the Parent Line. Lines before the first timestamp have no Parent Line and are always shown. Times are compared in the file's own clock, with no timezone conversion.
20. **Filter Per View, Marker Per Line**: A Log Space's Filter is shared by all its files, and each File View has its own separate Filter; both are remembered automatically and restored when reopened. A Marker belongs to one line of one file and shows wherever that line is shown; removing the file from the Log Space removes its Markers. Focus Tabs, with their Search Expressions, Regex Switches, Focus Finds and current lines, and Bookmarks are remembered per view in the same way. There are no project-level saved presets.
21. **No Quick Filter Menu**: There is no quick menu for filtering by a cell value; filtering is done from the Filter section only. A cell's context menu may offer "Highlight rows where…", which creates an ordinary Highlight Rule managed with all the others, and "Log Format…", which opens the Log Format editor on the cell's file with one of its lines as the sample.
22. **Interleave By Timestamp**: A Log Space's rows are ordered by timestamp across files. Equal timestamps keep the order of files in the Log Space, then line order. Continuation lines stay with their parent row. Lines before a file's first timestamp take that first timestamp. A file with no timestamps goes after all other rows and is flagged.
23. **Columns Are United By Name**: A Log Space's columns are the union of columns detected in its files, matched by name. Field Columns from JSON, Log Formats and Detected Fields are united by field name too.
24. **Space Kinds Never Mix**: A Static Log Space only gains local files and Archive Entries by import, and Remote Copies by Open in full; a Live Log Space only gains local files, Remote Files, Live Globs and Remote Commands, never Archive Entries or Remote Copies.
25. **Files Are Read-Only**: The app never changes a local file, an Archive Entry (or its Archive) or a Remote File. Removing it from a Log Space leaves it untouched on disk or on its server. An Archive Entry is static: it does not follow the Archive if it changes. A Remote Copy is static too: it does not follow the Remote File when it changes, until the user chooses Reload. Removing a Remote Copy from a Log Space deletes its content from the app's data folder.
26. **No Editor**: The app never edits a log and holds no text the user typed as one. (Retired: Scratch Log Space, scratch files, editing in the Raw View; ADR-0018.)
27. **Logs Come From Files Or Devices**: Lines enter the app only by opening files (Static Log Space) or by connecting to a Device (Live Log Space). (Retired: Save As of a scratch file.)
28. **Log Space Names Are Unique Per Project**: A Log Space needs a non-blank name not used by another Log Space in the same Project.
29. **One File Order Per Log Space**: A Log Space's files are ordered either by when they were added or by name. The same order is used in the sidebar and for breaking timestamp ties.
30. **Parsed Text Is Stored Text**: Every cell in the Parsed View that comes from the line (all but the Gutter, the Source Column and the `_` of a Continuation Line) shows exactly the characters of that line as stored. The app may read meaning from a value (a level, a time) to sort, filter or place Level Markers, but never rewrites the text it shows.
31. **No Marker Panel**: There is no list or panel of Markers. Markers are found by reading or through the overview ruler, and are changed or removed from the marked text itself. The Bookmarks Tab lists Bookmarks, never Markers.
32. **Marker Over Highlight**: A Marker's color always shows above any Highlight Rule color. Between Highlight Rules, the rule higher in the list wins.
33. **Highlight Rules Belong To The Project**: Highlight Rules are shared by every Log Space in a Project, remembered automatically, and each can be switched off without being deleted. They apply in the Parsed View and the Focus Pane.
34. **One Row Per Stored Line**: Every stored line is its own row in the Parsed View, continuation lines included, so line numbers match the file. A continuation line fills only the `message` column.
35. **Selection Is Stored Text**: A selection in the Parsed View may run across cells and rows, and copying it gives the stored text of the selected range. Copying from the Focus Pane gives only the lines it lists.
36. **Regex Reads Columns And Search**: Regex is used in Log Formats, to decide which stretch of text a cell takes, and in Search and Focus Find while their Regex Switch is on. Filter has no regex (rule 14). (Retired: Extraction Rules. Rules saved by an older version are ignored and dropped on the next save.)
37. **No Column Renaming**: A column always shows its own name; there is no alias. (Retired: Column Labels. A label saved by an older version is ignored.)
38. **One Value Per Field Per Line**: When several sources give a value for the same field name on a line, the value is taken in this order: fixed column or JSON, then Log Format, then Detected Fields.
39. **Unmatched Lines Lose Nothing**: A line that a Log Format does not match is still one row, keeps its text in MESSAGE, and only leaves empty the cells that could not be read.
40. **Invalid Patterns Keep Last Preview**: While the template of a Log Format is invalid, the Preview keeps the result of the last valid one. The error shows only once the user stops typing or leaves the field.
41. **A Jump Never Narrows**: Go to Line, next/previous Match and next/previous error only move the current line. They never change Search, Filter, the Time Range or which lines the view and the Focus Pane show, and what is typed in the Go to bar is not remembered.
42. **Reading Never Blocks**: Opening a file, Search, a Filter or Highlight Rule Custom Value, a new Detected Field and another Log Format all run in the background with progress; results show as they come, and the view can always be read and scrolled.
43. **Text Stays On Disk**: The app never holds the text of every line in memory: only the lines shown and a small set around them. A Remote File's lines are on disk in its Remote Cache (L10).
44. **Only The Open Tab Reads**: When the app opens only the chosen tab is read; every other tab is a Dormant Tab. Only the open tab reads: a tab the user leaves stops reading at once. Its Line Indexes stay in memory as a Warm Tab while they fit in the Warm Tab Budget, the tab left longest ago going Dormant first; a Dormant Tab reads its files again when chosen (a Remote File from its Remote Cache, then only what is new on the Device). Closing the last tab that shows files of a Device ends the connection to it.
45. **Syntax Color Sits Lowest**: Text is painted, from the top, by a Marker, a Highlight Rule, a Search Match, a Text Highlight, Syntax Color or a Value Color (they color different cells), then the default color. A higher paint covers a lower one only over the characters (or cell) it covers. Turning off Search Highlight or Syntax Color changes nothing about the other, nor about which lines Match. Only the lines on screen are tokenized, and at most their first 4096 bytes.
46. **Lines And Text Are Selected Apart**: The Gutter makes a Line Selection; a drag in cells selects text. Selecting either opens nothing. Line Selections are for copying lines and Bookmarks; selected text, inside one cell, is for copying, Markers and Text Highlights.
47. **A Marker Stays In One Line**: A Marker never spans lines. Marking a stretch of several lines is done by making them a Bookmark.
48. **One Key Per Mark**: `M` puts a Marker on the selected text in the color used last, and `M` again changes it to the next color; `H` makes a Text Highlight of it; `B` makes a Bookmark of the Line Selection, or adds it to the Target Bookmark when one is set; `⇧B` adds it to the Bookmark used last.
49. **Bookmarks Are Undone, Not Confirmed**: Making, changing and removing a Bookmark asks nothing; the status bar offers Undo (⌘Z) for a moment.
50. **A Bookmark Keeps Lines, Not Copies**: A Bookmark holds lines of its Log Space by file, Generation and line number, like a Marker, and shows them as stored. A line that leaves a Live Window, or whose file is removed from the Log Space, leaves the Bookmark.
51. **Bookmarks From The Focus Pane**: A Bookmark made from a Focus Tab starts with the tab's Search and Filter as its note. "Bookmark all lines" on a Focus Tab makes one Bookmark of every line it lists.
