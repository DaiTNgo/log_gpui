# 0019. Search Has A Regex Option

Partly supersedes ADR-0004 and ADR-0013: Search and Focus Find may now be written as a regex. Filter still has none.

## Context

ADR-0004 kept regex out of Search for one simple mental model, and ADR-0013 found that most requests for regex were really about pulling a value out of a line, which Log Formats now do. Users still ask for patterns a Search Expression cannot write, such as `timeout|refused` across many spellings, `5\d\d`, or an id of a given shape, while reading logs they do not control.

## Decision

The Search field has a **Regex** switch (the `.*` button in the field, and a Keymap command). Off, the field holds a Search Expression exactly as before. On, the whole field is one regex matched against the whole raw line:

- It is case-insensitive per Unicode, like a Search Expression; there is no match-case option.
- `&&`, `||` and parentheses are regex syntax there, not Search operators; the two cannot be mixed in one field.
- Every match of the regex is one Match colour; there are no Phrases to colour apart.
- While the regex does not compile, the Matches of the last valid Search stay and the field shows the error, as for an invalid Search Expression (rule 12).
- The switch belongs to the Focus Tab, with its Search Expression, and is remembered with it. Switching it keeps the text.

Focus Find has the same Regex switch, its own, with the same rules. Filter stays without regex (rule 14). The regex engine runs in linear time with a size limit on compiled patterns, so no pattern can hang the app.

## Considered Options

- **Regex terms inside a Search Expression** (`/5\d\d/ && checkout`): rejected, two syntaxes in one field and quoting rules nobody remembers.
- **Regex in Filter's Custom Values**: rejected for the same reason as in ADR-0013; Filter chooses values of columns.
- **Keep Search text-only** (ADR-0004): rejected, users reading logs they do not control need patterns.

## Consequences

- Rule 9 becomes "Search Expressions have no regex or negation; the Regex switch makes the field one regex".
- A regex Search still never narrows the view; it narrows the Focus Pane like any Search.
- Negation is still not offered; hiding lines is Filter's Hide Mode.
