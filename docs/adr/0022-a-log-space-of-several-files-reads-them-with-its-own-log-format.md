# 0022. A Log Space Of Several Files Reads Them With Its Own Log Format; Columns Follow It

_Changes ADR-0021's "fixed columns, from Log Format, then Detected Fields" order and its "a new Log Space starts with LEVEL and MODULE on"._

_Changed by ADR-0029: a Source File Shown Alone reads with its Source File's Log Format (kept by the Log Space), and a file row's "Log Format" sets that one._

## Context

The Columns section and both views listed a fixed set of columns (TIMESTAMP, SOURCE, LEVEL, MODULE, MESSAGE), while what decides which columns a line has is its Log Format. A Log Space of several files read each file with that file's own format, so it had no one set of columns: a field of one file's format was a column for some rows and nothing for the others, and nothing told the user which format "the Log Space" used.

## Decision

**One Log Format reads a Log Space.** A Log Space of one file reads it with that file's own Log Format (chosen, by glob, or Auto-detect). A Log Space of two files or more reads every line of every file with the **Log Space's Log Format**, a value kept with the Log Space; the files' own formats are not used there, and changing one does not change how that file shows in the Log Space. Static and Live Log Spaces follow the same rule, by how many files they hold.

**Where it comes from.** A Log Space made from several files takes the format of its first file. "Add files…" on a Log Space of one file gives it that file's format, so the columns shown do not move. Adding files to a Log Space of several keeps its format. When only one file is left, that file's own format reads it again, and the Log Space's is kept for when it has several files again. A Log Space of several files saved by an older version takes its first file's format.

**Where it is set.** "Log Format" on a Log Space's right-click is a submenu of Auto-detect and every format, the one in use checked; picking one applies it at once. On a Log Space of one file it sets the file's own format; on a Log Space of several files, the Log Space's; on a file row of a Log Space of several files, the file's own, used when the file is opened on its own. A file's own format picked this way is kept by its path and wins over the globs (2026-12-12: the menu used to open the format's editor instead). The editor opened from the status bar of a Log Space of several files has "Use another…" to pick the Log Space's format. Changing the Log Space's format reads every file again.

**Files of another format are not handled apart.** A line the Log Space's format does not match is still one row with its text in MESSAGE (rule 39); a file none of whose lines has a timestamp sorts after the other files. A file row in the sidebar carries a small warning when most of the file's lines do not match the Log Space's format.

**Columns follow the format.** Columns and both views list the columns of the format applied, by the names and in the order the format gives them; SOURCE sits right after TIMESTAMP in a Log Space of several files; Detected Fields switched on come after the format's columns; MESSAGE stays last, stretching. A column the format does not have is not listed. TIMESTAMP and MESSAGE still always show (and with no switch). A new Log Space starts with every column of its format on; a switch is kept by column name when the format changes, and a new column of the format starts on. "Show all" in Columns turns back on every column of the format (and SOURCE) that is off, with an Undo.

## Considered Options

- **Each file read with its own format, its values put in the Log Space's columns by column name**: rejected. Simple to keep each file readable, but hard to explain which column a value lands in when two formats name fields differently, and the user does not choose the shared columns.
- **Keep the fixed columns, add the format's after them**: rejected, a format without MODULE still shows an empty MODULE, and the order on screen is not the order of the line.

## Consequences

- A file whose format is far from the Log Space's shows its lines unsplit and, without timestamps, after the other files; the warning in the sidebar and "Open in new Log Space" or another Log Space format are the way out.
- Changing the Log Space's format reads every file again.
- Upgrading changes how an existing Log Space of several files reads a file whose own format differs from the first file's.
