# Pattern counts by normalizer (design Open Question 1)

Measured 2026-12-19 with the real `log_core::compare::normalize` (a temporary test, not kept), then each extra rule applied on top of its output. One MESSAGE per Parent Line; lines without a timestamp were taken as Continuation Lines and skipped.

Samples: `logs/` of the main checkout (`big-1m.log` is synthetic JSON from the probes; `otel-demo.jsonl` bodies; `tslog.log`) and, since `logs/` is mostly synthetic, real logs on this machine: macOS `install.log`, `wifi.log`, `system.log`, and the Claude desktop app's own logs (`main*.log`, `in-app-browser.log`, `claude.ai-web.log`). The real logs were only counted; no line of them is kept here beyond generic message shapes.

Extra rules tried (each alone, then all four):
- **quoted**: `"…"` and `'…'` → `∅`
- **key=**: the value after `name=` → `name=∅`
- **path/url**: `scheme://…` and paths with two `/` or more → `∅`
- **digit-words**: any word holding a digit (`u41`, `conn#7`, `ttys001`), which Compare keeps on purpose → `∅`

Patterns (share of patterns seen only once):

| Log | Lines | Compare | +quoted | +key= | +path/url | +digit-words | all four |
|---|---:|---:|---:|---:|---:|---:|---:|
| big-1m (synthetic) | 1 000 000 | 50 (0%) | 50 | **1** | 50 | **1** | 1 |
| otel-demo | 82 | 16 (18%) | 16 | 16 | 16 | 16 | 16 |
| tslog | 5 | 5 | 5 | 5 | 5 | 5 | 5 |
| macOS install.log | 15 493 | 1 220 (54%) | 1 123 | 1 220 | **833** | 1 111 | 767 (36%) |
| macOS wifi.log | 4 348 | 57 (19%) | 46 | 57 | 53 | 57 | 44 |
| macOS system.log | 69 | 3 | 3 | 3 | 3 | 3 | 3 |
| Claude app main logs | 171 261 | 7 088 (63%) | 6 965 | 6 586 | 6 315 | **4 408** | 3 900 (45%) |
| Claude in-app browser | 3 372 | 21 (23%) | 19 | 21 | 17 | 20 | 15 |
| claude.ai web console | 12 826 | 111 (45%) | **53** | 111 | 95 | 104 | 40 (22%) |

## Option B measured (both `key=` and path/url, as chosen)

Same samples, the two rules together on top of Compare's normalizer (quoted values after `name=` blanked to their closing quote; a path needs two segments):

| Log | Lines | Compare | B |
|---|---:|---:|---:|
| big-1m (synthetic) | 1 000 000 | 50 | 1 |
| otel-demo | 82 | 16 | 16 |
| macOS install.log | 15 493 | 1 220 | 833 (39% once) |
| macOS wifi.log | 4 348 | 57 | 53 |
| Claude app main logs | 171 261 | 7 088 | 6 186 (61% once) |
| Claude in-app browser | 3 372 | 21 | 17 |
| claude.ai web console | 12 826 | 111 | 95; the preload warning is one pattern of 11 573 lines |

## What it says

- **Compare's normalizer alone already does most of the work**: 4 348 → 57 (wifi), 3 372 → 21, 12 826 → 111, 171 261 → 7 088 (4%). The top patterns read well (`retry ∅/∅ for order ∅: gateway answered ∅`, `Processed events, count[ ∅], @[∅], took ∅`).
- **Where it fails, one rule explains it**:
  - `key=` values that are words: the synthetic `user=u41` makes 50 patterns of one message; in the app log `sessionId=null` vs `sessionId=…` splits one message in two (4 778 + 4 263 lines).
  - URLs and paths: one browser warning about a preloaded resource is ~100 patterns (one per asset URL); with path/url it is one (11 573 lines).
  - Words with digits (generated ids like `local_…`, `conn#7`): the largest gain on the app log (7 088 → 4 408).
- **Over-merging seen**: quoted strings also blank names that are not values (macOS dispatch queue names `dq:'com.apple….q'`, `(reading 'updateWorldMatrix')`), and digit-words blanks identifiers (`ttys001`, tool names holding digits). These are the merges Compare must not make: two different lines would match.
- **The long tail stays**: even with all four rules, 22–45% of patterns are seen once. Sorting by count keeps them at the end; they are the "unusual" lines a user may want (sort by First, New since).
- **Cap**: the real app log reaches 7 088 patterns in 171 k lines with Compare's normalizer. A log of a few million such lines may reach the 10 000 cap; with `key=` + path/url it is 13% lower (6 186).

## Outcome (2026-12-19)

Option B became the **masking step** for Patterns only, followed by **Drain** (design D3); Compare does not change (design D10). Drain was not measured here: task 2.3 measures it on these samples.

## Recommendation at the time (option B = 1 + 2 + 3)

1. Add **`key=` values** and **URLs/paths** to the shared normalizer: both are values by construction, both help Compare too (a different URL or `user=` already shows as a yellow value), the over-merge risk is low.
2. Do **not** blank quoted strings: they hold names as often as values.
3. Keep **words with digits** as Compare does, for both. If wanted, offer it later as a Patterns-only switch ("Merge words with digits"), never in Compare.
4. Keep the 10 000 cap; re-check on a multi-million-line real log once Patterns exists (task 3.4).

# Drain on the same samples (task 2.3)

Measured 2026-12-19 with a throwaway Drain in a temporary test (not kept): masking = Compare's normalizer + `name=` values + URLs/paths (option B), tokens split on whitespace, routing by token count then the first 1 or 2 tokens (a token holding `∅` or a digit goes to a shared branch; ≤ 100 children), similarity = equal tokens ÷ token count, join at ≥ threshold, differing positions become wildcards, cap 10 000. Two ways to count a wildcard in the similarity: **wild=eq** (a wildcard counts as equal) and **wild=not** (it does not; Drain3's way).

## Patterns per log

| Log | Lines | Masked only | eq p1 0.5 | not p1 0.4 | **not p1 0.5** | not p1 0.6 | not p2 0.5 |
|---|---:|---:|---:|---:|---:|---:|---:|
| big-1m (synthetic) | 1 000 000 | 1 | 1 | – | – | – | – |
| otel-demo | 82 | 16 | 10 | 10 | **10** | 10 | 10 |
| macOS install.log | 15 493 | 833 | 562 | 564 | **573** | 585 | 602 |
| macOS wifi.log | 4 348 | 53 | 41 | 38 | **43** | 46 | 43 |
| Claude app main logs | 171 261 | 6 186 | 810 | 847 | **940** | 1 143 | 968 |
| claude.ai web console | 12 826 | 95 | 49 | 50 | **50** | 52 | 50 |

(– not run for that config.)

## Over-general templates (≥ 60% of tokens are wildcards): templates / lines in them

| Log | eq p1 0.5 | not p1 0.4 | **not p1 0.5** | not p1 0.6 |
|---|---|---|---|---|
| install | 7 / 561 | 7 / 379 | **1 / 8** | 1 / 8 |
| wifi | 1 / 66 | 1 / 60 | **0** | 0 |
| Claude app | 24 / 24 568 | 9 / 1 734 | **2 / 4** | 0 |
| web | 2 / 124 | 1 / 39 | **1 / 39** | 0 |

With wild=eq a template that has grown general matches almost anything of its length and snowballs (`[airport]/∅ @[∅] ∅ ∅ ∅ ∅ ∅ ∅ ∅ ∅`). wild=not stops it.

## What Drain merges (wild=not, p1, 0.5)

- Good: `placing order ∅ for ∅` (bob, alice, chen, dana), `Not authorized to ∅ preference ∅` (write, clear), `Descriptor has changed since previous ∅` (download, apply).
- Words with meaning merged: `BackgroundActivity: ∅ Background Check Activity` (Starting, Finished); in the app log, two different function names before the same `sessionId=∅`; `socket closed: ∅ Error …` (establishment, handshake). These are why the values list (design D11) is needed.

## Speed (one thread, release build, this Mac)

- Masking: 5 000 000 messages of `big-5m.log` in 6.3 s, about **0.79 M lines/s** per thread. It runs in the Scan's parallel blocks.
- Drain, one consumer: **4.1 M lines/s** on `big-5m.log` (one template), **2.2 M lines/s** on the app log (≈ 940 templates).
- So one Drain tree in file order keeps up with masking on 3 or more threads; one tree per block is not needed (design Open Question 10).

## Chosen

**wild=not, routing by the first token, threshold 0.5.** Patterns on the real logs fall 1.2× to 6.6× below masking alone (app log 6 186 → 940), over-general templates almost vanish, and p1 keeps `user bob logged in` / `user alice logged in` together, which p2 would split.
