# Diagnostics for LLM authors

Most Submilli programs are written by language models in a loop: write, check,
read the errors, edit. A diagnostic is good when one read of it leads to one
correct edit. This document is the specification for DIA-001 to DIA-005 and
for every diagnostic a PRF or INT issue adds.

## Principles

1. **Locate exactly.** Path, 1-based line and column, the source line with a
   caret under the span, and the span's end. Never a bare line number.
2. **Keep TypeScript's words.** A ported check keeps the pin's code and
   message text byte for byte (D-013). LLMs know TypeScript's messages, and
   `pin` baselines compare on them. Everything Submilli adds is a separate
   field.
3. **Show the facts the fix needs.** What exists instead of what was asked
   for (members, names, exports, packages, overloads), what was expected
   (the signature, the declared type, the field-level difference), and where
   the expectation comes from (a related location).
4. **Offer the edit.** Where the fix is mechanical, a `Rewrite` with the span
   and the replacement text. Where it is not, one sentence naming the choice.
5. **One root error.** The error type poisons; a rejected construct produces
   one diagnostic, not a cascade into "missing `main`".
6. **Never truncate types.** `submilli` mode prints types in full
   (`noErrorTruncation`), bounded only by the render budget.
7. **Facts, not re-queries.** Hints are captured at the site that reports the
   diagnostic, from facts the checker already holds. The renderer never calls
   the checker.
8. **Carry the runtime's essence (D-089).** The runtime's own messages and
   help lines are written for LLMs. Where one has a counterpart here, the
   facts it names (the field, the receiver type, the index and length, why a
   value may be `undefined`) and the repair it proposes (`.at(i)`, a checked
   `as T`, `| undefined`, `Object.entries`) must reach the reader: in the
   TypeScript message, or else in a hint. The wording is ours; the content
   is not optional. The parity table `docs/diagnostics-parity.tsv` lists each
   runtime diagnostic (message pattern, the upstream file that reports it),
   our code, and the hint that carries each of its facts and repairs.

## Model

```text
Diagnostic {
  code:      Code,            // TS2339 or STC0015
  severity:  Error | Warning,
  span:      Span { file, start, end },     // byte offsets
  message:   String,          // the pin's text for TS codes
  chain:     Vec<String>,     // the pin's message chain, flattened in order
  related:   Vec<Related { span, message }>,
  help:      Vec<Help>,
  rule:      Option<RowId>,   // docs/divergences.md row for STC codes
}

Help =
  | DidYouMean   { name }                       // best near miss
  | Candidates   { kind: Members | Names | Exports | Packages | Overloads,
                   items: Vec<String>, total: usize }   // ranked, capped
  | Signature    { text, doc: Option<String> }  // the callee as declared
  | Declaration  { text, span: Option<Span> }   // the receiver's type, lifted
  | FieldDiff    { missing, extra, mismatched: Vec<(name, expected, actual)> }
  | Rewrite      { span, replacement, label }   // a mechanical edit
  | Note         { text }                       // one sentence, a choice or a runtime fact
```

Positions: the pin's `.errors.txt` uses 0-based lines and UTF-16 columns
internally and prints them 1-based; the text renderer prints 1-based line and
column in UTF-16 code units (what editors and LSP use); JSON carries byte
offsets plus both line and column. Line breaks follow ECMAScript (LF, CR,
CRLF, U+2028, U+2029).

## Renderers

- **Pin format** (`.errors.txt`): unchanged, for the floor. Help never
  appears in it.
- **Text** (CLI default, and what the runtime shows): rustc style, as the
  runtime's renderer already does it.

  ```text
  error[TS2339]: Property 'add' does not exist on type 'Map<string, number>'.
   --> probe.ts:11:3
     |
  10 | const m = new Map<string, number>();
  11 | m.add("x", 1);
     |   ^^^
     |
     = help: did you mean `set`?
     = help: methods of `Map<string, number>`: clear, delete, entries, forEach,
             get, has, keys, set, values (9)
  ```

- **JSON** (`--json`, and the API): versioned (`"schema": 1`), every field of
  the model, so a tool can apply `Rewrite`s without parsing prose.
- **Contract projection** onto upstream's `Diagnostic { severity, span,
  message, help, notes }`, with no field added (CD-002, approved):
  `message` is the message text; the chain lines, then each `Help` rendered
  as one string, become `help` entries in order; each `Related` becomes a
  note with its span. Until DIA-001 the API (INT-001) projects the pin's
  diagnostics as they are (D-096): an error category is `Error` and every
  other one `Warning`, spans are byte offsets of the caller's file
  (`Span::at(FileId::COMPILER)` for a diagnostic of no caller's file), the
  chain in pre-order is `help`, and there is no `Help` yet. The code, the rule id and machine-applicable edits stay in this
  compiler's own text and JSON output; carrying them in upstream's struct
  would be a further contract divergence to propose. (Upstream's server
  JSON drops `help`; INT-009 puts that on the adoption list.)

## Hint catalog

| Family | Codes | Hints |
|---|---|---|
| Unknown member | TS2339, TS2551 | `DidYouMean`; `Candidates { Members }` grouped methods then properties, ranked by similarity, capped at 20 with the total; `Declaration` of the receiver type with doc summaries |
| Unknown name | TS2304, TS2552 | `DidYouMean`; `Candidates { Names }` from the scope chain and the prelude; for a known global the runtime lacks (`Date`), `Note` with the replacement (`Temporal`) |
| Unknown export or package | TS2305, TS2724, TS2307 | `Candidates { Exports }` of the module; for a package, `Candidates { Packages }` loaded for this compilation |
| Call arity and arguments | TS2554, TS2555, TS2345, TS2769 | `Signature` of the callee (every overload for TS2769) with parameter names and doc summary; the failing argument as the primary span; for a missing argument, `Rewrite` inserting a placeholder named after the parameter |
| Assignability | TS2322, TS2741, TS2739, TS2353 | `FieldDiff` (missing, extra, mismatched with expected and actual); `Related` to the declaration of the expected type; for an excess field, `DidYouMean` and the valid fields |
| Possibly null or undefined | TS2532, TS18047, TS18048, TS2531 | the expression named; `Rewrite`s for `x!` (runtime-checked), `x ?? fallback` and a guard `if (x !== undefined) { … }`, each labeled with its runtime effect |
| Implicit or explicit `any` | TS7006, TS7005, STC | `Rewrite` adding the inferred annotation when inference has one |
| Profile rejections | STC | `rule` set; `Note` stating what Submilli does instead; `Rewrite` where mechanical (`var` → `let`, `x == null` → `x === null \|\| x === undefined`, `let n: number;` → `let n: number = 0;`); link to the `docs/divergences.md` row |
| Cargo features off | STC0006, STC0015, ... | the feature's name and that this build has it off, then the rewrite without the feature |
| Limits | STC0002 | which budget, its value, the span where it ran out, and what to simplify |
| Internal | STC0001 | "internal compiler error", the stage, and "report this with the source program" (the runtime's wording) |

## STC catalog

Codes STC0001 to STC0024 keep submilli-tsc2's numbering and texts
(`~/git/submilli-tsc2/crates/core/src/messages/stc.rs`), adapted where this
plan's decisions changed the rule. STC0023 (submilli-tsc2's "check not
implemented" deferral boundary) is retired: a complete port has no unported
branches. New codes start at STC0025 and are added here by the issue that
introduces them, with the `docs/divergences.md` row.

| Code | Name | Row or use |
|---|---|---|
| STC0001 | internal compiler failure | the program boundary |
| STC0002 | compiler limit | §14 limits |
| STC0003 | surrogate pair split by a line continuation | scanner |
| STC0004 | JSX | `jsx` |
| STC0005 | decorators | `decorators` |
| STC0006 | namespaces | feature `namespaces` |
| STC0007 | `var` | `var` |
| STC0008 | `delete` | `delete` |
| STC0009 | `import =` | `import-equals` |
| STC0010 | `export =` | `export-equals` |
| STC0011 | `require` | `require` |
| STC0012 | `with` | `with` |
| STC0013 | runtime evaluation | `runtime-evaluation` |
| STC0014 | dynamic import | `dynamic-import` |
| STC0015 | async and await | feature `async` |
| STC0016 | generators | feature `generators` |
| STC0017 | `using` | `using` |
| STC0018 | overloads | feature `overloads` |
| STC0019 | symbols | feature `symbols` |
| STC0020 | retired (template index signatures are allowed since D-082) | — |
| STC0021 | JSDoc types | `jsdoc-types` |
| STC0022 | suppression directive (warning here, D11) | `suppression-directives` |
| STC0023 | retired | — |
| STC0024 | intrinsic used as a value | `product-intrinsics` |
| STC0025 | construct not lowered yet: "this compiler cannot lower <construct> to the runtime's typed AST yet", where `<construct>` is "a `<SyntaxKind>`", "the type `<T>`" (the checker's text of a type the lowering cannot express), "the operator `<op>`" (one the lowering lacks), "the operator `<op>` on `<T>`" or "… on `<T>` and `<U>`" (operands of types it does not take, the checker's text), "an optional call", "a call of a callee that is not a name", "the narrowing of `<x>`" (at the reference, with a note "the type checker narrows `<x>` to `<T>` here; it is declared `<D>`"), "the reference to `<x>`" (a name the lowering binds nothing for), "a documentation comment" or "a type nested more than 100 levels deep, which the type checker does not relate" (D-165), with "an" for a kind that starts with a vowel; a type is located at its annotation when it has one, an inferred return type at the function's name, a function's own type outside the subset (an expando, a parameter that is not required, a predicate, or one level deeper than 100 through a part of 100 levels) at its name, once; none at a read of a name a refused declaration declares (D-159), one per construct, at the outermost one, only when the check reports no error (D-095, D-157) | `not-lowered` (temporary, INT-004 to INT-007) |
| STC0026 | retired (module names the program could not hold apart, D-097; every name is checked since INT-003, D-135) | — |
| STC0027 | a name only the type checker may use: "`<name>` is not available in Submilli", with help "the runtime has no such global; the type checker declares it for its own use only", at the reference, after the check; the names: `Function`, `CallableFunction`, `NewableFunction`, `IArguments`, `Symbol`, `SymbolConstructor`, `globalThis`, `FlatArray`, `FlatDepth`, `TemplateStringsArray`, `ImportMeta` and every name the renderer makes (prefix `__submilli_`: placeholders, hidden types, module namespaces, encoded names), where they resolve to a symbol declared in the internal file or the checker's `globalThis`, or (a name the renderer makes) to one any library file declares under that name and that is no caller's member, through a shorthand property, an export specifier or a string element access too (D-106, D-108); the command line prints it after the pin's diagnostics, by file name and position, as `file(line,col): error STC0027: <message>` with a `help:` line, or a JSON object with a `help` list (D-129) | `absent-globals` |
| STC0028 | import from a type-only package: "package `<x>` is not a dependency of `<p>`", with upstream's help "`<x>` is in this package's dependency closure — a dependency depends on it — so its types resolve, but importing from it needs `<x>` in this package's own `dependencies`", at each module specifier that is not relative (import and export declarations, import types and `import()` calls) and names a type-only transitive package exactly, after the check, beside the pin's diagnostics (D-136) | `type-only-transitive` |
| STC0029 | circular import between a package's modules: "circular import: <a> -> <b> -> <a>", with upstream's help "break the cycle by inlining one import or extracting shared declarations into a third module", once per package (the first cycle upstream's `topo_order` finds), at the specifier that closes it, after the check, beside the pin's diagnostics; none when a relative import names no module (D-137) | `import-cycles` |
| STC0030 | a namespace import read as a value (`import * as L`, or `import L from`, of a package or a package's module): "namespace `L` cannot be used as a value" at `L`, with help "access a member via `<name>.<export>(…)`, or use a named import: `import { <export> } from \"<pkg>\";`"; "namespace member `L.x` is only valid in call position" at `L.x`, with help "to bind it as a value, use `import { x } from \"<pkg>\";`"; "static members are not accessible through a namespace import" at `k` of `L.C.k(…)` for a class `C`, with help "import the class directly: `import { C } from \"<specifier>\"; C.k(…)`" (upstream's messages and helps, its placeholders included; the last names the import's specifier, `<pkg>` for a namespace imported by name, D-147); a member is `L.x`, `L["x"]` or ``L[`x`]``, and `L.x?.()` is the namespace error, after the check, beside the pin's diagnostics; the command line prints it as it prints STC0027 | `namespace-import-members` |
| STC0031 | an export list in a script: "`export { … }` re-exports are only valid in multi-file packages", with upstream's help "this package has a single module; mark the declaration itself (`export function`, `export const`, …) instead", at the statement, after the check; `export * from` too (not `export {};`, I-060; not the command line's, whose files are modules, D-149) | `script-export` |
| STC0032 | `declare` in a script: "`declare` is not allowed in a script", with help "`declare` describes what something else provides, and nothing provides a script's: give the declaration its value without `declare`, or remove an ambient block (`declare global`, `declare module`)", at each `declare` keyword, after the check (a package compile and the command line accept it, D-149) | `ambient-declarations` |
| STC0033 | a package module's export list naming a name a forgiven prelude import binds: "module `<m>` does not export `<x>`" (upstream's message, `export_symbol_from`), with help "`<x>` is built in: every module sees it without an import, which binds nothing to export; remove it from the export list", at the list's name, after the check (the help is this compiler's, where upstream lists the module's exports, D-146); the command line names a file's module by its path below its root (D-139) and prints it as it prints STC0027 (D-146) | `prelude-import-noop` |
| STC0034 | a namespace or default import of a module named as a prelude namespace: "the namespace import `<N>` hides the built-in `<N>`"; a named import of a class, enum or module under such a name, a callable import named as an intrinsic call (`assert`), a value import named as a prelude class (`Error`), a type import named `ReadonlyArray`, or a class import named `undefined`: "the import `<N>` hides the built-in `<N>`" ("the namespace import" for a namespace or default import); with help "`<N>` is built in and every module sees it; bind the import to another name", at the import's local name, after the check, in the API and the command line (upstream reads the name as the prelude's, D-151) | `namespace-import-members` |
| STC0035 | an import named as a value or type the prelude puts in scope (upstream's `top_symbols` and types from `populate_prelude`): "duplicate declaration of `<x>` (import collides with an existing binding)", "duplicate declaration of type `<x>` (import collides with an existing type)" or "duplicate declaration of `<x>` (namespace import collides with an existing binding)" (upstream's messages), with help "`<x>` is built in and every module sees it; bind the import to another name", at the import's local name (no collision with upstream's utility types, which module scope shadows), after the check, in the API and the command line (D-152) | `namespace-import-members` |

## Today's output, and the target

The pinned checker on a typical model-written mistake list (probe of
2026-10-28, `--pretty false`; since DEL-004 `submilli-tsc check probe.ts`
prints the same lines, and since INT-011 it does so in `submilli` mode with
the runtime's declarations, as the API reports them, `tests/submilli_tsc.rs`):

```ts
interface User { id: number; name: string; email?: string }
const users: User[] = [{ id: 1, name: "a" }];
users.pussh({ id: 2, name: "b" });                   // TS2551 ... Did you mean 'push'?
const n = users.lenght;                              // TS2551 ... Did you mean 'length'?
const u: User = { id: 3, nme: "c" };                 // TS2561 ... Did you mean to write 'name'?
function greet(user: User, loud: boolean): string { return user.name; }
greet(users[0]);                                     // TS2554 Expected 2 arguments, but got 1.
let total: number;                                   // accepted
const s = "abc".toUppercase();                       // TS2551 ... Did you mean 'toUpperCase'?
const m = new Map<string, number>();
m.add("x", 1);                                       // TS2339 ... (no candidates)
const r: string = users.find(x => x.id === 1).name;  // TS2532 Object is possibly 'undefined'.
const x = [1, , 3];                                  // accepted
async function f() { await 1; }                      // accepted
```

Targets, by issue:

- `m.add`: did you mean `set`, plus the method list of `Map` (DIA-002).
- `greet(users[0])`: the signature `greet(user: User, loud: boolean): string`
  and a `Rewrite` inserting `, loud` (DIA-003).
- `users.find(...).name`: names `users.find(x => x.id === 1)` and offers the
  three rewrites (DIA-003).
- `let total: number;`: rejected, `Rewrite` to `let total: number = 0;` or to
  `number | undefined` (PRF-002, DIA-004).
- `[1, , 3]`: rejected, "write `undefined` explicitly" (PRF-001).
- `async function`: STC0015, Cargo feature `async` off (PRF-001).

Every line also gets the excerpt and caret of the text renderer (DIA-001).

## Testing

- Tests assert the code, span, chain and structured help before the rendered
  text; renderer goldens are separate.
- DIA-005 keeps an evaluation set of at least 60 model-typical mistakes with
  goldens and checks that each error has a location, an excerpt and at least
  one actionable help.
- The parity table is tested: for each row, the runtime's own fixture (an
  `expect-error` fixture or a diagnostic snapshot) compiles here and its
  diagnostic carries every fact and repair the row lists, checked on the
  structured help, not on rendered text. A row whose runtime diagnostic has
  no counterpart here says why (a rule not ported yet, with its owner).
