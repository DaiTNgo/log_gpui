# 05: Display width via unicode-width

**What to build:** Every measure of how many monospace cells text takes uses one function built on `unicode-width`: text hit-testing when selecting, the widest line of a view, Column widths from their longest value, header widths, and the log_nsh grid and Space text. Lines with CJK, fullwidth characters or emoji are no longer cut short or selected one cell off, and combining marks take no cell. Today three hand-written range tables disagree with each other and Column sizing counts `chars()`.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] One width function in log_core; the three range tables are gone
- [ ] Column and header sizing count display cells, not chars
- [ ] Hit-testing and widest-line agree on the same string (test with CJK, emoji, combining marks)
- [ ] The hand-written `floor_char_boundary` copies are replaced by std `str::floor_char_boundary`
