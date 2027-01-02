# Architecture

What the compiler is made of, who owns each piece of state, and how code
reaches it. ARC-001 wrote this document and fixed the ownership model (D-050);
CLN-003 finishes it. Where the code still differs from the model, the
"Ownership today" section says so and names the issue that closes the gap.

## Pipeline

One compilation runs on one thread (D-005):

```text
ProgramInput ──> load ─────> bind ──────> check ──────> diagnostics
                 parse       symbols      types         typed AST (lowering)
                 resolve     flow graph   relations
```

| Phase | Code | Output |
|---|---|---|
| Load | `frontend/compiler` (Go `compiler.NewProgram`), `frontend/parser`, `frontend/scanner`, `frontend/module` | Parsed files, resolved modules, file order, program tables |
| Bind | `binder/` | Symbols, the flow graph, binder fields of nodes |
| Check | `checker/` (with `checker/display`, `printer/` and `pseudochecker/` for type display) | Types, diagnostics |

`docs/runtime-contract.md` is the boundary above this: inputs arrive in
memory, and what leaves a compilation is owned data with no reference into it.

### The API (INT-001, INT-018)

`compile` holds `TscFrontEnd`, this compiler as the engine's `FrontEnd`
(the trait of upstream's crate `submilli-front-end` at the contract pin,
D-224). Its parse is a `SyntaxTree`, which holds a parse's result (file id,
source, the module specifiers the pin collects for the file) because a
parsed file belongs to its program's `Ast`, which is not `Send` (D-093);
`imports` gives each non-relative specifier once in source order. Its check
infers against the request's declarations through `typechecker::infer`
(`infer` to `infer_package_checked`, the phase entry points below the
trait, with the engine's names, D-226) and returns the `TypedAst` with
every diagnostic, errors included (INT-026, D-235): the tree of a program
with errors is whole, its placeholders (`null` typed `Error`) where the
checker typed through its error recovery or a construct was refused, and
unfit to compile; `Err` only for a syntax error, a limit or an internal
failure. Submilli's rules and the classification of imports are the
engine's (D-225). A package is lowered as
a script is, its modules into one tree under upstream's mangled names, in
JavaScript's evaluation order (`lowering::module_set`, INT-007, D-716; a
module the root does not reach is evaluated by a test's import of it,
`lowering::evaluations`, INT-151, D-1128),
and its `PackageDeclaration` and module surfaces built from the tree
(`lowering::package_declaration`, D-718); `check_package` returns them as a
`CheckedPackage` with every diagnostic. Each step runs on a compile
thread of `COMPILE_STACK_BYTES` behind the one `catch_unwind`
(`compile_thread`, D-091), whose failures are `CompilerFailure::Unavailable`
as upstream's. `front_end` makes one `Program` of the caller's
sources over an in-memory file system (`memory_fs`, D-006) with `submilli`
mode's options and the global scope rendered from the runtime's
`PackageDeclaration`s (`global_scope`, INT-002, D-104): the request's or
the caller's, or for the command line the runtime's own (embedded,
`declarations/`);
the program resolves its imports by Submilli's rules (`modules`, INT-003,
D-135: a relative specifier by `ModulePath` to a module of the package, any
other to a package of the compile by its exact name, nothing else; the
pin's Node resolution stays the loader's default for `pin` mode only,
D-134; the command line resolves the same way over its file system, D-139).
It checks it through the per-program boundary, adds to the pin's
diagnostics of an unknown member or name their hints (`hints`, DIA-002,
D-830: the members and names in scope, ranked, the receiver's declaration,
the runtime's repairs and imports; of an unknown export, module or package,
DIA-006, D-843: the exports, the modules, the loaded packages and why a
specifier names nothing; a note naming each name the global scope's
renderer made in a message; of a call, an assignment and a value that may
be `null` or `undefined`, DIA-003, D-847: the callee's signature as
declared, the missing arguments, the field-level difference and the
expected type's declaration, the `?.`, `!`, `??` and guard repairs; of a
tuple read past its end, an index of no `number` type, a dynamic key, a
read before assignment, an uninitialized property and a cast of no
overlap, DIA-007, D-851: `.at(i)`, a pattern's default, the index's type,
the receiver's keys, an initial value, `| undefined`, the constructor's
assignment and the cast through `unknown`; the
command line the same), reports
the syntax gate's errors first (`gate`, PRF-001, D-856 to D-859: the
rows of `docs/divergences.md` §2 a syntax walk decides, and the
constructs of §3's Cargo features, `features`, that the build has off;
`Features::BUILT` in the product, every feature on in the lowering's
tests; the lowering runs as without the gate, and its refusals around a
rejected construct are dropped after it, those around a construct a
feature lifted noted), the
names only the checker may use, and the uses of `Date` but `Date.UTC`
(`unavailable`, STC0027, D-106, D-1108, with `name_place`'s reading of what a
name is read for), the import checks
(`modules`: STC0028 for a type-only package, STC0029 for a cycle) and the
rules of what an import binds and a script declares (`bindings`, INT-013,
each an operator decision since PRF-011, D-174: STC0032 for `declare` in a
script, O-86, and STC0033 for an export of a forgiven prelude import, O-110;
every other import and export binds what TypeScript binds), the generic
function values whose type arguments cannot reach them (`generic_conversions`,
INT-048, D-326: STC0036 for the forms of row `generic-value-conversions`,
O-141, with the reading of a generic value's root conversion and its slot
that the lowering shares; and its `higher_order`, INT-051, D-347, the
reading of a call whose type arguments are free at it, where its result is
given one instance or held, which the rule and the lowering share), the
class forms TypeScript types otherwise than JavaScript runs them
(`class_rules`, INT-068, D-431: STC0037 for rows `super-call-value`,
`new-target-function`, `super-object-literal`, `computed-name-key`,
`accessor-half-redefinition`, `static-method-value-this` and `this-spread`,
O-152 to O-158, with the readings of those forms the lowering shares;
since INT-078 also `setter-over-getter`, `static-this-construct`,
`super-write-narrowing`, `this-mapped-spread`, `super-write-below-setter`
and `abstract-this-construct`, O-159 to O-162, O-166, O-167, whose reading
of `new this(…)` the lowering shares in `this_construct`) and
a write to a built-in namespace's member (`namespace_rules`, INT-054,
D-433: STC0038 for row `builtin-namespace-write`, O-151) and a pattern's
read TypeScript types `any` while its type is circular (`pattern_rules`,
INT-076: STC0039 for row `circular-pattern-read`, O-171; since INT-104,
D-1656, TypeScript's own check of the part of the default around the read,
asked again before any rule at the names' types, `Checker::check_anew`,
decides it, and gives the rules and the lowering the facts of a sound one) and the length
form of the `Array` constructor (`array_rules`, INT-122, D-680: STC0040 for
row `array-length-constructor`, O-180, but for the form `.fill` fills at once,
whose reading the lowering shares in `filled_length`, INT-154) and the array methods whose types a run
does not keep (`array_rules/methods`, PRF-007, D-1026, D-1029: STC0089 for row
`flat-static-type`, O-140, and STC0092 for row `tuple-mutators`, O-123) and a
spread argument whose length decides which parameter takes a value
(`spread_rules`, PRF-007, D-1030: STC0091 for row `spread-position-shift`,
O-145) and a computed name that may be a member of the object literal which its
value is not of (`computed_key_rules`, PRF-397, D-2040: STC0677 for row
`computed-key-over-member`, O-993; since PRF-472 a key whose type lists its
names too, for row `computed-key-of-a-union`, O-1137, D-2134, and the spread of
a value of an index signature, STC0731 for row `record-spread-over-member`,
O-1138, D-2135) and the reads of a member a value may lack
by its type and JavaScript may find (`absent_member_rules`, PRF-007, D-1031: STC0093 and STC0094 for rows
`literal-computed-key`, `literal-inherited-member`, `literal-spread-member`,
`literal-normalized-member` and `optional-inherited-member-type`, with the
reading of a literal's missing property the lowering shares; since PRF-008 a
read of a setter alone too, STC0118 for row `setter-only-read`, O-120, D-1070;
what a cast or a generic makes of one, `absent_member_rules/setters`, D-1299)
and the rows of a class's declaration and its receiver
(`class_declaration_rules`, PRF-008, D-1069: STC0113 for row
`this-outside-class`, O-60, STC0114 for `interface-merging`, O-73, STC0116 for
`static-field-init`, O-08, whose readings the lowering shares), of a default
export (`module_rules`, PRF-008, D-1068: STC0115 for row `default-exports`,
O-74) and of a `toString` or `toJson` no conversion calls (`conversion_rules`,
PRF-008, D-1067: STC0117, a warning, for row `to-string-shape`, O-17) and the
reads and calls this
profile's flow analysis takes otherwise (`narrowing_rules`, PRF-028, D-989:
STC0079 to STC0081 for rows `stable-predicate-reference`,
`getter-narrowing`, `closure-assignment-extent`, `declared-never-calls`,
`self-referencing-iife`, `narrowed-this-member-write` and
`narrowed-view-member-write`, O-37 to O-39, O-173 and O-195, that of a `this`
by the criterion the lowering shares, and that of a getter's read taken at its
type before the test by one it shares too, `getter_reads`, PRF-031, D-1010; each read against the
pin's narrowed type, a finding only where its use needs that type) and the type
predicates a function writes, held to its body (`predicate_rules`, PRF-006,
D-1012: STC0082 to STC0084 for rows `user-predicates`, `guard-false-branch` and
`assertion-predicates`, O-43, O-138, O-139: the flow type at each `return` as
`getTypePredicateFromBody` asks it, and the tests of the value's members,
`predicate_rules/members`, where nothing the body calls may write them,
`predicate_rules/writers`, the names of conditions followed back through the
flow by what is supposed of them, `predicate_rules/members/supposed` (and
`members/assigned`, which names keep an outcome: a flag, a count, a list of what is
wrong; D-1438, D-1439), the loops over the elements, `members/elements` and
`members/indexed` (D-1440), the ways through a `finally`, `members/finally`
(D-1473), which object a write is of,
`predicate_rules/writes/objects` (D-1471, D-1472), and the
`catch` past what throws nothing left out, `predicate_rules/throws`, D-1358 to
D-1361 and D-1476, where what may be missing is asked by `predicate_rules/missing`, D-1561 to
D-1745, and the condition that a call asserts is a test, as `copy_rules` and
the lowering take it too, `asserted`, and the `never` that such a test
leaves of what has changed since is asked, `predicate_rules/stale`, PRF-134, D-1802, with STC0088 for a guard TypeScript infers of a
parameter with a default, which its body does not show, row
`inferred-guard-default`, O-207, PRF-033) and the writes through a cast (`cast_rules`, PRF-006:
STC0087 for row `cast-write-target`, O-150), projects
the pin's
diagnostics onto the contract's `Diagnostic` with the caller's file ids
(D-096), and lowers the checked program (`lowering`); the lowering decides
one rule itself, before it lowers anything, as its criteria are its own: a
read that may hold the missing value of a read stored into a place
TypeScript narrows (`lowering/stored_reads`, INT-141, D-779: STC0041 for
row `missing-read-storage`, O-137), in rounds to a fixed point, as a read
taken into another such place is a store in turn (INT-145, D-810). Where
TypeScript infers a type from such a read, the lowering stops before it lowers
anything and `front_end::check` checks the same loaded program again, by a new
checker that types those reads `T | undefined` (`lowering/retyped`, INT-147,
D-1238; four checks, and more while they take no more
together than one may, D-2114), keeps the first check's TypeScript errors, and
makes a later check's new ones the rule's. A program that compiles, whose
locals or arrays declared empty hold such reads, is tried so too (`lowering/trials`,
INT-148, D-1278), and only the reads that give an error, or change what a package
declares, stay as they were: they are searched for by halves, from the reads whose
inferred types reach the error (`lowering/inferred_flow`), in twelve trials at most
(INT-262, D-1760).
A program whose check typed a read of an `Object.assign`'s value wider than
TypeScript does is checked once more by TypeScript's reads alone, and, where
that finds an error of an assignment or of a circular type that the program's
own check has not, a last time with it among TypeScript's errors
(`typescripts_errors`, D-1626). Before either, a check that guessed what a write
by a key puts into such a value, as the type that tells was being inferred, is
followed by one that is told, whose own types then show whether that holds
(`Checker::values_for_another_check`, D-1686; five more at most). The command
line's check (`command_line`) does so too.
Beside the rule, `lowering/stored_locals` takes the reads of a local that holds
a stored read (D-1239) and `lowering/stored_texts` says which `JSON.stringify`
that gives no text is a store (D-1240). And it
reports, as it lowers, a cast it would check whose target the run time cannot
test (`lowering/casts`, PRF-006, D-1013: STC0085 and STC0086 for rows
`cast-erased` and `cast-targets`, O-40). A
program failure is one `CompileError`.

### The typed AST (INT-004)

The checker records, while it checks, what the lowering needs: one named
recording point, `Checker::record_expression` at the end of
`checkExpression`, fills the checker-owned `TypedFacts`
(`checker/typed_facts.rs`, D-156) with each expression's type, the
contextual type it was checked against, a reference's symbol and declared
type (the one its links hold, or, for a parameter declared with a type
whose links hold none, a context-sensitive function's, the one its check
read, D-313), and a call's signature; `pin` mode records nothing. A node's record
and its operands' are of one check, though the pin checks an expression
more than once: the table follows the checks in progress, a check under
its parent's is part of it and its records reach the table together, and
a check from outside its parent's records nothing where a check of the
parent recorded the node; a returned expression has the record of the
check its function's return type was inferred from (D-230). Tests audit
that property: with the checker's `test-support`, which only
dev-dependencies turn on, each record keeps the type its check got from
each operand, and the lowering fails where one is not the type of that
operand's record (`TypedFacts::mixed_record`). The facade's
`lowering` reads those facts and the syntax, never checking again, and
builds the contract's `TypedAst` of a script: `script` (the walk, the top
level, names, spans from the syntax tree and the typed-tree height the back
end checks), `statements`, `loops` (`while`, `do`…`while`, `for`, `for…of` by
the `ForOfKind` its value's lowered type decides, `for…in` as upstream's
parser lowers it, the object held and `Object.keys` behind a nullish
guard, a head outside the loop written from a fresh `const`; INT-022,
D-360; a `let` without an initializer, `undefined` in a slot of its type
with `undefined`, its reads viewed as the checker's type, is `script`'s),
`switches` (`switch` as the contract's `Switch`, each clause's body a block,
an expression label compared with the discriminant held in `#switch_<n>`,
a clause that runs into the next as the dispatch of its place into
`#case_<n>` and a run of the clauses from it in a frame of `break`, a use
of a clause's name outside it the shared form's, and `exhaustive_switches`
and `unmatched` by TypeScript's criteria; INT-055, D-367, INT-072),
`guarded` (a local whose use may run before its declaration: a name of a
case block a use outside its clause needs, declared around the `switch` of
the shared form with its flag `#ready_<n>`, and a loop head's name a
closure of its iterated value reads, in a slot `#head_<n>` whose flag
nothing sets; a use that may run before the declaration tests the flag and
throws `ReferenceError`, where JavaScript checks the binding; one walk of
the script finds the constructs; INT-072, D-453),
`exceptions` (`throw` of a value of any type and `try` with its catch
clause, its variable of the checker's type in a scope around its block or
a temporary `#catch_<n>`, and its `finally`; INT-056, D-370),
`exports` (a script's module forms: an export-marked declaration lowered
as the declaration with upstream's entry in `exports`, a class's public
statics' first; an `export { … }` of the script's own names as upstream's
root-module specifiers; re-exports and side-effect imports of a package as
`imported_packages`; `export default` refused as O-74's rejection;
INT-025, D-447),
`labels` (labels and jumps, by the checker's targets: a labeled construct
a `break` names in a frame `switch (0)`, a jump that leaves no frame as
`Break` or `Continue`, any other by a flag `#break_<n>` or
`#continue_<n>` tested after each frame it leaves and held in
`#saved_<n>` through each `finally` it leaves through; INT-058, D-397),
`casts` (`as` and `<T>` as the contract's `Cast` of the checker's type,
checked unless TypeScript's assignability proves it (`is_cast_proven`: with
what the source says of the members the cast adds, `profile/cast_proofs`,
D-1892); a cast to the
operand's own type and `satisfies` as the operand in its place; the
refusals of row `cast-erased`, of I-116's instances and of a write
through a cast; INT-023, D-399),
`chains` (optional chains: each `?.` that tests a value TypeScript types as
maybe nullish holds it in `#chain_<n>` and tests it, `undefined` (`true`
for a `delete`) where it is nullish and the rest of the chain, by the
plain accesses' routes, on the held value viewed as present otherwise;
the type each step is read at while its chain is lowered, through
`Lowerer::expression_facts`; INT-062, D-403; a call's `?.` of a member
holds the member's receiver first, `#object_<n>`, which the call passes
as `this`, `CallClosure.receiver`, the rest of the chain from such a
call held inside an earlier `?.`'s rest, where the receiver is read;
INT-054, D-433; a variable that is a constant reference, not narrowed at
the `?.`, is tested and read again instead of held, `NamedValue`, so the
back end names it in the errors of the rest; INT-146, D-816; a value typed
with `null` that a read may leave missing is listed as one never nullish is,
INT-604, D-2167),
`dropped_results` (the type arguments the run time is given where nothing
but a dropped result names a type parameter: `unknown` for TypeScript's
`void`, by its own inference asked without the result; INT-604, D-2168),
`classes` (a class of the top level with no `extends` and no type
parameters: its entry built with the script's types, its
`TypedClassDecl` with its members' bodies lowered after the top level,
its static fields' initializers and `class_declaration_points` where it
is declared, its members read, written and called by the class route
(`FieldAccess`, `AssignField`, `MethodCall` of the class, a static's
global or function), `this` of a member and the class's `this` type,
`instanceof` of a class (of the script, of a package, and one the host
makes the objects of, `x instanceof Map`; of `Object`, the value's
`typeof` test in `conditions`; INT-071, D-730, D-731), a class of the
global scope read as a value (`ClassValue`, D-730); the refusals of the
class forms later parts lower; INT-024, D-414; static accessors as functions of the tree, static
blocks, static methods as values, optional methods, literal computed
names, keys of one name that is no literal, receivers viewed as a
class's instance; INT-066, D-424, D-425; optional static methods,
computed names of late-bound literals, a getter alone over a pair, static
methods named apart, `this` of a static member, narrowed `this` forms;
INT-067, D-427, D-428),
`class_keys` (an element of a class's instance or of a class by a key of
several names: the key's name tested over the members' reads, a write's
over their stores; INT-066),
`class_writes` (a member written through a value that holds instances of
several classes, or a class's beside other objects: a chain of `if`s on
`instanceof` of each class over the held receiver, each block the field's
write on the receiver viewed as its class's instance; INT-065, D-444),
`narrowed_this` (a member of a `this` narrowed to no subclass that its
class does not declare: the dispatch by class over the subclasses that
declare it, the rest `undefined`; INT-065, D-444),
`static_shadows` (a static field written through a subclass, the
subclass's own property behind a static accessor of its own, and a
static method a write names, held in a static field; INT-067, D-428;
written through `this` of a copy or through `super` in a static member,
each class the member runs on; INT-069, D-435; an own property over an
inherited accessor a `super` write defines, a redeclared field its
class's initializers may read early, present from its initializer, and a
method a copy's write lands on, held; INT-074, D-492; one that narrows the
inherited static, its getter checking the inherited value at the field's
type, and one over an inherited accessor, its setter running the
accessor's until present; INT-121, D-682, D-683),
`field_checks` (a field a subclass redeclares at a narrower type: its
`FieldNarrowingCheck`, upstream's choice of the test on the checker's
types, and of what its allowlist leaves out though its test tells it
apart; INT-121, INT-131, D-681, D-1202),
`outer_bindings` (a class's outer binding: the global of whether a class
whose static initialization may run code is defined, declared after its
last static initializer and read first by each use of its name outside
its body in code run when called; INT-121, D-684),
`static_copies` (a static method's or accessor's half's body for each
class it runs on: a copy of a member that reads `this` in each subclass,
its `this` that class, called through it, by name, `this` or `super`; a
static reached through a class, its nearest redeclaration, and the
redeclaration's read held at the checker's type in a declaration;
INT-069, D-435; INT-074, D-492),
`host_statics` (a static a class inherits from a built-in class that the
global scope renders as an interface beside its constructor's value,
`RegExp` and the `Temporal` types: the value's member, whatever names the
class; INT-132, D-1249),
`shared_arguments` (the arguments of a call in a copied static member that
read its `this`, each bound to a closure, so that the list of written
arguments the member's bodies share is each one's own; INT-132, D-1252),
`private_names` (a class's `#private` members, CD-028: each access names
the class that declares the name, its receiver viewed as that class; a
private static through a subclass's `this` throws; `#x in o`; INT-130,
D-746, D-747),
`auto_accessors` (an auto-accessor's private storage, named apart, and
its two halves; a static one's halves and their copies; INT-130, D-745),
`generic_classes` (generic classes: the instance of a generic class a
value of a subclass is, for the view of a union receiver; an element of
a class's instance by a key of a type parameter; a method's type
parameter of its class's name named apart; INT-064, D-437),
`inheritance` (a class's base, of the script or of the global scope:
`ClassExtends` of the entry and the declaration, the constructor a class
inherits, `super(…)` and `super.m(…)`, a member redeclared as another
kind refused, an abstract member no class implements refused;
statics through a subclass noted for `inherited_static_receivers` at the
expression `push_expr` makes, and the global chain past a base of the
global scope for the validator (`Externals::class_parents`); `abstract`
members in `classes`, flagged `abstract_member` with no body (CD-030,
D-733), and a class declared `abstract` as `abstract_class` (CD-043); a base the host makes the objects of (`class M extends Map`) and
its members through `super` (D-732); the type arguments of a `super`
call of a generic method (CD-026, D-734); INT-063, D-419 to D-423,
INT-071),
`patterns` (binding patterns: the statements that take a value apart, held
once in `#pattern_<n>` or in the parameter, the loop's `#element_<n>` or
the catch clause's `#catch_<n>`, each element read as the plain read of it
reads where the value's type reads it one way, defaults, holes, nested
patterns and rests; INT-057, D-373; the elements of a binding and of an
assignment pattern by their syntax, `PatternElement`),
`pattern_reads` (a pattern's computed keys and the reads its value
decides: the key held first, the element it names read as `o[k]` reads
it; `dispatch`'s chain over the held value; numeric names that are no
array index, an object literal's missing defaulted property, a kept
prototype method refused; INT-060, D-382; and, since INT-061, a key that
may name a member read by the literal its value is, a default of a read by
index of a value that may be a primitive guarded as its values read it,
D-390, D-391),
`pattern_steps` (an array pattern of a value that is no array, tuple or
string with something between its iterator's steps: the iterator held,
each element's step a `next()` into an array of the steps' values that the
elements read by index, the rest's steps a loop; INT-061, D-387),
`assignment_patterns` (assignment patterns: the value held, each element
written to its name, property or element, its receiver and key held
first, or taken apart by a nested pattern; a block as a statement, a
`Sequence` of the held value and the block as a value, a block of a
`for…of`'s body as its head; INT-059, D-378),
`expressions` (each with the type the checker
recorded), `narrowing` (a read the checker narrowed: the contract's
`Narrowed` around the plain read, cast to the type the checker recorded at
that read, with a binding of its own; no region is built, since the flow
walk says read by read where a narrowing holds; INT-006, D-228; a read
whose reference no binding of the tree roots, a callable of the global
scope, held in a `#narrowed_<n>` temporary and the held value narrowed;
INT-054, D-357),
`conditions` (`? :`, `??`, `typeof` beside a tag and as a value, `x!`,
and a `&&`, `||` or `??` whose right operand TypeScript leaves out of its
type, which is its left operand alone only where that makes its own value),
`stale_reads` (which values may be of another type than TypeScript's, an
operand held to its type or to the primitives, or converted, where the
lowering converts by the static type; PRF-034, D-1021),
`held_elements` (the elements of an empty array, which TypeScript types `never`
and the array's holder otherwise: a read of a record that may find one is at a
type that any value is of and carried to TypeScript's, where the checker asks
the places that take it; a template's part and a key are converted, a `?.` tests
it, and so does a `throw`; INT-574, D-2198, D-2199),
`ruled_out` (the values TypeScript rules out by the truth of a `!` whose
operand may be missing or stale: a pass over the script before the lowering
gives the `!`, the operators over it, the locals, and the functions nothing but
calls by name take, the types they have where it is a `boolean`; a value not of
its place goes there as a `never`, and is tested only where it is called or
iterated; out of a generic function, each type parameter of it is an
`unknown`; INT-161, INT-148, INT-467, D-1046, D-1280, D-1823),
`literals` (object, array and tuple literals: an object's members in
source order and its fields' origins in canonical order, a spread's
properties as sources of their own, a computed key's literal built by
name; INT-019, D-242; a spread's fields TypeScript's spread type of its
value, and a literal of no object type built by name as `{}` and viewed
as the checker's type; INT-032, D-269; a method a property that holds its
closure, the literal built with upstream's layout, whose shape the tree
collects; INT-039, D-351), `receivers` (`this` outside a class and `this`
parameters, which O-60 rejects, refused under `class_declaration_rules`' error;
INT-039, D-351), `function_values` (callables read as values: a function
of the global scope and a method of an interface of static dispatch as
their `FunctionRef`s, an intrinsic as the function of the tree that calls
it, a method read off a value's prototype as the closure that throws
JavaScript's `TypeError` where the read is only tested; INT-052, D-353;
a member of the global scope named inside parentheses and after the
operands of commas, read after those operands; INT-054, D-357),
`elements` (fields and elements read and written:
`FieldAccess`, `IndexAccess`, `AssignField`, `AssignIndex`, a key of an
object type by its property name; a read the flow walk narrowed, which the
checker's record tells by the type it asked the walk with, is a
`Narrowed` around the plain read, of the reference's path, INT-030,
D-243, D-248), `dispatch` (a member that is not one interface's own for
every value of the receiver: its values grouped by `typeof` tag, each
class's instances a group of their own tested by `instanceof` of the class
(a subclass's before its bases', INT-065, D-444), a
primitive at an object type among them, a call of an array's or a byte
array's method beside another object's told apart by `Array.isArray` and
`instanceof`, every other member of objects that reach it in two ways read
by its name (INT-131, D-1198), each group's read or call, and,
for several, the receiver and arguments held in temporaries and a
`Ternary` chain on the tag; a member of an intersection's part through
the part's view, a part of a type parameter's or a generic
intersection's base constraint through one view of the value, and a
branded primitive's brand as `undefined` (its type in `submilli` mode
since PRF-027, row `brand-member`), and a call of one as a call of
`undefined`, JavaScript's `TypeError`; a generic method of several groups
at the call's type arguments; INT-030, D-248, D-262, D-270, D-301; a
group's call of the held field function passes the held receiver as
`this`, `CallClosure.receiver`, a field held at an interface with a call
signature viewed as the signature's function type; INT-054, D-433),
`callees` (calls a value's type decides: a value of a union of function
types cast to the checker's union signature, a value of a type
parameter viewed through its bound, then a `CallClosure`; a union with an
interface's call signature through `Object`'s call signature on the
value; INT-042, D-301; a value of an intersection of one function type
and object types viewed as its function part, a generic intersection by
its constraint's generic call signature, a union the contract reduces to
a type parameter through its bound, INT-053, D-355),
`parameters` (optional, defaulted and rest parameters of the script's
functions, closures and nested functions: each a slot of its declared
type with `undefined` where a call may leave it out, a defaulted one's
default run before the body in the parameters' initializations
(`parameter_default_prologues`, `parameter_inputs`,
`parameter_initializations`), its reads at the checker's type; a rest
parameter of a tuple's type holds the tuple of the written arguments,
one through an alias of an array the array; the calls'
binding of arguments is `calls`' `bind_arguments`, `bind_by_function_type`;
INT-037, D-305; INT-044, D-315),
`spreads` (spread arguments, bound by their positions at run time: into
the rest parameter its array's `Spread` elements, at a fixed parameter's
position the array of every argument read by position and the rest its
`slice`, into no parameter the authored arguments alone, `JSON.stringify`'s
positions, with the pin's arity as the defence; INT-044, D-315),
`keyed` (elements by keys and receivers only the run time decides: a key
of a string type by the number its name is, an element of a union by the
way its values read one (a group's intersection through its indexed
part), an intersection's indexed part, a type parameter's value by the
key's name; a key of one literal type that is no literal runs after its
held receiver; a key whose values may name a member tested by its name,
each member and the element read on the held receiver; INT-031, INT-033,
D-262, D-270), `strings` (a template and `+` that TypeScript types
`string`: a concatenation, each substitution and each primitive operand
that is no string converted by the runtime's `ToString`, the string beside
it held to its type, an operand that may hold an object left to the addition; INT-020, D-274, D-275), `assignments` (the writes of a
name: `=`, the compound and logical assignments, `++` and `--`, as a
statement the assignment, as a value a `Sequence` that holds the value,
`x++` a `PostfixUnary`; INT-020, D-274; an update of a `number | bigint`
by the value's `typeof`, INT-034, I-189), `member_writes` (the writes of
a property or an element in an expression: the receiver and a key that
is no literal held first, which every lowering of those nodes then reads,
so the target's read and write are the routes' own; a `Sequence` in every
position; INT-034, D-277), `deletes` (`delete` of an optional
property: a `DeleteField` of the receiver as it is, by the checker's
`Optional` flag of the resolved property, a key of one literal type run
after the receiver while it is held; INT-035, CD-009, D-310), `refused` (what of INT-045 no tree holds, D-319: a read or a type of the `arguments` object, which O-59 rejects, refused with the rest parameter's repair until PRF-013; a function with properties, which O-84 rejects, refused at its name with the repair until PRF-013, INT-053, D-355; a value of the type of a tagged template's strings, `TemplateStringsArray`, which the contract has no type for, owner EXT-001, D-341), `templates` (tagged templates, INT-045, CD-016, D-341: the call of the tag with the site's `TemplateObject` first and the substitutions after it, through every call path by the call's arguments, `Argument`, `call_arguments`, and its callee, `callee_of`; one node a site, which the validator holds), `higher_order` (higher-order inference, INT-051, D-345, D-347: a call whose generic result TypeScript infers from a generic argument, `pipe(id)`, lowered at the one instance its result is given where it is used, a call's callee through parentheses, a `!` or a comma, a conditional callee's branch or a flow to a plain function type, with every type inside the call the checker's instance at the instance's type arguments, `at_instance` with a mapper of the result's type parameters, `instance_mapping`, but those a generic function type or closure inside binds again, and memos of its own; held as a generic value, or at a generic type whose own type parameters it infers, the defence of row `generic-value-conversions`' STC0036, whose reading it shares, `generic_conversions::higher_order`), `overload_sets` (the value
of a package's overloaded function, INT-125, CD-035, D-1398: the
intersection of its signatures' function types; a call viewed as the
resolved signature at the call's arguments, or by `Object`'s call
signature; a generic one received as the first signature that fits, D-1399),
`ruled_values` (the value of `Array.from` and `Object.assign` where the rules
of their calls would not see it, refused, D-1401),
`generic_values` (generic function values, INT-038, D-323: a
generic function type written, by fresh names (one per type parameter,
`generic_parameter_names`), wherever it is since INT-049 (D-328: inside
other types, declarations, type arguments and runtime tests; a flow of a
value that holds one refused past the rule's walk,
`check_nested_generic_flow`, by `held_generics`, the validator's check too;
since D-339 fail-safe: a value that may hold a generic function type is
written as it is only at a flow `generic_conversions::flow_place`
recognizes, refused at any other; since INT-594, D-2144, a type of the
runtime's own inside a named one holds what its type arguments do);
the memos put aside while a generic
signature's or a generic closure's type parameters are named; a call's
type arguments; a value's conversion where it flows, to the plain function
type its contextual type is as `InstantiateFunction` at the type
arguments of the checker's `instantiateSignatureInContextOf`, once for a
value made of parts, or to a generic type of its type parameters by
position as it is, as `generic_conversions::root_conversion` reads it; since
INT-048, D-326, a conditional callee's generic branch at the call's type
arguments (with `callees`), an interface of one call signature, a union of
function types, a cast, and an assignment whose value is read, its write
converting the held value, `assignments`' `#instance_<n>`),
`instantiated_parts` (an instantiation expression of a value that is not
one generic function alone, INT-101, D-1706: beside values of other types,
held in `#generic_<n>` and told apart by its kind; beside other parts or
members, instantiated and viewed as the whole instance), `closures` (arrow functions, function
expressions and the functions a block declares (generic ones with their
own type parameters), each a `Closure` of the
checker's type of the function with a frame of its own; a function
expression's receiver and name and a recursive local `const`'s name in
their side tables; a nested function's binding a `let` that opens its
block, its closure assigned right after the block's bindings, but for one
that reads an enum of the block declared after it, itself or through a
function of the block it names (which the closure's own lowering, done
before the block's statements, tells), assigned once the enum is declared
and its name refused before then (EXT-001); a variable a closure uses
before its declaration, a global or a local of a block around it, used by
its name (CD-014, INT-040, D-312); the walk's state in `ClosureState`;
INT-021, D-281), the types (below), `runtime_tests` (the table of
runtime type tests), and `validate`, which every produced tree passes.
Every read has the type the checker gives it. A narrowed read of a global,
of a captured local or of a property names its place (`narrowing`), so the
back end reads and checks the value again where a use needs the type, and an
operator keeps the right operand the narrowed type rules out (rows
`narrowing-across-calls` and `path-narrowing-across-calls`, D-1021). Where
TypeScript's narrowing is wrong in itself, the case is a row for the operator
(`narrowing-across-own-calls`, `coalesce-condition-narrowing`,
`coalesce-assignment-narrowing`, `optional-chain-condition-narrowing`,
`loop-incomplete-narrowing`, `case-test-assignment`, each decided and
built in the checker's flow walk in `submilli` mode by PRF-005,
PRF-026 and PRF-033), no rule of the lowering. What it cannot express yet is an STC0025 error at
the construct (D-154, D-157), whose place is a placeholder; a package's
modules lower by the same walk (INT-007). A program with errors is lowered too
(`covering`, INT-026, D-235): what an error covers is a placeholder or
refused with no error of its own, so the lowering adds no diagnostic to
the check's, and a construct refused for its syntax alone is reported
beside them. An error covers what holds it, a read of a name whose
declaration holds it where it decides that declaration's type (or holds
such a read, INT-076; by the value's type where the value decides it,
through loop heads, evolving `let`s and generic calls, INT-094), and
what an expression that only wraps the construct is reported at; a type
written through a refused alias is rooted at the alias, and a call of a
chain under TS2722 is lowered as its fix writes it (INT-094, D-557). The tree is tested on its own (D-167): the
parity crate hands it to upstream's back end (`capture`, `desugar`,
`codegen`) and runs the module, which must give the result each script
states; it is not compared with what upstream's front end would build.
A script states what the program means in TypeScript, JavaScript's
result. The lowering refuses nothing because of the back end (D-190):
where the pinned back end rejects a tree or runs it otherwise, the script
is listed in the parity crate's ledger of upstream defects
(`tests/lowering/upstream-defects.tsv`, read by `tests/common/ledger.rs`)
with its upstream issue and the failure the back end gives, and the gate
holds it to that failure, so the re-pin that brings the fix removes the
entry. Where a type TypeScript gives does not hold at run time, the
facade's `causes` (`test-support` only, INT-027, D-238) says whether a
program reaches one of the causes `docs/divergences.md` §7 names, each
detector from the recorded facts, the syntax and checker queries; the parity crate holds each
to its row's programs (`tests/causes.rs`) and runs a seeded differential
fuzz against node (`tests/fuzz.rs`), where a run that differs with no
detector firing is an unexplained cause.

What a script reaches in the global scope (INT-014, D-177) is read from
the declarations: the checker resolved the name (the recording point also
keeps the member a property access resolved to), and `declared` finds the
entry of the runtime's declaration behind the symbol through the global
scope's side table, once per declaration, and walks a symbol's list of
more than one declaration once per list: the
checker makes a symbol of its own for each member of an instantiated
type and each property of a mapped type, with the declarations of the
symbol it comes from, so nothing is kept by symbol (D-196). It keeps
what a call reads of its callee's parameters once per declaration
(`ParameterFacts`, D-182), so a call costs its arguments. `calls` lowers a call to the dispatch
kind the back end reads (`Call` of a package's function, `MethodCall` or
`GenericMethodCall` with the declaring interface, `IntrinsicCall`,
`GenericCall` of a script's generic function), with the omitted arguments
spliced from the parameters' defaults and the rest arguments packed. A call
of a function's value whose function may count its arguments passes the
written ones alone (`passed_arguments`, D-1833, D-1834). A checked cast to an
object type that names a type parameter tests a value that is no object of the
script's by its members (`member_casts`, D-1835).
Since INT-036 (D-291) it lowers the generic and type-guard members of
packages too: a package's generic function and its generic class's
constructor are a `GenericCall` (`function_call`), a method with type
parameters of its own boxes what its declaration types by a type
parameter and passes its own type arguments where upstream passes them
(`method_call`, `takes_type_arguments`: a program's or a caller's
interface, or a method its package lists in `runtime_generics`), a
call's type arguments are the ones the check resolved
(`call_type_arguments`), and a call of a type guard or of an assertion
carries the predicate of the signature it reads its callee as
(`call_predicate`; the script's own functions and closures have theirs
from `structures::signature_predicate`, written or inferred by
TypeScript);
`members` the reads (`GlobalRef`; a property by its interface's dispatch:
`InterfacePropertyAccess` of a getter or of a static interface's constant,
`FieldAccess` for an interface dispatched through a vtable; the view of a
value through its type parameter's bound). The validator is given what
the tree names outside itself (`Externals`).

The types (INT-005, D-200) are the checker's, written in the contract's
canonical forms; nothing is decided again. `types` is the walk: one
entry, `lower_type`, which bounds the depth at the contract's 512 levels,
counts the nodes against its 65,536, keeps each lowered type once per checker type (but one lowered inside an
alias's body that holds a reference back to it, which is that place's;
and a kept type that writes an alias out is not reused inside that
alias's body, so a type's form does not depend on what was lowered
first), and tells apart
the two ways a type stays outside the tree, one the contract cannot
express and one that names a declaration of the script that was refused
(whose error is the root);
`structures` writes unions, intersections, objects (each index signature
its own, CD-013), arrays, tuples, functions and template literals;
`operators` the types that stay generic (INT-017, CD-004): a mapped type,
a deferred conditional type and an intersection that is neither an object
type nor a refinement, each as the checker keeps it, with the variables
they bind named apart from the script's type parameters; `named` what has a name: an alias as the
label upstream writes around its body, a utility type over a type
parameter as the prelude's `AliasRef`, enums with their members' values,
and the interfaces and classes of the global scope by mangled name with
their type arguments, a reference costing its arguments and never its
members. `interfaces` builds an interface's runtime test: its members, its
call signature and its index signature from the checker's instance (as
`runtime_tests` reads a class's fields from the class's), so that a type
they name is lowered from a checker type and the test does not depend on
which statement names it first: the tests and the class tables are built
once, when the script is lowered, from the set of the tree's types in
the types' own order, with every instance the program's types bring
known; and the values other than objects that satisfy it
(a string, a number, an array, a `Map`) decided by TypeScript's
assignability, `Checker::is_type_assignable_to`, asked only of the
families whose declarations have every member name the interface needs,
and for a map each pair of candidates; what the lowering copies and asks is
charged to the program's work and memory (`kept_memory`, D-2112);
`Checker::begin_query`
(`typed_facts.rs`) starts the instantiation count of each such question
afresh, as each expression's check does. `runtime_tests` records the
tests of a type by the two rules of upstream's `record_runtime_type_test`,
one for a value's type and one for a type held inside another, with the
class tables beside them, bounded at 1,024 levels (chosen for the
documented 16 MiB stack, which a test holds). The tree's `shapes`
come from every type that enters it: an expression's, a global's, a
parameter's, a result's and a local's.

The script's own `interface`, `type` and `enum` declarations (INT-016,
D-214) are `declarations`': each is an entry of the script's package (a
`TypeSymbol`, an interface dispatched through a vtable), found before
anything is lowered (`ScriptTypes`, with the key, the type parameters, an
enum's values and whether an alias names itself) and then built from the
checker's types of its members into its `TypedTypeDecl` (an interface's
bases as written, and in its entry every member the checker resolves
through them, CD-005, INT-017); `declared`'s
`Library` answers a script's symbol or mangled name with its entry, so
`named`, `interfaces`, `runtime_tests`, `members` and `calls` read it as
one of the global scope. An interface declared more than once is one
entry and declaration, the first's, whose parts give their members and
bases in the source's order (O-73, INT-025, D-447). A type declared in a block is lifted under
upstream's key (`Name%<block start>[%<lifted>]`), with the function's
type parameters it lifts first in its declaration; a type of a lifted
alias is the type it names at its instantiation, unlabelled, as the
checker keeps no argument for the lifted parameters. A utility type, or
a lifted alias, met inside its own application refers to an alias
synthesized for that application (`<Name>%u<n>`, SUB-2154), declared
with the script's types after the runtime tests. A union the checker
flattened from `A | null` is lowered from what the source wrote (its
origin), which inside `A`'s body ends at `A`'s back-edge. A declaration that is
refused is the one error of the types that name it.

### The profile hooks (INT-013)

`CompilerOptions::profile` says which language a program is checked in
(D-143): `Profile::Pin`, the default, which no configuration or test-case
option changes, or `Profile::Submilli` with a `SubmilliScope` (the
compile's package names and the prelude's namespaces, values and types),
which the facade
sets for every program it checks over a global scope (`front_end`,
`command_line`). The checker's `profile` module holds the hooks
(`hook_<row>`), each one named site in the pin's code that is inert in
`pin` mode and changes what the checker computes only for a `model` or
`relax` row: a default import of a package binds the package's namespace
(`get_target_of_module_default`; D-176), and a
forgiven prelude-namespace import aliases the globals and resolves no
module (`get_target_of_alias_declaration`, `check_import_declaration`).
The hook table of `docs/divergences.md` places every row (PRF-000,
D-853), and `scripts/check-hook-table.py` keeps it complete. A `strict`
row's diagnostics come from the profile layer after the check,
`front_end::submilli_checks` (`gate`, `unavailable`, `modules`, `bindings`,
`generic_conversions`, `class_rules`, `namespace_rules`, `pattern_rules`,
`array_rules`, `spread_rules`, `computed_key_rules`, `absent_member_rules`, `exception_rules`, `delete_rules`, `function_rules`,
`early_error_rules`, `feature_rules`, `declaration_rules`,
`directive_rules`, `narrowing_rules`, `predicate_rules`, `cast_rules`), and two from the lowering (`lowering/stored_reads`,
D-779; `lowering/casts`, D-1013): the layer reads the syntax, the recorded facts and checker
queries, and only adds diagnostics, each naming its row
(`diagnostic::Diagnostic::rule`, D-231). Row `suppression-directives`
(PRF-002, D-873) is an intervention too: in `submilli` mode the program's
diagnostics keep what a directive covers and a `// @ts-nocheck` file is
checked (`program.rs`), and `directive_rules` warns at each directive and
names the row on each error a directive would hide at the pin.

The harness's `submilli` mode (PRF-000, D-852) holds the whole to that:
the `submilli_mode` test of `submilli-tsc-conformance` checks each
corpus case of `.ts` files through `oracle::check_submilli` or, a case of
several files and a module, `check_submilli_package` (the product's check,
structured) and `check_pin_structured` or `check_pin_package_structured`
(the same program in `pin` mode), and fails on a pin diagnostic the product lacks, one whose message
differs, or an added one
that names no placed row, unless `conformance/submilli/explained.tsv`
explains it by a built `model` or `relax` row; its classes are ratcheted
in `conformance/submilli/counts.tsv`. The test and the `typed_ast` test
read the corpus through one module (`tests/corpus`), which decides the
program a case is (INT-129, D-1218).

The crate-private `typechecker::infer::infer_with_test_modules_checked`
infers a script or a package's test: a test's `TestModules` are rendered as
module files (`GlobalScope::with_test_modules`) that the test's relative
imports name (`modules::TestModuleTable`, row `test-visibility`, D-150). A
package's `finalizer` is an export as any other to every importer (D-1791),
where upstream's inference shows it to the package itself alone.

### The global scope (INT-002)

`global_scope` renders declarations as declaration source the pin's checker
reads (D-009, D-104): a global file of what upstream's `populate_prelude`
puts in scope, an internal file of what the checker requires and what
upstream's checker knows of the prelude without a declaration (D-105), and
one ambient module per importable or type-only package (a module file
instead for a name the pin finds no ambient module of, which the resolver
names by the exact name, D-138). The values a package
   exports as types alone, and another export gives, are a module file of their
   own that the package's module exports by `export type *` (D-1790). A type or a value that several packages export is
declared once, in its own package's module where the scope has it, and the
others re-export that declaration (`choose_homes`, INT-152, INT-136, D-1148,
D-1159), so that TypeScript takes the names for the one binding they are: a
`switch` through either name of an enum is exhaustive, a class of a private
member is assignable to itself, and two stars of one name are no ambiguity.
They are library
files under `submilli:///declarations`, checked with `skipDefaultLibCheck`.
Its side table (`entries`) leads from a rendered declaration, by file, path
of names and meaning, back to the declaration entry it stands for, for what
the checker cannot carry (mangled names, dispatch, defaults); a round-trip
test lowers every rendered entry's checker types back to the contract's
`Type`. A static that a declaration says outside its class's entry is put in
the entry first (`completed_statics`, INT-182, D-1318, D-1319): those of a
class its package does not export, which the listings below it name, and a
field that a package of upstream's front end has a slot of the class for,
at the class that declares it too where the package does not export that one
(INT-279, D-1368). A type parameter's bound (`GenericParameters`) is its `extends`
clause, and upstream's `KeyOf` and `IndexedAccess` are `keyof T` and `T[K]`;
the prelude's utility aliases, which upstream evaluates in Rust, are written
as TypeScript's text in the internal file and recorded as the prelude's
entries (INT-012, D-111, D-127; `FlatArray` too since INT-029, D-240). An
interface's call and construct signatures (its `call` and `construct`
since the re-pin of INT-029) are TypeScript's signatures, apart from its
methods, and a generic function type is written with its type parameters;
a conditional type's `infer` name is written with its constraint the first
time (INT-079, D-1308), and by a reserved alias of the internal file where
TypeScript has no syntax for it: a constraint that names another name of the
clause (`__submilli_infer_N`), and a name the `extends` type holds no use of
(`__submilli_infer`); what the prelude declares since SUB-2202 and the internal file declared
before, the internal file adds only where a prelude lacks it. Before a
scope is built from a caller's declarations, `global_scope::well_formed`
rejects malformed ones with an internal failure that names them (INT-133,
D-752): two declarations under one mangled name, a name of the package
being compiled, or a reference of the wrong kind. The command line checks with the same global scope (`command_line`,
INT-011, D-129): its library files in memory over the file system it reads.
What follows the load is the API's (`front_end::LoadedCompile`, INT-098,
D-1780): the check, the rules, the hints and the lowering, whose tree it drops.
No product crate holds a `lib.*.d.ts` (D-128); `pin` mode's are test data the
dev harness reads from the pinned checkout (`frontend::bundled`, built only
with `test-support`).

## Module layout

ARC-006 merged the Go line-range files into modules by subject; each module's
`//!` comment says what it owns. A function keeps its `// Go:` marker, which
names its source when the module does not. Within a module, items keep Go's
order.

| Path under a crate's `src/` | Owns |
|---|---|
| `checker/state.rs`, `globals.rs`, `reporting.rs` | `Checker` and its keys, setup and globals, diagnostic collections |
| `checker/symbols/` | Tables and merging, name lookup, aliases, exports and late binding, external modules, references, the symbol at a location |
| `checker/types/` | The data model (`model.rs`), constructors, the type of a symbol or a type node, members, and one module per kind of type |
| `checker/instantiation/` | Type mappers and instantiation |
| `checker/relations/` | Relater state, structured relations, members, variance, reporting and elaboration |
| `checker/inference/` | Inference contexts, the walk that collects candidates, the choice among them |
| `checker/flow/` | The flow walk, narrowing, references, reachability, assignments |
| `checker/expressions/`, `calls/`, `statements/`, `declarations/`, `classes/` | Checks of each form |
| `checker/grammar/` | Grammar checks |
| `checker/display/` | Type display: the node builder and the checker's printer entry points (D-004) |
| `checker/utilities/` | Checker-only syntax helpers, the order of symbols and types |
| `checker/profile.rs` | The profile hooks of `submilli` mode (`hook_<row>`, inert in `pin` mode; INT-013) |
| `binder/` | `Binder` state, symbols, declarations, the flow graph, strict mode, the walk |
| `frontend/parser/`, `frontend/scanner/`, `frontend/module/` | Parser, scanner and module resolver by subject |
| `printer/` | `Printer` state, writing, and one module per node family |
| `ast/utilities/` | Syntax queries, one module per kind of question |

A module that ARC-006 made is private to the crate (`pub(crate) mod`), and its
directory re-exports its items (`pub use child::*`), so such an item is named at its
directory or at the crate's prelude, with a few paths to one file where two
modules hold the same private name. The module names repeat across directories
(`members`, `signatures`), and a public `mod` would make the globs ambiguous. The
older modules of `checker`, `ast`, `printer` and `frontend` stay `pub mod`.

A private item that a move put out of its users' reach became `pub(crate)`
(47 items, `docs/research/module-layout/promotions.tsv`). ARC-007 gave each the
narrowest visibility that compiles in its crate
(`docs/research/crate-split/narrowed.tsv`): one is private again, 15 are
`pub(super)` or `pub(in crate::frontend)`, and 31 stay `pub(crate)`, because
their users reach them through the crate's prelude, which is outside their module.

## Crates

ARC-007 split the compiler along its dependency spine (D-063). Each crate is a
directory `crates/<package>` with its own `src/lib.rs`, from the bottom:

| Package | Holds | Depends on |
|---|---|---|
| `submilli-tsc-core` | The syntax model (`astdata`), the message catalog (`diagnostics`, `diag`), compiler options and the option kinds of `flags` (`options`, `flags`), `jsnum`, the text of byte strings (`byte_text`), the panic emulation (`panic_value`, with the pin's `debug` checks), `gostd` (Go standard library behavior that std lacks, D-065), and the path and file system layer (`frontend`: `tspath`, `vfs`, `json`, `bundled` with the embedded `libs/`); its `failure` re-exports the contract's failure, stage and span types | upstream's `submilli-front-end` at the contract pin (D-224) |
| `submilli-tsc-syntax` | The node store and `Ast` (`ast`, with the parser-set fields of a file in `ast::file_info`), the handles, symbols and flow data (`core`), the scanner and the parser (`frontend::{scanner, parser}`), the printer (`printer`), the scanner's text helpers (`scanner_util`), the flags of syntax and symbols | core |
| `submilli-tsc-binder` | The binder (`binder`) and its flags | core, syntax |
| `submilli-tsc-program` | `Program` and its loader (`frontend::compiler`), module resolution (`frontend::module`, `frontend::packagejson`), module specifiers (`modulespecifiers`), the Go `Program` methods and the bind of a program (`program`) | core, syntax, binder |
| `submilli-tsc-checker` | The checker with type display (`checker`), `evaluator`, `pseudochecker`, the checker's flags, and the checker pool with the diagnostics pipeline (`program`) | core, syntax, binder, program |
| `submilli-tsc` | The facade: the API (`compile`'s `TscFrontEnd`, the engine's `FrontEnd`, and below it `typechecker::infer` and `SyntaxTree`, over the contract's types; behind them `front_end`, `sources` (the caller's sources and the diagnostic projection), `modules` (module resolution and the import checks), `bindings` (the rules of imports and scripts), `generic_conversions` (the rule of row `generic-value-conversions`), `class_rules` (the rules of the class forms of O-152 to O-158), `namespace_rules` (the rule of row `builtin-namespace-write`, O-151), `pattern_rules` (the rule of row `circular-pattern-read`, O-171), `array_rules` (the rule of row `array-length-constructor`, O-180), `delete_rules` (row `delete`, O-77, whose decision the lowering calls), `function_rules` (rows `function-expando` and `arguments`, O-84, O-59), `early_error_rules` (JavaScript's early errors of O-183 and O-184), `declaration_rules` (rows `required-initializer`, `definite-assignment-assertion` and `void-position`, O-02, O-03, O-07), `directive_rules` (row `suppression-directives`'s warning and the row named on each error a directive no longer hides, O-10), `feature_rules` (the checker's forms of the features `intersections`, `enum-forms`, `class-values` and `tuple-rest`), `narrowing_rules` (the `strict` narrowing rows, O-37 to O-39 and O-173), `predicate_rules` (the type guards and assertions a function writes, held to its body, O-43, O-138, O-139), `cast_rules` (row `cast-write-target`, O-150), `getter_reads` (the getter's reads whose use takes the type before the test, which it accepts and the lowering reads at that type), `flow_walks` (the backward walk of the flow graph it and `class_rules` share), `pattern_reads` (the member each element of a pattern reads, with its narrowed type), `span_sets` (the spans of the pin's errors the rules leave alone), `type_parts` (the bounded walk of a checker type's parts), `element_keys` (literal keys and array indexes), `filled_length` (the `new Array(n)` that `.fill(v)` fills at once), `enum_values` (an enum's member values) and `quoting` (source text as a message quotes it), which the rules and the lowering share so that no rule depends on the lowering, `call_like` (a call's, a `new`'s or a tagged template's callee and written arguments, which the lowering, the rule and the detectors read alike, INT-045), `diagnostic` (the structured model and its renderers, DIA-001), `hints` (the help of the pin's member, name, export, module and package diagnostics, DIA-002, DIA-006, and of its call, assignment and possibly-null diagnostics, DIA-003; of a value of another type, of every other code and of the syntax errors, DIA-005), `lowering`, `memory_fs` and `compile_thread`), the per-program boundary (`boundary`), the command line, its diagnostic writer, and the modules of the crates below at the paths they had before the split | all of the above, and `submilli-front-end` |
| `submilli-tsc-conformance` | The dev harness: the baseline writers (`baseline`) and the `baselines`, `soak`, `multi_program` and `program_drop` tests; nothing of it ships | `submilli-tsc` |
| `submilli-tsc-contract-parity` | The parity harness (D-094, D-224), its own Cargo workspace, excluded from this one: the engine compiling through `TscFrontEnd` (its Submilli rules and back end on every run test, with the ledger of upstream defects), the lowering's limits, the runtime declarations the facade embeds, the facade beside the engine where both decide the same thing, and, in its own stage, upstream's own test suites at the pin through `TscFrontEnd` (the `upstream` test, whose runners and cases `build.rs` exports from the reference checkout; `conformance/upstream/ledger.tsv` holds every case that differs, with its reason, INT-156); nothing of it ships | `submilli-tsc` (tests), upstream's `submilli-engine` and `submilli-front-end` at the pin |

What each crate cannot see decided where its shared parts went: a type that a
lower crate reads moved down to its owner (`SourceFileInfo` and the lazy JSDoc
parse to `ast::file_info`, each flag type to the lowest crate that reads it),
and the program crate reaches the checker only through
`modulespecifiers::CheckerShape`, which the checker crate implements.

**Paths.** A module keeps its path in every crate. Each crate imports the
modules of the crates below that it uses at its root (`use
submilli_tsc_syntax::{ast, core, ..}`), privately, so `crate::ast::Node` means the same in every crate. A module
that several crates extend re-exports the lower one's and adds its own items:
`flags`, `frontend` and `prelude` in each crate, `program` in the checker crate
(over the program crate's), `core` and `scanner_util` in the syntax crate (over
the core crate's `panic_value` and `byte_text`). The facade re-exports the top of
each at the old paths, and its `prelude` and `frontend::prelude` are the
preludes of the whole compiler, which the harness uses.

**Tests.** A crate's unit tests use only that crate and those below. A test that
needs a program or a checker is in the lowest crate that has one
(`crates/submilli-tsc-program/src/program/{store,binder}_tests.rs`,
`crates/submilli-tsc-checker/src/program/{names,publish,modulespecifiers}_tests.rs`);
a test that reads private state of its module stays there and publishes a parse
with `ast::publish_parse` instead of loading a program. Fixtures that tests of a
crate above use are behind that crate's `test-support` feature, which only
`[dev-dependencies]` turn on.

**Code generation.** A call into a lower crate inlines only when the callee is
`#[inline]` or generic. The node-list iterator (`NodeSliceIter`, `IntoIterator
for NodeSlice`) is `#[inline]` for that, and two attributes and one
out-of-line helper keep the binder's and parser's recursion frames at the
base's, which the crates' own codegen units moved (`bind_each_child`,
`parse_name_of_parameter`, `Binder::method_excludes`; D-064).

## Ownership model

**One value owns a compilation, and code reaches it by being passed a
reference to it.** There is no process state, no thread-local and no leak
(`AGENTS.md`). D-050 records the choice and its measurements.

### Owners

```text
Program                         one compilation; dropped at the end of it
├── Ast                         everything a node read needs
│   ├── blocks                  per-file node columns, node data and tables, by file id
│   ├── build                   the files being parsed
│   ├── files                   the file order and the lookup that a factory SourceFile reads
│   ├── caches                  what a read computes once, by node
│   ├── synthetic               nodes that the factories make, with print scopes
│   └── names                   the interner
├── symbols                     the binder's SymbolArena, with the symbol ids; a checker's copy borrows its chunks and shares those ids
├── options                     CompilerOptions
└── tables                      file metadata, resolved modules, include diagnostics

CheckerPool<'a>                 borrows the Program; Go's pool of one checker, made at its first use
└── Checker<'a>
    ├── program: &'a Program
    ├── ast: &'a Ast
    └── its own state           types, own symbols with their ids, links, relations, synthetic flow nodes, the name hint, the module specifier patterns
```

`Program` (`frontend::compiler::Program`) is the merge of `core::GoProgram`,
`NewProgram` and `program::VersionTables`. `Ast` is new. A `Checker` is a value
the caller holds next to its `Program`, in a `CheckerPool` that keeps Go's order
(a program with syntactic errors never binds):

```rust
let program = Program::load(options)?;       // parses, resolves, publishes
let mut pool = CheckerPool::new(&program);
let diagnostics = get_semantic_diagnostics(&mut pool, file);  // binds, makes the checker
let output = render(&program, &diagnostics);
drop(pool);
drop(program);                               // frees what the checker made
```

`Program` and `Checker` are two values, not one: a `Program` that held its
`Checker` would borrow itself, which safe Rust cannot express. For the same
reason nothing stored in `Program` borrows its `Ast`. While a program loads,
`Ast` is a local that the loader borrows; `Program` takes it by move when the
load returns, and a `Program` reads `self.ast`. A `Program` is not `Send`: the
whole of a compilation stays on its thread.

`Program` is in `frontend::compiler` of the program crate, with `program` and
`modulespecifiers::host`, the two modules that read it. The checker pool and the
diagnostics pipeline, which make and read a checker, are the checker crate's
`program` (ARC-007).

The Go `Program` methods that read a node are free functions in `program.rs`,
with the program first (`get_resolved_module(program, file, name, mode)`), where
the frontend's methods of the same Go names read a `ParsedSourceFile`.

The file lookup by path is in `Ast`, not in `Program`, because a node read needs
it: `source_file_info` of a factory SourceFile reads the parsed file with its
path (`published_source_file`), and `is_external_module`, `source_file_imports`
and the JSDoc tag reads go through it. A printer that needs a symbol takes
`symbols: &SymbolArena`, the rule for `ast` functions below, not `&Program`
(`is_unique_local_name`). So `&Program` is read by the checker, the loader, module
specifier generation and the baseline writer, and everything else reads `Ast`.

### How code reaches the owner

- **Handles stay ids.** `Node`, `SymbolId`, `TypeId`, `FlowNodeId`, `Name` are
  `Copy` ids that mean nothing alone; `docs/clean-code.md` forbids references
  into parser arenas in semantic data. Semantic tables, links and diagnostics
  keep holding ids, with no lifetime.
- **Every read takes the owner.** The context is the first parameter after the
  receiver: `node.kind(ast)`, `is_class_like(ast, node)`,
  `node.for_each_child(ast, |child| ..)`.
- **`&'a Ast` is one word and `Copy`.** A holder keeps it in a field, so a read
  in a `&mut self` method does not borrow `self`:
  `self.check_type(node.parent(self.ast))`. The holders are `Checker`, `Binder`,
  `Parser`, `Printer`, both `NodeFactory`s, `EmitContext`, `PseudoChecker`,
  `NameResolver`, `NameGenerator`, `NodeVisitor`, `TypeWriterWalker` and
  `FileLoader`, the set the trial needed, without its `NewProgram`, which became
  the owner. The printer's `NodeFactory` reads the field of the `ast::NodeFactory`
  it holds (`base`) through `Deref`. Each is generic over the lifetime of the
  `Ast`; a borrow of a checker in a visitor state is a second lifetime
  (`ExistingNodeTreeState<'a, 'c>`), because `Checker<'c>` is invariant.
  `EmitContext<'a>` is covariant: `new_emit_context` makes it and its factory
  together (`Rc::new_cyclic`), so `&'s EmitContext<'a>` is `&'s EmitContext<'s>`.
- **Free functions and helpers take `ast: &Ast`.** That is how Go's implicit
  global becomes visible, and it is the whole cost of the model: 1,680
  signatures and about 14,300 call sites
  (`docs/research/2026-10-30-ownership-trial.md`).
- **Interior mutability stays narrow.** `Ast` is shared by `&` in every phase. A
  cell that holds only values becomes a field with the same `RefCell`, and
  `OnceCell` and `Cell` replace `OnceLock` and atomics. This moves state without
  moving an algorithm. Making the phases `&mut` is a later cleanup (SAF-015 and
  after), not a requirement of the model.
- **A cell that keeps a `&'static` into its own owner changes shape**, because
  that would be a self-reference; see "Storage inside `Ast`". This keeps the key,
  the value and the order of computing, so it is a representation change, and the
  issue that makes it records it.
- **A closure that must outlive a borrow copies the reference first**
  (`let ast = self.ast;`). The trial needed this at 14 sites. A stored closure
  (`Rc<dyn Fn ..>`) that captures the context gets `+ 'a` on its `dyn` type; one
  that takes the checker reads `c.ast` instead, so it needs no lifetime.
- **A list handle read at each use carries the owner** (`NodeSlice<'a>`), so
  `for child in node.statements(ast)` stays a plain loop; an iterator's `next`
  has no parameter to take it from. The variants that read a store or an arena
  hold it, so `NodeSlice::NIL` and `from_nodes` need none. A stored list stays a
  `NodeList` id.
- **Traits that cannot take a parameter** (`Display`, `Hash`, `Ord`, `Iterator`)
  do not read the owner. `Name` has no `Deref<Target = str>`, `Display`, `Ord`,
  `Borrow<str>` or `From<&str>`, and its `Hash` is of the id: code asks
  `ast.names.text(&name)` and `ast.names.intern(text)`, and compares by id with a
  constant of the seed list (`Name::THIS`). A table read of a computed text takes
  `SymbolArena::get_text`, which keeps no text. Own traits (`ChildVisit`, `EndLike`,
  `Discriminator`, `ModuleSpecifierGenerationHost`) take the parameter.

### Storage inside `Ast`

| State | Shape | Why |
|---|---|---|
| Published files | `OnceCell<Box<[FileBlock]>>`, set once at the publish of the program, by file id | A program publishes all its files at once, so no growable table is needed under `&`; a read is the pointer, the length and a bounds check, and a reference into a block lives as long as `&Ast`. `FILE_BLOCKS` and `HIGH_BLOCKS` are gone |
| Files being parsed | `BuildStores`: an append-only table of `RefCell<FileStore>` in chunks of `OnceCell`, by file id | A store keeps its place while the table grows, so `&Ast` gives `&RefCell<FileStore>`. The `ACTIVE` compare is `file - first < len`: after the publish `len` is 0, so a published or synthetic id stops at one compare, and no id of an active store is kept. A file parsed after the publish takes the next id and stays a store |
| Node columns | `Box<[T]>`; `Cell` for what the bind writes (`flags`, `up`, `bind` of `NodeRecord`) | The parse writes through `&mut`, the bind through `&Ast` |
| Node data | `OwnedAst` while a file is parsed: cells in `Rc` chunks, so a reader that makes nodes can hold one. `Box<[Option<BoxedData>]>` by slot after the publish (`OwnedAst::into_slots`). `None` is the nil slot, an alias slot, or a name slot, whose data is the one shared `shared_name_node` | One index for a published read, as Go's `node.data`. No per-file `cell_of` and no second table stay |
| Lists | `OwnedList` in a table of the file; `StoreList` (file, index and what the hot reads need) is the handle, and a field of node data is the index | `StaticList` and `ListRef::Ts` went with the leaked tier, so a list has one representation |
| Interner | `Names` (`core/names.rs`): text by sequence number in chunks that double, of `OnceCell<Box<str>>`; hash of the text to id in a `RefCell` map, with a map of the texts whose hash another text has. A new `Names` starts from the fixed seed list, whose ids are the `Name` constants | Chunks give `text(&self) -> &str` with no guard, and a text keeps its place as the table grows, so a scanner, a file name read and a joined text read hold a borrow of the `Ast` |
| `LAZY_JSDOC` | `FileCaches::lazy_js_doc`, a `NodeCache` by node, the base's key, read through `SliceRepr::LazyJsDoc` | Few nodes have an entry, so a column of slots cost more than the map; `NodeSlice` is `Copy` and holds no `Rc`, so it reads the entry at each use |
| Subtree facts | A `Cell<u32>` column of the file once published; a `Vec` by file id in `FileCaches` before that | No borrow leaves the read. The unpublished column is not in the store, because a data read holds the store's borrow while it computes facts |
| ECMA line map | `OnceCell<Rc<[i32]>>` of the file; `FileCaches` for a file with no block | Computed once per file |
| Synthetic nodes | `Ast::synthetic`: a `RefCell<SyntheticArena>` of slots, node data and lists in chunks, with the print owner and `next_auto_generate_id` | The cell that was `ARENA`, one per `Ast`. Two owners stay: the `Ast`, and the print owner, whose chunks a to-string call frees (`PrintScope`, a guard that holds `&Ast`) |
| Name tables, position and declaration maps, identifier sets, joined text, node ids | `FileCaches`: a `NodeCache` per table, one small type over a `RefCell` map whose methods hold no borrow, with `Rc` values where a read keeps one | One read serves a published file, an unpublished one and a factory SourceFile; a borrow cannot leave a `RefCell` map |

### What the model rules out, and what it does not

- A read after the compilation ends through a holder: `Checker<'a>` cannot
  outlive `Program`, so "file version N is released" stops being a runtime panic.
- Two compilations seeing each other: nothing is shared, so tests run on
  parallel threads.
- Go-emulated ids depending on what ran before: the id counters are per
  program, so a second compilation in a process computes what a first one does.

**A new failure mode.** Handles have no lifetime and file ids start at 0 in each
`Ast`, so a `Node` read with another `Ast` gives wrong data and no error, and test
roots that parse with no program hold an `Ast` of their own. A synthetic handle is
the same since ARC-004: slot numbers restart in each arena. A `Name` is the same
since ARC-011: ids restart in each `Names`, so a name of another `Ast` reads another
text, and panics only past the end of the table. A flow id of another
checker is the same (`Checker::synthetic_flow`). The rule is that no id leaves the
scope of its `Program`: a `Diagnostic` holds a `Node`, so it is rendered or
projected before the drop, and the contract's types hold none. So a parse keeps the
identity of its `Ast` (`ParsedSourceFile::is_parse_of`), and a load refuses a parse
of another one, which a file id can no longer show. The corpus harness compares the
two programs of a configuration, so `compile_files_with_host` moves the first
one's diagnostics to the second's files by path (`in_program`).

## Rejected models

| Model | Reach | Why not |
|---|---|---|
| Thread-local session | `n.kind()` reads a scoped thread-local | No call site changes, but `AGENTS.md` and `docs/refactor-rules.md` forbid thread-locals, and the end state has none in compiler code. It also keeps the failure mode: a read outside the scope is a runtime panic |
| Reference handles, `Node<'a>` (rustc's `&'hir`) | `n.kind()` with the arena in the handle | 438 of 1,309 named types and 5,313 of 10,832 function signatures would carry the lifetime, and `Symbol`, `Type` and `Diagnostic` with them; `docs/clean-code.md` forbids references into arenas in semantic data; `Cell` fields make `Node<'a>` invariant, so a print scope cannot free its nodes early |
| Interning `Name` by `Rc<str>` | `Name` keeps `Deref` | 16 bytes against 4 in packed columns, a refcount write per clone, and text comparison when two names come from different interners; the interner's surface is only about 500 sites |

## Ownership today

D-001 to D-049 kept the Go port's state where it was. This is what remains,
after DEL-011, the ARC-001 prototype, ARC-009, which deleted the sharing between
program versions, ARC-002, which made `Program` the owner of a compilation
(D-054), ARC-003, which moved the node store into `Ast` (D-056), ARC-004,
which moved the synthetic arena and the symbol ids to their owners (D-057), and
ARC-011, which moved the interner into `Ast` (D-058), and ARC-005, which took the
last leaks and the file system cells (D-060). Every
thread-local and mutable static is
in `docs/work-items/ARC-001-inventory.md` with its owner and issue.

| State | Today | Owner | Issue |
|---|---|---|---|
| Immutable tables | Unicode tables, keyword maps, the diagnostic catalog and its keys, regular expression aliases, finders of constants | Stay: constants, no program data | The inventory lists them |
| Facts of the process | The case rule of the OS, whether `/proc/self/fd` exists | Stay: each read once from the OS, no program data | The inventory lists them |

`LoadedFile` and the binder's per-file data are in the file's block. Node ids keep
their shape: file id in the high half, slot + 1 in the low half.

A program reads files only through the host in its `ProgramOptions`, its case rule
included. `osvfs_fs()` makes a value with no state, and a host over it is a choice of
the caller (`program::load_input`, the CLI), not a default that a test replaces, so a
process can hold programs on different file systems.

`tests/soak.rs` guards this on a slice of the corpus, in the `soak` stage of
`scripts/check.sh`: a program's memory goes with it, on the paths that slice takes,
and resident memory stays flat. D-060 says what each measure can miss.

Reads in `ast/store.rs` keep their structure: one lookup (`file_block`) and the same
columns.

## Migration

`docs/plan.md` holds the rows; this is the reasoning. Deletions came first so
that later issues thread less code (ARC-009, D-052). The node context is threaded next, while the
store is still global, as a mechanical change whose only runtime effect is one
more argument: `Ast` starts as a `&'static` handle on the registry. Threading it
before `Program` matters, because the AST predicates reach `Program` only through
the file lookup: with the lookup in `Ast`, ARC-002 does not thread `&Program`
through them and ARC-010 again (172 signatures in 60 files become 131 in 39). Only
then does state move, one owner at a time.

| Order | Issue | What | Size | Kind |
|---|---|---|---|---|
| 1 | ARC-010 | Thread `&Ast`, at first a `&'static` handle on the registry, as in the trial | Measured on the change: 1,831 library signatures (102 of them `&'static Ast`), 12 holder fields; 156 files. The figures of the trial were 1,680, 14 and 14,300 | Mechanical, `perf` |
| 2 | ARC-002 | `Program` owns options and tables; `prog()` goes; `'a` reaches the holders | Measured on the change: 162 files, 4,061 lines added and 5,143 removed (`docs/work-items/ARC-002.md`); the 13 holders and 221 impl headers; 15 cells | Ownership |
| 3 | ARC-003 | The node store moves into `Ast`; the leaked AST arena, file liveness and the second node tier go, and the caches keyed by node come along, because file ids restart in each `Ast` | Measured on the change: `docs/work-items/ARC-003.md` | Ownership, `perf` |
| 4 | ARC-004 | Synthetic nodes and the rest of the ids | Measured on the change: `docs/work-items/ARC-004.md` | Ownership, `perf` |
| 5 | ARC-011 | The interner and lib names | Measured on the change: `docs/work-items/ARC-011.md` | Ownership, `perf` |
| 6 | ARC-005 | Remaining leaks and statics; the soak test | Measured on the change: `docs/work-items/ARC-005.md` | Ownership, `perf` |

SAF-002 deleted the last Go emulation cells (`GO_RECOVER_DEPTH`, `UNPORTED_NAMES`,
D-069), so the compiler has no `thread_local!` and no mutable static but the
immutable tables and the facts of the process above; each earlier row accepted
on its own cells, ARC-008 last (D-065).

## Failures, budget and keys

A program's fatal failures and its limits are SAF-002's (D-069):

- `submilli_tsc_core::failure`: `CompilerFailure`, `CompilerStage`, `FileId` and
  `Span` in the runtime's shape, and the internal causes `InternalError`,
  `LimitExceeded` and `Fatal`.
- `submilli_tsc_core::budget::Budget`: the limits of one program, owned by its
  `Ast` through `Names` and read as `ast.budget()`. A check or charge past a limit,
  or an internal error that a site cannot return (`Budget::fail`), latches the first
  failure; the site goes on with a neutral value.
- `submilli_tsc_core::hashing::KeyedState`: the program's SipHash keys, drawn from
  the OS by `Program::load` (`Ast::new`); the interner's text hash and the symbol
  table hash (`TableKey`) are keyed with them. A test without a program uses
  `Ast::for_tests` (fixed keys, `test-support`).
- A map whose keys a source chooses (a path, a module name, a package.json member)
  hashes under the keys of its owner (SAF-017, D-080): the program's (`Ast::keys`)
  for what the program, its loader, its resolver (`ResolverOptions::keys`), the
  package.json reads (`packagejson::parse`, `JsonDecoder::new`) and module specifier
  generation (`ModuleSpecifierGenerationHost::keys`) make; a host's own for its file
  system caches (`new_cached_fs_compiler_host`). A map that a reader walks where the
  order can reach output is a `KeyedIndexMap` or `KeyedIndexSet` (insertion order);
  the others are `KeyedHashMap` or `KeyedHashSet`, which nothing walks into output.
  The file system's membership sets, which no keyed owner reaches, are `BTreeSet`s.
- `submilli_tsc::boundary`: load, check and render with a checkpoint after each; a
  latched failure gives one `ProgramFailure` and nothing else. The command line
  checks through it.

The program's work and memory are one meter's (HRD-002, D-2112), in both modes:

- Every read of a node or a symbol adds a step to a cell of the `Ast`
  (`Ast::count_read`), as most work of a compile reads what it visits; the types
  read count as half a step. What no read counts (a list compared or sorted, a far
  read, bytes copied) is counted where it is done: `Checker::spend`,
  `Checker::spend_memory`, `Ast::count_steps`.
- Every recursion of the checker and every loop that is long by the source asks
  `Checker::out_of_work` (`checker/work.rs`): once for each 4,096 steps that looks
  at the counts, charges them to `Counter::ProgramWork`, and charges what the
  checker made since (types, symbols, signatures, mappers, table entries) to
  `Counter::ProgramMemory`. Past an allowance it answers true from then on, and the
  caller gives the neutral value of its result. `Ast::out_of_work` is the same for
  a walk without a checker, which every `for_each_child` asks.
- The lowering charges each type where it enters the tree or is kept, with the
  names that stand in it, and each copy of a declaration's name, which its
  package's stands in (`lowering/kept_memory.rs`: `charge_kept`, `charge_bytes`,
  `add_function`, `add_global`), and stops with `Stop::Failed` (`check_budget`). A
  package's surfaces hold each value and type at every module that exports it
  (`charge_surface`). The rules, the hints and the validator walk through the same
  checker and the same tree. An error's texts are charged where the checker adds it
  (`Checker::spend_diagnostic`).
- The bounds in time and on the stack hold for optimized builds, which the tests of
  the gate are too: a debug build takes more stack a frame and many times as long.
- The parser charges each token by what its scan reads and each literal's node by
  its text (`Parser::charge_token`, `charge_text`), and `Names` each long name as
  it is made.
- Each allowance grows with the program's own text (`Budget::grow_by`), so what is
  linear in the source meets none, up to the most that a program of any length may
  take (`Counter::most`).
- Values made after a stop are neutral ones, not results: an error type may stand
  where a mapped type or a reference was asked for, so what reads its parts asks
  first. `tests/budgets.rs` stops compiles anywhere (`SUBMILLI_TSC_STOPS`).

The scanner and the parser are bounded and free of panics (SAF-003, D-070):

- Every cycle of the parser's recursion passes `Parser::nested`, which counts a
  level against `Bound::ParserNesting` (4,096, chosen for the runtime's 16 MiB
  stack); the regular-expression scanner's groups and class sets count against
  `Bound::RegExpNesting` (256), and `Scanner::set_text` checks
  `Bound::SourceTextBytes` (positions are `i32`). A recursion added to the parser
  enters a `nested` level; a walk over a tree the parser builds in a loop (member,
  binary and `T[]` chains) is a loop, since the nesting bound does not cover it.
- Once a program's budget holds a failure, every scan gives the end of the text
  (`Scanner::stopped`), so a parse ends at once after a limit, in a speculation
  too.
- A Go panic or `debug.Assert` and a broken port invariant latch an
  `InternalError` (`Parser::fail`, `Parser::ensure`) and the parse goes on with a
  neutral value. Scanner positions advance with saturating steps, convert with
  `text_index` and `text_position`, and slice with `get`.
- The parse's diagnostics are an `Rc<ParseDiagnostics>` shared with the scanner's
  error callback, its vector in a `Cell` that each method takes and puts back.

The syntax tree (the `ast` module and `astdata`) is bounded and free of panics
(SAF-004, D-071):

- A read or a write that meets a state Go panics on (a nil handle, a handle that
  names no node, a freed synthetic entry, a field of a kind without it, an index
  past a list, a store of a finished file, `debug.Assert`) latches an
  `InternalError` (`Ast::fail`, `Ast::ensure`; debug-only self-checks use
  `Ast::debug_ensure`) and answers the neutral value of its result: nil, an
  empty list, 0, false, `SyntaxKind::Unknown`, `NO_NODE_DATA`, the empty file of
  `Ast::no_file`. A write that cannot happen writes nothing. Inside the tree the
  lookups give `Option`; the public handles keep `NIL` until SAF-015.
- Every level of a `NodeVisitor` passes `call_visit`, which counts it against
  `Bound::SyntaxVisitDepth` (4,096); the scan of a file for dynamic imports counts
  its steps against `Bound::DynamicImportWalk` (2^24). Walks along the chains the
  parser builds in loops (`a.b.c`, `A.B.C`, `T[][]`, binary chains) are loops or
  work stacks; a recursion over nested syntax is capped by the parser's bound and
  fits the documented stack (`ast::limits_tests`).
- A test `Ast` keeps each failure message (`take_failures`), so a test checks
  that a broken state fails rather than that it panics.

The binder is bounded and free of panics (SAF-005, D-072):

- Every level of the binder's walk passes `Binder::bind`, which counts it against
  `Bound::BindDepth` (4,096); past it, and once the budget holds any failure, the
  node and its subtree stay unbound. The binary frames (`BindBinaryFrame`) bind a
  chain of binary expressions in one level. The walks along chains that the parser
  builds in loops (the narrowing predicates, `lookup_entity`, the combination of
  antecedent lists) are loops or work stacks; `binder::limits_tests` binds every
  form at the bound on the documented 16 MiB stack.
- The scans whose cost grows faster than their input (the narrowing tests of
  chains, the label walks, the syntax tree's ancestor and namespace walks through
  their counted forms (`*_counted`), `add_antecedent`'s scan of a label, the scan
  of a symbol's declarations and of a pattern parameter's list, the diagnostics of
  a conflicting declaration) charge `Counter::BindWork` (2^30 units a program,
  weighted by cost in `binder::work`). Once the budget holds a failure,
  `is_narrowable_reference` answers false, `add_antecedent` adds nothing and the
  deferred expando assignments are not declared, so the levels the bind returns
  from, the binary frames and the phase after the walk do no more such work.
- A broken invariant of the bind latches an `InternalError` through the `Ast` and
  the bind goes on with a neutral value: a flow id that names no flow node of the
  file reads and writes `Binder::no_flow_node`, a missing extras entry is none, a
  file that is not published or is bound already gives no `BoundFile`. There is no
  default `NodeBindRecords` or `BindRecords`: each holds its `Ast`.
- The boundary runs no checker work and collects no bind diagnostics once the
  budget holds a failure (`boundary::with_pool`, `boundary::bind_diagnostics`),
  and checks the budget before it sorts the diagnostics.

The program, its loader and the diagnostics plumbing are bounded and free of
panics (SAF-006, D-075):

- The load and the publish return `InternalError` (`Program::load*`,
  `process_all_program_files`, `publish_program`, `publish_file_stores`); the
  boundary reports it as the program's failure of stage `Parse`.
- The module resolver holds the program's budget (`ResolverOptions::budget`,
  from `Ast::shared_budget`) and latches there (`ResolutionState::fail`). Every
  level of its recursion over package.json targets counts against
  `Bound::ModuleResolutionDepth` (256, `DefaultResolver::enter_resolution_level`),
  and each resolution that an `imports` target naming another specifier starts,
  the one place where a resolution starts another, counts against
  `Bound::NestedModuleResolutions` (32 within one outermost resolution,
  `enter_nested_resolution`), so a fan-out of such targets costs at most 33
  resolutions; each name or path a pattern target makes counts its length
  against the bytes one outermost resolution may make
  (`Bound::ResolutionNameBytes`, 1 MiB, 256 a name beside its length, and the
  `typesVersions` table at each load of a package's directory) before it
  is made (`charge_name_bytes`
  from `target_with_subpath` and each `paths` or `typesVersions` substitution;
  the count starts anew at each outermost resolution) (D-076, D-077). The loader's walk over the program's files (`collect_files`) is a
  work stack in Go's order.
- The program's `RefCell` state is read through `cells::CellAccess`
  (`try_borrow` with a closure): a cache that is lent reads as a miss and keeps
  nothing; other state latches an internal error. The resolver's tracer keeps
  its list in a `Cell`.
- The walk back from a diagnostic to a comment directive charges
  `Counter::LineWalk` 64 units a line beside its blanks.
- The include reasons that the loader copies to check a file name's casing,
  and that a diagnostic explaining a file renders, count against
  `Counter::IncludeReasonCopies` (2^16 a program, D-077). The files of a
  program count against `Counter::LoadedFiles` (2^16, D-2112), past which the loader's
  queue ends.
- The position conversion of `scanner_util` charges the bytes it walks from a
  line start to `Counter::LineWalk` (2^30 a program); past the allowance and once
  the budget holds a failure it walks nothing, so the boundary locates a failure
  with a budget of its own. A position outside the text latches an internal
  error.
- The renderers latch where Go panics on a message (`formatted_text_or_fail`)
  and on a negative repeat; `Category` is an enum.

The core crate's path, file system and JSON layer (`frontend`) is free of
panics (SAF-016, D-079). It has no budget, so a Go panic there either becomes
the error its caller already handles or a state its values rule out:

- A Go panic with an error channel returns the error:
  `get_relative_path_from_directory` gives `None` for an absolute and a
  relative path, which its callers latch on the program (module specifiers
  through `ModuleSpecifierGenerationHost::fail`, the resolver through
  `ResolutionState::fail`, the include-reason text through `Ast::fail`); the
  JSON layer's "invalid kind" and indent checks are `JsonError`s; a write to
  the embedded file system is an `FsError`.
- A Go panic with no channel becomes a missing answer: a relative path at the
  root of a `vfs::Common` file system has no root and reads as missing; the
  case-sensitivity probe of an `OsFs`, made with each value, counts a failed
  probe as case sensitive.
- No process-wide state: the tables and probes are constants, searches or
  asked when an `OsFs` is made (the `LazyLock`s and `OnceLock`s went).
- The layer's walks are loops or work stacks in Go's order (`os_mkdir_all`,
  `vfsmatch`'s pattern match and directory visit, the JSON decoder, which stops
  at Go's 10,000 levels).

A line of ARC-010 is one context added to an existing line, so the erase check
below lets a reviewer read the short list that is not mechanical. The measured
cost of each step is in D-050 and in the work items of ARC-010 and ARC-003.

The gap of D-050 between the corpus (+15.5% CPU) and the projects (+3.3%
instructions) is traced (`docs/work-items/ARC-003.md`). The owned tier costs per
node: a box and a free. A node read costs nothing more: a program of the lib files
with no drop runs the same instructions as the base. So the cost is the share of
parsing and dropping in a run. A parse alone is +25%, 14 points of it the
allocations and 11 the drop. A corpus configuration parses its libraries for two
programs and checks little, and a project spends most of its run in the checker.

## Method for mechanical migrations

The trial established how to thread a parameter through this code base safely.
`docs/research/2026-10-30-ownership-trial.md` has the details and the tools.

1. **Let rustc find the sites, not grep.** Add the parameter and collect `E0061`
   from `--message-format=json`: exact sites, with macro expansions resolved.
   Grep miscounted because `.kind()` and `.name()` are also methods of other
   types.
2. **Never apply rustc's "provide the argument" suggestion.** When two arguments
   have the same type it reorders them (`update_node(updated, node, ..)` became
   `update_node(node, updated, ..)`), which compiles. The context is always the
   first argument after the receiver, so insert it right after `(`.
3. **A fixed point is an empty error list.** A closure argument gives `E0282`, not
   `E0061`, so "no edit left" with errors means the count is not final.
4. **Prove it with an erase check.** Delete the context from the result and
   compare with the base, ignoring whitespace. What remains is exactly the list
   of non-mechanical edits for the reviewer. The check must lex the source and
   keep braces, `;`, literals and comments (`docs/research/ownership-trial/arc010/erase-tok.py`):
   the ARC-010 review planted five edits that a regular expression normalizer did
   not see. On the trial it was 171 diff lines of
   struct fields and closure wrappers, and no moved argument.
5. **Keep the floor byte for byte.** Compare `results.tsv` with the base entry
   by entry, messages included.

## Fuzzing

`crates/submilli-tsc-conformance/src/bin/fuzz` (HRD-001) makes programs and
runs each through `TscFrontEnd` in `submilli` mode, with every built feature, as
a script or as a package of one module: parse, bind, check, the rules, the
lowering and the tree's validator. It is submilli-tsc2's design: on the stable
toolchain, with no dependency, and with the programs in worker processes, so that
one that ends its process ends no run.

- **An input** is made of the seed, its number and the seed programs alone. The
  first are the seed programs as they are (`fuzz-seeds/`: scripts of the parity
  crate, and some by hand). After them most are one of these with tokens,
  statements or expressions of it or of another one moved, repeated, removed or
  replaced; the rest are soups of tokens and one form nested deep.
- **A defect** is a panic, a process that ended, an internal failure, an input
  that took more than 60 s of the processor's time or 2 GiB, a diagnostic that does not render, or
  another answer to the same program (D-2051). Errors and limits are answers. The
  run names each kind of defect once, with its first inputs as replay files in
  `target/fuzz`, and fails.
- **Each defect is fixed** and its least program becomes a regression test
  (`crates/submilli-tsc/tests/fuzzed_programs.rs`; one TypeScript accepts is run
  too, parity `1491_*`). There is no list of known failures (D-2052).

The run ends at its time but for an input that has taken 5 s by then, which goes
on to its end or its limit: a hang is seen in 30 s too.

The gate's stage `fuzz` runs the supervisor's self-test, then 30 s of the seed
`0x2027`. Longer runs, with other seeds and with more seed programs:

```text
cargo build --release --locked -p submilli-tsc-conformance --bin fuzz
target/release/fuzz run --seconds 3600                      # the gate's seed, an hour
target/release/fuzz run --seconds 3600 --seed 7 \
  --corpus crates/submilli-tsc-contract-parity/tests/lowering
target/release/fuzz run --seconds 3600 --seed 8 --jobs 8 \
  --corpus ~/git/refs/typescript/tsc/testdata/tests/cases/compiler \
  --corpus ~/git/refs/typescript/tsc/testdata/tests/cases/conformance
target/release/fuzz replay target/fuzz/<file>.ts            # in this process, with a backtrace
target/release/fuzz minimize target/fuzz/<file>.ts          # writes <file>.min.ts
target/release/fuzz show 33117                              # an input by its number
```

A number names the same program only while the seed programs, the vocabulary and
the mutations are the same; the replay file holds the program itself. A run after
a change to the lowering, the rules or the checker's hooks is worth an hour of
the second and the third command.

## Port conventions

This section replaces the rules of the upstream `PORTING.md` that still describe
the code. ARC-007, ARC-008, SAF and CLN change them; each change updates this
section.

### Names

- Go names become `snake_case` with the same words (`getTypeOfSymbol` to
  `get_type_of_symbol`), and Rust keywords get a trailing underscore (`type_`).
  An exported and an unexported Go name that collide: the exported one ends in
  `_exported`.
- Go flag constants become associated constants of generated flag types
  (`TypeFlagsAny` to `TypeFlags::ANY`). `a&b != 0` is `a.intersects(b)`.
- `ast.KindFoo` is `SyntaxKind::Foo`; `JSDoc...` is spelled `JsDoc...`.
- Diagnostics keep Go's names: `diag::Type_0_is_not_assignable_to_type_1`.
- A function, macro or type is not named for Go (`go_*`, `Go*`) but for its
  role (D-065): a Go string's bytes are `text_bytes` and `byte_len`
  (`byte_text`), a Go type name in a JSON error is a `reflect_type_name`, a
  reference implementation in a test is `reference_*`, and `go_flags!` and
  `go_enum!` are `flag_set!` and `int_enum!`. Only the panic emulation keeps
  its Go names (`go_panic`, `go_assert!`, `go_nil_dereference`, ...) until the
  SAF area issues remove it; SAF-002 removed the recover emulation (D-069). Go's standard library
  is std, a typed error (`ModuleResolutionError`, `StaticResolutionsError`,
  `regexp::syntax::Error`) or, where std gives another result, `gostd`, whose
  module comment says why for each part.
- Go `checker` functions that touch checker data are `impl Checker` methods;
  the rest are free functions. `ast` and `binder` functions that take a symbol
  take `symbols: &SymbolArena` first.

### Types

| Go | Rust |
|---|---|
| `*ast.Node` and its aliases | `Node` (`Copy`; `Node::NIL` is nil) |
| `*ast.NodeList`, `*ast.ModifierList` | `NodeList`, `ModifierList` (`Copy` handles) |
| `*ast.Symbol`, `ast.SymbolTable`, `*ast.FlowNode` | `SymbolId`, `SymbolTable`, `FlowNodeId` |
| `*Type`, `*Signature`, `*IndexInfo`, `*TypePredicate`, `*TypeMapper`, `*InferenceContext` | `TypeId`, `SignatureId`, `IndexInfoId`, `TypePredicateId`, `MapperId`, `InferenceContextId` |
| `*InferenceInfo` | `usize` into `inference_contexts[ctx].inferences`, with the context id |
| `*diagnostics.Message` | `&'static Message` |
| `int` | `i32` (`int64` is `i64`; a value that can pass 2^31 stays `i64`, such as `Parser::identifier_count`). A position is a byte offset of the port form (`byte_text`); where the pin writes its own byte offset, `text_byte_offset` converts it, with checked arithmetic |
| `func(*ast.Node) bool` parameter | `impl FnMut(Node) -> bool`, or `fn(&Ast, Node) -> bool` for a Go function value |
| `func(*Type) bool` parameter | `&mut dyn FnMut(&mut Checker, TypeId) -> bool` |
| `map[K]V` | `FxHashMap<K, V>`; `IndexMap` where Go's iteration order reaches output |

A handle is nil when zero: `x == nil` is `x.is_nil()`. `Option<Handle>` arrives
with SAF-015 and SAF-007. Copy what you need out of an arena entry before calling
another `&mut self` method; clone a `Vec` you iterate while calling one.

### Checker data

`Checker` holds its arenas: `symbols` (from the program's binder symbols),
`types`, `signatures`, `index_infos`, `type_predicates`, `mappers`,
`inference_contexts`. Each has a dummy entry at index 0, so a handle of 0 stays
nil (SAF-007 removes the dummies). A new entry is pushed and its id is its index,
so Go's `TypeId` order holds; type ids decide union order, so creation order is
an invariant. Symbol ids are given on first request, in Go's order, and they reach
output: a late-bound name holds one (`__@k@<id>`), the node builder counts its
length, and `compare_symbols` compares such names as text. Keep every call that
gives an id, in order. `ChunkedArena` keeps entries in chunks so growth copies
nothing.
Link stores are paged per file (`LinkStore`, `SparseLinkStore`). The port keeps
every mapper and inference context of a run, so `TypeMapper` and
`InferenceContext` stay small; compile-time asserts hold their sizes.

### AST reads

- Every read takes the context first (`node.kind(ast)`), and the node read
  macros (`by_data!`, `with_data!`, `list_of!`, ...) take it as their first
  argument.
- `Node` methods read a store node's record (kind, flags, parent, loc) without a
  borrow, and a synthetic node's slot in `Ast::synthetic`.
- `fields.rs` has one accessor per Go field, for every kind that has the field; on a
  wrong kind, where Go's `AsX()` panics, it latches an internal error and
  answers the field's zero value (`missing_field`, D-071). A Go method of the
  same name wins, in `node.rs`, and answers nil on a kind without it.
- Node data is read with `by_data!`, `with_data!`, `with_ast_data`, and `list_of!`
  for a list. A published node gives a borrow of the `Ast`; a synthetic node and a
  node of a file being parsed are read in a scope, and nothing returns a reference
  into them.
- Each store slot has a 24-byte `NodeRecord`, a `SyntaxKind` in the kind column and
  a 16-byte `NodeKids`. Published files have one lookup, `file_block` in
  `ast/store.rs`; keep the fast path free of calls.
