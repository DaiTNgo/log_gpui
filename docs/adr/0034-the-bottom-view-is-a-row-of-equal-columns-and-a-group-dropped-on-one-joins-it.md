# 0034. The Bottom View Is A Row Of Equal Columns, And A Group Dropped On One Joins It

_Replaces the three places of a Bottom View part (Tab, Left, Right; spec `bottom-view-layout`, change `bottom-view-placement`). A window of its own stays as it is._

## Context

The Bottom View had one tab row that could hold several groups (Focus Tabs, Bookmarks, Terminal, Inspector), plus any number of islands on its Left and Right, each holding exactly one group. Dragging a group's place icon with a drop preview (change `bottom-view-drop-preview`) showed what this model costs. When the user dropped Bookmarks on the tab bar of the Focus island, the model had no way to put Bookmarks there, so it pulled Focus back into the tab row instead, and every group ended up in one row. The overlay could only say "Move here" over the Focus island. On 2026-12-17 the user tested it and said it was not convenient to use: where you drop is not where the group lands.

Two rules existed only to keep this model working: the tab row column was an anchor that could never go away (a drag of the sole Tab group across a side island flipped that island to the other side), and with no tab row left a drop on another island's bar merged both into a new tab row.

## Decision

**A row of equal columns.** The Bottom View is one to four columns, left to right. Every column is a tab row of its own, holding one or more groups and showing its open group under it. No column is special. By default there is one column holding every group. A group sits in one column, or in a window of its own. A column left with no group goes away.

**A group moves whole.** Dragging or moving a group takes all its tabs (every Focus Tab, every Bookmarks list).

**Where it is dropped is where it lands.**
- On a column's tab bar, the group joins that column at the insertion line (in its own column, this reorders).
- In the left or right edge band of any column's body, the group becomes a new column beside that column.
- In the middle of a body nothing happens.

The overlay covers what the group will take; it names the action for a split ("Split left", "Split right") and says nothing for a join, where its frame and the insertion line on the tab row are enough. The faint edge bands are not drawn over a join, nor on the column where the group is alone. Nothing changes until the drop. That rule comes from change `bottom-view-drop-preview` and stays, because Native Shell ends a drag when its source leaves the tree.

**The places menu** offers Split Left, Split Right (a new column beside the current one; dimmed when the group is alone in it), Move to ▸ (each other column, named by its groups) and Open in new window. The Command Palette's Inspector and Terminal commands become Split Left, Split Right, Move to the First Column and Move to a New Window. They keep the old ids, so shortcuts the user bound still work.

**Kept per column:** its groups in order, its open group and its width (the last column fills the rest). A new column makes every column share the width equally. `bottom_view.tsv` moves to a format of columns. An older file is read as Left parts (one column each), then one column of the Tab parts, then Right parts (one column each).

## Considered Options

- **Keep the model, make the overlay say what happens**: rejected. It is the cheapest, but the result still goes against what the user aimed for, and with three groups or more it is hard to predict.
- **Keep the model, forbid dropping on a side island's bar**: rejected. Fewer surprises, but it removes a gesture and still cannot put two groups side by side in one island.
- **Columns, with the middle tab row kept as a special anchor column**: rejected. It keeps the anchor and flip rules that the user found surprising, for no gain once every column can hold several groups.
- **Move single tabs (one Focus Tab) between columns**: rejected for now. A group's actions (+, Copy, Export) are shared by its tabs, and splitting a group across columns would need one set per column.

## Consequences

- One kind of column, built by one function, instead of a tab row plus side islands with their own bar. The drop solver loses two branches (the anchor flip, and merging two islands with no tab row) and returns one of three outcomes.
- `Layout` stays `Copy`: a column index per group, plus each column's open group and width (at most four columns). The drop preview can still compare layouts cheaply.
- Users who knew Left, Right and Back to tab learn Split Left, Split Right and Move to. Old shortcuts still map to the new commands.
- An older app reading the new `bottom_view.tsv` ignores its `col.*` lines and opens with the default layout: nothing breaks, the arrangement is lost.
- Vertical splits and single-tab moves stay out. Both can be added later without changing this model.
