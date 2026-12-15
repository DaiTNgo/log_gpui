# 0027. Column Resize Shows A Guide Line And Sets The Width On Release

_Extends ADR-0003: its "Interactive Column Resizing" (decision 4) now says how the drag behaves, how a width is kept, and how Auto columns and manual widths move. Its monospace ingestion scan and `min_width` floor stand._

## Context

ADR-0003 promised a Column Resize Handle, but the native shell only had Auto-fit: the column widths were recomputed from the longest value every time, so a very long MODULE or Field Column took room from MESSAGE with no way to take it back. The rows are virtualised and every mounted row is its own view, so a width change rebuilds every mounted row of both views. On the Windows Cloud PC without a GPU (WARP) one rebuild per mouse move is a risk, and binds per cell are the suspect behind the scroll-bar drag jank (nss/11).

## Decision

**A guide line, not a live resize.** Dragging a Column Resize Handle moves one vertical guide line over the view, with the width it would set; the Column Header and the rows stand still. The width is set once, on release. Esc during the drag cancels it. The line stops at the floor. Double-clicking the handle returns the column to Auto-fit; "Columns: Auto-fit All" and "Auto-fit all columns" in the Column Header's menu do it for every column.

**Auto columns only grow; manual widths stay.** A column that was never set follows Auto-fit and widens when a longer value comes (Live, a big file indexed little by little), but never narrows again, not even after Clear, until the next Auto-fit. A column set by hand keeps its width when longer values come; the cell ends in "…". The floor is about 40 px, only to leave room to press; there is no ceiling; MESSAGE is never cut and has no handle.

**Widths follow the font size.** A manual width is kept as pixels and the font size it was set at, and scales with the Text Size and Density. An Auto column is recomputed.

**One width per column, kept with the Log Space.** The Main View and the Bottom View share it; it is kept in the Log Space's column state (beside the ADR-0021 switches), across restarts and while the column is hidden. ⌘Z does not undo it.

**No fit-to-window mode.** Squeezing all columns into the window width is not offered; the canvas scrolls sideways (ADR-0001).

## Considered Options

- **Re-lay out the rows on every mouse move (live resize)**: rejected, each move would rebuild about 50 mounted rows in each of two views, which can stutter on WARP, and nobody needs to see it live.
- **Bind each cell's width reactively, so a drag moves only the bind**: rejected, smooth, but it adds a bind per cell on every row, and binds are the suspect in nss/11.
- **Keep a manual width as a number of characters**: rejected, a width dragged by hand is not a whole number of characters, and the header uses another font than the rows.

## Consequences

- A drag costs one rebuild of the mounted rows, on release, not a cost per move; it does not depend on the number of lines in the Log Space.
- The user does not see the cells change shape while dragging, only where the column will end.
- Auto widths seen in a run are not saved: after a restart an Auto column is computed again from the data then present, so it can be narrower than before a Clear.
- The "…" in a cell is the only sign that a manual width is cutting a value; Auto-fit shows it all again.
