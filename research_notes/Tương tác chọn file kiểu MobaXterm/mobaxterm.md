# MobaXterm SFTP side panel ("SSH-browser"): interaction model

Scope: the graphical browser in the left sidebar of an SSH session tab (Mobatek calls it the "SSH-browser" and renamed it from "SFTP browser" in v8.4). It is not the separate two-pane "SFTP session" type. Versions covered: v22 to v26.6 (2022 to Oct 2026). The main primary source is the official changelog on the Home Edition download page. The official documentation is brief on UI detail.

Legend: **[confirmed]** means a cited source backs it. **[UNVERIFIED]** means recalled from general product knowledge or screenshots with no citable text found. Check those in a running copy before copying them.

## 1. Structure: flat list or tree, columns, Follow terminal folder

### Takeaway
It is a flat, single-folder list in Explorer "details" style, not a tree. It has sortable, resizable columns, an address bar at the top, and a "Follow terminal folder" checkbox at the bottom. Since v25.2 that checkbox is on by default, and it moves the list to the shell's `cd` target.

### Cited Findings
- Connecting over SSH opens "a graphical SSH-browser" in the left sidebar for drag-and-drop over SFTP or SCP. The session setting "SSH-browser type" can be None, SFTP protocol, SCP (enhanced speed) or SCP (normal speed). [confirmed] — [MobaXterm documentation](https://mobaxterm.mobatek.net/documentation.html)
- If SFTP fails, it falls back to SCP (v8.4), with better SFTP-failure detection to "trigger SCP protocol switch" in v25.0. With SCP it reuses the terminal's SSH connection. Since v24.2 a failed SCP browser can restart "in multiplex mode by using the terminal session channel". [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- The panel looks like a "Windows File Explorer-like view" and by default "points to the home directory of the logged in user". [confirmed] — [Managed Server review](https://www.managedserver.eu/recensione-di-mobaxterm-il-tool-per-eccellenza-di-ogni-sistemista-linux/)
- Address bar: in v22.0 graphical browsers gained the ability to "jump directly to them using the top address bar". [confirmed, partial quote] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Columns: sortable in reverse order, with sort preferences saved (v9.4). Column sizes are saved and restored across restarts (v26.4). The selection is refreshed when the sort order changes (v22.1). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html); [Mobatek blog 9.4](https://blog.mobatek.net/post/mobaxterm-new-release-9.4)
- Exact column set: Name, Size (KB), Last modified, Owner, Group, Access (permission string such as `drwxr-xr-x`). [UNVERIFIED, from screenshots in memory]
- There is a ".." parent-folder entry at the top of the list, whose display was "enhanced" in v9.2. Hidden (dot) files are "faded out" (v9.2). A toolbar button toggles showing hidden files (v7.4). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Follow terminal folder: the session setting "Follow SSH path (experimental)" places the browser in the terminal's folder and "may not work on old Unix systems". [confirmed] — [Documentation](https://mobaxterm.mobatek.net/documentation.html)
- The checkbox is labelled "Follow terminal folder" and sits at the bottom of the panel. [confirmed] — [Managed Server review](https://www.managedserver.eu/recensione-di-mobaxterm-il-tool-per-eccellenza-di-ogni-sistemista-linux/); [Univ. of Reading guide](https://research.reading.ac.uk/act/knowledgebase/arc-ssh-with-mobaxterm-step-by-step-guide/)
- Changelog history of Follow terminal folder [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html):
  - v25.2: "the 'Try to follow SSH path in the browser' setting is now enabled by default in SSH sessions".
  - v26.0: it follows the path even when it was changed via a macro. A bug was fixed where the folder showed empty when a listing and Follow fired at the same time.
  - v26.4: fixed an empty browser when quickly switching tabs with Follow enabled.
  - v26.6: "the SSH browser follows the current terminal path even when the browser tab is hidden".
- Before v26.6, Follow did not update while the left pane showed another tab. The workaround was to run `cd .` after switching back. [confirmed for old versions] — [Stack Overflow mirror](https://kiwix.lema.org/stackoverflow.com_en_all_2023-11/questions/72193255/mobaxterm-follow-terminal-folder-doesn-t-work)
- Follow breaks when login scripts print output, for example `ntpdate` in `.bashrc`. The fix is to redirect that output to `/dev/null`. The official FAQ also warns that echoes in startup scripts break SFTP. [confirmed] — [Stack Overflow mirror](https://kiwix.lema.org/stackoverflow.com_en_all_2023-11/questions/41830936/mobaxterm-follow-terminal-folder-stfp-and-byobu); [Documentation sec. 6.8](https://mobaxterm.mobatek.net/documentation.html)
- With a jump host, the browser shows the first host's files, not the hosts reached through it. [confirmed] — [Univ. of Reading guide](https://research.reading.ac.uk/act/knowledgebase/arc-ssh-with-mobaxterm-step-by-step-guide/)
- Global settings (Settings → Configuration → SSH): "Enable graphical SSH-browser", "Automatically switch to SSH-browser tab after login", "Preserve file dates during SSH-browser transfer". [confirmed] — [Univ. of Reading guide](https://research.reading.ac.uk/act/knowledgebase/arc-ssh-with-mobaxterm-step-by-step-guide/)
- v26.4: users can choose the browser's location by clicking the SSH browser title icon. [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)

### Inferences
- The model is "one current folder plus navigation", like Explorer's details view. There is no expandable tree. Following the shell's cwd is the signature feature, and Mobatek kept investing in it through 2026 (hidden-tab follow, macros, race fixes).
- Follow is a one-way sync from terminal to browser. No source says clicking a folder in the browser `cd`s the terminal. Middle-click pasting a path into the terminal is the reverse bridge (see section 2).

### Gaps
- Exact column names and default column set were not confirmed in text.
- Whether the address bar is editable free text with autocomplete or a breadcrumb was not confirmed. The changelog says "jump directly... using the top address bar", which implies typing a path.

## 2. Mouse interactions: click, double-click, Ctrl/Shift-click, middle-click, right-click, drag-and-drop

### Takeaway
Double-clicking a folder enters it. Double-clicking a file downloads it to a temp copy and opens it in the configured "default text editor", which is MobaTextEditor by default. Saving it triggers an upload prompt. Multi-select with Ctrl/Shift works, and several files can be edited at once. Middle-click pastes the item's full path into the terminal. Drag-and-drop works both ways with Windows Explorer and the desktop.

### Cited Findings
- "In the SSH side browser, you can double-click on a remote file in order to edit it directly using your favorite program. Your changes will be saved to the remote server automatically!" [confirmed] — [Documentation sec. 1.6](https://mobaxterm.mobatek.net/documentation.html)
- The global setting "Default text editor program" defaults to the embedded MobaTextEditor. The browser lets you edit remote files with MobaTextEditor (sec. 6.1). [confirmed] — [Documentation](https://mobaxterm.mobatek.net/documentation.html)
- Users can set the default editor to another program, such as Notepad++. [confirmed, forum] — [Devolutions forum](https://forum.devolutions.net/topics/29872/sftp-connection-doesnt-allow-me-to-edit-files)
- Multi-select: "you can now select and edit multiple files in the SSH-browser" (v12.0). In v11.0, editing several remote files with the same name was fixed. [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Standard Windows list multi-select: Ctrl-click toggles an item, Shift-click selects a range, and single click selects. [UNVERIFIED; implied by the v12.0 multi-select, but the exact modifiers are not documented]
- Middle-click "on an SSH-browser element copies full path to the terminal" (v11.1). In v8.1 it copied "the item path to the SSH session". [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Mouse button 4 (back) goes to the parent directory (v23.2). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Drag-and-drop to and from the remote server: "drag and drop files directly from or to the remote server". [confirmed] — [Documentation](https://mobaxterm.mobatek.net/documentation.html)
- v26.5: "in SFTP sessions, files can now be dragged directly from the remote server into a subfolder in the local file browser". This applies to the separate SFTP session type. [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Uploading a folder over an existing folder with the same name merges their contents (v10.6, SCP). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Right-click on files or folders lets you change permissions (v9.4, SFTP sessions). v9.2 added "a graphical editor for files/folders permissions through SSH, SFTP or SCP". A "Properties" entry exists and shows sizes in bytes (v9.4). An "Open with" contextual entry exists (fixed in v22.0 for FTP/SFTP sessions). MobaTextDiff can be launched from the SSH browser (v26.1 fix). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html); [Mobatek blog 9.4](https://blog.mobatek.net/post/mobaxterm-new-release-9.4)
- Full right-click menu, as recalled: Open (default editor), Open with..., Open with default program/associated app, Download, Upload to current folder, Delete, Rename, New folder, New empty file, Copy file path / Copy full path, Permissions, Properties, Refresh, Compare (MobaTextDiff). [UNVERIFIED. Only "Open with", "Properties", permissions and MobaTextDiff are confirmed by the changelog. No source listing the full menu was found.]
- One user opened a file via a "view" option, which opened it in their local editor, and found their edits were not saved back. This suggests a separate read-only "view" path besides "edit". [confirmed, forum; product not fully clear] — [Devolutions forum](https://forum.devolutions.net/topics/29872/sftp-connection-doesnt-allow-me-to-edit-files)

### Inferences
- The ergonomics to copy are: double-click means "open for work" and is never a mode switch; middle-click bridges the item to the terminal (path paste); the back mouse button goes up a level; drag-out goes straight to Explorer.
- Edit and view are distinct. Edit is double-click with save-back. "Open with" or view hands the app a temp copy.

### Gaps
- No source confirms whether double-clicking a binary or non-text file goes to the Windows-associated app or still to the text editor.
- The exact menu order and labels were not found. A screenshot of v25 or v26 is needed.

## 3. Keyboard shortcuts, path bar and toolbar

### Takeaway
F2 renames, F5 refreshes, arrows, Enter and Backspace navigate, type-ahead jumps to an item by its first letter, and Ctrl+V or Shift+Insert pastes Windows files to upload them. The toolbar is a row of icon buttons above the list, and the address bar sits at the top.

### Cited Findings
- "you can now navigate in the SFTP browser using arrows, return and back keys" (v8.2). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- "added F2 shortcut for quick rename of sessions, but also files and folders in SSH-browser" (v10.5). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- F5 refreshes: v11.1 fixed duplicate entries "when pressing F5 without releasing the key in SSH-browser". v9.0 added F5 refresh for local folders in SFTP sessions. [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- "typing the first character of a file/folder in SSH-browser now gets you to that file/folder" (v11.1). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- "you can now paste some files to the SSH browser using Ctrl+V or Shift+Insert" (v22.3). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Delete key deletes the selection after a confirmation. [UNVERIFIED]
- Confirmed toolbar buttons [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html); [Mobatek blog 9.4](https://blog.mobatek.net/post/mobaxterm-new-release-9.4):
  - show/hide hidden files (v7.4)
  - ASCII/Binary toggle (v7.4)
  - Reconnect (v7.4)
  - SUDO mode, shown only in SCP mode (v9.4)
- The download icon downloads the selected file. A green upload button opens a local file picker and uploads into the remote folder currently shown. [confirmed] — [Notre Dame guide via search snippet](https://cassandra.nd.edu/general_pages/m/mobaxterm.html) (page cert expired, snippet only); [Fordham guide](https://storm.cis.fordham.edu/~yli/documents/CISC2200Fall21/3_TransferFilesMobaXtermWINDOWS.pdf)
- The download location is remembered across restarts (v20.2). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Full toolbar order, as recalled: Parent folder, Download, Upload, Refresh, New folder, New file, Delete, Toggle hidden, ASCII, Sudo, Reconnect. [UNVERIFIED]

### Inferences
- The keyboard set is Explorer-standard: arrows, Enter, Backspace, F2, F5 and type-ahead. Paste-from-clipboard as upload is a cheap but valued addition.

### Gaps
- Not confirmed: Delete key behavior, Ctrl+A, Ctrl+C (copy path vs. download), and whether Enter on a file opens it in the editor.
- No text source lists the toolbar labels or tooltips.

## 4. Edit then auto-upload, transfer progress, name clashes

### Takeaway
After an edited temp copy is saved, a confirmation popup asks whether to upload it back. Its buttons were restyled in v23.6. Transfers show a progress dialog, and since v26.0 the size is computed before a download starts. Until v26.4 there was no overwrite confirmation. v26.4 added "a confirmation prompt before overwriting files downloaded or uploaded with the SSH browser".

### Cited Findings
- v23.6: "after having modified a remote file, the confirmation popup now contains buttons with borders". This confirms a save-back confirmation popup exists. [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- The documentation says changes are "saved to the remote server automatically". [confirmed] — [Documentation](https://mobaxterm.mobatek.net/documentation.html). Inference: "automatically" means the upload is triggered by a watch on the temp file, with a confirmation step.
- The exact popup text and buttons (something like "File X has been modified. Do you want to upload it to the server?" with Yes / No / an option to stop asking) could not be confirmed. [UNVERIFIED]
- Edge cases fixed: "when editing a file and simultaneously clicking on another one" (v20.x); permissions of edited files were sometimes lost (fixed v22.1); permissions are preserved after a direct edit in SCP mode (v9.1); "a 'permission denied' error message is now displayed when modifying a remote file through SCP" (v10.4). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Progress and size: v26.0 calculates the download size "immediately before the download begins". v24.4 added multi-block transfers. v25.4 improved speed. v26.2 fixed delayed session close with "SCP transfer in progress, please wait". v22.1 added "better detection of pending transfers when SSH connections are closed". [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Name clashes: v26.4 "added a confirmation prompt before overwriting files downloaded or uploaded with the SSH browser". Before that, overwrites were silent. Folder uploads over a same-named folder merge (v10.6). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- What the progress window looks like (per-file bar, cancel, queue) was not confirmed. [UNVERIFIED]

### Inferences
- Even with "automatic" save-back, Mobatek uses an explicit confirmation per save, which avoids accidental overwrites. Overwrite prompts came late (2026), so silent overwrite was a long-standing weakness.

### Gaps
- No source confirms the progress UI style (modal vs. inline, background queue) or whether a transfer can continue while browsing.
- No rename-on-clash or "keep both" option is documented.

## 5. Known complaints and limits

### Takeaway
The recurring problems are: the browser breaks when login scripts print text; Follow terminal folder is flaky (hidden tab, races, old Unix); drag-and-drop is unreliable for many or large files; listing is slow on big folders; the browser fails with keyboard-interactive or 2FA auth; and it does not see through jump hosts. Many were fixed in 2024 to 2026 releases.

### Cited Findings
- "The drag-and-drop file browser works reliably only for a small number of small files". For large trees it "will fail or silently drop files". The guide recommends rsync instead. [confirmed] — [NHR@KIT docs](https://docs.nhr.kit.edu/services/mobaxterm/)
- An OpenWrt user reports sidebar drag-and-drop failing even after switching from SFTP to SCP. [confirmed, forum] — [OpenWrt forum](https://forum.openwrt.org/t/mobaxterm-file-drag-n-drop-fails/141178)
- A r/mobaxterm post (via a mirror) reports the download button leaving the cursor busy for minutes before the download window appears. [confirmed, low-quality mirror] — [r/mobaxterm mirror](https://lr.us.psf.lt/r/mobaxterm)
- Login-script output breaks SFTP and Follow. Keyboard-interactive auth can stop the tab from appearing or cause repeated password prompts. For "connection reset", the FAQ suggests disabling the SSH-browser. [confirmed] — [Documentation sec. 6.8](https://mobaxterm.mobatek.net/documentation.html)
- Performance: big folders were slow to list (improved v11.0, v12.4, v26.0); SFTP mode used a lot of CPU (reduced v25.1). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- Symlink downloads were sometimes truncated (fixed v26.0). Files over 4 GB had issues in SCP mode (older fix). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- With two connections to the same server, Follow tracked the wrong terminal (fixed v11.0 and v20.4). [confirmed] — [Changelog](https://mobaxterm.mobatek.net/download-home-edition.html)
- A user saved an edited remote file and the upload never finished. [confirmed as report, via search summary only] — [Univ. of Toronto SciNet mirror of changelog/search result](https://support.scinet.utoronto.ca/education/go.php/534/links/index.php/view/377/)

### Inferences
- For a log viewer the lessons are:
  1. Keep the file list independent of shell output.
  2. Make cwd-follow robust when the panel is hidden, which took Mobatek until v26.6.
  3. Prompt on overwrite from day one.
  4. Make large or bulk operations visibly report progress and failures instead of dropping files silently.

### Gaps
- No direct Reddit or r/sysadmin threads were reached (search did not surface them). Mobatek has no public bug tracker; the changelog is the only official issue record.
- The TU Dresden PDF tutorial (https://doc.zih.tu-dresden.de/access/misc/basic_usage_of_MobaXterm.pdf) holds screenshots only and could not be rendered here. It may confirm the toolbar and context menu.
