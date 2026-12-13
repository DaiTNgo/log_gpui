# 05: Parser: drop the schema path, one parent/continuation loop

**What to build:** Parsing text has one bytes entry point and one with progress and a Log Format; all of them drive the same line parser, so the parent-line-or-continuation rule is written once. The unused schema-inference path is gone.

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] Schema builder and the with-schema entry points are removed
- [ ] Every parse entry point goes through one line parser; no copy of the continuation loop remains
- [ ] Parser tests and golden outputs are unchanged
