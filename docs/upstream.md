# Upstream

## Pin

The checker reproduces the Go code of
[`microsoft/TypeScript`](https://github.com/microsoft/TypeScript) under `tsc/` (TypeScript
7.1.0-beta):

- Commit: [`3e9236361fa97a9e6c685f4833ac457ae2d8c50a`](https://github.com/microsoft/TypeScript/commit/3e9236361fa97a9e6c685f4833ac457ae2d8c50a)
  (2026-10-19), the `gitHead` of the npm build `typescript@7.1.0-beta`.
- Reference checkout: `~/git/refs/typescript`, made and kept at the pin by
  `scripts/fetch-references.sh`. It is read-only data: `tsc/internal` is the Go source that settles
  semantic questions, and `tsc/testdata` holds the corpus and the expected baselines that the
  ported compiler runner compares against (`TS_GO_REPO`, default `~/git/refs/typescript/tsc`).
  Nothing in this repository builds or runs it.

## Fork point

This repository forks [`pingdotgg/ts-rust`](https://github.com/pingdotgg/ts-rust) at `main`
[`620020295c64ff80debd9c58f37c68857f155aad`](https://github.com/pingdotgg/ts-rust/commit/620020295c64ff80debd9c58f37c68857f155aad)
(2026-10-27), already ported to the pin above. At the fork point the compiler runner passed all
13,728 configurations of the corpus in every baseline kind (`docs/plan.md`, "Starting point").
The `origin` remote is that project; this fork never pushes to it.

The upstream project's history, pin tooling (`UPSTREAM.json`, `scripts/upstream`), earlier pins
(`fed0bf24149f`, `673a5f17d713`, and `microsoft/typescript-go` before 2026-09-29) and process
documents are in Git history at the fork point; FND-001 deleted them from the tree.

## Moving to a later pin

There is no pin tooling yet. A move is its own plan issue: update the pin in
`scripts/fetch-references.sh`, `scripts/check.sh` and this file, port the Go changes between the
two commits function by function (the `// Go: file.go:LINE` markers locate them; CLN-001 later
replaces them with line-free references), run the checks below, and keep the floor of
`scripts/check.sh --conformance`.

## Pin bump checks

Some port-only shortcuts are exact only while some Go code stays as it is. At each pin bump, check
each one against Go at the new pin (`git diff <old>..<new> -- tsc/internal` in the reference
checkout lists the Go changes), and fix or drop the shortcut
when the condition no longer holds. DEL-005 deletes the hand-proved memos below (identmatch1,
the distribution memo, `member_mask`, `UnionCalls`); each entry leaves this list with its code.

- `crates/ts_goport/src/flags.rs` holds Go's integer flag and enum consts, kept in step by hand.
  Compare it with `internal/{ast,binder,checker,core}` at the new pin.
- Identity matching in inference (identmatch1) keeps each member's normalized type between the
  pairs of one `inferFromMatchingTypes` call, so it holds second copies of Go code (Go lines at
  `3e9236361fa9`): `infer_from_identical_types` (`checker/inference_p1.rs`) copies the loop of
  `inferFromMatchingTypes` (inference.go:381, port `infer_from_matching_types`);
  `is_type_identical_in_matching` (`checker/inference_p2.rs`) copies `isTypeRelatedTo`
  (relater.go:169, port `is_type_related_to_kind` in `checker/relater_p1.rs`);
  `is_normalized_type_identical_in_matching` copies the start of `isRelatedToEx`
  (relater.go:2634-2665, port `is_related_to_ex` in `checker/relater_p3.rs`); and
  `check_normalized_type_identical_to` copies `checkTypeRelatedToEx` (relater.go:358, port
  `check_type_related_to_ex`) and the end of isRelatedToEx's identity branch (relater.go:2666).
  Check: a Go change in any of these functions goes into both copies. A kept type is exact only
  while a repeat of `getNormalizedType` (checker.go:28470) gives the first result. The guard
  covers two things. First, a repeat that makes something moves one of the counts that
  `normalize_for_matching` compares (instantiations, types, symbols, signatures, diagnostics), or
  emits only a tracer event (no type is kept with `--generateTrace`). Second, the path reads
  lazily set state that it does not compute in one place: `IsEmptyAnonymousObjectType`
  (checker.go:27077; for example in getIntersectionType and shouldNormalizeIntersection) reads
  `MembersResolved` and does not resolve. So its answer for an anonymous type goes
  from false to true when the type's members are first resolved and are empty, also between two
  pairs. `Checker::empty_anonymous_resolves` counts these resolves
  (`resolve_structured_type_members_slow`, `checker/checker_p21.rs`): a normalization during which
  it moves is not kept, and a kept type is used only while the count is the one it was kept with.
  The other reads on the path read cached or computed-once values, and a repeat reads what the
  first normalization read (audit of identmatch1 round 3, an upstream
  working file that is not in this repository). At a bump, check
  `getNormalizedType` and the functions it calls (getReducedType, getIntersectionType,
  getUnionType, the simplifications) for a new step that makes or changes state that no count sees,
  and for a new read of lazily set state that does not compute it (another `MembersResolved` read,
  or a field that is set later). Add a count for it or drop the slots.
- `Checker::is_distribution_dependent` (`checker/relater_p5.rs`) keeps the answer of its first walk
  on the conditional root (chkperf3). That is exact only while the walk
  (`isTypeParameterPossiblyReferenced`, checker.go:22891 at `fed0bf24149f`) reads only state that
  its first read fixes: the AST; `resolvedSymbol` of TypeReference nodes, whose one writer is
  `getSymbolFromTypeReference` (checker.go:23606; TypeScript's JS `getTypeFromTypeReference` also
  writes it); the write-once `getResolvedSymbol` links (checker.go:14169); and the declarations of a
  resolved value symbol (check-time `mergeSymbol` clones a non-transient target before it appends,
  checker.go:14424-14449). A transient target is not cloned: `mergeSymbol` appends to its
  declarations in place (checker.go:14449). The merges of `initializeChecker` (checker.go:1309-1398:
  globals, pattern ambient modules, module augmentations) do that before any walk. At check time
  only `combineSymbolTables` (checker.go:16360) merges, when a late-bound member or export of a
  late-binding container has the name of an early one. The early symbol is transient only when an
  init merge made it, and it is a value that name resolution returns only in a corner (a function
  merged with a namespace across files, with a late-bound expando of the same name). That corner
  is not checked. Check: `grep -n 'resolvedSymbol = ' internal/checker/*.go`, the callers of
  `mergeSymbol` and `mergeSymbolTable`, and the walk itself. If a new writer of `resolvedSymbol` can reach a TypeReference node (or the first
  identifier of a `typeof` query), or the walk reads other state, drop the memo or clear it there.
- `Type::member_mask` (`checker/types.rs`, memberflags1): a new union or intersection stores the OR
  of its members' flags and of nested members' masks, and `maybe_type_of_kind`
  (`checker/checker_p30.rs`) tests that mask in place of Go's walk (`maybeTypeOfKind`,
  checker.go:28211 at `3e9236361fa9`). That is exact only while no type's flags and no member list
  change after the type can be a member. At `3e9236361fa9` Go writes `Type.flags` after
  `newType` at 3 places, each before the type can be a member: checker.go:24476 (an enum union gets
  `EnumLiteral`, port `checker_p26.rs`), 26351 (a 2-member boolean union gets `Boolean`,
  `checker_p28.rs`) and 28795 (the regular type of an object literal, `checker_p31.rs`). Only
  `newUnionType` and `newIntersectionType` (checker.go:25778, 25784) write the members of a union
  or intersection (the other `.types` writes are of tuple element lists and template literal
  types). Check: `grep -nE '\.flags (\|=|&\^=|=) ' internal/checker/*.go` for a new write
  to a `*Type`'s flags, and `grep -n '\.types = ' internal/checker/*.go` for a new write of
  members. If a new write can reach a type that is already a member, drop the mask.
- `UnionCalls` (`checker/checker_p28.rs`, unionmemo1): `get_union_type_ex` keeps the result of a
  call with no origin and no subtype reduction, and gives it to a later call with the same
  reduction, alias and types in the same order without Go's worker (`getUnionTypeWorker`,
  checker.go:26251 at `3e9236361fa9`). That is exact only while the data that the worker's sort and
  key read does not change once a type can be a member: the sort (`CompareTypes`, utilities.go:418)
  reads `Declarations()[0]` of a type's symbol, also through `compareSymbolsWorker`
  (utilities.go:366). One case is open: `mergeSymbol` (checker.go:14422) appends declarations in
  place when its target is transient (checker.go:14454), and at check time `combineSymbolTables`
  (checker.go:14372) merges. If such a merge gives a transient type symbol its first declaration
  between two equal calls, Go sorts again and can make another union, and the memo gives the old
  one. No case is known, and Go's own `unionTypes` cache (`getUnionKey`, checker.go:17940) rests on
  the same condition. Check: `grep -n 'SetDeclarations(' internal/checker/*.go` for a write that
  can reach the symbol of a type that already exists, the callers of `mergeSymbol`, and what
  `CompareTypes`, `compareSymbolsWorker` and the worker read. If such a write is found, or the
  worker gets a new effect (a counter, a cache write, a new type), drop the memo or move
  `UnionCalls::mark` at that step.
