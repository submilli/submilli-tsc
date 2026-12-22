# Reviewer prompt templates

One template per perspective plus the light fix check. Fill every
placeholder; the issue-specific focus is the only free text. Never include
another reviewer's conclusions.

| Template | Used for |
|---|---|
| `rust.md` | every issue; the sole reviewer for DEL, ARC, SAF and CLN |
| `behavior.md` | FND, PRF, INT and DIA, beside `rust.md` |
| `performance.md` | rows tagged `perf` |
| `fix-check.md` | after a perspective's round without a major finding, and after its third full round (D-984) |

| Placeholder | Value |
|---|---|
| `{{ISSUE_ID}}` / `{{ISSUE_TITLE}}` | the selected plan issue |
| `{{ROUND}}` | full review round (1 for the first) |
| `{{BASE_COMMIT}}` | the recorded review base |
| `{{DIFF_PATH}}` | complete diff of the candidate against the base, including new files |
| `{{SCRATCH_DIR}}` | a fresh directory for this reviewer only |
| `{{REFS_DIR}}` | the read-only reference checkouts (default `~/git/refs`) |
| `{{ROLE}}` | `sole reviewer` or `one of two reviewers` (`rust.md` only) |
| `{{FOCUS}}` | issue-specific scrutiny points |
| `{{ROUND_CHANGES}}` | what changed since the previous round, or `first pass` |
| `{{PERSPECTIVE}}` / `{{FIX_DIFF_PATH}}` / `{{OWN_FINDINGS}}` | fix check only |
