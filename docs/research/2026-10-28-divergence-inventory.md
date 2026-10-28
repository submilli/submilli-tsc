# Submilli vs TypeScript: consolidated divergence inventory

Read-only research, 2026-10-28. Merges three compiler/runtime sources and deduplicates.

## Sources and abbreviations

| Tag | Source |
|---|---|
| T2-DIF | `~/git/submilli-tsc2/docs/typescript-differences.md` (rule ids `strict-divergence:*`, `divergence:*`, syntax-gate table) |
| T2-PRO | `~/git/submilli-tsc2/docs/language-profile.md` |
| T2-RUL | `~/git/submilli-tsc2/docs/submilli-rules.md` |
| T2-DEC | `~/git/submilli-tsc2/docs/decisions.md` (D-nnn) |
| T2-POR | `~/git/submilli-tsc2/docs/porting-rules.md` "What to port, delete, gate" |
| T2-RC | `~/git/submilli-tsc2/docs/runtime-contract.md` |
| T2-SRC | `crates/semantic/src/profile/mod.rs` (`Features` flags), `crates/core/src/messages/stc.rs` (STC texts) |
| T1 | `~/git/submilli-tsc/docs/{typescript-differences,language-profile}.md`, `docs/decisions/krn015-initialization-proposal.md`. T2's two docs were copied from T1 on 2026-10-24; T1 = T2 unless a row says otherwise. STC1xxx codes are T1 codes that T2's text still quotes. |
| RT-LLM | `~/git/submilli-public/llm-prompt.md` (what the runtime tells LLMs) |
| RT-LANG | `~/git/submilli-public/docs/part-6-reference/language.md` |
| RT-SPEC | runtime language spec `~/git/submilli/spec.md` (2026-10-27; not in submilli-public, but every runtime `.triage` reason cites it as "spec §x") |
| RT-TRI | `crates/conformance/typescript/**/*.triage` (502 entries: 296 by-design, 107 bug, 112 artifact; counts per reason below) |
| RT-DIV | `crates/conformance/typescript/**/*.divergences` (548 cases; 20,260 tsc type entries compared, 1,199 differ; 825 "ours, tsc accepts", 181 "tsc rejects, we accept") |
| RT-EXC | `crates/conformance/typescript/EXCLUDED.md` + `typescript-baselines/port-suite.cjs` (3,816 upstream cases left out: 1,689 not supported, 1,019 multi-file/JS, 684 port changes check, 316 thin, 108 duplicate) |
| RT-262 | `crates/conformance/{rejected/,cases/*/divergence/,SKIPS.md,README.md}` (118 verbatim rejected test262 cases, 17 divergence pins) |
| RT-SRC | `crates/interpreter/src/{parser.rs,lexer.rs,packages.rs,typechecker/**}` |
| RT-FIX | `// expect-error:` lines in runtime test fixtures (about 1,000 distinct messages) |
| [Dn] | see Disagreements section |

Behavior classes: `reject` (permanent), `flag:off`, `flag:on`, `strict` (extra rule; only turns accept into reject), `semantics` (runtime differs, no compile change), `keep` (explicitly kept). One extra class is needed for honesty: `relax` (Submilli accepts what TypeScript rejects; tsc2 calls these `divergence:*`). The first token of the Behavior cell is the class used in the totals. It is the tsc2 (T2) verdict when T2 states a rule; otherwise the runtime's (RT) verdict. A second verdict after "RT:" or "T1:" marks a source that differs.

## 1. Syntax and input exclusions

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| excluded:jsx | JSX / `.tsx` input (rejected at file boundary at 0..0, even empty) | `reject` | STC0004 "JSX and TSX input are excluded from this language profile." Repair: use .ts and ordinary calls | T2-DIF "Profile syntax gate"; T2-PRO; D-054; RT-EXC (.tsx not read) |
| excluded:js | `.js/.jsx/.mjs/.cjs`, `allowJs`, `checkJs` | `reject` | harness label | T2-PRO "Permanent v1 exclusions"; D-029; RT-EXC 1,019 multi-file or JS |
| excluded:jsdoc-types | JSDoc type nodes `*`, `?T`, `T?`, `!T` | `reject` | STC0021. RT: "write `name?: T` instead of `name: T?`"; nullable shorthand `T?` rejected, write `T \| null` | T2-DIF; D-040; RT-SRC parser.rs; RT-SPEC matrix |
| excluded:tsconfig, json-modules, package-json, node-module-extensions, non-utf8-source | tsconfig/jsconfig, JSON modules, package.json, `.mts/.cts`, non-UTF-8 text | `reject` | harness labels; options come from host | T2-PRO; D-029. RT: manifest is `submilli.toml`, `.ts`/`.subm` sources |
| excluded:decorators | decorators, metadata reflection | `reject` | STC0005; express behavior in ordinary functions | T2-DIF; T1; RT-SPEC Excluded; RT-EXC |
| excluded:namespaces | `namespace`/`module` blocks, `global` augmentation, `export as namespace` (string-named ambient modules kept for pin-lib) | `reject` — RT: planned Phase 2 support [D12] | STC0006; use ESM imports/exports. RT-LLM: `namespace` is a reserved word, rename it | T2-DIF; D-054; T1; RT-SPEC §2.12; RT-EXC "user-declared namespaces" |
| excluded:var | `var` and hoisting | `reject` | STC0007; use let/const. RT: generic parse error (`var` is not a keyword) | T2-DIF; T1; RT-SPEC Excluded; RT-SRC lexer.rs |
| excluded:delete | `delete` expression | `reject` | STC0008; model absence or build a new object. RT: "the `delete` operator is not supported"; spec repair: type it `T \| null` and assign `null` | T2-DIF; T1; RT-SPEC Excluded; RT-FIX; RT-262 |
| excluded:import-equals | `import x = require(...)` | `reject` | STC0009; use ESM import | T2-DIF; T1 |
| excluded:export-equals | `export =` | `reject` | STC0010; use named ESM exports | T2-DIF; T1 |
| excluded:require | spelled `require(...)` call, even when locally shadowed; `module.exports`, `exports` | `reject` | STC0011; use static ESM imports (lexical rule, D-055) | T2-DIF; T2-PRO; T1 |
| excluded:with | `with` statement | `reject` | STC0012; qualify accesses | T2-DIF; T1; RT-SPEC Excluded |
| excluded:runtime-evaluation | `eval`, `Function`/`new Function`, even shadowed or via `.call/.apply/.bind` | `reject` | STC0013. RT: also `eval`/`arguments` cannot name any binding | T2-DIF; D-055; T1; RT-SPEC Excluded, §1.3 |
| excluded:dynamic-import | `import()` and computed specifiers | `reject` | STC0014; use a static import | T2-DIF; T1; RT-SPEC Excluded; RT-EXC |
| excluded:function-expando | `f.p = v` on a function value (TS expando declaration); RT also bans interface with call signature + fields | `reject` | T1 code STC1003 at member name; other uses poison; missing member STC1001. Repair: separate binding, or object with a method | T2-DIF "Excluded: function expando"; D-083; T1 (user, 2026-10-09); RT-SPEC Excluded; RT-TRI 12 |
| excluded:prototype-mutation | `f.prototype` writes, prototype chain, descriptors, `Object.create`, `__proto__` | `reject` | STC1003 naming the rule (T1 code). RT: no prototypes; "Object.prototype only `.toString()`" | T2-DIF; T2-PRO; RT-SPEC Excluded; RT-LLM; RT-262 (about 20 cases) |
| (profile) | `Proxy`, `Reflect`, runtime descriptor mutation | `reject` | absent from library | T2-PRO; RT-SPEC Excluded; RT-LLM |
| excluded:target-diagnostics / declaration-emit | no `target` mode; no emit, downlevel, source maps, declaration emit | `reject` | target is oracle metadata only | T2-PRO "No JavaScript target mode"; D-028 |
| strict-divergence:regexp-line-separator | U+2028/2029 inside a regex literal (pin accepts or crashes) | `strict` | TS1161 "Unterminated regular expression literal."; write ` ` | T2-DIF; D-038 |
| strict-divergence:split-surrogate-escape | `"\uD83E\` newline `\uDD80"` (halves split by line continuation) in strings and untagged templates | `strict` | STC0003 "These surrogate escapes form one character at run time..."; write escapes adjacent | T2-DIF; D-039, D-047 |
| (RT) holes | array literal holes `[1, , 3]` | `reject` — T2/T1: no rule [D2] | RT parse error "expected expression"; destructuring holes `[, x]` are accepted | RT-SRC parser.rs `parse_array_literal`; RT-SPEC §1.2, §1.6 destructuring; RT-262 "sparse arrays (holes) are unrepresentable"; RT-README rule 3 |
| (RT) labels | labeled statements, `break/continue label` | `reject` — T2: keep [D16] | generic parse error | RT-SPEC matrix (Never); RT-EXC |
| (RT) for-in | `for (k in o)` | `reject` — T2: keep [D16] | "expected `of`"; use `for...of` with keys | RT-SPEC Appendix; RT-TRI 4 |
| (RT) comma | comma operator | `reject` — T2: keep [D16] | parse error | RT-SPEC §1.6; RT-EXC |
| (RT) prefix-update | prefix `++x`, `--x` (postfix only) | `reject` — T2: keep [D16] | parse error | RT-SPEC Excluded, §1.6; RT-SRC |
| (RT) tagged-templates | tagged templates, `String.raw` | `reject` — T2: keep (T2 explicitly keeps tagged templates in split-surrogate rule) [D16] | — | RT-SPEC matrix; RT-262 |
| (RT) call-spread | spread in call arguments `f(...xs)` | `reject` — T2: keep [D16] | "expected `,` or `)`" | RT-SPEC matrix; RT-SRC `parse_call_args` |
| (RT) arguments | `arguments` object | `reject` — T2: keep [D16] | use rest parameters | RT-SPEC Excluded; RT-TRI 1 |
| (RT) this-outside-class | `this` outside class bodies, `this` parameter, `this` types | `reject` — T2: keep [D16] | "`this` is only valid inside a class method or constructor body" | RT-SPEC Excluded; RT-FIX; RT-EXC ("`this` types") |
| (RT) computed-keys | computed property names | `reject` (partial) | RT: computed methods rejected ("computed methods are not supported"); computed string keys in literals accepted (give an index signature). T2: symbol keys deferred; layouts beyond string/number index store deferred | RT-SRC; RT-SPEC §1.2 Records (spec Excluded table still says Never); RT-LLM; T2-PRO V1-deferred |
| (RT) generics-syntax | generic function expressions; generic nested functions; generic call signatures; generic optional methods; default values in function-type annotations | `reject` — T2: keep [D16] | "generic function expressions are not supported", "a nested function cannot be generic", "generic call signatures are not yet supported" | RT-SRC; RT-FIX; RT-EXC |
| (RT) construct-signatures | `new (...)` signatures in object types | `reject` — T2: keep [D16] | "construct signatures are not supported in object types"; declare an `interface` with the `new (…)` signature | RT-SRC; RT-EXC 107 |
| (RT) tuple-rest | rest elements in tuple types | `reject` — T2: keep | "rest elements in tuple types are not supported" | RT-SRC; RT-SPEC §1.2 |
| (RT) destructuring | nested destructuring; object destructuring in `for-of` head; optional destructured param | `reject` — T2: keep | "nested destructuring is not supported"; "object destructuring is not supported in `for-of`" | RT-SRC; RT-SPEC §1.6 |
| (RT) enums | `const enum`, computed members, reverse mapping, mixed number/string members | `reject` — T2: keep | "mixed numeric and string enum members are not allowed" | RT-SPEC matrix; RT-SRC |
| (RT) regex | lookahead, lookbehind, backreferences, Annex-B escapes; `d` and `v` flags | `reject` | "lookbehind (`(?<=...)` / `(?<!...)`) is not supported", "backreferences ... are not supported", "Submilli does not support the ES2022 `d` (hasIndices) flag." T2: "regular-expression features unsupported by the eventual runtime" deferred, no flag | RT-FIX; RT-262; T2-PRO V1-deferred |
| (RT) regex-compile-time | invalid regex pattern is a compile error (JS: runtime SyntaxError) | `strict` | "invalid regex pattern" | RT-262 divergence pin |
| (RT) bitwise | bitwise operators | `keep` | RT-LLM: follow TS (32-bit for numbers; bigint all but `>>>`). RT-SPEC still says excluded/deferred [D24] | RT-LLM; RT-SRC token.rs |

## 2. Deferred features (feature flags)

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| deferred:async | `async` functions/arrows/methods, `await`, top-level await, `for await`, `await using`; Promise as language machinery | `flag:off` (`Features::ASYNC`) — T1: reject, no flag; RT: reject, no flag [D1] | STC0015 "Async functions and await are deferred in this language profile."; use synchronous functions or ASYNC. RT-LLM: "no `async`/`await`"; stdlib calls return results synchronously | T2-DIF gate table; T2-PRO "Syntax gate"; T2-SRC; T2-POR; T1-PRO; RT-SPEC (Deferred, "Component Model async may enable later"); RT-LANG; RT-EXC |
| deferred:generators | `function*`, `yield`, async generators | `flag:off` (GENERATORS) — T1: reject; RT: reject (Never) [D1] | STC0016; use arrays/functions | T2-DIF; T2-SRC; RT-SPEC matrix |
| deferred:using | `using`, `await using` | `flag:off` (USING) — RT: reject | STC0017; use try/finally | T2-DIF; RT-EXC |
| deferred:function-overloads | overload signatures (bodiless nonambient functions, repeated ambient/abstract/call/construct/method signatures, merged interfaces) | `flag:off` (OVERLOADS) — T1: reject, no flag (STC1003, user 2026-10-08); RT: reject (Never) [D1] | STC0018; one signature, or distinct names. Single ambient/abstract signature stays allowed. Flag removes syntax gate only | T2-DIF "Deferred: function overloads"; D-056/D-059/D-060/D-077; T1-DIF; RT-SPEC matrix |
| deferred:symbols | `symbol`/`unique symbol` types, `Symbol(...)` calls, symbol index signatures | `flag:off` (SYMBOLS) — RT: reject (Never) | STC0019; string/number keys. RT: `Symbol.iterator` replaced by named `.iterator()` protocol | T2-DIF; D-055; RT-SPEC; RT-TRI 4; RT-262 |
| deferred:template-index-signatures | template-pattern index domains `[k: \`a${string}\`]` | `flag:off` (TEMPLATE_INDEX_SIGNATURES) — RT: reject (string keys only) | STC0020; string index or explicit properties | T2-DIF; T2-PRO Index signatures |
| deferred:record-refined-key | `Record<string & Brand, V>`, symbol/template key constituents | `reject` (deferred, no flag) | defers the whole `Record` | T2-PRO "Index signatures and Record" |
| (T2) iterator-customization | user iterator protocol (`[Symbol.iterator]`) | `reject` (deferred, no flag) — RT: named `.iterator()` protocol is first-class [D22] | — | T2-PRO V1-deferred; RT-SPEC §1.5 for-of |
| (all) flag:on | — | none | No flag defaults on. All six T2 flags default off and only remove a syntax gate; checking/lowering/runtime support is still required | T2-SRC "Default is empty" |

## 3. Declarations and initialization

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| strict-divergence:required-initializer | `let n: number;` (even if assigned later) when the type excludes `undefined` | `strict` (T1, T2, RT agree) | T2: reject at declaration; repair `let n: number = 0;` or `let n: number \| undefined;`. RT: "`let` declaration requires an initializer"; RT-LLM "`let x: T;` needs an initializer unless `T` includes `undefined`" | T2-DIF; T2-PRO "Nullability and absence"; T1 KRN-015 (user, 2026-10-08); RT-SPEC §1.3; RT-LANG; RT-EXC 41 |
| (T2) initializer-free-undefined | initializer-free declaration of `undefined`, `void`, `unknown` or a union containing one | `keep` | explicit undefined conversion; RT: "unless T includes undefined" | T2-PRO; RT-LANG |
| (T2) definite-assignment-assertion | `let x!: T` | `strict` | rejected in v1 | T2-PRO "Assertions"; PRF-001 |
| (all) TDZ | closure capture does not read a cell; captured read/write before init throws catchable `ReferenceError`; direct static TDZ is a compile error | `keep` | RT: "cannot access `x` before its initialization" | T2-PRO; T1 KRN-015; RT-LANG (defaults); RT-FIX |
| strict-divergence:mutable-function-binding | assigning to a function declaration's binding | `relax` (T1, T2 accept; TS rejects TS2630; labelled "strict-divergence") — RT: reject [D9] | RT: "cannot assign to function `f`" | T2-DIF; T2-PRO; RT-FIX |
| strict-divergence:update-write-soundness | `++`/`--`/`t = t + 1` on literal-typed storage | `strict` — RT: widens the variable to `number` and accepts; rejects fields [D10] | widen annotation to number/bigint | T2-DIF table; T2-PRO; RT-SPEC §1.3; RT-TRI §1.3 |
| (RT) annotations-required | return type on function declarations and class methods (arrows infer); parameter annotations (unless contextual); class field annotations; a variable used by a function above its declaration | `strict` — T2: keep (pin infers) [D15] | "parameter requires a type annotation", "class fields require a type annotation", "`items` is used by a function above its declaration, so its type must be written" | RT-LLM; RT-LANG "Other differences"; RT-EXC; RT-FIX; RT-README port step 4 |
| (both) no-evolving-any | `let x = []`, `let b = null` | `strict` | T2: implicit any is an error. RT: `never[]` / `null` typed, "cannot infer the element type of `x` from an empty array" | T2-PRO "any and unknown"; RT-TRI Excluded-Features 8 |
| (RT) void-position | `void` only as a return type (not param, union member, element, field, `===` operand, switch discriminant) | `strict` — T2: keep | — | RT-SPEC §1.1 matrix |
| (RT) static-field-init | static field needs initializer; cannot be optional | `strict` — T2: keep | "a static field must be initialized; give it a value with `= …`" | RT-SRC; RT-TRI §2.2 4 |
| (RT) braceless-decl | declaration as braceless `if`/loop body | `keep` | TS also rejects (TS1156) | RT-SPEC §1.3 |
| (RT) reserved-namespace | `namespace` cannot name a variable | `strict` | rename (`ns`) | RT-LLM |

## 4. Type-system strictness (relation hooks and checks)

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| (profile) any-ban | explicit, implicit, contextual `any`, `any` type argument, `any` from declarations | `strict` (T1, T2, RT agree) | T2: diagnose, recover with non-executable Error type (code planned PRF-001). RT: "`any` is not supported" (parser) | T2-PRO; T2-DIF table; T2-POR "keep internally, reject at the surface"; RT-SPEC; RT-EXC 125 |
| (profile) always-on-options | `strict`, `noImplicitAny`, `strictNullChecks`, `strictFunctionTypes` (extended to methods), `strictPropertyInitialization`, `useUnknownInCatchVariables`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`; options may not weaken | `strict` — RT differs on the last three [D3, D4, D8] | option-mismatch for weakening configs | T2-PRO "Always-on strictness"; D-028 |
| strict-divergence:writable-member-invariance | mutable alias of a property type (`{a: 1}` as `{a: number}` then write) | `strict` | ordinary mismatch; declare target readonly or copy | T2-DIF; T2-PRO |
| (T2) array-invariance | mutable arrays and generic containers invariant; readonly covariant | `strict` (RT similar: `concat` arg must fit `readonly T[]`; generic interfaces invariant) | — | T2-PRO; T2-DIF table "Writable aliases"; PRF-002; RT-SPEC §1.2 |
| strict-divergence:readonly-member-view | readonly source member to mutable target | `strict` (RT agrees for arrays) | declare target readonly | T2-DIF; RT-FIX |
| strict-divergence:method-parameter-variance | method parameter bivariance removed | `strict` (RT agrees: "a method member is a function-typed property"; override params contravariant) | widen param or wrap | T2-DIF; RT-TRI §1.2, §2.2 |
| strict-divergence:callback-return-variance | callback results under methods compared covariantly only | `strict` | — | T2-DIF |
| strict-divergence:optional-member-width | source must declare every optional member of the target | `strict` | declare `a?: T` or assign a fresh literal | T2-DIF; T2-PRO |
| strict-divergence:union-member-write | write through union receiver must fit every member | `strict` — RT stricter: any union-receiver write rejected | RT: "cannot assign to `f` through `A \| B`: a union receiver has no single field layout to write" | T2-DIF; RT-FIX |
| strict-divergence:exact-optional-intersection | `{a?: T} & {a: T \| undefined}` keeps `a: T` | `strict` | readonly view or `a?: T` | T2-DIF; T2-PRO |
| strict-divergence:union-literal-hidden-undefined | present `undefined` hidden under a union constituent that lacks the key | `strict` | leave the key absent | T2-DIF; T2-PRO |
| strict-divergence:optional-discriminant | optional source discriminant to a union requiring it | `strict` | make member required or build `{ k: s.k }` | T2-DIF |
| strict-divergence:branded-primitive-object-view | `{b?: number} & string` to object types; writes through brands | `strict` | keep branded type, rename, or build new object | T2-DIF |
| strict-divergence:primitive-object-view | primitive to non-empty object type (`string` to `{length?: number}`) | `strict` | pass `{ length: s.length }` | T2-DIF |
| strict-divergence:primitive-weak-comparability | primitive vs all-optional object comparisons | `strict` (diagnostic-only either way) | — | T2-DIF |
| strict-divergence:empty-object-type | `{}` or `{}`-typed value to `object` | `strict` | add a member or annotate `{}` | T2-DIF |
| divergence:eager-never-reduction | `{x:1} & {x:2}` reduced to `never` eagerly | `relax` (sound: uninhabited) | — | T2-DIF |
| divergence:literal-nesting / canonical-identity-nesting / canonical-member-order | relation depth limit met differently | `relax` (resource limit only) | STC1127 (T1 code) where pin TS2321 | T2-DIF "Relation limits" |
| (T2) relation-budget | per-query 4,096 obligations/frames; nesting 100 | `strict` | structured limit | T2-DIF "Relation limits" |
| (both) nominal-classes | executable class instance identity nominal | `strict` (T2, RT agree) | RT: an instance of one class isn't assignable to a same-shaped class | T2-PRO; T2-DIF table; RT-TRI §2.2; RT-SPEC §2.2 |
| (both) nominal-enums | enum identity nominal; `number` not assignable to numeric enum | `strict` (T2, RT agree) | — | T2-PRO; RT-TRI §1.2 5 |
| (RT) nominal-method-interfaces | interfaces with methods behave nominally (literal typed as the interface; not an `as` target) | `strict` — T2: structural [D17] | "`as` to X is not yet supported: interfaces with methods are nominal" | RT-TRI §2.3 4; RT-EXC 12 |
| (RT) homogeneous-arrays | array literal elements must share one type | `strict` — T2: keep [D16] | "expected X (matching first element), got Y" | RT-TRI §1.2 25; RT-DIV 18; RT-SPEC §1.2 |
| (RT) plus-no-coercion | `+` adds two numbers or concatenates two strings only | `strict` — T2: keep [D16] | "`+` not defined for `number` and `string`" | RT-TRI §1.6 12; RT-DIV (256 operator rejections total) |
| (RT) relational-same-type | `< > <= >=` only number/number or string/string; bigint vs number rejected | `strict` — T2: keep | "`<` not defined for `bigint` and `number`" | RT-TRI §1.6 10; RT-262 BigInt pin |
| (RT) unary-numeric | unary `-` only number/bigint; `+` also string | `strict` — T2: keep | "unary `-` not defined for `string`" | RT-SPEC §1.6; RT-TRI 6 |
| (RT) nan-compare | `x === NaN` | `keep` (TS also reports) | use `Number.isNaN` | RT-SPEC §1.6 |
| (RT) generic-limits | `keyof T` on type parameters (generics erased); `never` as type argument; `typeof` of own binding/parameter; tuple index must be numeric literal | `strict` — T2: keep | "`never` cannot be used as a type argument" | RT-TRI §1.2, §2.2 |
| (RT) rest-and-overrides | rest param type must be written as array; rest function types only satisfied by rest functions of same arity; overrides must declare every inherited param | `strict` — T2: keep | "rest parameter type must be an array" | RT-TRI §1.4 9 |
| (RT) type-features | mapped, conditional, template literal, string-mapping types; utility types (`Partial`, `ReturnType`...); general `keyof` | `reject` — T2: keep (normalize at concrete uses) [D16] | RT-LLM: "General mapped types and unresolved generic Record keys are unsupported" | RT-SPEC matrix (Never/Deferred); RT-EXC; T2-PRO |
| (RT) intersections | intersection types | `reject` (partial; Phase 2, not in RT typed AST) — T2: keep | — | RT-SPEC; RT-EXC "intersection types"; T2-RC (typed AST has no intersection) |
| (RT) to-string-shape | a `toString`/`toJson` member must be `(): string` | `strict` | "class method `toString` must have signature `(): string`" | RT-TRI §1.6; RT-FIX |
| (RT) no-Function-type | no `Function` type; `typeof x === "function"` keeps `unknown` | `strict` | — | RT-TRI §1.6 |

## 5. Narrowing restrictions

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| strict-divergence:captured-call-invalidation | any call drops narrowing of captured non-const bindings | `strict` (RT stronger: a variable a closure reassigns holds no narrowing at all) | recheck or take a const snapshot. RT: "a variable a closure reassigns cannot hold a narrowing — bind `captured` to a `const` first" | T2-DIF; T2-PRO; RT-FIX |
| strict-divergence:stable-predicate-reference | predicate/assertion calls narrow only stable references | `strict` (RT similar: elements not narrowable) | use a `const` copy. RT: "an element is not a place a guard can narrow — bind `elems[0]` to a `const` first" | T2-DIF table; T2-PRO; RT-FIX |
| strict-divergence:closure-assignment-extent | closure created by an assignment's own value reads the declared type | `strict` | STC1130 (T1 code) | T2-DIF |
| strict-divergence:object-equality-narrowing | `===` with an object keeps every object member | `strict` — premise conflicts with RT structural `===` [D6] | STC1126 (T1 code); compare a discriminant | T2-DIF; T2-PRO |
| strict-divergence:loose-equality-coercion | `==`/`!=` keep members of other runtime classes | `strict` — RT: `==` is `===` [D5] | STC1126 (T1 code); use `===` | T2-DIF |
| strict-divergence:declared-never-calls | only explicitly `never`-annotated callees end flow | `strict` | STC1126; annotate `never` | T2-DIF |
| strict-divergence:self-referencing-iife | named IIFE referencing itself while using outer bindings | `strict` | STC1126; declare the function separately | T2-DIF |
| (RT) getter-narrowing | a guard doesn't narrow later getter reads | `strict` — T2: keep | — | RT-TRI §1.6 |
| (RT) unknown-condition | `unknown` used as a condition / in `&&`, `\|\|` | `strict` — T2: keep [D26] | "cannot use `unknown` as a condition" | RT-SPEC §1.6; RT-TRI 4 |
| (RT) eq-null | `x == null` / `x != undefined` | `strict` — T2: keep [D5] | "`x == null` does not also match `undefined`: `==` compares like `===`"; write `x === null \|\| x === undefined` | RT-LLM; RT-LANG; RT-TRI 5; RT-DIV 40 |
| (RT) assignment-type | after assignment a variable has the assigned value's type (not declared) | `semantics` (type-level) | — | RT-TRI §1.6 10 |
| (RT) logical-typing | `a && b` is `falsy_part(a) \| b` keeping `number`/`boolean` whole | `semantics` (type-level) | — | RT-SPEC §1.6; RT-TRI 16 |

## 6. Assertions, casts and runtime checks

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| (all) checked-as | `expr as T`: safe conversions free; downcasts carry a runtime check throwing catchable `TypeError` | `semantics` (T2, RT agree) | RT: required fields present with type, extra fields allowed, `a?: T` rejects JSON null | T2-PRO "Assertions"; RT-LANG; RT-SPEC matrix |
| (T2) unsound-assertion | assertion with no sound static or runtime interpretation; double assertion through `unknown` | `strict` | rejected | T2-PRO |
| (both) cast-targets | non-checkable targets: T2 callable/overloaded shapes, accessors, recursive structures, non-checkable index values; RT class types, interfaces with methods, recursive interfaces | `strict` | RT: "recursive interface types aren't supported as `as` targets" | T2-PRO; RT-SRC; RT-EXC 23 |
| (all) non-null | `x!` is a runtime check throwing `TypeError` | `semantics` (T2, RT agree) | RT-LLM: removes null and undefined | T2-PRO; RT-LLM; RT-SPEC |
| (T2) satisfies | `satisfies` checks assignability, keeps inferred type | `keep` — RT: not supported [D16] | — | T2-PRO; RT-EXC "`satisfies`" |
| (T2) user-predicates | user `is T`/assertion predicates checked by a caller-side wrapper that throws `TypeError` | `semantics` — RT: body must narrow the parameter statically; predicate not part of the function type [D18] | RT: "type-guard return value does not narrow parameter X to Y" | T2-PRO "Runtime-compatible value features"; RT-TRI §2.11 7 |
| (T2) cast-contracts | narrowed mutable views install persistent runtime contracts on the value and descendants | `semantics` — RT: not documented [D20] | — | T2-PRO "Index signatures" |
| (T2) RuntimeCheckLimitError | runtime check budget exhaustion throws a distinct catchable error | `semantics` — RT: no such class [D19] | — | T2-PRO |
| strict-divergence:diagnostic-suppression | active `@ts-ignore`, `@ts-expect-error`, `@ts-nocheck` | `strict` — RT: directive is inert (doesn't hide, never reported unused) [D11] | STC0022 "Diagnostic suppression directive '{0}' is not permitted; remove it and fix the reported errors." | T2-DIF; T2-PRO; D-088; RT-SPEC Excluded; RT-TRI 3 |

## 7. Index signatures and `Record`

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| (T2) index-keys | `string` and `number` index signatures | `keep` — RT: string keys only [D13] | RT: "index signatures require string keys; use `[key: string]: V`"; number-keyed Record: use `Map` | T2-PRO; RT-SRC; RT-TRI 2 |
| (T2) index-variance | mutable index descriptors invariant; readonly covariant | `strict` | — | T2-PRO |
| (both) checked-record-read | broad-key or unknown-key read is `V \| undefined` | `keep` (TS with noUncheckedIndexedAccess; RT applies even without the option) | — | T2-PRO; RT-LLM; RT-TRI §1.2 6 |
| (T2) dynamic-index-write | broad-key write dispatches to fixed fields with runtime check; rejected without a plan | `strict` | conflicting fields listed | T2-PRO |
| (T2) erased-index-view | assigning to a mutable erased index view when hidden fixed fields lack guards | `strict` | use a readonly view | T2-PRO |
| (T2) record-key-normalization | `Record<K, V>`: never, finite literals, broad string/number, enums; unknown/boolean/object keys rejected | `strict` | constraint diagnostic | T2-PRO; RT: "unsupported Record key type", "unresolved generic keys are not supported" (RT-SRC) |
| (T2) index-store-limits | entry, key-code-unit, byte limits on insertion/spread/serialization | `semantics` | RuntimeCheckLimitError | T2-PRO |
| (RT) record-spread | spread of a record keeps its index signature beside fields | `semantics` (type-level) | — | RT-TRI §1.2 |
| (RT) keyof-open-index | `keyof` of an open string-indexed type is `string` | `semantics` (type-level) | — | RT-LLM |

## 8. Classes

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| (RT) class-modifiers | `abstract` classes, `protected`, static accessors, static blocks, `#private` names | `reject` — T2: keep [D16] | "abstract classes are not supported", "`protected` is not supported", "static accessors are not supported" | RT-SRC; RT-SPEC matrix; RT-EXC |
| (RT) class-placement | class declared only at module top level; classes are not values (`typeof C`, passing a class); method reference without call not a value | `strict` — T2: keep | "a `class` must be declared at the top level of the module"; "method X must be called — a method reference is not a value" | RT-SRC; RT-TRI §1.2, §2.2 |
| (RT) class-extends | extend only another class (`extends Object`, `null` rejected); `implements` only interfaces | `strict` | "can only `extends` another class" | RT-TRI §2.2; RT-FIX |
| (RT) super-rules | `super(...)` its own statement, once per path; statics reach statics via class name; no `this` in static members; static methods not reassignable | `strict` | "`this` is not available in a static member" | RT-TRI §2.2 |
| (RT) instanceof-unrelated | `instanceof` an unrelated class is always false, rejected | `strict` | — | RT-TRI §2.2 |
| (RT) module-privacy | `private` is module-scoped (accessible anywhere in its module) | `relax` — T2: class-scoped [D21] | — | RT-TRI §2.2 3 |
| (RT) field-init-order | field initializers run before parameter properties are assigned (useDefineForClassFields order) | `semantics` | an initializer cannot read a parameter property | RT-TRI §2.2 |
| (RT) generic-classes | type-erased generics; no method-level generics on instance methods | `strict` | — | RT-SPEC matrix |
| (RT) interface-extends | interface `extends`; declaration merging (class+interface, repeated interface) | `reject` — T2: keep [D16] | "duplicate declaration of interface X"; use intersections | RT-TRI §2.3; RT-EXC 7; RT-SPEC |

## 9. Modules, packages, entry visibility

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| (all) static-esm | only static ES modules; no Node resolution, package.json conditions, symlinks, URL/absolute imports, CommonJS fallback | `strict` | — | T2-PRO "Module policy"; RT-SPEC §1.10 |
| (all) package-map | bare specifiers are exact host package-map entries (`submilli:*`, `@org/name`, `@mcp/server`) | `semantics` | — | T2-PRO; RT-LANG |
| (T2) no-dts-product | `.d.ts` only in harness pin-lib mode; product globals from runtime `PackageDeclaration`s; side-effect-only `.d.ts` imports rejected | `strict` | — | T2-PRO; D-006, D-008, D-099; T1 used trusted `.d.ts` + ABI manifest |
| (RT) side-effect-imports | `import "./x"` | `reject` | "side-effect-only imports are not supported" | RT-SRC |
| (RT) default-exports | `export default`; combined default + named import | `reject` — T2: keep [D16] | "`export default` is not supported"; "use two separate `import` statements" | RT-SRC; RT-SPEC Excluded; RT-EXC 22 |
| (RT) export-star | `export *` | `reject` — T2: keep | — | RT-SPEC Excluded |
| (RT) circular-imports | import cycles | `reject` — T2: allowed when init rules defined | "circular import" | RT-SPEC Excluded; RT-FIX; T2-PRO |
| (RT) default-import-namespace | `import x from "pkg"` binds the whole package namespace (no default exports) | `semantics` | — | RT-SPEC §1.10; RT-LANG |
| (RT) prelude-import-noop | importing a prelude namespace (`Temporal`) is forgiven | `relax` | — | RT-LLM "What we've learned" |
| (RT) script-export | `export` on top-level declarations in scripts accepted and ignored | `relax` | — | RT-SPEC matrix |
| (T2/RT) entry-visibility | package API is the export set of `src/lib.ts`; other files' exports are package-internal; transitive packages type-only | `strict` | importing from a transitive package is an error | T2-RUL; T2-RC; RT |
| (T2) test-visibility | tests (`tests/*.test.ts`) see internal exports | `keep` — RT: tests see only the public declaration [D14] | — | T2-RUL; D-010 |

## 10. Standard library and prelude

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| (all) curated-prelude | no ECMA `lib.d.ts`; globals come from `submilli:prelude`, host and stdlib declarations | `strict` | — | T2-PRO "Standard library"; D-006; T2-RC; RT-LLM |
| (all) absent-globals | `Date` (use `Temporal`), `Symbol`, `Proxy`/`Reflect`, `Promise`/`setTimeout`, `WeakMap`/`WeakSet`/`WeakRef`, `Intl`, `ArrayBuffer`/`SharedArrayBuffer`/other typed arrays, `globalThis`, Node/browser APIs, `Function`/`CallableFunction`/`IArguments` | `reject` | RT: "`Date` is not supported", "`WeakMap` is not supported" | T2-RC; D-099; RT-SPEC Excluded; RT-LLM; RT-TRI 10 |
| strict-divergence:product-intrinsics | `JSON.parse`/`JSON.stringify`/`assert` call-only; parse returns `unknown`; stringify replacer only null/undefined, result `string \| undefined`; no type arguments; no reviver | `strict` (T2, RT agree) | STC0024 "Compiler intrinsic '{0}' must be called directly"; RT: "`JSON.stringify` only accepts `null` or `undefined` as its replacer argument", "`JSON.parse` does not take type arguments" | T2-DIF; T2-PRO; D-100; RT-LLM; RT-SRC packages.rs; RT-262 |
| (RT) no-reflection-members | only `.toString()` of `Object.prototype` (use `Object.hasOwn`); no `valueOf` on primitives; no `fn.name` (`fn.length` ok); no wrapper objects | `reject` | — | RT-LLM; RT-SPEC Excluded; RT-TRI 2 |
| (RT) no-coercing-apis | `Number(x: string \| bigint)`, `BigInt(string \| number)`, `parseFloat(string)`, `isNaN(number)`: no implicit ToNumber/ToString | `strict` | — | RT-262 (about 10 cases); RT-SPEC §1.6 |
| (RT) array-api | `reduce` requires initial value; `flat` depth integer literal; `flatMap` callback returns an array; `concat` array arg must fit `readonly T[]`; no array-likes or `this` coercion | `strict` | "method `reduce` expects 2 argument(s), got 1"; "depth must be a non-negative integer literal" | RT-262 pins; RT-SPEC §1.2 |
| (RT) string-api | core method set: no locale methods, no `substr`, no `escape`/HTML methods; `localeCompare` code-unit, no locale | `strict` | — | RT-TRI §1.7 3; RT-SPEC Excluded |
| (RT) regex-api | `exec`/`match` return `RegExpMatch` record; `lastIndex` read-only; `replaceAll` with non-global regex replaces all (no TypeError); `.` matches code points without `u` | `semantics` | "cannot assign to readonly property `lastIndex`" | RT-262 pins; RT-TRI §1.7 |
| (RT) errors | `throw` only `Error` values; no `stack`, no `cause`; no `EvalError`; typed `catch (e: MyError)` and multiple catch clauses (extension) | `strict` (throw) — catch typing [D8] | — | RT-SPEC matrix §1.8; RT-TRI §1.8 11; RT-262 |
| (RT) collections | `Map#forEach(value, key)` only; set algebra takes `Set` only; `Map<K,V>` keys statically typed (no number/bigint mix) | `strict` | — | RT-262; RT-SPEC §2.7 |
| (RT) Object-statics | `Object.values/entries` erase to `unknown`; non-object receivers yield `[]` | `strict` | — | RT-TRI §1.6; RT-262 pin |
| (RT) temporal | ISO-8601 only, IANA zone strings, no Calendar/TimeZone objects | `reject` | — | RT-262 (3 cases); RT-LLM |
| (RT) host-generics | host deserializing generics need a checkable type | `strict` | "`llm.call<unknown>` would not verify anything" | RT-FIX |

## 11. Runtime semantic differences

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| (all) strings-utf16 | strings are UTF-16 code units; `length`/indexing per JS; lone surrogates preserved | `keep` | — | T2-PRO "Strings"; D-022; RT-SPEC §1.7 (RT-262 note "lone surrogates unrepresentable" is stale [D24]) |
| (all) absent-vs-undefined | absent property differs from present `undefined` (`in`, `Object.keys`, spread, JSON) | `keep` | — | T2-PRO; RT-LANG |
| (RT) array-oob | `arr[i]` out of range (read or write; negative, fractional, NaN) throws catchable `RangeError`; `at(i)` returns `undefined` | `semantics` [D3] | probe with `arr.at(i)` | RT-LLM; RT-LANG; RT-SPEC §1.2; RT-262 pin |
| (RT) no-sparse | no holes: growing `length` throws `RangeError`; writes past end throw | `semantics` [D2] | — | RT-SPEC §1.2; RT-262 |
| (RT) loose-eq | `==`/`!=` are `===`/`!==` | `semantics` [D5] | — | RT-SPEC §1.6; RT-LANG |
| (RT) structural-eq | `===` on objects and arrays is deep structural; class instances nominal + structural; `Object.is` structural; `Map`/`Set` themselves by reference | `semantics` [D6] | — | RT-SPEC §1.6, Object statics; RT-262 pin |
| (RT) structural-keys | `Map` keys and `Set` elements compare by structural equals/hash | `semantics` | — | RT-262 pins; RT-SPEC §2.7 |
| (RT) key-order | `Object.keys/values/entries` canonical sorted order; JSON.stringify keys sorted (RFC 8785) at every level; `main()` object results serialized sorted | `semantics` — T2: ECMAScript insertion order [D7] | — | RT-262 pins; RT-SPEC; RT-LANG |
| (RT) json | `JSON.stringify(bigint)` serializes (JS throws); `(value, null, space)` allowed | `semantics` | — | RT-262; RT-SPEC |
| (RT) math | `Math.round` is `floor(x + 0.5)` and returns `+0` for `-0`; `clz32`/`imul` use saturating ToUint32 | `semantics` | — | RT-262 (spec.md 1.10 cited) |
| (RT) uint8array | owns storage, `subarray` is a deep copy; negative byte writes saturate to 0 | `semantics` | — | RT-262 pins |
| (RT) truthiness | full JS truthiness and value-returning `&&`/`\|\|` (SUB-706/707) | `keep` | — | RT-LLM; RT-SPEC §1.6 |
| (RT) template-nullish | template literals render `null`/`undefined` like `String(x)` | `keep` | — | RT-LLM |
| (RT) catch-binding | `catch (e)` binds `e: Error` | `semantics` [D8] | — | RT-SPEC matrix; RT-TRI §1.8 7 |
| (RT) typeof-tag | `typeof` expression returns runtime tag; classes are not values | `keep` | — | RT-SPEC matrix |
| (RT) program-result | `main()` return value is the output (string verbatim, number/boolean toString, objects JSON); top-level statements run before `main` | `semantics` | — | RT-LANG; RT-LLM |
| (RT) host-errors | capability denials throw `PermissionDeniedError`; budgets `QuotaExceededError`; `secrets.get` refused to `main` | `semantics` | "permission denied … capability=…" | RT-LLM |

## 12. Submilli-only post-check rules

| ID | Feature / construct | Behavior | Diagnostic / repair | Sources |
|---|---|---|---|---|
| main-required | a script declares `function main()` with no parameters and a declared return type; a package must not declare `main` | `strict` | "missing `main` function" (help: `function main(): void { … }`), "`main` must have no parameters" | T2-RUL; T2-RC; RT-SRC rules/main_required.rs; RT-LANG |
| security-check-discipline | `submilli:security` `check(...)` in an exported, caller-reachable body; each caller value read once; the approved value is the one used | `strict` | (rules/check_discipline) | T2-RUL; RT-SRC |
| capability-consistency | `@capability` doc tags agree with `check()` calls; capability strings literal | `strict` | "missing `@capability {cap}` for `check()` call", "dynamic capability string in `check()`; use a string literal" | T2-RUL; RT-SRC rules/capability_consistency.rs |
| exported-docs | exported declarations (and exported interface members) need doc comments | `strict` | "exported symbol `{name}` has no doc comment" | T2-RUL; RT-SRC rules/exported_docs.rs |
| exported-signature-types | exported signatures use nameable (exported) types | `strict` | "exported function `make` uses private type `Result`" | T2-RUL; RT-SRC; RT-FIX |
| (RT) doc-consistency | `@param` tags match parameters and order; no duplicates | `strict` — not in T2 list [D23] | "`@param {}` does not match any {} of this function" | RT-SRC rules/doc_consistency.rs |
| control-flow overlap | missing return, unreachable code, definite assignment, `super` order, return outside function | `keep` (TS equivalents TS7030/2366, TS7027, TS2454, TS17009, TS1108) | — | T2-RUL; RT-SRC |
| (RT) no-fallthrough | every `case` ends with `break`/`return` | `strict` | "case body must end with `break` or `return` — no fallthrough" | RT-SRC rules/fallthrough.rs; RT-TRI §1.5 5 |
| (RT) exhaustive-switch | `switch` over literals without `default` must cover every value; code after exhaustive switch unreachable | `strict` | names the missing case | RT-SPEC §1.5; RT-TRI §1.5 4 |
| dispatch-kinds | every call resolved at check time to a dispatch kind; `Dispatch::Static` receivers | `keep` (lowering contract, D-009) | — | T2-RUL; T2-RC |
| declaration-limits | `check_type_limits`, `MAX_SYNTAX_HEIGHT` 256, `MAX_TYPED_HEIGHT` 1024, `MAX_TYPE_DEPTH` 512, `MAX_CLASS_CHAIN_LEN` 62, `MAX_CLOSURE_ARITY` 255, `MAX_FUNCTION_LOCALS` 50,000, `MAX_NAMESPACE_DEPTH` 128 | `strict` | `CompilerFailure::Limit` | T2-RUL; T2-RC; RT-SRC compiler_limits.rs |
| strict-divergence:scanner-limits | regex nesting 256, non-decimal bigint 65,536 bits, regex recovery 2^26 bytes | `strict` | STC0002 limit | T2-DIF; D-036 |
| strict-divergence:parser-limits | parser nesting 384, reread factor 64 + 1 MiB | `strict` | STC0002 | T2-DIF; D-042, D-048 |
| strict-divergence:binding-limits | binding work 2^26, diagnostics 2^24 bytes, nesting 128 | `strict` | STC0002 | T2-DIF; D-077, D-084 |
| strict-divergence:type-construction-limits | 65,536 type nodes, 2^24 work, depth 256, checker stack 1,100 units | `strict` | STC0002 | T2-DIF; D-087, D-102 |
| strict-divergence:checker-limits | cumulative scan/directive/resolution work | `strict` | STC0002 | T2-DIF; D-090 |
| (unconfirmed) finalizer | a "finalizer" rule was mentioned; no such rule exists in the runtime | — | — | T2-RUL |

## Disagreements

- **D1 Deferred features: flag or permanent rejection.** T2 gates async, generators, `using`, overloads, symbols and template index signatures behind `Features` flags, all off by default (STC0015–STC0020). T1 rejected the same set with no flag (overloads: STC1003, user decision 2026-10-08). The runtime has no flags: async is "Deferred" (sync-only v1), while generators, overloads and `Symbol` are "Never" in RT-SPEC. User example 2 (async off by default behind a flag) is true only for T2.
- **D2 Array holes.** The runtime rejects `[1, , 3]` with a parse error, throws on writes past the end and on growing `length`, and still accepts destructuring holes (`[, x]`). Neither T1 nor T2 has a hole rule. The only mention is T2's research note §7 ("remove hole-creating index writes"). TypeScript accepts holes. User example 3 is confirmed for the runtime only, and it is a gap in the T2 rule set.
- **D3 Indexed access.** T2 always enables `noUncheckedIndexedAccess`, so `arr[i]` is `T | undefined`. In the runtime `arr[i]` is `T` and an out-of-range access throws `RangeError`. Record reads are `V | undefined` in both.
- **D4 `exactOptionalPropertyTypes`.** T2 always enables it, and five relation hooks (exact-optional-intersection, union-literal-hidden-undefined, optional-discriminant, optional-member-width and its repair text) depend on it. The runtime triage says "optional properties ... admit explicit undefined; exactOptionalPropertyTypes is not a language mode", and RT-LANG says the same.
- **D5 `==`.** T2 models JavaScript loose-equality coercion, both in the `loose-equality-coercion` hook and in its premise. In the runtime `==` is an alias for `===`, and `x == null` or `x != undefined` is a compile error.
- **D6 Object equality.** T2's `object-equality-narrowing` assumes objects compare by identity. In the runtime `===` on objects, arrays and class instances is deep structural, `Object.is` is structural, Map and Set keys are structural, and only Map and Set values compare by reference.
- **D7 Enumeration order.** T2 follows ECMAScript order: array indices ascending, then insertion order. The runtime enumerates in canonical sorted order for `Object.keys/values/entries`, `JSON.stringify` and `main()` output.
- **D8 Catch and throw.** T2 uses `useUnknownInCatchVariables`, so `catch (e)` binds `e: unknown`. In the runtime `catch (e)` binds `e: Error`, `throw` accepts only `Error` values, and typed and multiple catch clauses are an extension.
- **D9 Reassigning function declarations.** T1 and T2 accept `f = ...` after `function f(){}`, which TypeScript rejects with TS2630. The rule is labelled `strict-divergence` but it relaxes, which contradicts T2-POR ("a hook can only turn an acceptance into a rejection"). The runtime rejects it: "cannot assign to function `f`".
- **D10 Literal-typed updates.** T2 rejects `n++` on `let n: 1 | 2`. The runtime widens `n` to `number` and accepts. Both reject the same update on a field.
- **D11 Suppression directives.** T2 rejects every active directive (STC0022). The runtime treats a directive as an inert comment, so a program with an unused `@ts-expect-error` is accepted by the runtime, rejected by T2, and rejected by TypeScript (TS2578).
- **D12 Namespaces.** T1 and T2 exclude them permanently (STC0006). RT-SPEC §2.12 plans user namespaces for Phase 2. The runtime rejects them today and reserves `namespace` as a name.
- **D13 Index keys.** T2 supports `string` and `number` index signatures and `Record<number, V>`. The runtime accepts string keys only and suggests `Map`.
- **D14 Tests and internal exports.** T2 (D-010, the operator's rule) lets tests see internal exports. The runtime compiles tests against the public declaration.
- **D15 Annotations.** The runtime requires return types on declarations and methods, annotations on parameters and class fields, and annotations on forward-used variables. T2 follows TypeScript inference.
- **D16 Restrictions only the runtime has.** T2 has no rule for any of these, so a pin-exact T2 accepts them: labels, `for-in`, the comma operator, prefix `++`/`--`, tagged templates, call spread, `arguments`, `this` outside classes, default exports, `export *`, import cycles, abstract classes, `protected`, static accessors, static blocks, `#private`, construct signatures, generic function expressions, generic nested functions, tuple rest elements, nested destructuring, interface `extends` and merging, mapped, conditional and template literal types, utility types, intersections, `satisfies`, homogeneous array literals, `+` without coercion, same-type relational operators, unary operator limits and `void` placement.
- **D17 Interfaces with methods.** The runtime treats them nominally: a literal is typed as the interface, and the interface cannot be an `as` target. T2 keeps them structural.
- **D18 User predicates.** T2 inserts a caller-side runtime check that throws `TypeError`. The runtime checks the predicate's body statically, and the predicate is not part of the function type.
- **D19 `RuntimeCheckLimitError`.** It appears only in the T2 contract. The runtime has no such class.
- **D20 Cast contracts.** T2 casts install persistent contracts that guard later writes through every alias. The runtime documents only a check at the moment of the cast.
- **D21 Privacy.** In the runtime `private` is module-scoped, which relaxes TypeScript. In T2 it is class-scoped, as in TypeScript.
- **D22 Iteration protocol.** T2 defers iterator customization. The runtime has a first-class named `.iterator()` protocol (`Iterable<T>`, `Iterator<T>`) that `for-of` uses.
- **D23 Post-check rules.** The runtime's `doc_consistency` rule is missing from T2-RUL. T2-RUL's "finalizer" rule does not exist in the runtime.
- **D24 Contradictions inside the runtime's own documents.**
  - Bitwise operators: RT-SPEC excludes or defers them, while RT-LLM says they are supported and the lexer has the tokens.
  - Computed property names: RT-SPEC marks them Never, while string-key computed literals work.
  - Destructuring defaults: the spec matrix says Never, while RT-LANG says they are supported.
  - `import *`: the spec matrix says Never, while §1.10 and RT-LANG accept it.
  - Arrow return types: the spec matrix requires them, while RT-LLM says arrows infer them.
  - Lone surrogates: an RT-262 note calls them "unrepresentable", while spec §1.7 and the fixtures support them.
  - `JSON.stringify` space argument: an RT-262 note says it is not accepted, while the spec and the declaration allow it.
  - `ReferenceError`: an RT-262 note says it does not exist, while the spec matrix lists it.
  - Truthiness: the old "no truthy coercion" rule was dropped (SUB-706/707).
- **D25 T1 and T2 inputs.** T1's prelude was trusted `.d.ts` plus an ABI manifest. T2 uses the runtime's `PackageDeclaration`s, and `.d.ts` exists only in harness mode. T1 has no syntax-gate codes, intrinsic rule, suppression rule or limit rules. Those were added in T2.
- **D26 `unknown` as a condition.** The runtime rejects it. TypeScript and T2 accept it.

Agreement points:
- Uninitialized `let` without `undefined` (user example 1) is rejected by T1, T2 and the runtime.
- All three sources ban `any`, `var`, `delete`, `with`, `eval`, decorators, JSX and function expandos.
- `as` and `x!` are runtime-checked and throw `TypeError`.
- Class and enum identity is nominal.
- Method parameters are contravariant.
- JSON intrinsics: `parse` returns `unknown` and `stringify` accepts only a null or undefined replacer.
- The rules for `main`, entry visibility, security discipline, capability consistency, exported docs and exported signature types match.

## Totals per behavior class

Counted by the first class token of each row's Behavior cell. The `flag:on` row records that no such flag exists and is not counted.

| Class | Rows |
|---|---|
| reject | 47 |
| flag:off | 6 |
| flag:on | 0 (one note row: no flag defaults on) |
| strict | 87 |
| semantics | 26 |
| keep | 16 |
| relax | 6 |
| unclassified (finalizer, unconfirmed) | 1 |
| Total rows | 190 (188 classified) |

Of the 188 classified rows, 54 carry a second verdict from another source (marked `— RT:` / `— T2:` / `— T1:`); 35 of them are runtime restrictions where T2 states no rule and would follow the pin (D16 family and neighbours).

Runtime evidence volume (for scale):
- **TypeScript suite:** 548 ported cases. 825 lines where the runtime rejects and tsc accepts. 181 lines where tsc rejects and the runtime accepts, chiefly TS2872/TS2873 always-truthy/falsy (89) and TS2783 (14). 1,199 of 20,260 compared types differ.
- **Triage:** 296 by-design entries, by spec section: §1.6 87, §1.2 58, §2.2 36, Excluded-Features 31, §1.8 11, §2.5 10, §1.5 10, §1.4 9, §2.3 7, §2.11 7, Appendix 6, §1.7 5, §1.1 3, §1.3 1.
- **EXCLUDED.md:** 1,689 upstream cases are marked not supported. The leading reasons are `any` (125), construct signatures (107), index signatures (51), `protected` (29) and `export default` (22).
- **test262:** 118 verbatim rejected cases and 17 divergence pins.
