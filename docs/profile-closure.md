# Profile closure

PRF-010's report: what `submilli` mode does with the pin's whole corpus (§1),
where it differs from what the runtime itself calls by design (§2) and from what
its fixtures expect (§3), and what is left for the operator to decide (§4). The
numbers are those of the gate's files, which fail when one changes:
`conformance/submilli/{counts,explained}.tsv` (the `conformance` stage) and
`conformance/upstream/ledger.tsv` (the `upstream` stage). The report states them
at PRF-010; the files are the truth after it (D-1211).

TypeScript is the target (D-173). A rejection the runtime makes by design is a
rule here only by a row the operator approved.

## 1. The corpus in `submilli` mode

The 12,974 cases of the pin's corpus, each of one class. None is unexplained:
the stage fails on a difference that no row's diagnostic names and
`explained.tsv` does not list.

| Class | Cases | What it says |
|---|---|---|
| `pass` | 1,558 | the pin's diagnostics, and none of ours |
| `excluded` | 4,458 | a feature or a form the profile excludes, by its row |
| `strict` | 332 | errors of `strict` rows beside the pin's |
| `model` | 10 | a difference of a `model` row |
| `relax` | 2 | a difference of a `relax` row |
| `syntax` | 534 | the pin's own syntax errors, which end the check |
| `option-mismatch` | 2,923 | options that are not the profile's fixed ones |
| `multi-file` | 2,159 | more than one file, which the script's host does not take (INT-129) |
| `not-a-script` | 987 | a `.js`, `.tsx`, `.d.ts`, `.cts`, `.mts` or `.jsx` file |
| `limit` | 10 | past a limit of the front end |
| `not-text` | 1 | not UTF-8 text |

- The inclusion invariant holds: `submilli` mode reports every diagnostic `pin` mode
  reports of the same program, but where a `model` or `relax` row explains the
  difference, and each diagnostic it adds names its row.
- `excluded`, the largest: `var` 1930, `ambient-declarations` 720, `feature:namespaces` 563, `not-lowered` 239, `feature:overloads` 171, `feature:symbols` 140, `feature:class-values` 95, `feature:generators` 91, `feature:async` 89, `feature:nested-classes` 85, `absent-globals` 69, `default-exports` 50.
- `strict`: `any-ban` 189, `required-initializer` 47, `static-field-init` 19, `writable-member-invariance` 10, `nominal-classes` 9, `readonly-member-view` 6, `throw-error-only` 6, `guard-false-branch` 5, `method-parameter-variance` 5, `user-predicates` 5, `index-variance` 4, `stable-predicate-reference` 4, `optional-member-width` 3, `suppression-directives` 3, `assertion-predicates` 2, `eq-null` 2, `rest-and-overrides` 2, `array-invariance` 1, `cast-targets` 1, `definite-assignment-assertion` 1, `empty-object-type` 1, `generic-limits` 1, `generic-spread` 1, `generic-update-write` 1, `method-slot-write` 1, `new-target-function` 1, `no-function-type` 1, `shared-contextual-type-parameters` 1.
- `explained.tsv` has 114 lines: `catch-binding-error` 44, `no-evolving-any` 40, `loose-eq-as-strict` 8, `evolving-variable-fallback` 6, `narrowing-equality-overlap` 5, `named-iterator-protocol` 4, `typed-multi-catch` 4, `and-falsy-operand` 2, `object-type-truthiness` 1.

## 2. What the runtime's TypeScript conformance rejects by design

Upstream runs 995 of TypeScript's cases through its own front end and records what
it does otherwise than `tsc`: an error `tsc` does not give (`.divergences`, "ours
rejects, tsc accepts"), and the reason (`.triage`: `by-design`, `artifact`, `bug`,
or none). Each line, with what decides it here, is in
[`profile-closure-rejections.tsv`](profile-closure-rejections.tsv).

Where upstream rejects a line that TypeScript accepts, this compiler accepts it
too ("accepted: TypeScript's") unless an approved row rejects it. The tables give
each reason once. **None is proposed as a rule:** what of them TypeScript has
unsound is a row of `divergences.md` already, decided or in §4.

### Errors

| Upstream's reason | Lines | Cases | Here |
|---|---|---|---|
| spec §1.6 `<`, `>`, `<=`, `>=` compare only two numbers or two strings | 178 | 8 | rejected: relational-same-type |
| spec §Excluded-Features assigning properties onto a function is rejected, where tsc makes the function an expando object | 112 | 6 | 105 rejected: function-expando; 7 accepted: row function-expando, which reports at the write; TypeScript's at this read |
| spec §1.6 `==` and `!=` against `null` or `undefined` are rejected, since they compare like `===` and would miss the other nullish value | 48 | 5 | rejected: eq-null |
| spec §Excluded-Features `Intl`, `SharedArrayBuffer` and `globalThis` aren't provided | 47 | 7 | 37 rejected: TS2304; 7 rejected: TS2583; 1 rejected: TS7017, absent-globals; 1 rejected: TS2339, absent-globals; 1 rejected: TS2304, TS2583 |
| spec §1.8 `throw` accepts only `Error` values | 33 | 8 | 27 rejected: throw-error-only; 4 rejected: TS7027, throw-error-only; 2 rejected: any-ban |
| spec §1.4 a function type with a rest parameter is only satisfied by another rest function with as many parameters | 30 | 2 | rejected: rest-and-overrides |
| spec §1.6 unary `+`/`-` apply only to numbers and bigints | 30 | 6 | rejected: unary-numeric |
| spec §2.5 only structural object types can be spread | 21 | 3 | 17 rejected: generic-spread; 4 accepted: row generic-spread for a function; TypeScript's for an instance: the copy rules hold what it loses |
| spec §1.2 enums are nominal, so a `number` isn't assignable to a numeric enum | 11 | 6 | rejected: nominal-enums |
| spec §1.6 `&&` keeps `number` whole in its falsy part, where tsc narrows to `0` | 10 | 2 | 5 accepted: row and-falsy-operand; 5 rejected: TS2322 |
| spec §1.6 unary `+`/`-` apply only to numbers and bigints (and `+` to strings) | 10 | 2 | rejected: unary-numeric |
| spec §2.2 there is no `this` in a static member | 10 | 5 | accepted: TypeScript's |
| spec §2.2 a class may only extend another class, `Object` is a prelude interface and `null` is not a class | 9 | 3 | 7 rejected: TS2507; 2 accepted: TypeScript's |
| spec §2.2 a method reference without a call is not a value | 9 | 3 | 7 rejected: not-lowered; 2 accepted: dropped method-reference-value |
| spec §2.2 a static field requires an initializer | 8 | 5 | rejected: static-field-init |
| spec §1.2 a class or a whole enum is a type, not a value, so `typeof` has nothing to take | 7 | 4 | 5 rejected: feature:class-values; 2 accepted: feature class-values |
| spec §1.2 a tuple index must be a numeric literal | 6 | 1 | rejected: generic-limits |
| spec §1.5 code after an exhaustive `switch` is unreachable | 6 | 4 | rejected: TS7027 |
| spec §Excluded-Features `// @ts-ignore` and `// @ts-expect-error` are excluded, so a directive neither hides the next line's error nor is reported unused | 6 | 1 | rejected: suppression-directives |
| spec §1.4 a method's parameters are compared contravariantly, where tsc compares them both ways, since nothing checks the argument at the call | 5 | 1 | rejected: method-parameter-variance |
| spec §1.4 a rest parameter's type must be written as an array, not an alias or tuple | 5 | 4 | accepted: TypeScript's |
| spec §1.5 a case must end with `break` or `return`, no fallthrough | 5 | 4 | 3 rejected: TS7029; 2 accepted: TypeScript's: TS7029 where the clause has a statement |
| spec §1.7 strings have a core method set without the locale methods or `substr` | 5 | 2 | rejected: TS2339 |
| spec §Excluded-Features the `arguments` object is excluded, use rest parameters | 5 | 2 | 4 rejected: TS7053, arguments; 1 rejected: arguments |
| spec §1.2 a binding can't name its own type with `typeof` | 4 | 1 | rejected: generic-limits, not-lowered |
| spec §1.6 an `unknown` must be narrowed before it is used as a condition | 4 | 2 | accepted: dropped unknown-condition |
| spec §1.6 numbers format with `toString`, `toFixed`, `toPrecision` and `toExponential`, and bigints with `toString`, without the locale methods | 4 | 1 | rejected: TS2339 |
| spec §1.8 `catch (e)` is sugar for `catch (e: Error)`, where tsc makes it `unknown` | 4 | 1 | 3 rejected: TS2339; 1 rejected: TS2322 |
| spec §2.2 `this` is valid only inside class method and constructor bodies and field initializers, so not in a parameter default | 4 | 2 | accepted: TypeScript's |
| spec §2.3 interface `extends` is not in v1 | 4 | 3 | accepted: TypeScript's |
| spec §Appendix there is no prototype chain, so there is no `Object.create` | 4 | 1 | rejected: TS2339 |
| spec §Excluded-Features `// @ts-ignore` doesn't suppress the next line's error | 4 | 1 | rejected: suppression-directives |
| spec §Excluded-Features a directive that hides an error is excluded, so `// @ts-nocheck` doesn't suppress the file's errors | 4 | 2 | 2 rejected: suppression-directives; 2 accepted: row suppression-directives |
| spec §Excluded-Features no prototype methods such as `hasOwnProperty`, use `Object.hasOwn` | 4 | 2 | 2 rejected: TS2339; 1 rejected: TS7053; 1 rejected: TS7015 |
| spec §1.4 a method override must declare every parameter of the inherited method | 3 | 3 | rejected: rest-and-overrides |
| spec §1.5 a `switch` over literals without `default` must cover every value, where tsc accepts it | 3 | 2 | accepted: row exhaustive-switch, a rule of the engine's after this check |
| spec §1.5 code after a `return` is unreachable | 3 | 1 | rejected: TS7027 |
| spec §1.6 `+` concatenates a string only with a string, a number, a boolean, or an `Error`, and converts no other operand | 3 | 1 | accepted: dropped plus-no-coercion |
| spec §2.11 a cast's source and target must be related by assignability in one direction, where tsc's comparable relation also relates them | 3 | 3 | 2 accepted: TypeScript's; 1 rejected: nominal-classes |
| spec §2.2 an instance of one class isn't assignable to a same-shaped unrelated class | 3 | 1 | 2 rejected: nominal-classes; 1 rejected: writable-member-invariance |
| spec §2.3 a name has a single declaration site, so a class can't merge with an interface | 3 | 2 | accepted: row interface-merging, at the interface |
| spec §1.5 `Iterable` takes only the element type | 2 | 1 | rejected: cast-targets |
| spec §1.6 `&&` keeps `number` whole in its falsy part, where tsc narrows to `0`, so `nt && {…}` can't be spread | 2 | 1 | rejected: TS2698 |
| spec §1.6 `BigInt` takes only a `string` or a `number` | 2 | 1 | rejected: TS2345 |
| spec §1.6 `localeCompare` takes one argument and compares by the root collation, with no locale argument | 2 | 1 | rejected: TS2554 |
| spec §1.6 a `let` or parameter that a closure reassigns is never narrowed, since the closure could run between the test and the read | 2 | 1 | accepted: row captured-reassignment, where the read may see the write; TypeScript's elsewhere |
| spec §1.6 string concatenation does not convert plain object operands | 2 | 1 | accepted: dropped plus-no-coercion |
| spec §1.9 `console` has only `log`, which writes the debug output channel | 2 | 1 | rejected: TS2339 |
| spec §2.2 a `super(...)` in each branch of an `if`/`else` or ternary is rejected as a second call | 2 | 1 | accepted: TypeScript's |
| spec §2.2 a `super(...)` must be a statement of its own | 2 | 2 | rejected: super-call-value |
| spec §2.2 a `super(...)` must be a statement of its own; also by-design spec §2.2 a `super(...)` in each branch of an `if`/`else` or ternary is rejected as a second call | 2 | 1 | rejected: super-call-value |
| spec §2.2 a constructor's `return` takes no value, so `new` always yields the instance it built | 2 | 1 | rejected: nominal-classes |
| spec §2.2 a required field must be initialized or assigned in the constructor | 2 | 2 | accepted: TypeScript's: a property named by a string is not checked |
| spec §2.2 a static method can't be reassigned through the class name | 2 | 1 | rejected: method-slot-write |
| spec §2.2 a static reaches another static through the class name, not `super`; also by-design spec §2.2 there is no `this` in a static member | 2 | 2 | accepted: TypeScript's |
| spec §2.2 classes are nominal, so `instanceof` a class unrelated to the operand's is always false and rejected | 2 | 1 | accepted: dropped instanceof-unrelated |
| spec §2.3 interface `extends` is not in v1, so `StringTreeArray` (line 9) has no `push` | 2 | 1 | accepted: TypeScript's |
| spec §Excluded-Features `Symbol` is excluded | 2 | 2 | 1 rejected: TS2339, feature:symbols; 1 rejected: feature:symbols |
| spec §1.10 a namespace import may only appear as the left side of a member access, not as a value | 1 | 1 | accepted: TypeScript's |
| spec §1.2 a parameter can't be named with `typeof` from its own signature | 1 | 1 | rejected: cast-targets, generic-limits |
| spec §1.2 a parameter can't be named with `typeof` from its own signature; also by-design spec §1.2 a binding can't name its own type with `typeof` | 1 | 1 | rejected: generic-limits, not-lowered |
| spec §1.4 a nested function cannot be generic | 1 | 1 | accepted: TypeScript's |
| spec §1.5 code after a `throw` is unreachable | 1 | 1 | rejected: TS7027 |
| spec §1.6 `JSON.parse(s)` returns `unknown`, which an `as` cast gives its type | 1 | 1 | rejected: TS2322 |
| spec §1.6 a `toString` member must return a string, since `String(x)` and interpolation call it | 1 | 1 | rejected: to-string-shape |
| spec §2.11 a type guard's body must narrow the parameter to the asserted type | 1 | 1 | rejected: user-predicates |
| spec §2.2 `never` is not a valid type argument to a generic class | 1 | 1 | rejected: cast-targets |
| spec §2.2 a class is declared at the top level of a module, not inside a function | 1 | 1 | rejected: feature:nested-classes |
| spec §2.2 an override may not require a parameter the inherited method lets callers omit | 1 | 1 | rejected: method-parameter-variance |
| spec §2.2 an override's parameters are checked contravariantly, where tsc allows method bivariance | 1 | 1 | rejected: method-parameter-variance |
| spec §2.2 redeclaring an inherited member as another kind is rejected, so a field can't override a method | 1 | 1 | accepted: TypeScript's |
| spec §2.4 a package's exported signatures name only types the package exports | 1 | 1 | accepted: TypeScript's |
| spec §Appendix `Promise` is deferred, it comes with async | 1 | 1 | rejected: TS2583, TS7006 |
| spec §Appendix `instanceof` takes a class (or `Uint8Array`), so `x instanceof Array` is rejected; arrays narrow with `Array.isArray` | 1 | 1 | accepted: TypeScript's |
| spec §Appendix a string mapping such as `Uppercase<string>` has no run-time check, so an `as` cast to one is rejected | 1 | 1 | rejected: not-lowered |
| spec §Excluded-Features `Intl`, `SharedArrayBuffer` and `globalThis` aren't provided; also by-design spec §Excluded-Features `Symbol` is excluded | 1 | 1 | rejected: TS2339, TS2583, feature:symbols |
| spec §Excluded-Features `eval` and `Function()` are excluded | 1 | 1 | rejected: TS2304, runtime-evaluation |
| spec §Excluded-Features `this` is excluded outside classes | 1 | 1 | rejected: this-outside-class, throw-error-only |
| spec §Excluded-Features the `with` statement is excluded | 1 | 1 | accepted: row with |
| none | 82 | 26 | 57 accepted: TypeScript's; 10 rejected: nominal-classes; 3 rejected: not-lowered; 2 rejected: writable-member-invariance; 2 rejected: cast-erased; 2 rejected: TS7027; 2 rejected: TS2349, feature:symbols; 1 rejected: user-predicates; 1 rejected: absent-globals, feature:class-values; 1 rejected: TS2339; 1 rejected: static-field-init |
| artifact | 58 | 21 | 50 accepted: TypeScript's; 4 rejected: user-predicates; 3 rejected: TS2304; 1 rejected: index-variance |
| bug | 12 | 5 | 11 accepted: TypeScript's; 1 rejected: cast-erased |

### Types

A type upstream gives otherwise than `tsc`, and a line `tsc` rejects and upstream
accepts, by design.

| Upstream's reason | Lines | Cases | Here |
|---|---|---|---|
| spec §Excluded-Features assigning properties onto a function is rejected, where tsc makes the function an expando object | 120 | 7 | row function-expando, which reports at the write; TypeScript's at this read |
| spec §1.6 after an assignment the variable has the assigned value's type, where tsc keeps the declared one | 65 | 15 | TypeScript's: an assignment narrows the declared type |
| spec §1.6 `a && b` is `falsy_part(a) \| b`, even when `a` is always falsy | 57 | 5 | row and-falsy-operand where the left may be falsy; TypeScript's elsewhere |
| there is no `any`: an evolving `let` or array and its reads (27 reasons) | 54 | — | row no-evolving-any |
| spec §1.6 `&&` keeps `number` whole in its falsy part, where tsc narrows to `0` | 21 | 4 | row and-falsy-operand |
| spec §2.5 only structural object types can be spread | 19 | 2 | row generic-spread for a function; TypeScript's for an instance: the copy rules hold what it loses |
| spec §1.6 the result of `\|\|` or `??` includes the right operand's type, even when the left can't fall through to it | 18 | 4 | TypeScript's |
| spec §1.1 a `void` result may hold any value, since a value-returning function stored as a `void` one returns it, so `typeof x !== "undefined"` keeps a `void` member where tsc drops it | 14 | 1 | row void-member-narrowing |
| spec §1.8 `catch (e)` is sugar for `catch (e: Error)`, where tsc makes it `unknown` | 14 | 4 | row catch-binding-error |
| spec §Excluded-Features `Intl`, `SharedArrayBuffer` and `globalThis` aren't provided | 12 | 3 | row absent-globals |
| spec §1.6 `&&` keeps a type parameter in its falsy part, since a `T` can be falsy | 11 | 2 | row and-falsy-operand |
| spec §1.2 a class or a whole enum is a type, not a value, so `typeof` has nothing to take | 8 | 1 | feature class-values |
| spec §1.6 `==` is an alias for `===`, so `x == y` narrows `x` to the values it shares with `y`, where tsc keeps members `==` could coerce | 8 | 2 | row loose-eq-as-strict |
| spec §2.3 a literal checked against an interface with methods is typed as the interface, which a plain object type isn't assignable to | 8 | 4 | row nominal-method-interfaces |
| spec §1.2 `&&` keeps `{}` in its falsy part, as it may hold `0` or `""`; tsc drops it | 7 | 1 | row and-falsy-operand |
| spec §1.3 a variable that `++` writes holds the base type of its literal types | 6 | 1 | TypeScript's |
| spec §1.6 `!=` against `null` or `undefined` is rejected and checked as `!==`, so the other nullish value stays | 6 | 1 | row eq-null |
| spec §1.6 `==` is an alias for `===`, so `o?.x == y` with a `y` that can't be `undefined` proves the chain ran to its end, where tsc's `==` also matches a short-circuited `undefined` with a `null` `y` | 6 | 1 | row loose-eq-as-strict |
| spec §2.5 a spread of a union merges its members into one object type with optional fields | 6 | 3 | TypeScript's |
| spec §Excluded-Features the conditional already holds the normalized union, with its added `?: undefined` fields, where tsc normalizes only on widening | 6 | 2 | TypeScript's |
| spec §1.2 a primitive is not assignable to an object type with members, even one its wrapper satisfies such as `{ toString(): string }`, so a `typeof` test for a primitive narrows such a type to `never` | 5 | 1 | dropped primitive-object-view |
| spec §1.2 a union holding `number` absorbs a numeric enum, including an enum with no members, which tsc keeps apart | 5 | 1 | row nominal-enums, by the relation; the union is TypeScript's |
| spec §1.5 a case must end with `break` or `return`, no fallthrough | 5 | 3 | TypeScript's: TS7029 where the clause has a statement |
| spec §1.6 an assignment that may not run installs no narrowing, so the variable keeps its declared type | 5 | 3 | TypeScript's |
| spec §Excluded-Features `// @ts-ignore` and `// @ts-expect-error` are excluded, so a directive neither hides the next line's error nor is reported unused | 5 | 1 | row suppression-directives |
| spec §1.10 `import type` is a no-op synonym for a plain import, so a type-only import can be used as a value | 4 | 2 | TypeScript's |
| spec §1.2 a binding can't name its own type with `typeof` | 4 | 1 | TypeScript's |
| spec §2.2 privacy is module-scoped, and these uses of the `private` constructor are in its module | 4 | 1 | TypeScript's |
| spec §2.1 a property read through a type parameter has its bound's property type, where tsc keeps the indexed access `T["b"]` | 3 | 1 | TypeScript's |
| spec §Excluded-Features the array literal already holds the normalized union, with its added `?: undefined` fields, where tsc normalizes only on widening | 3 | 1 | TypeScript's |
| spec §1.1 a `void` result may hold any value, since a value-returning function stored as a `void` one returns it | 2 | 2 | row void-member-narrowing |
| spec §1.10 a namespace import may only appear as the left side of a member access, not as a value | 2 | 1 | TypeScript's |
| spec §1.4 a rest parameter's type must be written as an array, not an alias or tuple | 2 | 1 | TypeScript's |
| spec §1.6 `!=` against `null` or `undefined` is rejected and checked as `!==`, so the equality branch contains only the tested nullish value | 2 | 1 | row eq-null |
| spec §1.6 `&&` keeps `number` and `boolean` whole in its falsy part, where tsc narrows to `0` or `false` | 2 | 1 | row and-falsy-operand |
| spec §1.6 `==` against `null` or `undefined` is rejected and checked as `===`, so the other nullish value stays | 2 | 1 | row eq-null |
| spec §1.6 `Object.values` and `Object.entries` take no type parameter, so the argument literal has no generic context to keep `true` in | 2 | 1 | the prelude's signature (O-113) |
| spec §1.6 a `let` or parameter that a closure reassigns is never narrowed, since the closure could run between the test and the read | 2 | 1 | row captured-reassignment, where the read may see the write; TypeScript's elsewhere |
| spec §1.6 there is no `Function` type, so `typeof x === "function"` keeps `unknown` and rules out `{}` | 2 | 1 | row no-function-type |
| spec §Appendix trailing commas are accepted in generic argument lists, which tsc rejects | 2 | 1 | TypeScript's |
| spec §1.10 `import type` is a no-op synonym for a plain import, so a `type` modifier inside `import type` is accepted | 1 | 1 | TypeScript's |
| spec §1.2 a parameter can't be named with `typeof` from its own signature; also by-design spec §1.2 a binding can't name its own type with `typeof` | 1 | 1 | TypeScript's |
| spec §1.2 a spread widens an earlier named field by the value of a later source's index signature that matches its name, since that source may overwrite it, where tsc leaves the field alone | 1 | 1 | row object-assign-index-source for Object.assign; TypeScript's for a spread |
| spec §1.2 the cycle runs through `typeof f`, which names `f` before its declaration, rejected on line 27 | 1 | 1 | TypeScript's |
| spec §1.2 the cycle runs through `typeof mul`, which names `mul` before its declaration, rejected on line 20 | 1 | 1 | TypeScript's |
| spec §1.2 tuples have no rest elements, so an array literal that spreads an array is an array, and each binding reads the union of its elements | 1 | 1 | feature tuple-rest |
| spec §1.4 a method's parameters are compared contravariantly, where tsc compares them both ways, so a `Map` of the entries' union would not fit the annotated `Map<AppType, AppStyle[]>`; the expected type stands as the binding instead | 1 | 1 | row method-parameter-variance |
| spec §1.6 (SUB-2074) permits redundant ?? with a warning so defensive agent code can run; TypeScript reports TS2869 | 1 | 1 | TypeScript's |
| spec §1.6 `JSON.parse(s)` returns `unknown`, which an `as` cast gives its type | 1 | 1 | the prelude's signature (O-113) |
| spec §1.6 a `toString` member must return a string, since `String(x)` and interpolation call it | 1 | 1 | row to-string-shape |
| spec §1.6 a guard doesn't narrow a later read of a getter, since each read may return a different value | 1 | 1 | row path-narrowing-across-calls; the read itself is TypeScript's |
| spec §1.6 destructuring is only in declarations and parameters, so we reject this assignment as an invalid target | 1 | 1 | TypeScript's |
| spec §1.6 there is no `Function` type, so `typeof x === "function"` keeps `T`, where tsc gives `T & Function` | 1 | 1 | row no-function-type |
| spec §1.7 (SUB-2074) named capture values include undefined for groups that did not participate; TypeScript lib types omit that runtime possibility | 1 | 1 | row match-array-elements |
| spec §1.8 `catch (e: Error)` is the explicit catch-all (an `Error` subclass annotation filters), where tsc allows only `any` or `unknown` | 1 | 1 | row catch-binding-error |
| spec §2.2 a method reference without a call is not a value | 1 | 1 | dropped method-reference-value |
| spec §2.2 privacy is module-scoped, and this read of the `private` parameter property is in its module | 1 | 1 | TypeScript's |
| spec §2.2 privacy is module-scoped, so a subclass in the same module may redeclare an inherited `private` field with a type assignable to it | 1 | 1 | TypeScript's |
| spec §2.2 statics live in their own namespace and share no slot, so a subclass may redeclare an inherited static | 1 | 1 | TypeScript's |
| spec §2.3 a literal checked against an interface with methods is typed as the interface; a function-typed field declares a method | 1 | 1 | row nominal-method-interfaces |
| spec §Appendix there is no `intrinsic` keyword, so `intrinsic` is an ordinary name | 1 | 1 | row absent-globals |
| spec §Excluded-Features `Symbol` is excluded | 1 | 1 | row absent-globals |

## 3. Upstream's fixtures that expect an error TypeScript does not give (I-682)

106 fixtures and 2 diagnostic snapshots of upstream's expect an error, and
this compiler accepts the program. Each has its reason in
`conformance/upstream/ledger.tsv`. Upstream's SUB-2691 restates them in
TypeScript's terms.

**Of an approved row (62):** the row rejects what is unsound, by its own text,
and the fixture's program is outside it.

| Row | Cases | Among them |
|---|---|---|
| `narrowing-across-calls` | 40 | `binding_scope/captured_write`, `bitwise/live_values`, `expect_error_initializer_captured_mutation` and 37 more |
| `to-string-shape` | 7 | `classes/expect_error_to_string_signature`, `expect_error_interface_to_string_property`, `expect_error_interface_to_string_signature` and 4 more |
| `cast-targets` | 4 | `casts/expect_error_as_host_backed_interface`, `json/parse_into_recursive_interface`, `records/record_recursive_interface_error` and 1 more |
| `never-type-argument` | 2 | `generics/expect_error_class_never_type_arg`, `void_nested_argument_does_not_hide_never_error` |
| `no-evolving-any` | 2 | `array_literal_mixed_element_reads_before_growth`, `expect_error_evolving_nested_loop_read_before_growth` |
| `product-intrinsics` | 2 | `json/expect_error_let_json_parse`, `json/expect_error_partial_json` |
| `cast-erased` | 1 | `utility-types/expect_error_cast_to_generic_utility` |
| `class-forms` | 1 | `classes/expect_error_static_accessor` |
| `generic-function-expressions` | 1 | `expect_error_nested_function_generic` |
| `path-narrowing-across-calls` | 1 | `narrowing/expect_error_field_with_every_member_ruled_out_is_not_never` |
| `tuple-element-order` | 1 | `expect_error_tuple_sort` |

**Of a row the operator dropped (45):** TypeScript's behavior was chosen.

| Row | Cases | Among them |
|---|---|---|
| `nested-function-tdz` | 7 | `expect_error_nested_function_reads_local_below`, `expect_error_nested_function_used_before_capture`, `expect_error_nested_function_used_before_sibling_capture` and 4 more |
| `front-end-limits` | 6 | `expect_error_class_chain_limit`, `expect_error_optional_chain_limit`, `expect_error_syntax_nesting_limit` and 3 more |
| `annotations-required` | 3 | `expect_error_later_module_variable_inferred_type`, `generics/expect_error_generic_contextual_closure`, `diagnostic_snapshots/b4_missing_return_type_help` |
| `front-end-grammar-gaps` | 3 | `errors/new_no_parens`, `imports/errors/export_list`, `narrowing/expect_error_user_guard_in_alias` |
| `for-init-capture` | 2 | `destructuring/expect_error_for_initializer_capture`, `loops/errors/expect_error_for_pattern_declarator_capture` |
| `generic-function-inference` | 2 | `generics/expect_error_generic_callee_still_inferring`, `interfaces/expect_error_generic_callable_alias_base` |
| `instanceof-unrelated` | 2 | `classes/expect_error_instanceof_unrelated`, `generics/expect_error_class_instanceof_impossible` |
| `override-compat` | 2 | `classes/issue_2488_required_before_rest_error`, `expect_error_void_override_of_value_method` |
| `self-applied-utility` | 2 | `utility-types/expect_error_recursive_alias`, `utility-types/expect_error_self_referencing_interface` |
| `type-query-order` | 2 | `expect_error_later_module_variable_annotation_names_later_value`, `local_types/expect_error_local_type_typeof_local` |
| `unknown-condition` | 2 | `unknown/expect_error_and_or`, `unknown/expect_error_truthiness` |
| `case-clause-early-write` | 1 | `expect_error_switch_later_clause_writes_shadowed_name` |
| `compared-operand-write` | 1 | `undefined_narrowing/expect_error_effectful_undefined_guard` |
| `duplicate-case` | 1 | `switch/errors/expect_error_switch_duplicate_case` |
| `empty-body-result` | 1 | `errors/no_return_closure_under_union_return` |
| `finally-jump-narrowing` | 1 | `narrowing/expect_error_flow_finally_break` |
| `generic-defaults` | 1 | `generics/expect_error_constraint_defaults` |
| `mapped-built-in` | 1 | `utility-types/expect_error_invalid_instantiation` |
| `namespace-function-value` | 1 | `imports/errors/namespace_member_as_value` |
| `narrowed-key-path` | 1 | `narrowing/dropped_index_path_hint` |
| `nested-destructuring` | 1 | `destructuring/expect_error_nested` |
| `plus-no-coercion` | 1 | `expect_error_string_plus_nullish_object` |
| `string-escapes` | 1 | `diagnostic_snapshots/b4_unknown_escape_help` |

**TypeScript's, with nothing to decide:** `expect_error_array_from_keyed_array_like`, which is an argument of a type
that TypeScript's own signature takes.

## 4. For the operator

### Undecided rows

**Decided by the operator on 2026-12-28 (D-1448), "apply your recommendations":**
each row below is `Planned` or `Dropped` in `divergences.md`, whose **Decided** text
stands where it differs from the recommendation here. The list is kept as it was put.

The `Proposed` rows of `divergences.md`, each with its program there. TypeScript's
behavior stands until one is built. "Build"
is the row's own proposal.

**Decided on 2026-12-28 (D-1448), as recommended here;** each row's **Decided** text
in `docs/divergences.md` stands. PRF-112 built the relations and guards, PRF-157 the
copies, PRF-159 the narrowing, and PRF-158 the rest (D-1329). Before the decision PRF-112 ran each row's
program again at `948e47b83`, through this compiler and the pinned back end, and by
Node: every hole and every refusal stood as its row recorded it, but for two rows
restated below, `void-union-instantiation` and
`discriminant-narrowing-across-calls` (D-1328). The rows by
what is recommended, as the operator was asked:

- **Build (25).** Copies: `instance-rest`, `interface-function-property-spread`,
  `built-in-subclass-spread`, `object-assign-held-instance`, `generic-mapped-copy`,
  `object-assign-index-source`, `object-assign-inferred-source`,
  `object-assign-member-leftover`. Declarations, calls and reads:
  `definite-assignment-field`, `closure-unassigned-read`, `method-write-by-call` (for
  `Object.assign`), `catch-block-function`, `optional-spread-last`,
  `tuple-rest-moved-elements`, `spread-normalized-member`. Narrowing:
  `boolean-comparison-truthiness`, `later-operand-write`,
  `negated-chain-condition-narrowing`, `switch-equality-overlap`, `void-object-test`.
  Relations: `routed-primitive-view` (its first part),
  `empty-object-at-generic-partial`, and the three relaxations
  `guard-constraint-variance`, `narrowed-reference-own-type` and
  `guard-by-unknown-function`.
- **Keep TypeScript's (9).** `written-undefined-copy`, `void-union-instantiation`,
  `optional-width-of-spread-literals`, `prelude-interface-variances`,
  `overload-return-either-way`, `expanding-relation-assumption`,
  `clause-or-finally-error-flow`, `discriminant-narrowing-across-calls`,
  `index-signature-method-read`.
- **Another plan row's (2),** to answer with these: `filled-array-element` (build,
  PRF-065) and `guard-drops-member` (build, PRF-133).
- **I-776:** keep the residue (below).

The two of the first group that reject the most right programs, as their texts
stand: `closure-unassigned-read` (`let stop: () => void; const end = () => stop();
stop = start(); end();` assigns before the call) and `definite-assignment-field` (a
field that an `init()` sets).

| Row | The hole | PRF-010's recommendation |
|---|---|---|
| `definite-assignment-field` | `x!: T` of a class field that nothing assigns reads `undefined` | build, as O-03 does a `let x!: T`; it rejects a field that a method sets (built by PRF-158) |
| `closure-unassigned-read` | a closure reads a `let` before its first write | build with `definite-assignment-field`, of the same kind; it rejects a `let` assigned before the closure is called |
| `instance-rest` | `const { x, ...r } = i` loses an instance's methods | build: the spread's rules (O-118, O-134, O-169, O-182) at a rest |
| `interface-function-property-spread` | a spread of an interface whose method is a function property | build: O-182's rule |
| `built-in-subclass-spread` | `{ ...new E2("m") }.message` of a class that extends `Error` | build: O-134's rule |
| `object-assign-held-instance` | `Object.assign({}, p).m()` of an instance held at an object type | build: O-182's rule |
| `generic-mapped-copy` | `{ ...t }` of a `Partial<T>` whose `T` may be an array | build: O-133's rule |
| `object-assign-index-source` | `Object.assign(c, m)` of a `Record` onto a named member | build: O-174's rule |
| `object-assign-record-source` | `Object.assign({ z: "a" }, m)[k]` of a `Record<string, number>` gives the `"a"` | build: D-1411's type, as of an array (PRF-145) |
| `setter-only-in-test` | `"w" in p ? p.w : 5` of a `W` with a setter alone of `w` gives an `undefined` | TypeScript's: a rule would refuse each right use at the union (PRF-145) |
| `object-assign-inferred-source` | a source's property that a call or a function gives, which was inferred alone | build: O-174's check over the call inferred again |
| `object-assign-member-leftover` | a member of a union over another that lacks an optional property | build, with the spread of the same |
| `written-undefined-copy` | `{ a: 1, ...o }` of `o = { a: undefined }` | keep TypeScript's: a rule would reject `{ ...defaults, ...options }` |
| `optional-spread-last` | `opt(...short)` of a tuple of optional elements into a union of rests | build: STC0091 (built by PRF-158) |
| `void-union-instantiation` | `void` in a union that an instantiation makes | keep TypeScript's (PRF-112): the row's first program is an error since O-254; what is left needs a `T extends void` or a `T["v"]`, which is rare |
| `optional-width-of-spread-literals` | `{ ...c }` at a type whose optional member `c` holds unlisted | keep TypeScript's: it rejects `f({ ...defaults, ...overrides })` |
| `prelude-interface-variances` | `Iterator<Dog>` as `Iterator<Animal>`, then a write of its result | keep TypeScript's: rare, and the rule needs the prelude's variances measured again |
| `method-write-by-call` | `Object.assign(b, { m: … })` writes a method at a wider type | build for `Object.assign`; a generic setter names nothing (built by PRF-158) |
| `overload-return-either-way` | an implementation returns what its overload does not say | keep TypeScript's: it rejects the common implementation |
| `expanding-relation-assumption` | TypeScript assumes types nested three deep in one generic related | keep TypeScript's: the assumption is what ends the relation |
| `clause-or-finally-error-flow` | an error thrown by a call in a `catch` or a `finally` | keep TypeScript's, as O-198 and O-199 did |
| `catch-block-function` | `catch (e) { function e() {} }`, a `SyntaxError` in JavaScript | build, with O-183's family (built by PRF-158) |
| `discriminant-narrowing-across-calls` | a variable narrowed by its property keeps it past a call that writes the property | keep TypeScript's (PRF-112): O-136, whose rule it extends, was amended to keep TypeScript's narrowing (D-1015), and the program throws at the read as in JavaScript |
| `boolean-comparison-truthiness` | `c === true` of a `c` that is truthy and not `true` | build: O-212's rule |
| `later-operand-write` | `k = (s === null && (s = d) !== "")` | build: O-211's rule |
| `negated-chain-condition-narrowing` | `(!(q \|\| z))?.toString()` | build: O-206's rule |
| `switch-equality-overlap` | `case y:` of an object equal to one of another type | build: O-253's rule |
| `void-object-test` | `typeof v === "object"` takes `void` away | build: O-254's rule |
| `spread-normalized-member` | `(o \|\| { ...x }).b` where the spread holds a `b` | build, rare (built by PRF-158) |
| `tuple-rest-moved-elements` | `p.unshift(0)` moves a tuple's other elements | build with the lowering of such a tuple; no program runs so yet (built by PRF-158) |
| `filled-array-element` | `new Array(3).fill(0)` is `unknown[]` here and `any[]` in TypeScript | built (PRF-065, O-592): it accepts what TypeScript accepts, but rejects a later store of another type (`new Array(3).fill(null)`, then `a[0] = 1`), whose error names the repair `new Array<number \| null>(3)` (D-1391) |
| `filled-array-call` | `Array(3).fill(0)`, without `new`, is `unknown[]` here and `any[]` in TypeScript | built (PRF-321, O-885): as `filled-array-element`, for the call |
| `implicit-index-hidden-member` | `{ v: string }` that holds a `w: 5`, at `{ [k: string]: string }` | **dropped by the operator** (O-636, D-1481): a rule rejects a common way to pass a record (found by PRF-065, I-2005) |
| `routed-primitive-view` | a primitive that reaches an index signature's type through `{}` | build its first part: `{}` is not assignable to such a type; O-190's facts are then needless |
| `empty-object-at-generic-partial` | `{}` as a `Partial<T>` | build: rare |
| `guard-constraint-variance` | none: O-21 refuses `its.filter((i): i is { v: number } => i.v !== null)` | build (PRF-110): a relaxation, of a form programs often write |
| `narrowed-reference-own-type` | none: O-20 refuses `render(row)` past `row.every(…)` | build (PRF-110): a relaxation |
| `guard-by-unknown-function` | none: O-43 refuses `v.every(is)` of a parameter `is` | build (PRF-110): a relaxation |
| `index-signature-method-read` | `x[k]` of an `X = number[] & { [k: string]: number }` at `"push"` is the method | keep the program, as its row proposes (O-378): the read throws a `TypeError` here (built by PRF-158) |
| `guard-drops-member` | a guard's `true` leaves out a member of a union that may pass it | build (O-437, PRF-110); built by PRF-112 |

### A residue of an approved row (I-776)

Row `object-type-truthiness` (O-131) asks whether a primitive is assignable to an
object type, so a class whose `valueOf` tests a value of its own class is
circular: `class Chain { next?: Chain; valueOf() { return this.next ? 1 : 0; } }`
is TS7023, which the return type written out ends. **Recommendation: keep it.**
Only a type whose every member a primitive has is concerned, and a criterion
that avoids the cycle would no longer be TypeScript's relation (D-892).

### Built in this row, to know of

- **`empty-object-route-truthiness` (O-190).** The approved text gives an object
  type that a primitive may reach through `{}` the truth of a primitive. So
  `rec && rec["a"]` of a `rec: Record<string, V>` has the type `Record<string, V> |
  V`, and `(c.env && c.env["A"]) || "d"` is an error where a `string` is wanted;
  `rec?.["a"]` and `rec ? rec["a"] : "d"` are the repairs. The same truth reaches
  further: `if (!res.data) { return res.error; }` of a union told apart by a
  `data: Record<string, V>` keeps both members (test `res.data === undefined`),
  `if (!env) { return env; }` of a `Record | null` is no `null`, the `else` of
  `if (x)` keeps the record of a `string | Record`, `rec && Object.keys(rec).length`
  is no `number | undefined`, `rec && rec["a"] === "b"` no `boolean | undefined`,
  and `opts && opts[key]` of a generic `Partial<T>` or `Pick<T, K>` may be the
  options. `typeof` and type
  predicates keep TypeScript's answers, since the text does not name them and
  common guards would be errors (D-1209). `routed-primitive-view`'s first part
  closes the route itself, and the idiom would type check again.
- **`generic-update-write` (O-188)** rejects an update of a `never` too, as its
  text says: `for (let v of []) { v++; }`, which never runs.
- **`optional-member-width` (O-33)** now holds a value of `{}` at
  `Partial<Options>`, as at the same members written out (D-1210).
