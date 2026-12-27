---
name: implement-plan-issue
description: Implement one plan issue of this ts-rust fork (Submilli's compiler) end to end - change map, evidence, the change, gates, independent review, commit. Use for work selected from docs/plan.md; not for ad hoc edits or read-only reviews.
---

# Implement one plan issue

Deliver exactly one issue from `docs/plan.md` as a tested, reviewed,
committed change. Do not start a second issue in the same session.

## Completion and stopping rule

Follow AGENTS.md's completion and stopping rule: satisfy all of the issue's
acceptance criteria, the required review, the gates and the commit, or stop
only for a verified external blocker after reasonable remedies and
independent work are exhausted. Honor an explicit user request to pause or
change scope.

A tested partial change is a checkpoint, not a deliverable that ends this
workflow. Missing implementation, open findings, task size, elapsed time,
context compaction and review rounds are not blockers. Keep working without
asking the user to repeat "continue". Do not weaken acceptance, add an
exclusion or move required work elsewhere to manufacture completion.

For a real blocker, keep the changes and record in the work item and the final
report: the unavailable prerequisite, exact failure evidence, remedies tried,
why no authorized next step remains, and the external action needed. Only then
set `Blocked`.

## 1. Load the contract and size the issue

Read `AGENTS.md`, `docs/refactor-rules.md`, `docs/clean-code.md`, the issue
row and its dependencies in `docs/plan.md`, the headlines of
`docs/decisions.md`, and `docs/issues.md` for the area. Then, by prefix:

| Prefix | Also read |
|---|---|
| FND | `docs/research/2026-10-28-ts-rust-survey.md` §7-8 (tests, infrastructure) |
| DEL | `docs/divergences.md` §1 (the issue's `R-` rows); the survey §2 for the subsystem |
| ARC | `docs/architecture.md` (from ARC-001); the survey §3 and §6 |
| SAF | `lints/README.md` and the ratchet (from SAF-001); the survey §4; `docs/architecture.md` |
| DIA | `docs/diagnostics.md`; `docs/runtime-contract.md` §4; `docs/contract-divergences.md` |
| PRF | the `docs/divergences.md` rows the issue owns and the hook table; the cited sections of `~/git/submilli/spec.md`; the runtime's code for each row |
| INT | `docs/runtime-contract.md`; `docs/contract-divergences.md`; upstream's source in `~/git/submilli-public` at the contract pin (`CONTRACT_PIN` of `scripts/fetch-references.sh`) |
| HRD, CLN | the rows and documents the issue names |

Select the issue the user named, else the first `Ready` row in table order.

Size it before writing code (AGENTS.md "Size before starting"): draft the
change map, count the files and lines, split mechanical from semantic. If the
issue is too large, re-plan first: split it or add a prerequisite issue,
record the decision in `docs/decisions.md`, update `docs/plan.md`, and
implement the first issue of the new order. Record the sizing in the work
item.

For a new issue, start from a clean tree and record the review base
(`git rev-parse HEAD`). For a resumed issue, keep its uncommitted changes, work
item and review base; the request to resume authorizes that. Set the row
`In progress` and create or update `docs/work-items/<ID>.md` from
`docs/work-items/README.md`.

## 2. Change map

Write the change map in the work item. Every item of the eventual diff
belongs to a row, and each row names its kind from `docs/refactor-rules.md`:

- **Deletion:** the items deleted, every inbound reference and how it is cut,
  retained work the feature shared and how it is kept, the floor exclusions
  expected with their evidence.
- **Ownership, fallibility, representation:** the sites (or an inventory file
  for many), the invariant each one guards, and whether it becomes
  unrepresentable, an `Err`, a budget or a move.
- **Profile:** the `docs/divergences.md` row, its hook site, its diagnostic,
  its tests in both modes.
- **Product:** the `docs/runtime-contract.md` section implemented and how it
  is verified against upstream; for code at the contract boundary (the
  `FrontEnd` implementation), the upstream definition it implements, and
  every difference from upstream with its `docs/contract-divergences.md`
  row.

When the issue needs a judgment call, decide it under AGENTS.md's decision
policy, append it to `docs/decisions.md`, and continue. Unwritten code and
missing infrastructure that can be built are remaining work, not blockers.

The exception is a divergence from upstream's contract (compiler API,
`PackageDeclaration`, `TypedAst`; `docs/contract-divergences.md` defines
it). Look for a design that needs none first. If none exists, write a
`Proposed` row with the upstream definition (file:line at the pin), the
proposal, the reason, the zero-divergence alternative and what upstream would
need to adopt it. Never write `Approved` or `Rejected`: only the operator
does. Do not make code depend on a row until it is `Approved`; finish every
other part of the issue, then set it `Blocked` naming the row. That is a
verified external blocker.

## 3. Evidence before the change

- Record the floor counts per kind and mode from the committed count files:
  the base passed the full gate when it landed, so do not run it again (D-1022).
- New behavior (PRF, INT, DIA, product code): write the tests first, run
  them, record the command and the failure. Expected output comes from the
  pin plus a `docs/divergences.md` row, or from the runtime's behavior, never
  from current output.
- SAF: record the ratchet counts of the touched modules and the crash-corpus
  outcomes of the inputs the issue targets.
- `perf` rows: time the base on this machine, in the same run you will time
  the change.

## 4. Make the change

- Stay within the refactor boundary. The checker's algorithms are the pin's:
  no simplified relation, heuristic, reordered check or dropped cache, even
  when the floor would stay green. No stand-in for retained code.
- Deletions keep the retained work a feature shared and cut callers at the
  narrowest point. Every changed corpus result is an exclusion with evidence,
  for the feature this issue deletes, and nothing else.
- Code you add or rewrite meets the end state: no panics, unwraps, unchecked
  indexing or arithmetic, globals, thread-locals or leaks; bounded recursion.
  The ratchet must not rise in any file.
- Hooks and gates only add diagnostics in `submilli` mode; `model` and
  `relax` rows carry their decision and tests in both modes.
- Update `docs/divergences.md` rows, `docs/diagnostics.md` codes and
  `docs/architecture.md` in the same change. Mark an approved contract row
  `Implemented` in the change that implements it.
- The contract is upstream's crate `submilli-front-end` at the pin
  (`docs/refactor-rules.md`, Product boundary); a difference from it
  without an `Approved` row is a defect, not a design choice.
- When the floor breaks, find the cause and fix it. Do not exclude a
  configuration to turn a gate green.
- Keep the change focused; no scaffolding for later issues. Fix small
  adjacent defects; log larger ones in `docs/issues.md`.

## 5. Gates and the change-map audit

Gate cadence (the operator, D-1022, superseding D-241): the full gate
(`scripts/check.sh --conformance`) runs once per row, at its end: in a lane
the script runs it at the landing (§7), and the session never does. Its `test`
stage is the workspace-wide `cargo test` (release); do not run that
separately, and not in a debug build, whose stack overflows and time bounds
are I-166's. Before review and between rounds, run only what the change
affects, once per candidate: single stages (`scripts/check.sh --only
<stages>`), `cargo test --profile quick -p <crate>` with a test target or a
name filter, and the corpus (`--only conformance`) when the change can move
the floor. The profile `quick` is `release` built incrementally: a rebuild
takes seconds instead of minutes, and the tests run about half as fast, so a
test that measures time runs with `--release`, and a stage keeps its own
settings. Do not hold the reviewers back for a run: launch them on the frozen
candidate while it goes on, and add its failures to their findings.

Fix failures; never weaken lints, tests, exclusions or expectations. Record
the results and counts in the work item.

Before-review checklist (D-241), for the classes of major finding that
recur:

1. Tests of behavior for every new rule, guard and refusal: a positive
   test (the program it accepts, lowers or runs) and a negative test (the
   program it rejects or refuses, with the diagnostic), including the
   program of each edge the code distinguishes. A line no program reaches
   is removed only with that reason written down and checked (D-284). No
   mutation testing, by anyone, at any step (the operator, D-307).
2. Every new walk or lookup over source input has a time-bound test on a
   large generated input.
3. Run the crash-corpus sweep and a long fuzz seed.
4. Lowering rows: INT-027's differential fuzz, the order-permutation test
   and the typed-facts audit.
5. The wide search comes here, before the review, not in the fix checks (D-1023):
   where the change alters what programs mean or accept, generate programs
   over its forms, their neighbors, the places a value goes to and the order
   of declarations, and compare the review base, the candidate and Node. Fix
   or record what is worse than the base, and keep the programs and the
   script in the scratch directory for the fix checks.

Audit before `Review`: walk every change-map row against the diff and confirm
its evidence exists; walk the diff and confirm every hunk has a row; check
every acceptance criterion against the actual result, not the gates alone.
Any gap is unfinished work. Then set the row `Review`.

## 6. Independent review

Reviewers by issue kind (D-015):

- DEL, ARC, SAF, CLN: one reviewer, `reviewers/rust.md`, told it is the sole
  reviewer, so it also runs the behavior-preservation checklist.
- FND, PRF, INT, DIA: two reviewers in parallel, `reviewers/behavior.md` and
  `reviewers/rust.md`.
- Rows tagged `perf`: add `reviewers/performance.md`.

Prepare for each reviewer: the issue row, the work item, and the complete
diff against the review base, including untracked files:

```sh
git diff <base> > <scratch>/diff.patch
git ls-files --others --exclude-standard -z |
  xargs -0 -I{} git diff --no-index /dev/null {} >> <scratch>/diff.patch
```

Fill every `{{...}}` of the template (`reviewers/README.md`) and launch each
reviewer as an independent read-only subagent with its own scratch directory.
Do not pass one reviewer's findings to another. Wait for all of them.

Consolidate, set the row back to `In progress`, fix every valid finding, and
run the stages and tests the fixes affect (not the full gate, D-1022). A
finding you believe invalid goes back to its reviewer with evidence; it
closes only when withdrawn or fixed.

Rounds (the operator, D-1023, superseding D-259's and D-984's caps): each
perspective has one full round and at most two fix checks.

1. The full round. Fix or record every valid finding.
2. First fix check: the same reviewers, `reviewers/fix-check.md`, over the fix
   diff. A new finding is fixed only if the change makes something worse than
   the review base (AGENTS.md defines it); record any other in
   `docs/issues.md` with its program, TypeScript's result and an owner row. A
   finding of the full round that is not fixed yet counts as worse.
3. Second fix check: only where the first led to a code change, over that
   change. What is still worse than the base after it is taken back to the
   base's behavior or refused (STC0025 with an owner row), and recorded. The
   affected tests and the programs of §5 check that; ask no reviewer again.

Severity (the operator, D-984): work or memory that grows faster than the
source but ends is minor anywhere (fixed if small, else recorded in
`docs/issues.md` under HRD-002); a hang, a stack overflow, a panic, work no
input bounds, or a dropped cache or limit of the pin stays major. A missing
test is minor: added before the issue is done and confirmed by the fix check.

A `not-lowered` refusal whose owner is missing or wrong is minor (D-259).

No mutation testing (the operator, D-307, superseding D-286): reviewers
do not build mutants or report survivors. A missing test is found by
reading the code and by writing adversarial programs that probe its
edges; it is a finding only with the program the tests miss.

Rust review's scope beside a behavior reviewer (the operator, D-346): the
code (panic, unsafe, leak, stack overflow, unbounded work, an internal
failure, the refactor boundary, ownership, clean code, tests of the code's
own guards). A lowering's meaning (a wrong tree or result, a form left out)
is the behavior review's: a rust reviewer that meets one reports it as
minor, fixed if small or recorded with an owner, and it starts no round.

Two findings of one cause mean the cause was not found: fix the cause, not
the forms. Where the fixes keep breaking one design, propose the redesign as a
row of its own and finish this one by step 3; do not go on fixing forms. Keep the
work item current: per round, counts and one line per finding with its fix.

## 7. Finish

Verify that no acceptance criterion, gate, finding or commit remains open. If
work remains and there is no verified external blocker, go back to it.

Set the row `Done`; promote every `Planned` row whose dependencies are now all
`Done` to `Ready`; mark the `docs/divergences.md` rows the issue completed;
complete the work item. Outside a lane, run the full gate
(`scripts/check.sh --conformance`) now; in a lane the script runs it after it
rebases the row, and gives a failure or a conflict back to the session. Fix
such a failure; one fix check of the same reviewers covers a fix that changes
behavior (D-1023). Commit everything as
`<ID>: <title>`, on the lane's branch in a lane. Do not push. A landing's
repair amends the row's commit.

In a rebase both rows' work stays. Count files, ledgers and `.divergences` are
never merged by hand: take `main`'s and write them again with their update
command. Keep both rows' appended lines in the documents.

Report: the issue, what changed (lines deleted, moved, added), the floor
before and after with the exclusions added, the ratchet delta, the review
rounds and findings, the decisions and divergences recorded (so the operator
can reverse them), contract rows proposed or implemented (proposals need the
operator's decision), deferrals with their owners, and remaining work outside
the issue. When the loop script started the session, end with its status
line.
