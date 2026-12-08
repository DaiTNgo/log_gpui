# 0020. Bookmarks Collect Lines; Markers Stay In One Line

## Context

Users who find the lines that prove a fault want to keep them together, with a note, in the order that tells the story, and hand them on. A Marker colours text but has no note and no list (rule 31), and a selection over several lines put one Marker on each line, which shows where but collects nothing. Meanwhile marking had too many steps: select text, right-click, pick a row, pick a colour.

## Decision

A **Bookmark** is one or more lines of one Log Space, with a note, kept in the order the user arranges. Bookmarks are listed in the **Bookmarks** tab of the Focus Pane, which can copy them as Markdown or export them.

Lines and text are selected apart:

- Clicking or dragging in the **Gutter** selects whole lines (Shift extends, ⌘ adds). `B`, the `+` shown in the Gutter on hover, or the right-click menu of the selected lines makes them a Bookmark, or adds them to a chosen one.
- Selecting text in a cell is for colour only. `M` puts a Marker in the colour used last (pressing `M` again changes to the next colour); `H` makes a Text Highlight. A Marker never spans lines: marking a stretch of several lines is what a Bookmark is for.
- Nothing opens by itself when something is selected.

Lines are added to an existing Bookmark by making it the **Target Bookmark** (its "+ Add lines"); while one is set, `B` and the Gutter `+` add to it instead of making a new one. `⇧B` adds to the Bookmark used last. A Bookmark's card adds the line just above or below it in the same file, and removes one line.

The Focus Pane's lines have the same Gutter, so Bookmarks are made from a Focus Tab as from the view; one made there starts with the tab's Search and Filter as its note. "Bookmark all lines" on a Focus Tab makes one Bookmark of every line it lists.

Making, changing and removing a Bookmark is never confirmed; the status bar offers Undo (⌘Z) instead.

## Considered Options

- **A note and a list for Markers**: rejected, a Marker is a colour on a few characters, while proof is whole lines in an order.
- **Keep multi-line Markers alongside Bookmarks**: rejected, two ways to mark a stretch of lines.
- **Name it Evidence**: rejected, it reads as a legal term; Bookmark is what users already call a kept place.

## Consequences

- Rule 31 (No Marker Panel) stands: the Bookmarks tab lists Bookmarks, never Markers.
- "Bookmark" is no longer a word to avoid; Recent Paths are not bookmarks.
- `M`, `H` and `B` are Shortcuts without ⌘ or ⌥, so they work only while no text field has the cursor (Keymap).
- A Bookmark keeps its lines by file, Generation and line number, like a Marker; a line that leaves a Live Window leaves the Bookmark.
