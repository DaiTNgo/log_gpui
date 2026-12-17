# Peer apps: file selection and opening models (compared with MobaXterm)

Scope: desktop remote-file browsers (WinSCP, FileZilla, Cyberduck, Transmit, Termius), IDE file panels (VS Code Explorer, JetBrains Project tool window), OS baselines (Finder, Windows File Explorer), and log tools (lnav, and others). Researched 2026-12-17. Official docs were thin on fine-grained click semantics, so several items are in Gaps. For VS Code, the setting text and the context-menu logic were read straight from the `microsoft/vscode` main-branch source, which is more exact than the docs.

## Single click vs double click vs Enter, on a file and on a folder

### Takeaway
IDE panels (VS Code, and JetBrains when set up for it) use a "single click = light open (preview), double click = commit (pin)" model, with a user setting to turn it off. Remote-file browsers (WinSCP, FileZilla, Cyberduck, Termius) use "single click = select, double click = act". The double-click action on a file can be configured (Edit/Open/Transfer), because users disagree on what it should do.

### Cited Findings
- **VS Code, file:** selecting a file in Explorer opens it in preview mode, which "reuses an existing tab". Double click gives it its own tab. Preview tabs show in italics — [VS Code UI docs](https://code.visualstudio.com/docs/getstarted/userinterface)
- **VS Code, `workbench.editor.enablePreview`** (default true): "There is a maximum of one preview mode editor per editor group… Its contents will be replaced by the next editor opened in preview mode… Opening a file from Explorer with a double-click persists its editor immediately." — [vscode source, workbench.contribution.ts](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/workbench/browser/workbench.contribution.ts)
- **VS Code, `workbench.list.openMode`**: values `singleClick` (default) and `doubleClick`. Description: "Controls how to open items in trees and lists using the mouse (if supported). Note that some trees and lists might choose to ignore this setting." — [vscode source, listService.ts](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/platform/list/browser/listService.ts)
- **VS Code, folder: `workbench.tree.expandMode`**: values `singleClick` (default) and `doubleClick`. "Controls how tree folders are expanded when clicking the folder names." In code, `doubleClick` sets `expandOnlyOnTwistieClick`, so a single click on the name then only selects and the chevron still expands — [vscode source, listService.ts](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/platform/list/browser/listService.ts)
- **VS Code, open to the side:** Ctrl+Enter (⌃Enter on macOS), or Alt+click a file — [VS Code UI docs](https://code.visualstudio.com/docs/getstarted/userinterface)
- Users who dislike single-click preview pair `openMode: doubleClick` with preview settings. One user reported the change needed a restart — [Stack Overflow mirror, "disable preview file with single click"](https://dev.library.kiwix.org/content/stackoverflow_en_nopic_2021-08/questions/40336583/how-to-disable-preview-file-with-single-click-in-vs-code)
- **JetBrains Project tool window:** options "Enable Preview Tab" (view files "in a single tab one by one") and "Open Files with Single Click" (without it, you double-click to open). "You cannot disable this option if you enable the preview tab." "Open Directories with Single Click" makes folders expand on one click. Otherwise "you need to double-click a directory to open it" or use the Expand icon. "Always Select Opened File" syncs the tree to the editor — [JetBrains Project tool window](https://www.jetbrains.com/help/idea/project-tool-window.html)
- **WinSCP:** "Operation to perform on double-click" on a file can be **Open**, **Copy** (transfer) or **Edit** (default). With Copy, "Confirm copy on double-click operation" can be turned off to transfer at once. "Full row select" off means only the name selects a row — [WinSCP Preferences, Panels](https://winscp.net/eng/docs/ui_pref_panels)
- **FileZilla:** by default, double-clicking a file (with an active connection) **transfers** it. A "Double-click action on files" dropdown changes this — [FileZilla Pro FAQ](https://filezillapro.com/docs/v3/faq/how-to-modify-double-click-behavior). A FileZilla ticket notes there is no good default when users want a remote double-click to transfer and a local one to open — [FileZilla Trac #12331](https://trac.filezilla-project.org/ticket/12331). Another reports that with the action set to None, Shift+double-click still transfers several files — [FileZilla Trac #13151](https://trac.filezilla-project.org/ticket/13151)
- **Cyberduck:** double-clicking a folder navigates into it. Preference "Double click opens file in external editor". **Return renames** by default (preference "Return key selects folder or file to rename"). Cmd/Ctrl+Down enters a folder and Cmd/Ctrl+Up goes up. Space toggles Quick Look (macOS) — [Cyberduck Browser docs](https://docs.cyberduck.io/cyberduck/browser)
- **Termius (desktop):** double-click a file, or right-click > Open / Open with, to download it to a temp folder for editing. Termius then offers to upload the changes — [Termius SFTP docs](https://docs.termius.com/organize-and-connect-to-hosts/managing-files-with-sftp)

### Inferences
- Two families. The **IDE family** treats opening as cheap and reversible: preview replaces itself, so a single click can open. The **transfer family** treats opening as costly (a download or an editor launch), so a single click only selects and the double-click action is a setting.
- For a log viewer, opening a remote log file is closer to the transfer family: it costs a network read and maybe a large file. A VS Code-style preview (single click shows it in one reusable tab, double click or an edit pins it) is still a strong pattern if the preview is lazy and cheap.
- Enter has no common meaning: open in VS Code (by convention), rename in Cyberduck (Finder heritage). A log viewer should pick Enter = open, matching the Windows audience (the user runs Windows 11).

### Gaps
- No official doc states what Enter does in VS Code Explorer, JetBrains Project view, or FileZilla.
- Transmit settings page returned 404. Transmit double-click behavior is not verified.
- Royal TSX / Tabby SFTP: no time to fetch docs. Not verified.
- Finder and Windows File Explorer baselines (double click opens a file or enters a folder; Enter opens in Explorer; Return renames and Cmd+O / Cmd+Down opens in Finder) come from general knowledge, not a fetched source.

## Tree (expand in place) vs flat list (navigate into) vs both

### Takeaway
IDEs are tree-only (expand in place). Remote-file browsers default to a flat list you navigate into, with a tree as an option: WinSCP Commander hides its tree by default, WinSCP Explorer shows a tree on the left, Cyberduck switches List ⌘1 / Outline ⌘2.

### Cited Findings
- WinSCP Commander: the directory tree is "hidden by default". Enable it from the Options menu or a context menu — [WinSCP Commander](https://winscp.net/eng/docs/ui_commander)
- WinSCP Explorer: "directory tree on the left", remote side only. It "can be used in the same way as Windows File Explorer" — [WinSCP Explorer](https://winscp.net/eng/docs/ui_explorer)
- Cyberduck: "View → as List (⌘1) or View → as Outline (⌘2) for expandable folders". In outline view, Right/Left arrows expand and collapse — [Cyberduck Browser docs](https://docs.cyberduck.io/cyberduck/browser)
- VS Code: chevron (twistie) always expands. A click on the folder name expands too, unless `workbench.tree.expandMode` is `doubleClick` — [vscode source](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/platform/list/browser/listService.ts)
- JetBrains: single or double click on a directory per option, or the Expand icon — [JetBrains docs](https://www.jetbrains.com/help/idea/project-tool-window.html)

### Inferences
- "Both" is common: the tree for location, the list for contents (WinSCP Explorer, Windows Explorer). For a picker of several log files spread over sibling folders (for example `/var/log/app/*.log` plus `/var/log/nginx/`), a tree with expand in place lets the user pick across folders in one selection. A flat list loses the selection when navigating away.

### Gaps
- No source on whether WinSCP or FileZilla keep a selection across folder changes (generally they do not, but this is unverified).

## Multi-select model and what actions take the selection

### Takeaway
Everyone uses Ctrl/Cmd+click (toggle) and Shift+click (range). WinSCP Commander adds Norton-Commander keys (Space/Insert, mask select). The actions that take the selection are transfer/download, delete, drag, and "open to the side"/open several.

### Cited Findings
- VS Code: Ctrl/Cmd toggles and Shift selects a range. Multi-select enables delete, drag and drop, and open to the side on several items — [VS Code UI docs](https://code.visualstudio.com/docs/getstarted/userinterface). `workbench.list.multiSelectModifier` (`ctrlCmd` default, or `alt`). The "Open to Side" mouse gesture adapts to avoid clashing with it — [vscode source](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/platform/list/browser/listService.ts)
- VS Code context logic (`getContext` in explorerView.ts): if there is a multi-selection and the focused item is in it, commands act on the whole selection. Otherwise they act on the focused item only — [vscode source, explorerView.ts](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/workbench/contrib/files/browser/views/explorerView.ts)
- WinSCP Commander: "Space just selects/deselects the focused file". "Insert" selects and moves focus down, so pressing Insert five times selects five files. **Selection and focus are separate**. The standard Windows selection style can be chosen instead. There is a Mark menu (select by mask, etc.) — [WinSCP Commander](https://winscp.net/eng/docs/ui_commander); [WinSCP file panel](https://winscp.net/eng/docs/ui_file_panel)
- WinSCP Explorer interface: selection works as in Windows File Explorer — [WinSCP file panel](https://winscp.net/eng/docs/ui_file_panel)
- FileZilla: Shift+double-click transfers several selected files — [FileZilla Trac #13151](https://trac.filezilla-project.org/ticket/13151)
- Cyberduck: "select multiple files to open/copy all URLs" — [Cyberduck Browser docs](https://docs.cyberduck.io/cyberduck/browser)
- Termius desktop: transfer by drag between panes or the context menu ("Copy to target directory") — [Termius SFTP docs](https://docs.termius.com/organize-and-connect-to-hosts/managing-files-with-sftp)
- JetBrains docs refer to "the selected item or items" but do not document the multi-select gestures — [JetBrains docs](https://www.jetbrains.com/help/idea/project-tool-window.html)

### Inferences
- The model closest to "pick several, then Follow" without checkboxes: standard Ctrl/Shift selection plus a context-menu or toolbar action that takes the whole selection ("Follow N files in Live Log Space"). This is how VS Code "Open to the Side" and FileZilla transfer work.
- The WinSCP Commander keyboard (Space toggles without moving, Insert toggles and moves down, with separate focus and selection) is a known way to build a multi-file pick from the keyboard without checkboxes. MobaXterm/Total Commander users will recognise it.
- A FileZilla-style shortcut (Shift+double-click acts on all) is easy to hit by accident and confuses users (see the bug). Keep the multi-file action explicit.

### Gaps
- No source on exactly how the selection is shown to the user before an action (for example a count in a status bar) in these apps.

## Does any of them use checkboxes for selection? When and why?

### Takeaway
None of the remote-file browsers or IDE file explorers studied uses checkboxes for file selection. Windows File Explorer has optional "Item check boxes" (since Vista), aimed at touch and keyboard-less use. VS Code supports checkboxes only in extension-defined tree views (a "pick then act" model), not in the Explorer.

### Cited Findings
- Windows: "Item check boxes" (Windows 11: View > Show > Item check boxes; also "Use check boxes to select items"). Introduced in Vista. Third-party guides describe them as most useful without a physical keyboard, on a touch screen. On touch screens they show by default, with a mouse only on hover — [FileInfo tutorial](https://fileinfo.com/tutorials/use_item_check_boxes_windows_10); [Computer Hope](https://computerhope.com/tips/tip194.htm); [Winaero](https://winaero.com/check-boxes-file-explorer-windows-10)
- VS Code has `workbench.tree.autoCollapseCheckedFolders`: "Controls whether folders in trees are automatically collapsed when all their sub-items have been checked. This setting applies to tree views that support checkboxes." So checkbox trees exist in the platform for views that choose them, not the file Explorer — [vscode source, listService.ts](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/platform/list/browser/listService.ts)
- WinSCP, Cyberduck, Termius docs fetched: no checkbox selection mentioned — [WinSCP file panel](https://winscp.net/eng/docs/ui_file_panel); [Cyberduck](https://docs.cyberduck.io/cyberduck/browser); [Termius](https://docs.termius.com/organize-and-connect-to-hosts/managing-files-with-sftp)

### Inferences
- Checkboxes appear where selection is (a) for touch, or (b) a long-lived "set of things to include" separate from focus or open (for example VS Code extension trees for test or include lists, sync previews). "Files to follow in a Live Log Space" is arguably type (b): a persistent set. If not checkboxes, a separate "selected for follow" indicator, or a staging list/badge, could serve. Alternatively a plain selection plus an action, as in WinSCP Commander's separate selection and focus.
- The user runs Windows 11 on a Cloud PC with a mouse, not touch. The touch reason for checkboxes does not apply.

### Gaps
- No Microsoft primary source on the design intent of Item check boxes. The touch reason comes from third-party sites.

## Right-click on an item that is not in the selection

### Takeaway
VS Code (current main) replaces the selection with the right-clicked item, Windows-style. VS Code's command context also falls back to "focused item only" when the focused item is outside a multi-selection.

### Cited Findings
- VS Code `onContextMenu`: `if (stat && !this.tree.getSelection().includes(stat)) { this.tree.setSelection([stat]); }`, with the comment "selecting the context-menu target must not open it" — [vscode source, explorerView.ts](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/workbench/contrib/files/browser/views/explorerView.ts)
- VS Code `getContext`: acts on the selection only if the focused item is in it. Otherwise it acts on `[focusedStat]` — same source.

### Inferences
- Right-clicking inside the selection keeps the selection (the action applies to all). Right-clicking outside it selects only that item. This is the de facto standard (Windows Explorer behaves this way too, per general knowledge) and the safest choice for "Follow these logs". Right-click must not open the file (VS Code comment).

### Gaps
- WinSCP, FileZilla, Cyberduck and Finder right-click selection behavior is not documented in the pages fetched. The Windows Explorer and Finder behavior is from general knowledge (Finder: right-click outside the selection selects that item. Inside, it acts on all), not verified.

## How log-centric tools let the user pick several log files

### Takeaway
lnav avoids an interactive multi-select picker: you pass several paths, globs or directories (command line or `:open`), and it merges them by time and watches directories for new files. No source was found for a multi-select file picker in Console.app, Splunk, Datadog or JetBrains log dialogs within budget.

### Cited Findings
- lnav: several files on the command line or via `:open`. Globs "to watch for files with a common name", with `**` matching directories (for example `/var/log/**/*.log`). A directory opens all its files and "will be monitored for files to be added or removed". Remote `[user@]host:/path` paths can be "viewed and tailed". Log files are "collated by time" into the LOG view. `:open` has TAB completion and preview for remote paths — [lnav usage docs](https://docs.lnav.org/en/latest/usage.html)

### Inferences
- lnav's model suggests a complement to click selection: let the user follow a **folder or glob** as a source (for example "Follow all *.log in this folder", which picks up new and rotated files), not only a fixed set of picked files. This fits "Follow in a Live Log Space" well, since live logs rotate.

### Gaps
- Console.app (macOS), Splunk "Add Data" / Datadog Agent file selection, and the JetBrains Run Configuration "Logs" tab (add log files with glob patterns) were not researched within the tool budget. Not verified.
- Royal TSX, Tabby SFTP and Transmit not verified (see above).
