# 0018. Parsed View Only; Logs Come From Files Or Servers

Supersedes the Raw View and the Scratch Log Space of ADR-0006, and the Raw View parts of ADR-0008.

## Context

Every view switched between the Parsed View and the Raw View, and a third kind of Log Space, the Scratch Log Space, held text the user typed or pasted into an editor in the Raw View. Each rule had to say what it did in each view (Filter ignored in Raw, Highlight Rules only in Parsed, a Selection Menu without filter items, Follow behaving differently, the Time Histogram hidden). Since ADR-0007 the Parsed View shows each line's stored text unchanged, and the Inspector shows the whole stored line with its Continuation Lines, so the Raw View no longer shows anything the user cannot read elsewhere.

## Decision

The app has one view, the **Parsed View**. There is no Raw View, no File Section and no switch between views.

Logs come in only two ways: opening files that already exist (a **Static Log Space**: local files, Archive Entries, Remote Copies) or connecting to a Server or device (a **Live Log Space**). There is no Scratch Log Space and no editor: the app never holds text the user typed as a log. Text from elsewhere is read by saving it as a file and opening that file.

The stored text of one line, with its Continuation Lines, is read in the **Inspector**, a full-width strip under the view.

## Considered Options

- **Keep the Raw View as a read-only fallback**: rejected, it doubled every rule about Filter, Highlight Rules, Follow and menus for a view that shows what the Inspector already shows.
- **Keep Scratch without the Raw View** (edit in a separate editor, view as Parsed): rejected, an editor is a second product inside a log viewer, and pasted text loses its file name, which Bookmarks and the Source Column rely on.

## Consequences

- A Log Space is either Static or Live. "New Scratch Log Space" and pasting text into a dialog are gone.
- A line that no Log Format matches is still one row with its text in MESSAGE (rule 39); that is how text without columns is read.
- A Marker can only be put on text a cell shows; separators between fields cannot be marked.
- Follow, Filter, Highlight Rules, the Time Histogram and the Selection Menu each have one behaviour.
- Markers saved for scratch files by an older version are dropped.
