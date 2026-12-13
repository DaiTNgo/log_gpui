# 06: Filter and Highlight Rules share one column condition

**What to build:** A Filter on a column and a Highlight Rule on a column test rows with the same compiled condition (ticked values, custom text, fallback to the row's text). Filter adds Hide, Highlight adds its colour and on/off. Saved Filters and Rules load as before.

**Blocked by:** 02

**Status:** ready-for-agent

- [ ] One column-condition type and one compiled form used by both Filter and Highlight
- [ ] Saved filter and highlight JSON is byte-for-byte compatible (flattened fields)
- [ ] Existing Filter and Highlight tests pass; one test shows both give the same match for the same condition
