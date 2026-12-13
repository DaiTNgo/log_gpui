# 05: Report an Issue

**What to build:** A user reports a problem in two steps from the app: "Report an Issue…" saves diagnostics (ticket 03), then opens where reports go, with what to write and a reminder to attach the file just saved.

Needs the user's decision first: **where do reports go?** (a GitHub repository's new-issue page with a template, an internal Jira / email address, …). Nothing is sent by the app itself; it only opens that page or mail draft.

**Blocked by:** 03, and the decision above.

**Status:** needs-info

- [ ] Where reports go is decided and written here.
- [ ] The command saves the file, reveals it, and opens the page (or mail draft) with the app version filled in.
