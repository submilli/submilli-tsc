# Clean Rust compiler code

This document is the review standard for readability, structure, naming, control
flow, and organization. Correctness and conformance are reviewed separately, but
clean structure should make semantic correctness inspectable.

Adopted from submilli-tsc2. All guidance here operates within `AGENTS.md` and
`docs/refactor-rules.md`: the checker's algorithms are the pin's and stay the
pin's. Changes are limited to the permitted kinds (deletion, fallibility,
ownership and execution safety, idiomatic representation, product boundary,
profile). Naming, helper extraction, control-flow cleanup and performance work
must preserve source responsibilities, semantic call order, state contracts,
caches and recovery. A cleaner implementation, matching output or a recorded
decision does not authorize a replacement design. The code this repository
inherits does not meet this standard yet; the ARC and SAF phases move it
there, and code you add meets it from the start.

## Design values

- Make ownership and phase boundaries obvious.
- Represent semantic distinctions with types, not comments or boolean clusters.
- Keep mutation local and make completed phase results immutable.
- Prefer a small explicit abstraction over shared incidental state.
- Improve measured hot paths only within the permitted adaptations, preserving
  the source design, algorithm and invariants.
- Treat diagnostics and recovery as designed outputs, not exceptional cleanup.

## SOLID in Rust

Use SOLID as design pressure, not a demand for object-oriented patterns.

- **Single responsibility:** a module owns one semantic concept; a function either
  orchestrates or computes, rather than parsing, resolving, checking, formatting,
  and mutating output at once.
- **Open/closed:** exhaustive enums and centralized constructors make new language
  cases visible. Do not hide missing cases behind default matches. Use traits when
  genuinely independent implementations are expected.
- **Liskov substitution:** trait implementations obey documented error,
  determinism, and ownership contracts. A VFS host and real host must produce the
  same semantic paths under the same case rules.
- **Interface segregation:** keep host and query traits narrow. A relation engine
  should not receive an entire compiler facade merely to look up object members.
- **Dependency inversion:** filesystem, parser, rendering, and oracle dependencies
  stop at adapters. Core semantic modules depend on compiler-owned data contracts.

Avoid trait-object architecture for its own sake. Plain functions, enums, and
generic parameters are usually clearer when there is only one implementation.

## Modules and APIs

- Give each module a short statement of what it owns and what it deliberately does
  not own.
- Keep public APIs minimal; default to `pub(crate)` until a stable cross-crate need
  exists.
- Put construction invariants behind constructors. Raw arena insertion is private.
- Use newtypes for IDs, ranges, diagnostic codes, flags with domain meaning, and
  other values that must not be mixed.
- Prefer typed contexts containing cohesive inputs over functions with long
  parameter lists or a global `Checker` passed everywhere.
- Break dependency cycles by moving the shared contract to its true owner, not by
  callbacks or interior-mutability escape hatches.

## Functions and control flow

- Functions should fit one level of reasoning. Extract a named semantic operation
  when a reader must track unrelated invariants at once.
- Prefer early returns for diagnostics and poison propagation when they reduce
  nesting.
- Use exhaustive `match` for syntax/type categories. A wildcard is acceptable only
  when the ignored remainder is semantically identical and future variants are
  safe.
- Keep hot recursive algorithms visually small: setup/cache handling, semantic
  cases, and result recording should be distinct.
- Make recursion and complexity limits explicit and test them.
- Do not encode state machines as interacting booleans. Use enums whose variants
  carry valid state.

No numeric line limit replaces judgment. A long table-like match can be clean; a
short function mixing phase ownership is not.

## Naming

- Name by semantic role: `source`, `target`, `candidate`, `constraint`, `declared`,
  `narrowed`, `resolved`, not `a`, `b`, `data`, or `thing`.
- IDs end in `_id`; arena-owned values and borrowed nodes should not share
  misleading names.
- Reserve `check_*` for operations that may diagnose, `is_*` for predicates,
  `resolve_*` for identity lookup, `get_*` for cheap retrieval, and `compute_*` for
  cached/expensive derivation.
- Avoid TypeScript implementation abbreviations unless they are standard language
  terminology and documented locally.

## Data and ownership

- Prefer immutable arenas and side tables keyed by IDs.
- Do not store references into parser arenas in semantic or public data.
- Clone IDs and small interned handles freely; justify cloning source strings,
  vectors of types, or syntax subtrees in hot code.
- Interior mutability belongs inside a cache with a clear key, lifetime, and
  invalidation boundary. It is not a way to avoid modeling phases.
- Hash maps are internal lookup tools. Sort at observable boundaries and use
  deterministic hashers/ordered maps where iteration itself is semantic.

## Errors and diagnostics

- Every compiler runtime path is critical path, including recovery and invoked
  dependencies in debug and release builds. Follow the no-panic contract in
  `AGENTS.md`; conformance and repository tooling remain verification
  infrastructure with their own quality gates.
- Return typed errors for API misuse, resource failures, and broken internal
  invariants. Validate before publishing output; do not turn incomplete work into
  success. Internal invariant assertions are not a runtime recovery mechanism.
- Use `Result` where failure is possible. Total operations may retain their
  ordinary return types when their bounds and termination are established; adding
  `Result` alone does not make a function panic-free.
- Test assertions and compile-time assertions are permitted. Keep any lint
  exception for a compile-time assertion on its constant item or inline const
  block, never on its surrounding module or a runtime function. The production gate (from SAF-001) is described in `lints/README.md`; implicit operations still require audit.
- Emit a root diagnostic once, attach related locations, and propagate a poison or
  `Error` type to suppress cascades.
- Do not build English strings inside type-relation hot paths. Return structured
  mismatch information.
- Construct structured help from facts already owned by the diagnosing phase.
  Rendering must not invoke name lookup, type relations, inference, or member
  resolution again.
- Make each error independently actionable: name the likely fix and include the
  receiver definition, candidate signatures, mismatch path, visible-name list, or
  other facts needed to apply it. Put source-anchored facts in related labels and
  unanchored advice in typed help payloads.
- The human renderer always includes `path:line:column`, a display-column-correct
  caret/underline, and one source line above and below when present. Do not emit a
  source error that is only a location and prose.
- Tests should assert code, spans, arguments, relations, and structured help before
  exact rendered prose and JSON snapshots.

## Comments and documentation

- Explain why a semantic rule, soundness divergence, cache state, or ordering
  invariant exists.
- Do not narrate syntax already clear from the code.
- Public items document invariants and ownership, not just field names.
- Link a conformance case or design decision for non-obvious TypeScript behavior.
- Update architecture/profile documentation in the same change that alters it.

## Tests and reviewability

- A behavior change includes a test that fails without the production change.
- Prefer small semantic inputs with one reason to fail.
- Test valid, invalid, recovery, recursive/cyclic, and deterministic cases where
  relevant.
- Keep baseline projections intentional and readable; never commit wholesale debug
  dumps.
- Organize commits/diffs so a reviewer can trace source syntax through facts,
  diagnostics, and typed AST.

## Performance

- Measure performance changes and identify their source counterpart and permitted
  adaptation category before implementing them.
- Preserve source algorithms, fast paths and caches. Bound excessive source work
  with explicit, fallible budgets; do not substitute a faster algorithm.
- Test source fast paths and their general paths. Equivalent output alone does
  not justify adding a different fast path.
- Document cache keys, cycle behavior, and memory ownership.
- Unsafe code is forbidden throughout the workspace. No design decision or
  performance justification permits an exception.

## Common rejection findings

- A god `Checker` or multi-thousand-line feature module.
- Parser-library nodes leaking past the adapter.
- A trait with one implementation and no boundary benefit.
- Boolean parameters that select different semantic operations.
- Raw `u32` IDs or hand-built union/intersection vectors.
- Silent fallbacks to `unknown`, implicit `any`, or success after an unsupported
  case.
- Diagnostic text used as control flow.
- Tests added only after output was accepted as a new golden.
- Broad clippy allowances, dead-code allowances, or wildcard matches masking
  unfinished behavior.
