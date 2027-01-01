# Repository instructions

## Mission

This repository is a fork of ts-rust (`pingdotgg/ts-rust`), a complete Rust
port of the TypeScript 7 compiler (typescript-go). We turn it into Submilli's
compiler front end: a type checker with no JavaScript emit, memory safe and
free of panics on untrusted input, written as idiomatic Rust, accepting
TypeScript, and producing the runtime's `TypedAst`, `PackageDeclaration` and
LLM-friendly diagnostics. The compiler runs in the host process; only the
compiled program runs in Wasm.

Why this project exists (the operator, D-173): models write TypeScript, and
reaching TypeScript compatibility from scratch proved too hard, so the
target is **TypeScript** at the pin. Submilli differs from it only by the
exceptions the operator approved (the operator review, the O-rows of
`docs/divergences.md`), which come from two needs: soundness (an unsound
type is a real bug, such as a hole in an array or an `undefined` where the
type has none) and Wasm (the runtime needs a more typed program than
JavaScript). The third purpose is diagnostics an LLM can act on in one turn.
The runtime's spec and code are not something to satisfy: upstream is the
back end this compiler hands programs to, through `TypedAst` and
`PackageDeclaration`, and those are extended when TypeScript compatibility
needs it.

Priorities, in order: no panic, no unsafe, no leak; TypeScript's semantics, exact
in `pin` mode and with only the operator-approved exceptions in `submilli`
mode; deterministic output; maintainable Rust; speed last.

Plan rows run in parallel lanes (`scripts/lanes.py`, the operator, D-1022): a
session works in its lane's worktree, on the branch `row/<ID>`, and commits
there. The script lands the row: rebase onto the published `main`, the full
gate, push. A session never creates or switches a branch or a worktree, never
rebases except where the script asks it to finish a landing, and never pushes.
Outside a lane, work on `main` and commit there: no branches, no worktrees.
The fork's `origin` remote is the upstream project: never push to it. The
public repository is the `github` remote (`submilli/submilli-tsc`): only the
lane script pushes there (`main`), and a release (`main` and its `vX.Y.Z`
tag, through the `release` skill on the operator's request, D-997).

## Required reading

Before changing code, read:

1. `docs/plan.md`: the phase notes and the selected issue row.
2. `docs/refactor-rules.md`: what a change may alter, and how Go-shaped code
   becomes Rust here.
3. `docs/divergences.md` when the issue touches the language, a removal or a
   flag.
4. `docs/runtime-contract.md` and `docs/contract-divergences.md` when the
   issue touches the API, packages, the prelude, the typed AST or
   diagnostics; `docs/diagnostics.md` for any diagnostic work.
5. `docs/clean-code.md`.
6. `docs/decisions.md` (headlines) and `docs/issues.md` for the area.

## Sources of truth

- **Semantics in `pin` mode:** TypeScript at the pin,
  `microsoft/TypeScript@3e9236361fa97a9e6c685f4833ac457ae2d8c50a` (7.1.0-beta),
  Go source under `tsc/internal/` in the read-only checkout
  `~/git/refs/typescript` (`scripts/fetch-references.sh`). This repository's
  code already reproduces it; the code is the implementation reference, the
  Go source settles doubts.
- **Expected output:** the pin's cases and baselines, `tsc/testdata`, run by
  the ported compiler runner of the dev harness
  (`crates/submilli-tsc-conformance/tests/baselines/compiler_runner`). The
  floor (D-003) is what passes at the fork point.
- **Submilli library:** the runtime's prelude and `PackageDeclaration`s are
  the truth for the global scope. There is no JavaScript target and no
  `lib.*.d.ts` in the product (D-025).
- **The language:** TypeScript at the pin, with the operator-approved
  exceptions of `docs/divergences.md` (rows with an operator decision, the
  O-rows; D-173). `docs/divergences.md` is the managed list of every
  difference from TypeScript and every removal. The runtime's spec
  (`~/git/submilli/spec.md`) and code (`~/git/submilli-public`) are evidence
  of what the back end runs, not a reference for what the language accepts
  or means (D-173 supersedes D-007 there).
- **Runtime contract:** the `FrontEnd` trait, `PackageDeclaration`,
  `TypedAst` and the types they carry: upstream's crate `submilli-front-end`
  (`~/git/submilli-public`, "upstream" in `docs/contract-divergences.md`) at
  the pinned commit, described in `docs/runtime-contract.md`. Product code
  depends on that crate (D-224, superseding D-022's mirror), from INT-150 on
  as its crates.io release, whose source commit is the pin (D-994), and
  implements its trait (`TscFrontEnd`); no product crate depends on the
  engine. Every divergence from upstream's contract needs the
  operator's approval (see the decision policy), and a shape difference is a
  change to upstream's crate.

The reference checkouts are read-only data. Read them; never build or run
them from this repository's tooling, and never edit them.

## Two modes

- **`pin` mode** is exact TypeScript at the pin: options come from the test
  case, except that there is no `target`, `module` or `moduleResolution` (the
  language level is always the newest, with ESNext modules and Bundler
  resolution, D-049), and the dev harness supplies `lib.*.d.ts` as test data. It exists
  only to keep the oracle; nothing of it ships. A change
  that alters a `pin` result outside a listed exclusion is a regression.
- **`submilli` mode** is the product: fixed options, the runtime's prelude, the
  syntax gate, feature flags and profile rules. A Submilli rule (every
  profile row, `strict` or otherwise) runs in a layer between the checker and
  the lowering: it reads the syntax, the recorded facts and checker queries,
  and only adds diagnostics; the checker stays the pin's (D-231). The
  exceptions are the `model` and `relax` rows of `docs/divergences.md`, each
  with a decision. Where one of them must change a type the pin computes, or
  a rule truly cannot be expressed in the layer, the checker changes as a
  surgical intervention: the smallest change at one site, in `submilli` mode
  only, marked `SUBMILLI INTERVENTION (<id>)` and listed in
  `docs/interventions.md`, so a re-port onto a newer ts-rust or typescript-go
  can apply it again.

## Workflow

One plan issue at a time, with the `implement-plan-issue` skill
(`.agents/skills/implement-plan-issue/SKILL.md`):

1. Select the first `Ready` issue in `docs/plan.md` order, or the one the user
   named. Start new work from a clean tree; when resuming, keep the existing
   uncommitted changes and recorded review base. Size the issue (see "Size
   before starting"). Set it `In progress` and create or update
   `docs/work-items/<ID>.md`.
2. Write the change map in the work item: what is deleted, moved, converted
   or added, the expected effect on the floor (exclusions with evidence), on
   the ratchet, and on tests.
3. Record the evidence before the change: the floor counts, and for new
   behavior the failing tests.
4. Make the change within `docs/refactor-rules.md`.
5. Run the gates and the skill's before-review checklist. Walk the change
   map against the diff; an item without its evidence is unfinished work.
   Then set `Review`.
6. Run the independent review (one or two reviewers by issue kind, D-015). Fix
   every valid finding. The full gate (whose `test` stage is the
   workspace-wide `cargo test`, in release) runs once per row (D-1022,
   superseding D-241): in a lane the script runs it at the landing, after the
   rebase; elsewhere the session runs it before the commit. A failure gets
   its fix reviewed. All other work runs only the affected stages and crates.
7. Set `Done`, promote newly ready dependents, complete the work item, commit
   as `<ID>: <title>`, on the lane's branch in a lane. Do not push. Do not
   start the next issue in the same session.

### Completion and stopping rule

An implementation request authorizes the entire issue through its definition
of done, including required fixes, gates, reviews and commit. Continue until
the issue is complete or a verified external blocker prevents further
progress. An explicit user request to pause, stop or change scope comes first.

- Partial work, green tests for a subset, a successful intermediate review,
  task size, elapsed time, a judgment call or the number of review rounds are
  not stopping conditions. Missing code is work, not a blocker.
- Do not end an implementation turn with an `In progress` handoff or ask the
  user to say "continue" while authorized work can proceed. Context compaction
  is a checkpoint, not completion.
- Do not shrink acceptance, move required work to another issue, or add an
  exclusion merely to declare the issue done. Moving work into a prerequisite
  issue ordered earlier is a recorded re-plan, not a deferral.
- A real blocker is a necessary external prerequisite that cannot be obtained
  or repaired with the agent's access: an unavailable pinned checkout, an
  unusable toolchain, denied access a gate needs, or the operator's approval
  of a `Proposed` contract divergence that the issue cannot avoid. Try
  reasonable remedies (for a divergence: a design that needs none) and finish
  independent work first.
- Before setting `Blocked`, record the failed prerequisite, the command and
  its output, the remedies tried, why no authorized step remains and the
  external action needed. Keep the changes. "Too large" and "needs more work"
  are not blockers.

## Decision policy

The agent decides; it does not ask the operator. Every decision and every
divergence is recorded, so a wrong call is cheap to find and reverse. Apply,
in order:

1. **Record everything.** A decision goes to `docs/decisions.md` (id, date,
   issue, question, choice, rule, how to reverse). A language difference goes
   to `docs/divergences.md` as a row with its class, diagnostic, owner and a
   test. A floor exclusion goes to `conformance/exclusions.tsv` with evidence.
   An unrecorded divergence or exclusion is a major review finding.
2. **TypeScript is the target** (D-173). What the language accepts, and what
   a program means, is the pin's, diagnostics included, except where an
   operator-approved row says otherwise. The runtime's spec and code are
   never a reason to reject, relax or retype a program; they are evidence of
   what the back end does.
3. **The back end serves TypeScript** (D-190). The lowering writes what the
   program means in TypeScript. Where upstream's back end rejects that tree,
   or runs it unlike JavaScript, that is upstream's defect, never a reason to
   refuse, narrow or rewrite a program here. Record it and go on as if it
   were fixed:
   - an upstream note in `docs/issues.md`: the program, JavaScript's result,
     the back end's, and the proposed fix (a runtime change, or a `TypedAst`
     or `PackageDeclaration` extension);
   - a Linear issue for it in the Submilli team's `interpreter` project,
     named in the note (if the session has no Linear access, the note says
     "to file" and the report lists it);
   - a `runtime` row in `docs/divergences.md`;
   - the run test states TypeScript's result, and the parity crate's ledger
     of upstream defects lists the script with its issue and the failure the
     pinned back end gives. The gate holds every listed script to its
     recorded failure and every other to its stated result, so the re-pin
     that brings the fix removes the entry.

   Where TypeScript's meaning needs a shape the contract lacks, propose the
   extension (a `Proposed` row of `docs/contract-divergences.md`); the
   construct is `not-lowered` until the operator approves it and the
   extension is built, never refused by a rule of its own.
4. **Soundness is approved, not invented.** The operator-approved rows hold
   the soundness exceptions. A new unsoundness the agent finds is written as
   a `Proposed` row in `docs/divergences.md` with a program that shows it;
   the compiler keeps TypeScript's behavior until the operator approves.
5. **Fix now over deferring.** A defect in the issue's area is fixed in the
   issue; an adjacent small one too; a larger one goes to `docs/issues.md`.
6. **Document every deferral** with its owner issue (create one in
   `docs/plan.md` if none fits) and the condition for picking it up.

A change toward TypeScript is the agent's: record it and name it in the
report. A new difference from TypeScript, a rejection or a relaxation, is
not: no row without an operator decision may reject or relax a program,
except a planned refusal of a construct the lowering does not reach yet
(STC0025, owned by a plan issue). What the back end does is never a reason
to reject a program (rule 3, D-190).

**The one exception: the runtime contract.** A divergence from upstream's
compiler API, `PackageDeclaration` or `TypedAst` (shape, content or behavior,
as `docs/contract-divergences.md` defines it) is not the agent's decision.
The agent writes it as a `Proposed` row with the upstream definition, the
proposal, the reason and the zero-divergence alternative; only the operator
sets `Approved` or `Rejected`. No code may depend on a row that is not
`Approved`. When TypeScript compatibility needs the contract extended,
propose the extension; do not refuse TypeScript to avoid one (D-173).

## Refactor boundary

This is a working compiler. Its algorithms are the pin's and stay the pin's.
`docs/refactor-rules.md` lists the permitted kinds of change:

1. **Deletion** of an out-of-scope subsystem or feature, with every effect on
   retained behavior traced and the floor's exclusions listed.
2. **Fallibility:** panics, asserts and Go panic emulation become states the
   types rule out, or `Err(InternalError)` propagated to the program boundary.
3. **Ownership and execution safety:** owned per-program state instead of
   process globals, thread-locals and leaks; bounded recursion; budgets.
4. **Idiomatic representation:** enums, `Option`, typed ids, ownership,
   iterators, semantic modules and names, std instead of Go stdlib emulation,
   while keeping each function's responsibilities, decision order, state
   transitions, caches and limits.
5. **Product boundary:** new code for the API, the global scope from
   `PackageDeclaration`s, module resolution, typed-AST recording and lowering,
   and diagnostic hints (Submilli's rules are the engine's, D-225).
6. **Profile:** gates, flags and the layer of rules after the check, which
   only add diagnostics in `submilli` mode, and the recorded `model` and
   `relax` rows. A change to the ported checker, binder, syntax or program
   code is an intervention (D-231): marked at its site, listed in
   `docs/interventions.md`, checked by the `interventions` stage.

Anything else that changes an algorithm of retained behavior (a "simpler"
relation, a heuristic, a reordered check, a dropped cache) is a major finding,
even when the floor stays green.

## No panic, no unsafe, no leak

- `unsafe_code = "forbid"` for the whole workspace. No exceptions.
- The end state (HRD-003) is submilli-tsc2's production gate: no unwrap,
  expect, panic, unreachable, todo, unchecked indexing or slicing, unchecked
  arithmetic, lossy casts, process exit, globals, thread-locals or leaks in
  production code. Until then the ratchet (`scripts/safety-ratchet.sh`, from
  SAF-001) applies: no count may rise in any file, a new file starts at zero,
  and a module at zero gets an inner `deny` that is never removed.
- Invariant failures are not relaxed. Make the bad state unrepresentable, or
  return `Err(InternalError)` to the per-program boundary, which reports one
  internal diagnostic and publishes nothing partial. The process stays alive.
- Every recursion is bounded: the pin's limit where it has one, otherwise a
  depth budget at the recursion's shared entry, measured at the documented
  stack size. A second stack overflow on another path means the bound or the
  structure is wrong; repair that cause.
- `catch_unwind`, process exit and bigger thread stacks do not satisfy any of
  the above. The API keeps one `catch_unwind` as a backstop; a caught panic is
  a failing test.
- Code you add must already meet the end state, even inside a file the
  ratchet still allows.

## Size before starting

An issue must be one reviewable change. Estimate it from the change map:
files and lines touched, and how much of it is mechanical (pure deletions,
moves, renames) versus semantic. Split the issue first, as a recorded re-plan,
when the semantic part is more than about 3,000 changed lines, or the whole is
more than about 25,000. A reviewer who cannot check the whole change says so,
and that is itself a finding.

## Review policy

Reviews are read-only, independent and run in parallel. Each reviewer gets the
issue row, the work item, the complete diff against the review base and its
own scratch directory, never another reviewer's conclusions. Prompts come from
`.agents/skills/implement-plan-issue/reviewers/`.

- **Mechanical issues** (DEL, ARC, SAF, CLN): one reviewer, `rust.md`, which
  includes the behavior-preservation checklist.
- **Behavior issues** (FND, PRF, INT, DIA): two reviewers, `behavior.md` and
  `rust.md`.
- Rows tagged `perf` add `performance.md`.

Findings are `major` or `minor`. Major: a panic, unsafe, leak, stack overflow
or unbounded work on source input; a `pin` result changed outside a listed
exclusion; an unsound `submilli` acceptance; an unrecorded divergence,
decision or exclusion; a contract divergence from upstream without an
`Approved` row, or an agent-written approval; a change outside the refactor
boundary; a missing required gate; a lowering that does not mean
what the program means in TypeScript; a test that states the back end's
wrong result instead of JavaScript's; a refusal, rule or rewrite added
because of the back end; a change to the ported checker, binder, syntax or
program code that is not a marked and listed intervention (D-231). A back-end defect (codegen rejects the tree, or
the run differs from JavaScript) that the issue's own tests or lowering
hit, without its upstream note, Linear issue, `runtime` row and ledger
entry, is minor (D-213): it is still recorded before the issue is done.
That the pinned back end rejects or misruns a correct tree is not itself a
finding against the lowering (D-190). A difference of the runtime library
from JavaScript that a reviewer finds by probing beyond what the issue
lowers and tests is minor: it is recorded the same way, and calls for no
sweep of the library (D-195). Anywhere in the change (the lowering, D-204;
the diagnostics, D-842; the checker, the binder, the flow walk and the
layer, D-984), work or memory that grows faster than the source but ends
(a type, a name or a declaration written out at each use; a walk a new
analysis does unpriced) is minor: fixed if small, otherwise recorded in
`docs/issues.md` with its program under HRD-002. A hang, a stack
overflow, a panic, work no input bounds, or a cache or limit of the pin
dropped stays major. A missing test (a side of a guard, a case the row
names) is minor: it is added before the issue is done, and the fix
check confirms it (D-984). A `not-lowered` refusal (STC0025) whose
owner is missing or wrong is minor: it gets its owner before the issue is
done (D-259). Everything else is minor.

Rounds (the operator, D-1023, superseding D-259's and D-984's caps): each
perspective has **one full round and at most two fix checks**.

1. The full round, all perspectives in parallel. Every valid finding is fixed,
   or recorded where the severity rules above allow it.
2. The first fix check (`fix-check.md`), by the same reviewers: their own
   findings and the code of the fixes, no new sweep of the change. A new
   finding is fixed only if the change makes something worse than the review
   base; any other goes to `docs/issues.md` with its program, TypeScript's
   result and an owner row. The operator excepts these from "do not shrink
   acceptance".
3. The second fix check, only where the first led to a code change, on that
   change alone. What is still worse than the review base after it is taken
   back to the base's behavior, or refused (STC0025 with an owner row), and
   recorded; the affected tests and the generated programs already at hand
   check that, and no reviewer runs again.

- **Worse than the review base** means, of a program or a rule the change
  touches: a right result now wrong, refused, an error or a trap; a refusal or
  an error now a wrong result in silence or an unsound acceptance; a new panic,
  unsafe, leak, hang, stack overflow, internal failure or work no input bounds;
  a `pin` result changed outside a listed exclusion; a change outside the
  refactor boundary or an unlisted intervention; an unrecorded divergence,
  decision or exclusion.

Where a behavior reviewer runs beside the rust reviewer (FND,
PRF, INT, DIA), the rust review's scope is the code (the operator, D-346):
panic, unsafe, leak, stack overflow, unbounded work, an internal failure
(a tree the validator rejects, a program that publishes nothing), the
refactor boundary, ownership, clean code and the tests of the code's own
guards. Whether a lowering means what the program means (a wrong tree, a
wrong result, a form left out) is the behavior review's; a rust reviewer
that meets such a defect reports it as minor: it is fixed if small, or
recorded in `docs/issues.md` with its program and an owner row, and starts
no round. For a mechanical issue, where `rust.md` is the sole reviewer,
behavior preservation stays its own and a changed result stays major. There is no mutation testing, by the
implementer or a reviewer (the operator, D-307, superseding D-286): tests
are positive and negative tests of behavior, and reviewers find missing
tests and defects by reading the code and by writing adversarial programs
that probe its edges. Where the fixes keep breaking one design, that
design is a row of its own: record it and finish this one. A disputed finding goes back to its reviewer with
evidence and closes only when withdrawn or fixed.

The work item records rounds, counts and one line per major finding. No
attestation files.

## Gates

```text
scripts/check.sh                 # plan, selftest, refs, interventions, contract, fmt, codegen, clippy, tests, baselines, typed, soak, ratchet, crashes, fuzz, parity, upstream
scripts/check.sh --conformance   # plus the corpus floor (pin mode; submilli mode from PRF-000)
```

Do not weaken lints, delete tests, add skips, add exclusions or accept new
output as a baseline to make a gate green. An exclusion is legitimate only
for a feature the issue deletes, with evidence per configuration. Expected
`submilli` output comes from the pin plus a `docs/divergences.md` row, never
from current output.

## Scope discipline

- One issue `In progress` or `Review` at a time in a tree: each lane has its
  own (D-1022). `Blocked` issues are parked.
- New ids (decisions, issues, O-rows, contract rows, codes, plan rows) come
  from the ranges the lane script reserved for the row; gaps are fine.
- No new feature work in a DEL, ARC, SAF or CLN issue; no refactoring sweep in
  a PRF, INT or DIA issue beyond what it needs.
- Defects outside the issue go to `docs/issues.md` with a repro and the pin's
  result.
- Never open an issue, comment or pull request on microsoft/TypeScript or
  microsoft/typescript-go (the operator, 2026-11-15). A defect of TypeScript
  itself is recorded in this repository only: its `docs/divergences.md` row and
  `docs/issues.md`.
- Preserve unrelated user changes; never rewrite published history; never
  push (the lane script and a release alone push, D-1022, D-997); no branches or
  worktrees but the lane's own.

## Definition of done

Change map complete with evidence, the floor holding except recorded
exclusions, the ratchet not raised, every decision, divergence and exclusion
recorded, every contract divergence approved by the operator and marked
`Implemented`, tests for new behavior, gates green, the review with no open finding,
the work item complete, dependents promoted, and the issue committed.
