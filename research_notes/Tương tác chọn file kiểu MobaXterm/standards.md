# Platform and accessibility standards for selecting and activating items in desktop list, tree and file views

Scope: desktop (Windows 11 and macOS matter most), current as of December 2026. Age of each source is noted. Microsoft's Win32 "UX guide" pages say at the top they were "created for Windows 7 and [have] not been updated", but they are still the most detailed written Microsoft rules on mouse and selection. The newer WinUI pages describe control behaviour more than design rules.

## 1. WAI-ARIA Authoring Practices: Tree View, Listbox, Grid and Treegrid keys, single-select vs multi-select, focus vs selection, aria-selected and aria-multiselectable

### Takeaway
The APG separates **focus** (exactly one navigation point, always visible) from **selection** (a state that can persist after focus leaves, and must look different from focus). Arrow keys, Home and End move focus. Type-ahead is recommended. In trees, Right and Left expand and collapse. `*` expands siblings. For multi-select the APG documents two models. In the **recommended** model, arrows only move focus and Space toggles selection. In the **alternative** model, which is the desktop-OS style, plain arrows move a single selection, Shift extends it, and Ctrl moves focus without changing selection. In single-select widgets, "selection follows focus" is optional and should not be used when selecting something triggers slow work.

### Cited Findings
**Tree View pattern** — [APG Tree View](https://www.w3.org/WAI/ARIA/apg/patterns/treeview/)
- Initial focus: in a single-select tree, the selected node, otherwise the first node. In a multi-select tree, the first selected node, otherwise the first node.
- Right Arrow: on a closed node, opens it without moving focus. On an open node, moves focus to its first child. On an end node, does nothing.
- Left Arrow: on an open node, closes it. On a child that is an end node or is closed, moves focus to its parent. On a closed or end root node, does nothing.
- Up and Down: move to the previous or next visible node without opening or closing anything. Home and End: move to the first and last visible node.
- Enter: performs the node's default action. For parent nodes this is often open/close. In a single-select tree where selection does not follow focus, Enter typically selects.
- Type-ahead is recommended for all trees, especially those with more than seven root nodes. Typed characters move focus to the next node whose name starts with them.
- `*` (optional): expands all siblings at the current level.
- Multi-select, recommended model: Space toggles the focused node. Shift+Up/Down moves focus and toggles. Shift+Space selects the contiguous range from the last selected node. Ctrl+Shift+Home/End selects to the first or last node. Ctrl+A selects all, and may toggle to unselect all. All but Space are optional.
- Multi-select, alternative model: moving focus without a modifier clears every selection except the focused node. Shift+Up/Down moves focus and toggles. Ctrl+Up/Down moves focus without changing selection. Ctrl+Space toggles the focused node.
- Multi-select selection is always independent of focus. Selection following focus in single-select trees "can be very helpful in some circumstances and can severely degrade accessibility in others." Separate Select All and Unselect All controls are said to improve accessibility.
- `aria-expanded`: `true` or `false` on parent nodes only. End nodes must not have it. `aria-multiselectable="true"` on the `tree` when it supports multiple selection. Use either `aria-selected` or `aria-checked` across the tree, never both. Selectable unselected nodes are `false`, and non-selectable nodes have neither. A single-select tree has at most one selected node. Suggested convention: `aria-selected` for single-select, `aria-checked` for multi-select. Consistency within the app matters most.
- If not every node is in the DOM (virtualised), each node needs `aria-level`, `aria-setsize` and `aria-posinset`.

**Listbox pattern** — [APG Listbox](https://www.w3.org/WAI/ARIA/apg/patterns/listbox/)
- Uses the same two multi-select models and the same keys as the tree: Space, Shift+arrows, Shift+Space, Ctrl+Shift+Home/End and Ctrl+A in the recommended model, and Ctrl+arrows and Ctrl+Space in the alternative model.
- Home and End are optional but strongly recommended for lists of more than five options. Type-ahead is recommended, especially for more than seven options.
- Single-select: selection may optionally follow focus. Multi-select: entering the list does not change selection.
- Avoid listbox for rich rows. Options expose a flat name, and interactive children (buttons, checkboxes, links) cannot be reached. "Use the Grid pattern" for lists of interactive elements. Keep option names short, and avoid names that all start with the same words.

**Treegrid pattern** (the closest match to a multi-column file list with folders) — [APG Treegrid](https://www.w3.org/WAI/ARIA/apg/patterns/treegrid/)
- Rows and cells can both take focus. Right Arrow on a collapsed parent row expands it. On an expanded row or a leaf, it moves into the first cell. Left Arrow on an expanded row collapses it.
- Enter, when focus is cell-only and on the first cell of a parent row, opens or closes the children. Otherwise it performs the cell's default action.
- Selection: Shift+Space selects the row. Ctrl+Space selects the column (on a cell) or all cells of the row (on a row). Ctrl+A selects all. Shift+Up/Down on a row extends the selection by whole rows.
- Single-select: only the selected row or cell has `aria-selected="true"`. Multi-select: every selectable row is `true` or `false`. `aria-expanded` goes only on parent rows.

**Keyboard interface practice** — [APG Developing a Keyboard Interface](https://www.w3.org/WAI/ARIA/apg/practices/keyboard-interface/)
- Focus is the single point where all operations happen. Selection is a separate state that can persist after focus leaves the widget. The page says "The visual focus indicator must always be visible" and that the selected state must look different from it.
- Selection following focus is fine for quick single-select widgets such as tabs. Avoid it when selecting triggers a slow network request or page refresh. Select only on Enter or Space instead.
- In multi-select widgets, the normal navigation keys move focus without changing selection.

### Inferences
- A desktop file list that wants to feel native on Windows and macOS will match the APG **alternative** model (plain arrow = select one; Shift = extend; Ctrl/Cmd = move focus without changing selection, plus Ctrl+Space to toggle). The APG explicitly permits this model.
- If a single click or arrow press triggers expensive work, such as opening or loading a large log file, the APG guidance argues against "selection follows focus" activating anything. Moving the selection should be cheap, and the expensive open should wait for Enter or a double-click.
- Focus and selection need two distinct visual treatments, such as an accent-filled row for selection and an outline ring for focus.

### Gaps
- The Grid pattern's own key table was not fetched separately. It is close to Treegrid minus expand and collapse.
- The APG does not prescribe mouse behaviour (click, Ctrl-click, Shift-click). That comes from the platform guidelines below.

## 2. Microsoft Windows: single click, double click, Ctrl-click, Shift-click, right-click, checkboxes, and WinUI SelectionMode

### Takeaway
On Windows, a single click **selects** a selectable object and a double-click **selects and performs the default command**. Shift-click extends the selection contiguously and Ctrl-click toggles one item. Right-click **selects the object** and shows its context menu. Double-click must always have a redundant command, such as a menu item or button. Microsoft recommends checkboxes when multiple selection is essential, common, or must be hard to lose by accident, because a plain multi-select list gives no visual hint and is easy to clear with one stray click. In WinUI, `Extended` is the classic desktop mode (modifiers needed). `Multiple` toggles without modifiers and always shows checkboxes. TreeView `Multiple` shows checkboxes with tri-state parents, while clicking the row still *invokes*.

### Cited Findings
**Mouse rules** — [Win32 UX guide: Mouse and Pointers](https://learn.microsoft.com/en-us/windows/win32/uxguide/inter-mouse) (Windows 7-era, page updated 2025)
- Standard table: single left-click "Activates or selects the object". Single right-click "Selects the object and displays its context menu". Double left-click activates or selects "and performs the default command". Shift-click "contiguously extends the selection". Ctrl-click "extends the selection by toggling the selection state of the clicked item without affecting the selection of other objects". Shift or Ctrl double-click does the same and "performs the default command on the entire selection". Ctrl+right-click and Shift+right-click behave like the left-click versions.
- "Selectable objects use single-click to perform selection, so they require a double-click to open, whereas non-selectable objects require only a single click to open". The guide also notes that many users do not understand this distinction.
- Right-click, double-click and Shift/Ctrl-click are "aren't intuitive", have no real-world counterpart, and usually aren't documented in the UI. So they should not be required for basic tasks, and their behaviour must be consistent.
- Pressing a mouse button over an object and then moving it means a drag or a multiple (rubber-band) selection. Keeping the mouse still means a click and single selection. Clicks take effect on button-up. Esc cancels a drag. Use the system double-click speed.
- Accessibility: "Don't make double-clicking and dragging the only way to perform an action." Everything doable by mouse should be doable by keyboard.
- Don't use Alt or Shift+Ctrl as mouse modifiers.

**List views** — [Win32 UX guide: List Views](https://learn.microsoft.com/en-us/windows/win32/uxguide/ctrl-list-views) (Windows 7-era)
- List views support "extended selection mode": Shift+click and Ctrl+click select contiguous and non-adjacent items, and dragging selects too. They do *not* support plain "multiple selection mode", where every click toggles regardless of modifiers.
- "Use single-click to select the list item." "Consider providing double-click behavior", with the same effect as selecting plus the default command. "Make double-click behavior redundant", meaning a command button or context-menu command must do the same.
- Checkbox list views: multi-select list views "have exactly the same appearance as single-selection list views, so there is no visual clue". Use checkboxes when multiple selection is essential or commonly used, especially for non-advanced users. Use a plain extended list when checkboxes would add clutter or draw too much attention. If the stability of the selection matters, use checkboxes, because in a standard multi-select list "it's very easy to clear all the selections even by accident".
- Show the number of selected items below a multi-select list. Add Select all and Clear all for checkbox lists. Use mixed-state checkboxes only for containers. Use Always Show Selection (visible when unfocused) and Full Row Select.

**Tree views** — [Win32 UX guide: Tree Views](https://learn.microsoft.com/en-us/windows/win32/uxguide/ctrl-tree-views) (Windows 7-era)
- Users expand and collapse containers with the expander buttons (plus/minus at the time). Double-click and context-menu rules are the same as for list views, and double-click must be redundant.
- The "Check box tree view" pattern is for when multiple selection is essential or common. Use mixed-state checkboxes for partially selected containers, show the selected count, and add Select all / Clear all.
- Persist expand and collapse state per user. Load deeper levels on demand. Don't make containers collapsible if there is no reason to. Avoid trees for novice users, and prefer breadth over depth.

**WinUI ListView SelectionMode** — [List view and grid view](https://learn.microsoft.com/en-us/windows/apps/design/controls/listview-and-gridview) (updated 2026-09); [Item containers and templates](https://learn.microsoft.com/en-us/windows/apps/design/controls/item-containers-templates) (updated 2026-10)
- `Single`: click, tap or Space selects. Ctrl+click or Ctrl+Space deselects. Ctrl+arrows move focus independently of selection.
- `Multiple`: click, tap or Space toggles the focused item with no modifier, and arrows move focus independently. Shift+click or Shift+arrows select a contiguous range.
- `Extended`: with no modifier it behaves like Single. Ctrl+click or Ctrl+Space adds or toggles, and Ctrl+arrows move focus only. Shift+click or Shift+arrows select a range.
- `None` + `IsItemClickEnabled=True` is "click mode", where clicking invokes instead of selecting. If ItemClick is enabled together with a selection mode, ItemClick fires first, then SelectionChanged.
- In `Multiple` mode the item template shows a selection checkbox, which can be turned off. It "can't [be turned] on ... in Extended or Single selection mode." Default visuals: hover is light grey under the item, selection is an accent-tinted rectangle, and keyboard focus is a high-visibility focus rectangle on top. These are three separate states.

**WinUI TreeView** — [Tree view](https://learn.microsoft.com/en-us/windows/apps/design/controls/tree-view) (updated 2026-10)
- Collapsed nodes show a right-pointing chevron and expanded nodes a down-pointing one. A node with children "can always be expanded or collapsed by clicking the expand/collapse glyph."
- Invoking (ItemInvoked) is always on. The doc's sample expands or collapses folder nodes when they are invoked, and otherwise only when the chevron is clicked.
- SelectionMode `None` (default), `Single` or `Multiple`. In Multiple, "a checkbox is shown next to each tree view node ... A user can select or de-select an item by using the checkbox; clicking the item still causes it to be invoked." Selecting a parent selects all its children, and a partial selection shows the parent checkbox as indeterminate.

**Selection mode (WinUI design page)** — [Selection mode](https://learn.microsoft.com/en-us/windows/apps/design/controls/selection-modes) (updated 2026-10)
- Selection mode "can be invoked through a context menu, by using CTRL+click or SHIFT+click on an item". When it is active, checkboxes appear next to each item. Command-bar actions apply to all selected items and are disabled when nothing is selected, except Select All.

**File Explorer (Windows 11)**
- File Explorer has an "Item check boxes" option under View > Show. With it on, clicking the box beside a file selects it in addition to Ctrl/Shift-click. Ctrl+A selects all in the current view — [MakeUseOf](https://www.makeuseof.com/how-to-enable-checkboxes-select-files-windows-11/); [How-To Geek](https://www.howtogeek.com/756933/how-to-turn-off-file-explorer-check-boxes-on-windows-11/); [Microsoft Q&A](https://learn.microsoft.com/en-us/answers/a/7756146). Secondary sources disagree on whether it is on by default in Windows 11. MakeUseOf says off, Groovypost says on — [Groovypost](https://www.groovypost.com/howto/disable-check-boxes-on-windows-11/).

### Inferences
- The Windows-native model for a file list is WinUI `Extended`, the same as Win32 extended selection: click selects one, Ctrl toggles, Shift selects a range, double-click opens, right-click selects then shows the menu, and Enter runs the default command.
- Checkboxes on Windows are an *opt-in affordance on top of* extended selection (File Explorer's "Item check boxes"), not a replacement for it. A reasonable design: extended selection always works, and a checkbox column or hover checkbox appears either when the user turns it on or when multi-select is central to the task, such as "pick files to download".
- WinUI's TreeView puts *selection* on the checkbox and *invoke* on the row. That is a useful split when the row click must open something but a multi-pick is also needed.

### Gaps
- I found no current (Windows 11 / Fluent 2) Microsoft *design* page that restates the mouse table. The Windows 7 guide is still the reference, but it is old.
- I did not find an official Microsoft page stating File Explorer's default for "Item check boxes" on Windows 11.

## 3. Apple HIG and macOS Finder: list, column and outline views, disclosure triangles, Option-click, Cmd-arrows, Return to rename vs Cmd-O / Cmd-Down to open

### Takeaway
On macOS, a single click selects, Cmd-click toggles, Shift-click extends, and double-click opens. **Return renames** the selected item in Finder. It does not open it. Opening is Cmd-O or Cmd-Down, and Cmd-Up goes to the enclosing folder. In Finder's list view, Right and Left arrows expand and collapse folders, and Option-clicking a disclosure triangle expands all subfolders. The HIG asks apps to retain expansion state, show hierarchy only in the first column, and notes that a single click on an editable cell may start editing while a double-click opens.

### Cited Findings
- Finder shortcuts: Cmd-Down opens the selected item. Cmd-Up opens the enclosing folder. Cmd-O opens the selected item. Arrow keys move to the adjacent item. Cmd-A selects all. Hold Cmd or Shift while selecting to select several items. Space or Cmd-Y shows Quick Look. Cmd-Delete moves to Trash. In list view only: Right Arrow opens (expands) the selected folder, Left Arrow closes it, and Option-click on a disclosure triangle opens all folders inside — [Apple Support: Mac keyboard shortcuts](https://support.apple.com/en-us/102650).
- Rename: "select it and press Return", or force-click the name, then type and press Return to confirm — [Apple Mac User Guide: Rename files, folders, and disks](https://support.apple.com/guide/mac-help/mchlp1144/mac).
- HIG Outline views (macOS only): "Parent containers have disclosure triangles that expand to reveal their children." "Make it easy for people to expand or collapse nested containers". In the Finder, clicking a triangle expands one folder, and Option-clicking expands all its subfolders. "Retain people's expansion choices." "Expose data hierarchy in the first column only." Let people sort by clicking column headings (click again to reverse) and resize columns. In editable cells, "people expect to be able to single-click a cell to edit its contents", and a cell can respond differently to double-click: single-click edits a filename, double-click opens the file. Use a centred ellipsis for truncation. Offer a search field for long outlines. The page has no explicit selection guidance — [HIG Outline views](https://developer.apple.com/design/human-interface-guidelines/outline-views) (fetched via its JSON data endpoint).
- HIG Lists and tables: "Provide appropriate feedback when people select a list item". A navigation table "persistently highlights the selected row", while an options table may highlight briefly and then add a checkmark. macOS: sortable headings, resizable columns, alternating row colours for multi-column tables, and an outline view for hierarchical data. No explicit multi-select or double-click rules — [HIG Lists and tables](https://developer.apple.com/design/human-interface-guidelines/lists-and-tables).

### Inferences
- Return is the one key where the platforms conflict. On Windows, Enter opens (default command) and F2 renames. On macOS Finder, Return renames and Cmd-O or Cmd-Down opens. A cross-platform app either follows each platform or picks one rule and documents it. For a non-file-manager app where renaming is rare, Enter/Return = open is defensible. Cmd-Down and Cmd-O should still open on macOS.
- Option-click on a disclosure triangle (expand all descendants) is the macOS counterpart of APG/Windows `*` (expand siblings). They are not identical: `*` acts on siblings, Option-click on all descendants.

### Gaps
- Apple's HIG has no explicit written rule for Cmd-click or Shift-click in lists. The Finder support page only says "Command or Shift while selecting". The details of Shift range anchoring on macOS (a contiguous range in list view, and sometimes additive behaviour) are not documented in the sources I fetched.
- The Option+Right/Left arrow shortcut (expand or collapse all nested folders by keyboard) is widely known in Finder list view, but it is **not** on Apple's shortcuts page. Treat it as unverified.
- I could not load the NSTableView `clickedRow` documentation text (it is a JavaScript-rendered page). See section 6.

## 4. GNOME and KDE: single-click vs double-click activation settings

### Takeaway
Both Linux desktops now default to **double-click to open, single-click to select**, and both offer a single-click-to-open preference. KDE switched its default from single-click to double-click in Plasma 6. GNOME's HIG pushes toward explicit "selection mode" with hover checkboxes in content collections, rather than Ctrl/Shift.

### Cited Findings
- GNOME Files (Nautilus): by default, clicking selects files and double-clicking opens them. Files and folders can instead open on a single click. In single-click mode, hold Ctrl while clicking to select — [GNOME/Ubuntu Help: File manager behavior preferences](https://help.ubuntu.com/stable/ubuntu-help/nautilus-behavior.html.en); [gnome-user-docs source](https://sources.debian.org/src/gnome-user-docs/48.2-1/gnome-help/C/nautilus-behavior.page).
- GNOME HIG selection mode: use it for large collections where people often act on many items, and only when at least three actions apply to a selection. In normal mode, "a check box should be shown over each content item" on hover, and clicking the box selects. Once one or more items are selected, selection mode is active: clicking anywhere on an item toggles it, the header bar shows Cancel and the selected count, and an action bar shows the actions — [GNOME HIG: Selection Mode](https://developer.gnome.org/hig/patterns/containers/selection-mode.html).
- GNOME HIG list and column views: covers row design and header sorting (click an unsorted header for natural order, click again to reverse). No activation rules on that page — [GNOME HIG: List & Column Views](https://developer.gnome.org/hig/patterns/containers/list-column-views.html).
- KDE: the Plasma 6 proposal "double-click to open files and folders by default" was approved, after being agreed at Akademy 2022. The setting "Clicking files or folders: Selects them / Opens them" is in System Settings — [KDE invent issue #72](https://invent.kde.org/plasma/plasma-desktop/-/issues/72); [KDE Bug 502134](https://bugs.kde.org/show_bug.cgi?id=502134) (a user complaint about the change); [KDE Discuss](https://discuss.kde.org/t/where-did-the-mouses-single-click-option-in-dolphin-go/13504).

### Inferences
- All three major desktops (Windows, macOS, and now GNOME and KDE by default) converge on "click selects, double-click opens". Single-click-open survives only as a user preference, and in that mode Ctrl-click becomes the way to select.
- If an app offers single-click activation as an option, the GNOME rule (Ctrl-click still selects) is the precedent to follow.

### Gaps
- I did not fetch the current KDE HIG (develop.kde.org/hig) text on selection. The KDE findings come from the Plasma proposal and bug tracker, not the HIG itself.

## 5. NN/g and similar: checkboxes vs click-to-select, and the cost of double-click

### Takeaway
Checkboxes make multi-select *visible* and *stable*. Each click changes one item, and nothing is cleared by accident. Modifier-click and double-click are invisible gestures that many users never learn. A plain single click that would clear a carefully built multi-selection is the main risk of the click-to-select model. I found no NN/g article specifically on double-click discoverability. The evidence on double-click comes from Microsoft's own guide and from Baymard.

### Cited Findings
- NN/g checkbox guidance: a checkbox list lets users select one, several, all or no items. Users expect the conventional square-with-check look. Make the label clickable, with a generous hit area, rather than forcing a click on a tiny box — [NN/g: Checkbox design guidelines](https://www.nngroup.com/articles/checkboxes-design-guidelines/).
- Design-system guidance (NICE, cited in search results): do not assume users will know how many selections they can make from the visual difference between radios and checkboxes alone. State it — [NICE Design System: Checkbox](https://design-system.nice.org.uk/components/checkbox/).
- Microsoft: multi-select lists without checkboxes give "no visual clue", and with them "it's very easy to clear all the selections even by accident". Prefer checkboxes when multi-select is essential or the selection must be stable — [Win32 List Views](https://learn.microsoft.com/en-us/windows/win32/uxguide/ctrl-list-views).
- Microsoft: right-click, double-click and modifier-click are not intuitive and are usually undocumented in the UI. They shouldn't be required for basic tasks, and double-click must have a redundant command — [Win32 Mouse](https://learn.microsoft.com/en-us/windows/win32/uxguide/inter-mouse).
- Baymard: more than 50% of people aged 40+ still double-click on links and buttons online. This is evidence that users carry the desktop double-click habit into single-click UIs — [Baymard: people still double-click online](https://baymard.com/blog/users-double-click-online).
- Microsoft: "If an object doesn't support double clicks but users are likely to assume it does, interpret a 'double click' as one single click" — [Win32 Mouse](https://learn.microsoft.com/en-us/windows/win32/uxguide/inter-mouse).

### Inferences
- If single-click activates, such as opening a file, a habitual double-click must not open it twice. Debounce it, following Microsoft's taskbar rule.
- A hybrid model fits both audiences: click and modifier-click for experts, plus a visible checkbox (persistent or on hover) and a "N selected" count with Select all / Clear for discoverability. This matches File Explorer's Item check boxes, WinUI Multiple, and GNOME selection mode.

### Gaps
- I found no NN/g article that measures double-click discoverability or compares checkbox vs Ctrl-click multi-select performance. The search returned nothing on point.

## 6. Drag-and-drop and context-menu conventions on a selection

### Takeaway
On Windows, right-click on an item **selects it** before showing the menu. Ctrl+right-click and Shift+right-click behave like the corresponding left-clicks, so they add to or extend the selection. Long-standing Explorer behaviour (from experience, not a fetched source) is that right-clicking an item that is already part of the selection keeps the whole selection, while right-clicking outside it replaces the selection with that item. On macOS, AppKit tables expose a separate "clicked row" for context menus distinct from the selection, and Finder shows a temporary outline ring on a right-clicked unselected item without changing the selection. That macOS detail could not be confirmed from a fetched Apple page. Pressing on an item and moving starts a drag (of the selection, if the item is in it). On empty space it starts a rubber-band selection. Esc cancels.

### Cited Findings
- Windows: single right-click "Selects the object and displays its context menu". Ctrl single right-click and Shift single right-click are the "Same as" the left-click variants — [Win32 Mouse](https://learn.microsoft.com/en-us/windows/win32/uxguide/inter-mouse).
- Windows: pressing and moving the mouse indicates "moving, resizing, splitting, dragging, and multiple object selection". Esc abandons a drag. Clicks act on button-up so users can cancel by moving away — [Win32 Mouse](https://learn.microsoft.com/en-us/windows/win32/uxguide/inter-mouse).
- Windows list views: provide context menus with Cut, Copy, Paste, Delete, Rename and Properties. List views can be a drag source and a drop target — [Win32 List Views](https://learn.microsoft.com/en-us/windows/win32/uxguide/ctrl-list-views).
- WinUI ListView and TreeView support drag and drop within and between controls — [List view and grid view](https://learn.microsoft.com/en-us/windows/apps/design/controls/listview-and-gridview); [Tree view](https://learn.microsoft.com/en-us/windows/apps/design/controls/tree-view).

### Inferences
- A safe cross-platform rule: right-click on an item inside the selection opens a menu that acts on the whole selection. Right-click on an item outside the selection either selects it first (Windows) or targets only that item without disturbing the selection (macOS `clickedRow` style). Either way, the menu must make clear which items it acts on, for example "Open 3 files".
- A press on an unselected item followed by a drag should drag that item. A press on a selected item followed by a drag should drag the whole selection. Selection changes on button-up so that a drag of a multi-selection does not collapse it on mouse-down.

### Gaps
- The text of Apple's `NSTableView.clickedRow` documentation and any HIG rule on right-click vs selection could not be retrieved (JavaScript-rendered page). The macOS right-click behaviour above comes from experience and should be verified.
- I found no official Microsoft text on "right-click inside an existing multi-selection keeps it". It is standard Explorer behaviour but unsourced here.
