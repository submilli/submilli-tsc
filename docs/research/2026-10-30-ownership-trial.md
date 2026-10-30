# Ownership trial (ARC-001)

Evidence for D-050: what it costs, in code and in time, to reach compilation
state through an explicit context instead of process state. Measured on the
review base `61d053dec` on this Mac (14 cores, shared with other sessions,
load 5 to 9). Everything here ran in scratch copies under `/tmp`; only the
flow prototype of `docs/work-items/ARC-001.md` entered the repository. The
tools are in `docs/research/ownership-trial/`, with `/tmp/arc001` paths as run.

## Questions

1. How many sites does an explicit context touch: an estimate, or an exact count?
2. Can it be applied mechanically without changing an algorithm?
3. What does it cost at run time on the node read path, the hottest in the
   compiler?
4. Is there a non-leaking form of the node data, and what does it cost?

## Counts

The context rows come from rustc (`E0061` in `--message-format=json`), so a
`.kind()` of another type is not counted. The interner row mixes rustc errors with
a text count, and the `Node<'a>` row is a syntax scan (`ty/`).

| Model | Probe | Result |
|---|---|---|
| Explicit `Ast` context | A parameter on the 165 methods of `impl Node`, then to a fixed point, then on `file_block` and to a fixed point again | 7,783 direct reads; in the end 1,680 parameters, 14 holder fields, 9,070 reads through a holder's field, 5,189 through a parameter or local; 96 sites where the probe fell back to a global value (traits, macros), and 13 `__cx: Default::default()` constructors that take it too; 48 wrapped callbacks; 14 local copies for a borrow; 13,677 lines added and 13,616 removed in 128 files; 83 lines in 10 test files and about 540 sites in `#[cfg(test)]` modules (258 of them in `ast/store.rs`) |
| Explicit `Program` context | A parameter on `prog()` and `try_prog()`, to a fixed point with no error left | 172 signatures, about 400 uses, 60 files when it runs first (AST predicates reach `Program` through `published_source_file`); 131 signatures, about 240 uses, 39 files with the file lookup in `Ast`, and 417 lines added and 401 removed. `docs/architecture.md` takes the second, so ARC-010 goes first |
| Interner | `Name` without `Deref`, `Borrow<str>`, `AsRef<str>`, `Display`, `Ord`, `From<&str>`, `PartialEq<str>` | 254 errors, a lower bound (a failed method hides later ones), plus 153 `.as_str()` and 75 `Name::from`, some of which are not `Name`: about 500 sites |
| `Node<'a>` reference handles | The closure of named types that hold a node (a syntax scan) | 438 of 1,309 types, 5,313 of 10,832 signatures, 498 of 1,007 impl headers |

The direct reads by holder: `Checker` 3,202, free functions 2,178, the node
factories 844, `Printer` 749, `Binder` 210, `Parser` 148, the rest under 120
each.

## Method

`add_param.py` adds the parameter, `cxmod2.py` runs the loop, `cg/` is a `syn`
scanner that gives the innermost function of a line, `fix3.py` makes the local
copies, `erase.py` is the erase check, `sites.py` and `closure.py` give the counts
by holder, and `ty/` gives the type closure.

1. For each `E0061`, insert the context right after the call's `(`.
2. For each unresolved context at a line: the innermost function has it, or it
   is a method of a holder (use the field), or it is a trait method (fall back
   and list it), or it gets the parameter. Parameters first spread through free
   functions; a holder stops the spread.
3. Repeat. The loop reached a fixed point in about a dozen rounds of 5 to 7 s
   each, after a first check of 13 s.

The first version applied rustc's "provide the argument" suggestion and passed
the build. The erase check then found 1,157 changed tokens: rustc reorders
arguments of the same type (`update_node(updated, node, hooks)` became
`update_node(node, updated, hooks)`, two `bool`s of `is_callee_worker` swapped).
That would have compiled and changed behavior, so `cxmod2.py` never uses it.

`erase.py` deletes the context and every helper form of it from the result and
compares with the base, ignoring whitespace. On the final trial 171 diff lines
remain. Each was read: struct field and constructor lines, the wrapped callbacks,
`ProbeTable` in `ast/store.rs`, and no moved or changed argument.

A fixed point means no error left. The first `Program` count stopped with 20
errors: a closure argument gives `E0282`, which hides the `E0061` behind it, so
everything above `with_tables` was not counted. The review found it, and
`cxmod2.py` now exits with an error when edits run out and errors remain.

What the codemod left to a person: 14 sites where a closure held `self.__cx`
across a `&mut self` call (a `let` copy), the 9 `fn(Node) -> ..` parameters, the `name_arms!` family of macros, whose callables differ. `Iterator`
for `NodeSlice` and `IntoIterator` have no parameter: the trial reads the global
value there, and the design gives `NodeSlice` the reference.

The trial's context is `'static` and has a `Default`, so it does not test these,
which ARC-010 and ARC-002 list as edits:

- `derive(Default)` on 5 holders (`ast::NodeFactory`, `Binder`, `PseudoChecker`,
  `EmitContext`, `NameGenerator`), the 13 constructors above and the thread-local
  `COMMENT_RANGE_FACTORY`: a holder of a real reference has no default.
- 12 stored closures capture the context (`evaluator.rs`, `checker/node_copy.rs`
  (2), `printer/change_tracker_writer.rs` (6), `printer/printer_p1.rs`,
  `ast/clone.rs` (2)); `Rc<dyn Fn>` is `'static` by default, so their `dyn` types
  need `+ 'a`.

## Whole-tree trial

The library with the context threaded through it, including `file_block`, built
in release with a harness cut down to the corpus. The context is not a zero-sized
token: `ProbeCx` holds a `&'static ProbeTable`, which holds the `(pointer, length)`
of the block table, made at run time behind a `OnceLock`, so nothing folds away.
A read loads the context, then the two words, then the bounds check, as
`ast.files` will. The 96 fallback sites load the global value instead of taking a
parameter, which is no cheaper.

Corpus, 8 jobs, alternating (seconds; `time -p` over the runner, children
included):

| Round | Base real/user/sys | Trial real/user/sys | Owned real/user/sys |
|---|---|---|---|
| 1 | 84.79 / 329.65 / 64.46 | 85.11 / 331.61 / 63.00 | 95.66 / 375.61 / 71.07 |
| 2 | 80.38 / 325.24 / 59.26 | 81.25 / 328.50 / 58.94 | 95.65 / 373.41 / 65.90 |
| 3 | 79.84 / 324.48 / 59.18 | 83.54 / 335.20 / 65.41 | 87.72 / 396.30 / 85.22 |

Median user CPU: base 325.2 s, trial 331.6 s (+2.0%), owned 375.6 s (+15.5%).
Per round the trial is +0.6%, +1.0%, +3.3%.

The trial's `results.tsv` equals the base's: 108,824 lines, status, kind, key and
message. The floor run of the owned build is `floor: 135954 passes; 68077
regressions, 68077 of them excluded, 0 not`, and its `results.tsv` equals the
base's too.

Three projects with `submilli-tsc check`, five rounds, median of `time -l`
instructions retired; the output is byte-identical in every run:

| Project | Files | Base | Trial | Owned |
|---|---:|---:|---:|---:|
| `~/git/submilli/agent-server/src` | 90 | 7.658 G | 7.798 G (+1.82%) | 7.908 G (+3.27%) |
| `~/git/submilli/console/src` | 39 | 4.231 G | 4.280 G (+1.17%) | 4.357 G (+2.99%) |
| pin `testdata/fixtures/compiler` | 79 | 10.333 G | 10.563 G (+2.22%) | 10.663 G (+3.19%) |

Peak resident memory: trial within 0.3% of the base; owned +5% to +12%.

## The owned node path

The store already has a node data tier with no leak: `OwnedAst` (boxed node data
owned by the store), made for the language server's freeable file versions and
read through scoped reads. The probe turned it on for every parse (two lines in
`ast/file_version.rs`). It passes the whole floor. Its cost includes the machinery
ARC-003 deletes (pins, hot slots, a version per file), and it has a cost that
ARC-003 must trace: +3% on a project against +15.5% on the corpus. Parsing and
binding the library does not explain it: the review measured +4.3% instructions on
a one-file program and +22% user CPU on the `controlFlow` slice (3 pairs, 4 jobs,
load 14). The harness uses the multi-program path and the CLI does not, which is
an untested candidate. So this figure is a measurement, not a bound.

## The checker arena

`CHECKER_ARENA` cannot move into `Checker`: `SharedList` and `ArenaBox` in
`Checker.types` keep references into it. The `Rc` and `Box` arm that a
multi-program process uses already exists. `use_checker_arena() = false` on the
base, three projects, five rounds: +1.38%, +1.94%, +0.66% instructions, byte-identical
output, and resident memory within 1%.

## Conclusions

1. Exact: 1,680 signatures and about 14,300 reads. That fits one mechanical
   change.
2. Yes, with position-based insertion and the erase check.
3. About +1% to +2%, in both corpus CPU and instructions, with every result equal.
4. Yes: `OwnedAst`, measured at +15.5% corpus CPU and +3.3% project instructions,
   with the cause of the gap open. `AGENTS.md` puts speed last, so that does not
   decide against it; ARC-003 traces it.
