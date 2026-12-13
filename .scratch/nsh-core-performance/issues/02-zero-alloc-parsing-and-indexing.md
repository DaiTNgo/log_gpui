# 02: Zero-allocation fast-path parsing and indexing hot loops

**What to build:** Indexing a large Log Space (plain text, JSON, or custom Log Format) and parsing rows on cache misses avoid per-line heap churn and redundant work. Level token matching, ASCII cell-width measurement, ASCII text folding, and common timestamp parsing run without heap allocations; building a parsed entry skips throwaway owned-text and duplicate metadata-map allocations; standard text lines short-circuit non-matching format regexes via cheap prefix checks; custom Log Formats extract fields using precomputed capture indices instead of per-line string hash maps; and per-chunk column indexing stops collecting distinct spellings as soon as a column exceeds the distinct-value cap (1,000) while recording line fields directly without O(F²) lookups or per-line scratch vectors.

Parent: `.scratch/nsh-core-performance/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** done (merged into main 2026-12-13)

- [ ] Level token classification, ASCII cell-width counting, ASCII case-folding, and standard timestamp parsing perform zero heap allocations on ASCII inputs while preserving identical behavior for Unicode and non-standard formats.
- [ ] Custom Log Format extraction uses precomputed capture group indices rather than allocating a field map per line, and standard lines do not run unrelated format regexes when a byte-prefix check rules them out.
- [ ] Chunk column indexing records fields in linear time per line's fields without allocating a temporary field vector per line, and switches high-cardinality columns to presence-only immediately upon exceeding the distinct-value limit (1,000) instead of collecting up to 65,534 spellings.
- [ ] All parser, custom Log Format, column-sizing, and Filter Index tests pass, and an indexing benchmark on a 1M-line file shows measurably faster indexing time.
