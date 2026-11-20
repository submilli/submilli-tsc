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
| STC0001 | internal compiler failure; also, from the command line, "compiler unavailable: <message>" with no help when the compiler could not run (`CompilerFailure::Unavailable`: its thread did not start, or it panicked; INT-018), which says nothing about the program | the program boundary; the compile thread (`compile_thread`) |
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
| STC0025 | construct not lowered yet: "this compiler cannot lower <construct> to the runtime's typed AST yet", where `<construct>` is "a member of a value of type `never`" or "a call of a value of type `never`" (with a note of what the checker read and the repairs: where no value reaches the place, remove the code, which never runs; where one does, copy the variable into a `const` inside the loop, and give the function a return type if it has none; INT-006), "a `<SyntaxKind>`", "the type `<T>`" (the checker's text of a type the lowering cannot express), "the operator `<op>`" (one the lowering lacks: `==` and `!=` until PRF-003), "the operator `<op>` on `<T>`" or "… on `<T>` and `<U>`" (operands of types it does not take, the checker's text; `!`, `&&`, `\|\|`, `===` and `!==` take any since INT-006, which also retired "a condition of type `<T>`"; since INT-020 every operator takes what TypeScript takes, and since INT-042 an arithmetic, bitwise or relational operator on a type parameter's value reads it through its bound, I-193, D-301; "the operator `++` on a value of type `<T>`" and "the operator `--` …", an update of a value that may be a number or a bigint until INT-034 lowered it, I-189, D-277, an update of a type parameter's value or of a union that holds one until INT-042 read it through its bound, and since then an update of a type parameter's value whose bound holds numbers and bigints, which TypeScript types `number`, row `generic-update-kind`, `Proposed`), INT-020's "the operator `<op>` on a property or an element", "an assignment to a property or an element used as a value" and "an update of a property or an element" (retired: INT-034 lowers them, D-277), "an optional call", "a call of a callee that is not a name" (a defence since INT-042: a member call the checker resolved no property for and no value reads through an index signature; or a member of a namespace named through a value, `(g(), Math).floor(1.5)`, INT-039, I-041; since INT-021 a call of any other expression of a plain function type calls its value, `fs[0]()`, `f()()`, and a callee in parentheses is the callee, D-281; since INT-030 a `Record`'s member is called as the field's function), "the narrowing of `<x>`" (a narrowed member in an optional chain, `<x>` its source text, at the read, with a note "the type checker narrows `<x>` to `<T>` here; it is declared `<D>`"; a narrowed read of a name lowers since INT-006, of a member or element since INT-030, D-248), INT-030's "a `new` of a value of type `<T>`" (since INT-042 a defence; a value of a union type is "a `new` of a value of the union type `<T>`": no node constructs by a value's own constructor, CD-015, `Proposed`, INT-043, D-301), "a `new` of the generic construct signature of `<I>`" and "a `new` of the generic class `<C>`" (both retired: INT-036 lowers them, D-291) and "a call of the property `<p>` of type `<T>`" (a field's function type of type parameters, INT-038; one of optional or rest parameters binds its arguments since INT-037, D-305), INT-019's "an object literal of type `<T>`" and "the spread of a value of type `<T>`" (defences since INT-032, which lowers every spread TypeScript types, D-269: the spread type of a source in a literal of a non-generic object type is an object type), "a shorthand property with a default" (covered by TS1312), "an element index of type `<T>`" (since INT-031, a key whose values may name a member as well as an element of an array, a tuple or a string, `"length" \| 0`; since INT-033, which reads by such a key of literals, a write by one until INT-034 wrote it, I-181, D-277, and a key of no literals where another part reads names through an index signature, INT-024, I-185), "the member `<m>` of `<x>` read by a key" (INT-033: a key one of whose values names a member the receiver's values read in no way the lowering knows: a method read as a value, INT-039; a required brand's member, row `brand-member`, PRF-005, D-271), "the member `<m>` of `<x>` written by a key" (INT-034: a write by a key one of whose values names a method of the script's interface, which `=` does not write by name either, INT-039, D-246, D-277), "an array literal of type `<T>`", "the write of `<x>`" (since INT-030; a method of an interface the script declares, in any declaration of the written property, INT-039, D-246), "a method of an object literal", "a hole in an array literal" and "an optional chain" (of an element access; and a `delete` in an optional chain, INT-023), INT-035's "the `delete` of `<x>`" (with a note: "`delete` removes only an optional property (`p?: T`, the operator's O-77); `<x>` is a required property, an index signature's key or an element: declare the property optional, or keep the keys in a `Map` and call `map.delete(key)`"; for a key of no one literal type: "`delete` removes only an optional property (`p?: T`, the operator's O-77), which its key names: the key of `<x>` may name more than one property or none; delete each property by a literal key, or keep the keys in a `Map` and call `map.delete(key)`") (a `delete` TypeScript accepts of what is no optional property: a required property whose type holds `undefined` or is `any` or `unknown`, an index signature's key, an element of an array or a tuple, an optional tuple element too, a key of no one literal type; row `delete`, which PRF-001 rejects as STC0008; D-310; "a `DeleteExpression`" is a `delete` of no property reference, the pin's TS2703, reached under a suppression directive only, PRF-002), a type that names a type no supplied package declares (I-048, INT-005) with its own text, "the type `<Name>` of the package `<package>` cannot be compiled: the declaration of `<package>` was not supplied" and the help "the host must supply the declaration of `<package>` with the packages that use its types; no change of the script supplies it" (this message never shows the placeholder the global scope declares for such a type; the pin's own messages that print a type still do, I-114; a read of a value that its declaration refines to such a type, or to a type the scope declares with other type arguments, has the same message, D-203), a type that names an alias of the global scope that refers to itself at once (TypeScript's TS2456 at the declaration, and `any` where it is used; INT-005, round 7) with its own text, "the type `<Name>` of the package `<package>` cannot be compiled: it is an alias that refers to itself, which TypeScript reads as `any`" and the help "the declaration of `<package>` must give `<Name>` a type that does not refer to itself at once; no change of the script gives it one" (never the placeholder either), "a value that its declaration keeps as a type no value has" (a declaration that refines a value to a type operator on no type parameter, or to a name the scope declares as another kind of type; one that refines to the error type is "the type `any`"), "the reference to `<x>`" (a name the lowering binds nothing for, or a function, namespace or intrinsic of the global scope read as a value; `<x>` may be a member, `Math.floor`), "a documentation comment", for a script's own type declarations (INT-016, D-214): "the merged declarations of `<I>`" (at each declaration), "the overloads of `<m>` of the interface `<I>`" or "the overloads of the call signature of the interface `<I>`", ("a call of `BigInt.fromString`", the back end's intrinsic, which the prelude declares as a method since `3f7ba121`, is retired: INT-020 lowers it), "a call of the overloaded call signature of `<I>`" and "a `new` of the overloaded construct signature of `<I>`" (a caller's interface whose call or construct signature has several signatures, `MethodSig::overloads`, as an overloaded method's, row `overloads`; INT-029's "a call of the generic call signature of `<I>`", "… optional …" and "a call of the call signature that is a type guard of `<I>`" are retired: INT-036 lowers them, D-291), "the index signatures of the interface `<I>`" (a key or value of no lowering; signatures of different values lower since INT-017, CD-013), for an interface's bases (INT-017, D-222; "the inheritance of the interface `<I>`" is retired: CD-005 lowers): "the class base of the interface `<I>`" (INT-024), "the construct signature that the interface `<I>` inherits", "the overloads of `<m>` that the interface `<I>` inherits", "the predicate of `this` of <member> that the interface `<I>` inherits" (<member> is "the method `<m>`" or "the call signature"; a base's method that is a guard of its receiver, `isLeaf(): this is Leaf`, which the contract's predicate, of a parameter, has no form of: INT-039; the script's own such method is "a `MethodSignature`" where it is declared, so the two come together where the base names the interface that extends it, I-206; an inherited predicate that asserts a type outside the subset is "the type `<T>`" at the clause, and one that names no parameter, the pin's TS1225, has the base's method as its root: no error at the clause; "<member> with a `this` parameter that the interface `<I>` inherits" and "the assertion signature of <member> that the interface `<I>` inherits" are retired: since INT-036 an interface that extends `Array<T>` or `ReadonlyArray<T>` inherits `flat` without its `this` parameter, as the prelude declares it, and an inherited assertion signature has its predicate, CD-012, D-291), at the `extends` clause (a class base at the base), "the enum `<E>` of number and string members", "the enum member `<E.A>` computed at run time", "the enum `<E>` as a value", "the enum member `<E.A>` read in `<f>` before the enum is declared" (with a note "`<statement>` runs `<f>` before `<E>` is declared, where TypeScript's enum is still `undefined`; declare `<E>` before that statement, or make it a `const enum`"), "the enum `<E>` declared as the body of a statement" (`if (c) enum E {…}`: its object exists only where the body runs) (INT-029 retired "the member `@call` of the interface `<I>` (the name the contract gives a call signature)", I-125: SUB-1524 keeps a call signature apart from the methods), for closures (INT-021, D-281): "a generic function expression" and "a generic nested function" (a closure with type parameters, INT-038), "an `AsyncKeyword`" and "an `AsteriskToken`" at an `async` function's modifier and a generator's `*` (rows `async` and `generators`, PRF-001), "a `Parameter`" at a closure's parameter that is no name, as at a function's (a pattern, with a default or not: INT-022; `this`: INT-039; optional, defaulted and rest parameters lower since INT-037, D-305), "a rest parameter of the type `<T>`" at a function's or a closure's rest parameter whose type is no array the callee sees (a tuple's, which TypeScript reads as fixed parameters; one through an alias of an array, which upstream's `rest_element` does not peel; INT-044, D-305), "the type `<T>`" at a closure, or at a nested function's name, whose own type is more than its signature (a parameter a call may leave out, `(x: void) => …`, retired: INT-037 lowers it; a property written onto a nested function, INT-039; a predicate of `this`, `(x: unknown): this is string => …`, which TypeScript takes on any function and the contract's predicate, of a parameter, has no form of, at a function of the top level's name too, INT-039; a predicate that names no parameter, at the predicate, under the pin's TS1225 there and so reported only where a directive hides it; a type guard's or an assertion's of a parameter, written or inferred by TypeScript, `(x) => x === 2`, has its predicate since INT-036, D-291), "a `FunctionDeclaration`" at each signature of a nested function's overloads (row `overloads`; the implementation is no error of its own), "a documentation comment" at a documented nested function (INT-025), "a call of a value of type `<T>`" at a call of an expression whose function type is generic (INT-038; the phrase a call of a value of a type parameter has; one of an optional or a rest parameter binds its arguments since INT-037), "a spread argument" at a call's or a `new`'s spread argument (rows `call-spread` and `call-spread-optional-tuple`, INT-044, D-305), "a use of `<x>` in a closure created before its declaration" (a closure's read or write of a local that a block around it declares after the closure is created; with a note of the repair that fits the use: "`<x>` is declared after this closure is created; declare `<x>` before the closure, or write the closure as a function declaration, which is created once `<x>` is declared"; where `<x>` is itself initialized with a closure, "…; write both as function declarations, which can use each other"; where the use is in `<x>`'s own initializer, "`<x>` is declared by the statement that creates this closure, and a closure can use only what is declared before it is created; write `<x>` as a function declaration, which can use its own name" (a `const` whose value is the closure), "…; if `<x>` is never assigned again, write it as a function declaration, which can use its own name; otherwise declare `<x>` with a first value before this statement, and assign this closure to it after" (a `let`), "…; call the function by its own name, `<name>`" (a named function expression), or "…; declare `<x>` with `let` and a first value before this statement, and assign it here" (a value that only holds the closure); in a function declaration of a block inside `<x>`'s, "`<x>` is declared after the block that declares this function starts; declare `<x>` before that block"; CD-014, `Proposed`, INT-040), "a use of `<f>` before `<x>`, which it needs, is declared" (a nested function's name used before a local or an enum of its block that it reads, or that a function of the block it names reads, is declared: a call, a read as a value, or a use from a closure or a function created before then; with a note "the function `<f>` reads `<x>`, itself or through a function it names, so it is created once `<x>` is declared; use `<f>` after the declaration of `<x>`, or declare `<x>` first", or, where the use is in `<x>`'s own initializer, "…; this closure is the value of `<x>`; write `<x>` as a function declaration, which is created with `<f>`" (a `const`), "…; this closure is the value of `<x>`; if `<x>` is never assigned again, write it as a function declaration, which is created with `<f>`; otherwise declare `<x>` with a first value, and assign this closure to it in a statement after" (a `let`), or "…; this statement declares `<x>`; use `<f>` after it"; CD-014, INT-040), and "the enum member `<E.A>` read in a closure before the enum is declared" (with a note "the closure is created before `<E>` is declared, and a call of it before then fails in JavaScript; declare `<E>` before the closure, or make it a `const enum`"; I-127, EXT-001; a nested function of the enum's block is created after the declaration and is not refused, and a `const enum`'s member is read anywhere), and, for what a script reaches in the global scope (INT-014, D-177): "the method `<a.m>`" (a method read as a value, INT-039), "an optional chain", "an import of a relative module", "a call of the generic method `<m>` of `<I>`" (retired by INT-042, D-301: a generic method among the groups of a dispatch, `v.conv(1)` of a `string | number` whose interfaces each declare `conv<U>`, is each group's method at the call's type arguments, D-291; "a call of the generic function `<f>`", "a call of the type guard `<f>`", "a call of the type guard `<m>` of `<I>`" and "a call of the optional method `<m>` of `<I>`" are retired, with the generic method's of one group of values, the generic call signature's and the generic construct signature's: INT-036 lowers them), "a call of the overloaded method `<m>` of `<I>`" (a caller's method of several signatures, `MethodSig::overloads`, INT-017), "a call that leaves out the argument `<p>`" (since INT-037 a package's default that does not fit its parameter, `[]` of no array type, `{}` of no object type, an enum member its enum does not have of that value or of a parameter of another type, a constant no package declares or of another type than the parameter's, which upstream checks where it builds a declaration; or one of a parameter whose type names the function's type parameters, which no caller's tree names, INT-038; D-305), "a call that packs its arguments into `<T[]>`" (since INT-037 also a function type's rest parameter typed through an alias of an array, INT-044, D-305; a rest parameter that a declaration misplaces; one of any element type is packed since INT-005, whose D-200 also retired "the type alias `<A>`", "the declared type of `<x>`" and "`JSON.stringify` with a replacer or an indent": those values and calls lower), "a call of a value of type `<T>`" (since INT-042 a call through a union's or a bound's signature that binds arguments, an omitted optional one or a rest parameter, retired: INT-037 binds them; a value of a type parameter is called through its bound, D-301; a value of `NonNullable<F>`, INT-038, I-213), "a call of a value of the union type `<T>`" (INT-005, round 9; since INT-042 a defence: a union is called through its union signature, D-301), "the element `<x[k]>` of a union of types" and "… of an intersection of types" (since INT-031, a union whose objects read elements in two ways that `typeof` does not tell apart, `x[0]` of a `number[] \| Uint8Array`, INT-024, I-168, D-262; INT-030, rounds 5 and 7; a union whose member is an intersection lowers since INT-033, but a group that holds a generic intersection beside other values, INT-024, I-187), "the member `<x.m>` of a function" (`Function`'s members, INT-039), "… of an instance of a class" (a class of the global scope's, INT-024), "… of a branded primitive's brand" (since INT-033 a read of a required brand's member, of a branded primitive, a type parameter or a generic intersection whose values are one, row `brand-member`, PRF-005, D-271; a read whose type holds `undefined` lowers as JavaScript reads it; INT-030, round 4), "the member `<x.m>` of a union of types", "… of an object type" and "… of an intersection of types" (since INT-030, a field a primitive the receiver may hold has as a method, read as a value, INT-039 (round 6); a union that holds a function or a class instance (INT-039, INT-024) or which decides such a member by the value, only a call of a member that the objects of a union reach in two ways (two interfaces of the global scope, `has` of a `Map<string, number> \| Set<string>`; an interface's method beside a field's function, `indexOf` of a `string[] \| { indexOf: (s: string) => number }`), which needs a run-time test of a value's interface the contract lacks (INT-024, which proposes it with `instanceof` of a class of the global scope, I-067); a field or a method of a primitive's other part (`x.a` of a `string & I`) was "… of a branded primitive's brand" from INT-031 (D-262) until INT-033 lowered the field (I-170); from INT-033 until INT-042 "… of an intersection of types" was also a method call through a generic intersection's interface constraint, I-186; before it, also of a branded primitive, `string & { __brand: "id" }`, INT-017; INT-005, rounds 8 to 10: a member that is not one interface's own for every value of the receiver: a union whose members do not all have it from one interface of the global scope, an object type that names an interface's members, which are its own, or two interfaces that both declare it; INT-019's), with "an" for a kind that starts with a vowel (no phrase refuses a program because of the back end: the four such phrases INT-014 wrote are removed, D-190, D-191); a type is the checker's text, which it shortens, and a declaration's name or a member's source text is quoted up to 80 characters, then `…` (a message repeats them at each refused use, D-180); a type is located at its annotation when it has one, an inferred return type at the function's name, and a type that names a type the script declares that is refused (an `interface`, a `type` or an `enum` the lowering cannot express, a `class`) is no error of its own: the declaration's statement is the one error (INT-005, D-200; INT-016, D-214), a function's own type outside the subset (an expando, a parameter that is not required, a predicate) at its name, once; none at a read of a name a refused declaration declares (D-159), one per construct, at the outermost one; since INT-026 (D-235) beside the check's errors too, but none at a construct an error covers: one an error reported before the lowering lies in, or an expression the checker typed with its error type, refused for its facts (an error of a call's argument is its own, no cover of the call's refusal; a construct refused for its syntax alone, a kind the lowering does not take, is reported beside the errors and covered only by an error at a statement, its span or first token), and none for what a placeholder replaces (`null` typed `Error`: what the checker typed through its error recovery) but a construct under it of a kind the lowering does not take; "a second declaration of `<x>`" where suppression directives hide the pin's errors at both declarations of a global or function name; the help is "the program type checks, but it cannot be compiled to run until the lowering supports this construct", or, beside errors, "even once the program's errors are fixed, it cannot be compiled to run until the lowering supports this construct"; a package that `TscFrontEnd::check_package` checks before INT-007 lowers packages is one STC0025 at the start of its root module when it has no statement (each statement is one otherwise), "the package `<name>`", with the help "the package type checks, but it cannot be compiled until the lowering supports packages", or, beside errors, "even once the package's errors are fixed, it cannot be compiled until the lowering supports packages" (INT-018, D-226; INT-026) | `not-lowered` (temporary, INT-004 to INT-007, INT-019 to INT-025 and INT-030 to INT-039, D-227, D-280) |
| STC0026 | retired (module names the program could not hold apart, D-097; every name is checked since INT-003, D-135) | — |
| STC0027 | a name only the type checker may use: "`<name>` is not available in Submilli", with help "the runtime has no such global; the type checker declares it for its own use only", at the reference, after the check; the names: `Function`, `CallableFunction`, `NewableFunction`, `IArguments`, `Symbol`, `SymbolConstructor`, `globalThis`, `TemplateStringsArray`, `ImportMeta` (`FlatArray` until INT-036, D-291: the prelude declares it) and every name the renderer makes (prefix `__submilli_`: placeholders, hidden types, module namespaces, encoded names), where they resolve to a symbol declared in the internal file or the checker's `globalThis`, or (a name the renderer makes) to one any library file declares under that name and that is no caller's member, through a shorthand property, an export specifier or a string element access too (D-106, D-108); the command line prints it after the pin's diagnostics, by file name and position, as `file(line,col): error STC0027: <message>` with a `help:` line, or a JSON object with a `help` list (D-129) | `absent-globals` |
| STC0028 | import from a type-only package: "package `<x>` is not a dependency of `<p>`", with upstream's help "`<x>` is in this package's dependency closure — a dependency depends on it — so its types resolve, but importing from it needs `<x>` in this package's own `dependencies`", at each module specifier that is not relative (import and export declarations, import types and `import()` calls) and names a type-only transitive package exactly, after the check, beside the pin's diagnostics (D-136) | `type-only-transitive` |
| STC0029 | circular import between a package's modules: "circular import: <a> -> <b> -> <a>", with upstream's help "break the cycle by inlining one import or extracting shared declarations into a third module", once per package (the first cycle upstream's `topo_order` finds), at the specifier that closes it, after the check, beside the pin's diagnostics; none when a relative import names no module (D-137) | `import-cycles` |
| STC0030 | retired (a namespace import read as a value, D-147, D-171; reverted by PRF-011, D-174: a rule from the spec with no operator decision, so a namespace import is TypeScript's) | — |
| STC0031 | retired (an export list in a script, D-148, D-171; reverted by PRF-011, D-174: TypeScript accepts it, and no operator decision rejects it) | — |
| STC0032 | `declare` in a script: "`declare` is not allowed in a script", with help "`declare` describes what something else provides, and nothing provides a script's: give the declaration its value without `declare`, or remove an ambient block (`declare global`, `declare module`)", at each `declare` keyword, after the check (a package compile and the command line accept it, D-149) | `ambient-declarations` |
| STC0033 | a package module's export list naming a name a forgiven prelude import binds: "module `<m>` does not export `<x>`", with help "`<x>` is built in: every module sees it without an import, which binds nothing to export; remove it from the export list", at the list's name, after the check (the import is a no-op, the operator's O-110, so the name is a global, which TypeScript cannot export either, TS2661; D-146, D-171); the command line names a file's module by its path below its root (D-139) and prints it as it prints STC0027 (D-146) | `prelude-import-noop` |
| STC0034 | retired (an import named as a prelude namespace, an intrinsic or a built-in type, read as upstream's front end reads the name, D-151; an import binds what TypeScript binds since INT-015, D-171) | — |
| STC0035 | retired (an import named as a value or type the prelude puts in scope, upstream's "duplicate declaration", D-152; the import shadows the global as in TypeScript since INT-015, D-171) | — |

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
