# 0021. One Column Switch For Both Views; TIMESTAMP And MESSAGE Always Show

_Partly superseded by ADR-0040: the Parsed View always shows every kept line (every line inside the Scope)._

_Partly supersedes ADR-0015: its "The Columns section only shows and hides columns of the Focus Pane" and "The Unified Canvas shows every column". Its "Log Format is the only way to define columns" stands._

## Context

ADR-0015 let users hide columns only in the Focus Pane (the Bottom View); the Unified Canvas (the Main View) showed every column. Users want to hide columns in the Main View too: a log whose MODULE is always empty, or a SOURCE they do not need, takes width from MESSAGE on every row. The native shell already drew both views from one column state, but not fully: Detected Fields showed only in the Main View, MESSAGE could be switched off, nothing said that a column was hidden, and the choice was lost at quit.

## Decision

**One switch per column, for the Main View and the Bottom View both.** The Columns section is the one place to switch a column; both views always show the same columns in the same order (fixed columns, from Log Format, then Detected Fields), Detected Fields switched on included.

**TIMESTAMP and MESSAGE always show.** They are listed in Columns with a note ("pinned", "always shown") in place of a switch, so a view can never be hidden down to nothing readable.

**Hiding only stops drawing.** Filter, Highlight Rules, Search, Value Colors and Level Markers read the line, not the cells drawn, and give the same results with a column hidden. Copy and Export still copy the stored line. A Detected Field switched off is no longer read, as in ADR-0015.

**A hidden column is always visible as such.** While a fixed column is switched off, the end of each Column Header says "+N hidden", which opens Columns. Detected Fields never switched on do not count: they start off, and counting them would flag nearly every file. A right click on a Column Header offers "Hide column" (not on TIMESTAMP or MESSAGE) and "Columns…"; hiding is undone with ⌘Z, never confirmed.

**The columns belong to the Log Space.** Each Log Space keeps its own switches, with its Filter and Focus Tabs, across restarts. A new Log Space starts with LEVEL and MODULE on, every Detected Field off, and SOURCE as the "Source Column" setting says; that setting also sets SOURCE in a Log Space whose SOURCE switch was never changed.

## Considered Options

- **Two sets of switches, one per view**: rejected, each column would have four states and the user would have to remember where it is hidden.
- **Let MESSAGE be switched off unless it is the last column**: rejected, a rule with an exception is harder to predict than "always shows".
- **Keep the switches per window**: rejected, each kind of log wants its own columns.

## Consequences

- ADR-0015's known trade-off (a Detected Field shows in the Canvas only while on in the Focus Pane) is no longer an exception: every column follows the same switch in both views.
- A user who had switched MESSAGE off sees it again; that state was never saved, so only a running session is affected.
- Hiding a Sticky Column would unpin it, and showing it again would not pin it back (the native shell has no Sticky Columns yet).
- The Log Name Column, once the native shell has it, follows the same switch and counts in "+N hidden" when switched off after being on.
