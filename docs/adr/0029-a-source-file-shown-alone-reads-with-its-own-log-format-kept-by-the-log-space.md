# 0029. A Source File Shown Alone Reads With Its Own Log Format, Kept By The Log Space

_Changes ADR-0022's "the files' own formats are not used there" for a Source File Shown Alone, and its "on a file row of a Log Space of several files, [it sets] the file's own [format]"._

## Context

ADR-0022 made a Log Space of several files read every line of every file with the Log Space's Log Format. A Source File Shown Alone was read from that same reading, so it also showed with the Log Space's Log Format; the file's format picked on its row was app-wide, kept by its path, and only used when the file was opened in a Log Space of its own. The user wants each file to keep its own reading when looked at alone, and a choice, when picking the Log Space's format, of making it every file's too.

## Decision

**Three formats.** The whole Log Space reads with the **Log Space's Log Format** (unchanged). A Source File Shown Alone reads with its **Source File's Log Format**, kept by the Log Space; when it has none, with the **File's Own Log Format**, kept app-wide by its path (then the globs, then Auto-detect). A Log Space of one file reads with its Source File's Log Format, else the File's Own Log Format.

**Picking the Log Space's Log Format asks**, only when some Source File reads alone with another format, in a small card listing up to three of them ("and N more"): "Keep their formats" or "Use ‹format› for every file". Either way the Log Space's Log Format changes; Enter, Esc and a click outside also keep their formats (only the second button writes). "Every" writes the picked format as each Source File's Log Format (Auto-detect is written too, not cleared), once: a file added later has none. One ⌘Z takes back the Log Space's and the Source Files' formats together. `log_space.set_format` takes `every` (default false).

**Where each is set.** "Log Format ▸" on a file row of a Log Space of several files, and "Use another…" in the editor opened while a Source File is Shown Alone, set that Source File's Log Format, in that Log Space only. The File's Own Log Format is set from a Log Space of that file only. "Open in new Log Space" on a file row takes its Source File's Log Format with it. A Live Log Space keeps them by the file's name.

**Reading.** A Source File Shown Alone whose format is the Log Space's is shown at once from the Log Space's reading; with another, it is read again in the background, with progress and lines as they come (rule 42), and kept while the Log Space is open. Its columns follow its own format.

**Upgrade.** A Log Space of several files saved by an older version gives each Source File the Log Space's Log Format, so what shows alone does not change.

## Considered Options

- **Keep the format a file reads alone app-wide, by path**: rejected. "Every" in one Log Space would change how the same file reads in every other Log Space and when opened on its own.
- **Ask with a confirmation that cancels the whole pick on Esc**: rejected. The pick in the menu is already done; the card only asks about the files.
