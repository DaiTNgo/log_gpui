# 0042. Patterns Group Lines By A Masked Message And Drain, And Hide Or Focus Through The Scope And The Filter

_Status: accepted (2026-12-19). Change `line-patterns`, spec `line-patterns`. Builds on ADR-0036 (Compare's normalizer, reused as is), ADR-0034 (Bottom View groups) and ADR-0040 (Scope and Filter, change `main-view-scope`, not merged yet). It supersedes nothing; Compare does not change._

## Context

Most lines of a large log are a few hundred messages repeated with other values. The user finds noise by scrolling and finds the unusual by guessing a Search. Grafana Loki's Patterns, Datadog's Log Patterns and Chrome's "group similar" show one list instead: this message, so many times, first and last seen. On 2026-12-19 the user agreed to add such a list.

What makes two lines "the same message" was settled in three steps that day. Compare's normalizer alone (numbers, ids, times) left one request with 50 user names as 50 rows; adding fixed rules for `name=` values and URLs helped (measured on 1.2 M messages, `openspec/changes/line-patterns/measurements.md`) but any fixed list leaves out values that are words (`bob`, `alice`), and the app cannot know which values matter. Grafana Loki and Datadog group with Drain-like template mining, which learns the changing positions from the data, and show the values behind each wildcard so nothing is lost. The user chose to do the same now. The user also said that Compare must show differences plainly, not through values the app decides to ignore; so this grouping is for Patterns only.

## Decision

**A pattern is a template mined by Drain from the masked message.** For each Parent Line, the MESSAGE is first masked: Compare's normalizer as it is (UUIDs, hex of eight characters or more, numbers with their unit, dates and times), plus, for Patterns only, the value after `name=` and URLs and paths of two segments or more. The masked message is tokenized on whitespace and fed to a Drain tree (route by token count and the first token; join the most similar template of the leaf when at least half of its tokens are equal constants, a wildcard not counting; differing positions become wildcards). These constants were measured (task 2.3): counting wildcards as equal made general templates swallow unrelated lines; routing by two tokens kept `user bob …` and `user alice …` apart. LEVEL, MODULE and Source File are not part of it; Continuation Lines belong to their Parent Line and are not counted; the message is never cut.

**Static results do not depend on the Row Order.** Lines are fed file by file in the Log Space's file order, each file in line order, so the same files give the same patterns. A Live Log Space feeds lines as received; its templates may grow more general.

**Grouping never hides what was grouped.** Every wildcard is a `∅` chip that opens its most frequent values with counts (read on demand from the pattern's lines), with Focus on this value.

**Patterns is a group of the Bottom View**, one tab, in every Log Space, placed like any group. It counts the Main View's rows (the Scope) by default, or the Focus (Scope ∩ Filter ∩ Search) with a switch. Selecting a pattern moves the current line; N / ⇧N step through its lines; nothing is narrowed by a jump.

**Actions write the existing layers.** Hide pattern writes a pattern condition Hide into the **Scope**, so its lines are dropped when read and kept nowhere (ADR-0040), tested by masking + template match, no Drain; Focus on pattern writes a Show into the **Filter**. Both are kept across restarts with their layer (ADR-0040). A pattern condition is a template, and it matches **lines** (same token count, constant tokens equal, a wildcard takes any token), as Loki's pattern match does; so it keeps its meaning whatever Drain does later. A cluster whose template is equal to or narrower than the condition is taken whole; only a cluster that grew more general is checked line by line.

**Counted lazily, in the background, without holding line text.** Nothing runs until the group is first shown or a pattern condition must be applied; then a Scan masks and tokenizes in parallel and one consumer feeds Drain in file order. Counting over the Scope or the Focus, Hide and Focus on are row-set operations. Live batches go through the same path on their worker (ADR-0014). At most 10 000 patterns per Log Space; the rest go to one "Other messages" row, and the list says so.

## Considered Options

- **Compare's normalizer alone**: rejected. One request with 50 user names was 50 rows; words are never grouped.
- **Compare's normalizer plus more fixed rules (option B alone)**: rejected as the whole answer. Every kind of value would need a rule, and no fixed list knows which values matter; kept as the masking step, for Patterns only.
- **Drain without masking**: rejected. Drain spends its similarity on numbers and ids, and short messages with two numbers fall under the threshold and split.
- **Drain later, fixed rules first** (an earlier draft of this ADR): rejected by the user. Weak grouping makes the list fail at its one job; the costs of Drain (order, drift, merging words with meaning) each have an answer here.
- **The same grouping for Compare** (an earlier draft): rejected. Compare must show every difference; diff tools ignore nothing unless the user turns on a visible option. Compare's own rules are a separate change.
- **A fixed list of keys never masked** (`status=`, `result=`): rejected. The app cannot know which keys matter; the values list shows them instead.
- **Patterns in a Side Panel, or as a "group similar" mode of a Focus Tab**: rejected. The dock holds settings of the view; grouping inside a Focus Tab would make its Gutter, Focus Find and Line Selection special cases.
- **Hide pattern writing the Filter**: rejected. Noise must leave the overview; that is the Scope's job (ADR-0040).
- **A condition that names a cluster id**: rejected. Ids change with the order of lines and across restarts; a template matched against lines does not.
- **Normalize during Indexing**: rejected. Every open would pay for a list most opens never show.
- **A pattern as a Filterable Column**: rejected. Thousands of values, past the 1000 a Filterable Column may have.

## Consequences

- Patterns group words that change (`user ∅ logged in`) as Loki and Datadog do, and also merge words that carry meaning (`connection ∅ by peer` for closed and reset). The values list makes this visible at once; Focus on this value separates them.
- A Live pattern's text may become more general while the user reads; its row and its conditions keep their meaning.
- Messages with a different number of tokens never group (`args: a b` and `args: a b c`).
- Measured on the samples: patterns fall 1.2× to 6.6× below masking alone (a desktop app's log 6 186 → 940); one Drain consumer runs at 2–4 M lines/s, so one tree in file order is enough. The constants were chosen on a few logs and should be re-checked on users' logs.
- Compare is untouched; `compare::normalize` is called by Patterns as its first masking step, so a change there changes both, and its tests guard it.
- The Scope and the Filter learn a second kind of condition (a template); their sections gain a Patterns card; Saved Scopes may carry pattern conditions.
- Patterns depends on `main-view-scope`: without the Scope there is no Hide pattern.
