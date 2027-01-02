//! The lowering's limits at their own bounds (INT-004, INT-014, INT-006,
//! D-158, D-167): the limits this compiler keeps on a typed AST, which bound its
//! own walks as they bound the back end's (its height,
//! `MAX_TYPED_HEIGHT`, at each kind of level the lowering makes; the size
//! of its types, `type_size`). At each bound our tree passes upstream's
//! back end and runs to the result it states; one past it, ours is the
//! limit, before the back end sees a tree.
//!
//! The back end's own limits are not the lowering's (D-190, D-191): a
//! callable of more parameters than its closure ABI has slots, and a
//! module past its engine's implementation limits, are trees as any
//! other, and the pinned back end's failure on each is held by the ledger
//! of upstream defects (`common::ledger`, cases `limits/…`; the scripts
//! of `tests/lowering/` hold a script's own wide function).

mod common;

use common::back_end::{Run, Runtime, load_ours_with, run_ours, run_ours_with, stdlib};
use common::ledger::Ledger;
use common::on_big_stack;
use submilli_front_end::FrontEnd;
use submilli_tsc::{FeaturedFrontEnd, Features};
use submilli_tsc_contract_parity::{contract, up};

/// `TscFrontEnd` with every feature on: these tests read what the lowering
/// does with the forms the gate rejects while a feature is off (D-857).
const FRONT_END: FeaturedFrontEnd = FeaturedFrontEnd(Features::ALL);

/// A left-deep chain of `k` ones: its typed tree is `k + 2` levels (the
/// body, the `return`, `k - 1` additions and a literal).
fn left_chain(k: usize) -> String {
    format!(
        "// result: {k}\nfunction main(): number {{\n  return {};\n}}\n",
        vec!["1"; k].join(" + ")
    )
}

/// `1 + (1 + (… 1))` with `k` additions: `k + 3` levels.
fn right_nested(k: usize) -> String {
    format!(
        "// result: {}\nfunction main(): number {{\n  return {}1{};\n}}\n",
        k + 1,
        "1 + (".repeat(k),
        ")".repeat(k)
    )
}

/// `0 + (0 + (… g()))` with `k` additions, `g` a local function value: `k +
/// 4` levels (the call's callee is a level below it).
fn nested_closure_call(k: usize) -> String {
    format!(
        "// result: 7\nfunction h(): number {{\n  return 7;\n}}\nfunction main(): number {{\n  const g = h;\n  return {}g(){};\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A global of a chain of `k` ones: the `AssignGlobal`, `k - 1` additions
/// and a literal, `k + 1` levels.
fn global_chain(k: usize) -> String {
    format!(
        "// result: {k}\nlet x: number = {};\nfunction main(): number {{\n  return x;\n}}\n",
        vec!["1"; k].join(" + ")
    )
}

/// `x %= 1 + (1 + (… 1))` with `k` additions: `k + 4` levels (the body, the
/// `AssignLocal`, the `%` it assigns, the additions and a literal; INT-015,
/// D-172).
fn nested_compound_assignment(k: usize) -> String {
    format!(
        "// result: 0\nfunction main(): number {{\n  let x = 0;\n  x %= {}1{};\n  return x;\n}}\n",
        "1 + (".repeat(k),
        ")".repeat(k)
    )
}

/// `0 + (0 + (… inner))` with `k` additions in the `return` of a function
/// of `header`: `inner` is at level `k + 3` of the typed tree.
fn nested_in(header: &str, k: usize, inner: &str, result: &str) -> String {
    format!(
        "// result: {result}\n{header} {{\n  return {}{inner}{};\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A call of a rest parameter of no argument below `k` additions: the call
/// and its packed array, `k + 4` levels (INT-014).
fn nested_rest_array(k: usize) -> String {
    nested_in("function main(): number", k, "Math.hypot()", "0")
}

/// A call of a rest parameter of one argument below `k` additions: the
/// call, its array and the argument, `k + 5` levels.
fn nested_rest_argument(k: usize) -> String {
    nested_in("function main(): number", k, "Math.max(7)", "7")
}

/// A call of a rest parameter of a union below `k` additions, whose
/// arguments are of no one member (INT-081, D-479): the call, the view of
/// the packed tuple as the union, the tuple and the argument, a level
/// more than [`nested_rest_argument`].
fn nested_viewed_rest_argument(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(...xs: [\"a\", number] | [\"b\", number]): number {{\n  return xs[1];\n}}\nfunction main(): number {{\n  const k: \"a\" | \"b\" = Math.random() > 2 ? \"a\" : \"b\";\n  return f(k, {}7{});\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A property read through a type parameter's bound below `k` additions:
/// the read, the view through the bound and the value, `k + 5` levels.
fn nested_bound_view(k: usize) -> String {
    format!(
        "{}function main(): number {{\n  return size(\"four\");\n}}\n",
        nested_in(
            "function size<T extends string>(x: T): number",
            k,
            "x.length",
            "4"
        )
    )
}

/// A property read with `?.` through a type parameter's bound below `k`
/// additions: the chain and its two parts, each a level in the back end,
/// `k + 5` levels (the base is one below the chain).
fn nested_bound_chain(k: usize) -> String {
    format!(
        "{}function main(): number {{\n  return size(\"four\");\n}}\n",
        nested_in(
            "function size<T extends string>(x: T): number",
            k,
            "x?.length",
            "4"
        )
    )
}

/// A member through a bound of `k` levels (function types nested through
/// their results): the view's type, the refinement of the type parameter
/// by the bound, has `k + 1` levels.
fn bound_view_depth(k: usize) -> String {
    format!(
        "// result: 1\nfunction f<T extends {}number>(x: T): string {{\n  return x.toString();\n}}\nfunction main(): number {{\n  return 1;\n}}\n",
        "() => ".repeat(k - 1)
    )
}

/// A parameter of the type `(q0: typeof g, …, q254: typeof g) => typeof r`,
/// with `g` of 254 parameters and `r` of `k`: 255 × 256 + `k` + 3 nodes,
/// 65,536 at 253.
fn exact_type_nodes(k: usize) -> String {
    let numbers = |count: usize| {
        (0..count)
            .map(|i| format!("p{i}: number"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let typeofs = (0..255)
        .map(|i| format!("q{i}: typeof g"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "// result: 1\nfunction g({}): number {{\n  return 1;\n}}\nfunction r({}): number {{\n  return 1;\n}}\nfunction f(h: ({typeofs}) => typeof r): number {{\n  return 1;\n}}\nfunction main(): number {{\n  return 1;\n}}\n",
        numbers(254),
        numbers(k)
    )
}

/// `k + 1` functions, each of two parameters of the previous one's type:
/// the type grows threefold at each level, which the checker shares.
fn typeof_chain(k: usize) -> String {
    let mut source = "// result: 1\nfunction f0(a: number): number {\n  return a;\n}\n".to_string();
    for i in 1..=k {
        let previous = i - 1;
        source.push_str(&format!(
            "function f{i}(a: typeof f{previous}, b: typeof f{previous}): typeof f{previous} {{\n  return a;\n}}\n"
        ));
    }
    source.push_str("function main(): number {\n  return 1;\n}\n");
    source
}

/// A parameter of `k` function types nested through their results: a type
/// of `k + 1` levels, and the function's own type of `k + 2`.
fn returned_function_types(k: usize) -> String {
    format!(
        "// result: 1\nfunction f(g: {}number): number {{\n  return 1;\n}}\nfunction main(): number {{\n  return 1;\n}}\n",
        "() => ".repeat(k)
    )
}

/// `0 + (0 + (… inner))` with `k` additions in the `return` of a function
/// of `header`, after the statements `before`, which `main` calls as
/// `call`: `inner` is at level `k + 3` of the typed tree.
fn nested_after(
    header: &str,
    before: &str,
    k: usize,
    inner: &str,
    call: &str,
    result: &str,
) -> String {
    format!(
        "// result: {result}\n{header} {{\n{before}  return {}{inner}{};\n}}\nfunction main(): number {{\n  return {call};\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

const NOT_NULL: &str = "  if (x === null) {\n    return 0;\n  }\n";

/// A narrowed read below `k` additions: the read, then its source and its
/// binding's read, `k + 4` levels (INT-006).
fn nested_narrowed_read(k: usize) -> String {
    nested_after(
        "function f(x: number | null): number",
        NOT_NULL,
        k,
        "x",
        "f(7)",
        "7",
    )
}

/// A narrowed read of a global below `k` additions: `k + 4` levels.
fn nested_narrowed_global(k: usize) -> String {
    format!(
        "// result: 7\nlet g: number | null = 7;\n{}",
        nested_after(
            "function f(): number",
            "  if (g === null) {\n    return 0;\n  }\n",
            k,
            "g",
            "f()",
            "7"
        )
        .split_once('\n')
        .map_or("", |(_, rest)| rest)
    )
}

/// `c ? 1 : 2` below `k` additions: the conditional and its operands, `k +
/// 4` levels.
fn nested_conditional(k: usize) -> String {
    nested_after(
        "function f(c: boolean): number",
        "",
        k,
        "(c ? 1 : 2)",
        "f(true)",
        "1",
    )
}

/// `n ?? 1` below `k` additions: `k + 4` levels.
fn nested_coalesce(k: usize) -> String {
    nested_after(
        "function f(n: number | null): number",
        "",
        k,
        "(n ?? 1)",
        "f(null)",
        "1",
    )
}

/// `n!` below `k` additions: `k + 4` levels.
fn nested_non_null(k: usize) -> String {
    nested_after(
        "function f(n: number | null): number",
        "",
        k,
        "n!",
        "f(5)",
        "5",
    )
}

/// `typeof x === "string"` as a conditional's test below `k` additions:
/// the conditional, the test and its operand, `k + 5` levels.
fn nested_typeof_test(k: usize) -> String {
    nested_after(
        "function f(x: unknown): number",
        "",
        k,
        "(typeof x === \"string\" ? 1 : 2)",
        "f(\"s\")",
        "1",
    )
}

/// `typeof x !== "string"` as a conditional's test below `k` additions:
/// the test is under its negation, `k + 6` levels.
fn nested_negated_typeof_test(k: usize) -> String {
    nested_after(
        "function f(x: unknown): number",
        "",
        k,
        "(typeof x !== \"string\" ? 1 : 2)",
        "f(\"s\")",
        "2",
    )
}

/// `typeof x === "symbol"` as a conditional's test below `k` additions:
/// the `false` after the operand, `k + 5` levels.
fn nested_symbol_test(k: usize) -> String {
    nested_after(
        "function f(x: unknown): number",
        "",
        k,
        "(typeof x === \"symbol\" ? 1 : 2)",
        "f(\"s\")",
        "2",
    )
}

/// A call of a narrowed variable below `k` additions: the call, its
/// callee's narrowed read, and that read's source, `k + 5` levels.
fn nested_narrowed_callee(k: usize) -> String {
    format!(
        "// result: 7\nfunction h(): number {{\n  return 7;\n}}\n{}",
        nested_after(
            "function f(x: (() => number) | null): number",
            NOT_NULL,
            k,
            "x()",
            "f(h)",
            "7"
        )
        .split_once('\n')
        .map_or("", |(_, rest)| rest)
    )
}

/// `x ?? y` whose right operand TypeScript leaves out, below `k`
/// additions: the operator, and the left operand's narrowed read and the
/// binding's below it, `k + 5` levels.
fn nested_left_out_operand(k: usize) -> String {
    nested_after(
        "function f(x: number | null, y: number): number",
        NOT_NULL,
        k,
        "(x ?? y)",
        "f(7, 1)",
        "7",
    )
}

/// [`nested_left_out_operand`] of a right operand of another type, a
/// property's read: the operator, the block that holds the right operand, its
/// declaration, the read and its receiver, `k + 7` levels.
fn nested_cast_left_out_operand(k: usize) -> String {
    nested_after(
        "function f(x: number | null, y: { s: string }): number",
        NOT_NULL,
        k,
        "(x ?? y.s)",
        "f(7, { s: \"a\" })",
        "7",
    )
}

/// `(!found && n) as number` of a `found` a callback sets, below `k`
/// additions: the cast of the operator, the operator, the boolean the
/// negation is held to, the negation, the narrowed read and the binding's,
/// with the declaration that holds it, `k + 8` levels (PRF-034).
fn nested_stale_negation(k: usize) -> String {
    nested_after(
        "function f(n: number): number",
        "let found = false;\n  [1].forEach(() => { found = n === 0; });",
        k,
        "((!found && n) as number)",
        "f(7)",
        "7",
    )
}

/// `v?.[0] ?? 6` of a missing `v` that TypeScript types `never`, below `k`
/// additions: the operator, the block that holds the tested value, the choice, the
/// block of the missing value, its declaration and the value (INT-262).
fn nested_missing_never(k: usize) -> String {
    nested_after(
        "function f(rs: number[][]): number",
        "  const v = rs[5];\n  if (v !== undefined) {\n    return 1;\n  }\n",
        k,
        "(v?.[0] ?? 6)",
        "f([])",
        "6",
    )
}

/// An element read of a value TypeScript rules out, `k` additions around it: the
/// operator, the read, two blocks that hold the value (at any type, and at the
/// place's), each with its declaration, and the value (INT-148).
fn nested_ruled_out_receiver(k: usize) -> String {
    nested_ruled_out(k, "(((!us[\"z\"] && p) || ns)[0] ?? 2)")
}

/// [`nested_ruled_out_receiver`] of a string of the library's, converted.
fn nested_ruled_out_string(k: usize) -> String {
    nested_ruled_out(k, "\"abcdef\".concat((!us[\"z\"] && p) || \"g\").length")
}

/// [`nested_ruled_out_receiver`] of a number that may be left out, held first.
fn nested_ruled_out_number(k: usize) -> String {
    nested_ruled_out(k, "\"abcdefgh\".slice((!us[\"z\"] && p) || 1).length")
}

fn nested_ruled_out(k: usize, read: &str) -> String {
    nested_after(
        "function f(us: Record<string, { id: string }>, p: { id: string }, ns: number[]): number",
        "",
        k,
        read,
        "f({ z: { id: \"q\" } }, { id: \"a\" }, [7])",
        "7",
    )
}

/// `(u + "a").length` of an `Uppercase<T>` below `k` additions: the
/// property, the addition, the conversion and the read (PRF-034).
fn nested_deferred_string(k: usize) -> String {
    nested_after(
        "function f<T extends string>(u: Uppercase<T>): number",
        "",
        k,
        "(u + \"a\").length",
        "f(\"ABCDEF\")",
        "7",
    )
}

/// A default below `k` additions (INT-037): the function's body, the
/// parameter's initialization, its choice and the default, `k + 4` levels
/// to the default's root.
fn nested_default(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(x: number = {}7{}): number {{\n  return x;\n}}\nfunction main(): number {{\n  return f();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A function's body below its parameters' initialization (INT-037): the
/// block that holds both, then the body's, the `return`, `k` additions and
/// the literal, `k + 4` levels.
fn nested_under_prologue(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(x: number = 1): number {{\n  return {}7{};\n}}\nfunction main(): number {{\n  return f();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A closure's parameters' initialization, its closure called below `k`
/// additions (INT-037): the call, the closure, the block of the
/// initialization and the body, the assignment, its choice, the test and
/// the argument's read, `k + 9` levels, past its returned value.
fn nested_closure_prologue(k: usize) -> String {
    nested_in(
        "function main(): number",
        k,
        "((a: number = 7): number => a)()",
        "7",
    )
}

/// A closure's expression body below its parameters' initialization, its
/// `k` additions in the body (INT-037): the call, the closure, the block
/// of the initialization and the body, the `return` and its value.
fn nested_closure_body_after_prologue(k: usize) -> String {
    format!(
        "// result: 7\nfunction main(): number {{\n  return ((a: number = 7): number => {}a{})();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A call that leaves out an optional argument below `k` additions
/// (INT-037): the call and the `undefined` it passes.
fn nested_omitted_argument(k: usize) -> String {
    nested_in(
        "function g(a?: number): number {\n  return 7;\n}\nfunction main(): number",
        k,
        "g()",
        "7",
    )
}

/// A call of the script's function of a rest parameter below `k`
/// additions (INT-037): the call, its packed array and the argument.
fn nested_script_rest(k: usize) -> String {
    nested_in(
        "function g(...xs: number[]): number {\n  return xs[0];\n}\nfunction main(): number",
        k,
        "g(7)",
        "7",
    )
}

/// A spread into a rest parameter below `k` additions (INT-044): the
/// call, its packed array and the spread's source, `k + 5` levels.
fn nested_rest_spread(k: usize) -> String {
    nested_in(
        "function f(xs: number[]): number",
        k,
        "Math.max(...xs)",
        "7",
    ) + "function main(): number {\n  return f([7]);\n}\n"
}

/// A spread into a fixed parameter below `k` additions (INT-044): the call,
/// the read of its position, the array of its arguments and the spread's
/// source, `k + 6` levels.
fn nested_fixed_spread(k: usize) -> String {
    nested_in(
        "function g(a: number): number {\n  return a;\n}\nfunction f(t: [number]): number",
        k,
        "g(...t)",
        "7",
    ) + "function main(): number {\n  return f([7]);\n}\n"
}

/// A spread into a fixed parameter before a rest one below `k` additions
/// (INT-044): the call, the rest's tail of the array of its arguments
/// (its bounds a level below it) and the array's element.
fn nested_spread_tail(k: usize) -> String {
    nested_in(
        "function g(a: number, ...r: number[]): number {\n  return a + r.length;\n}\nfunction f(t: [number, number]): number",
        k,
        "g(...t)",
        "8",
    ) + "function main(): number {\n  return f([7, 1]);\n}\n"
}

/// A spread into a callee of no parameter below `k` additions (INT-044):
/// the call and the spread's source, which the call's authored arguments
/// hold, a level below it: `k + 4` levels.
fn nested_discarded_spread(k: usize) -> String {
    nested_in(
        "function g(): number {\n  return 7;\n}\nfunction f(e: []): number",
        k,
        "g(...e)",
        "7",
    ) + "function main(): number {\n  return f([]);\n}\n"
}

/// A call of a rest parameter of a tuple's type below `k` additions
/// (INT-044): the call, the tuple it packs and the argument.
fn nested_tuple_rest(k: usize) -> String {
    nested_in(
        "function g(...xs: [number]): number {\n  return xs[0];\n}\nfunction main(): number",
        k,
        "g(7)",
        "7",
    )
}

/// A function `f`, after `prelude`, whose result is `inner` below `k`
/// additions, called by `main` as `call`, whose result is `result`
/// (INT-080's shapes).
fn nested_called(
    prelude: &str,
    header: &str,
    k: usize,
    (inner, call, result): (&str, &str, &str),
) -> String {
    format!(
        "// result: {result}\n{prelude}{header} {{\n  return {}{inner}{};\n}}\nfunction main(): number {{\n  return {call};\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A member of a name of the global scope by a key of several names
/// (`key_names`, INT-080): the key held, the test chain and the call.
fn nested_named_key_call(k: usize) -> String {
    nested_called(
        "",
        "function f(j: \"abs\" | \"sign\"): number",
        k,
        ("Math[j](-1)", "f(\"abs\")", "1"),
    )
}

/// A member of a name by a key of one literal type: the key for its
/// effect, then the call.
fn nested_literal_type_key_call(k: usize) -> String {
    nested_called(
        "const key = \"abs\";\n",
        "function f(): number",
        k,
        ("Math[key](-1)", "f()", "1"),
    )
}

/// A value's method by a key of one literal type: the receiver held while
/// the key runs.
fn nested_keyed_method_call(k: usize) -> String {
    nested_called(
        "",
        "function f(xs: number[], p: \"push\"): number",
        k,
        ("xs[p](4)", "f([1], \"push\")", "2"),
    )
}

/// A `delete` by a key of several names: the receiver and the key held,
/// the test chain.
fn nested_key_delete(k: usize) -> String {
    nested_called(
        "class P {\n  a?: number = 1;\n  b?: number = 2;\n}\n",
        "function f(p: P, k: \"a\" | \"b\"): number",
        k,
        ("(delete p[k] ? 1 : 0)", "f(new P(), \"b\")", "1"),
    )
}

/// A call of an element by a key of a type parameter, viewed through its
/// constraint.
fn nested_generic_element_call(k: usize) -> String {
    nested_called(
        "interface I {\n  m(): number;\n}\nclass D implements I {\n  m(): number {\n    return 5;\n  }\n}\n",
        "function f<K extends \"m\">(c: I, k: K): number",
        k,
        ("c[k]()", "f(new D(), \"m\")", "5"),
    )
}

/// An operand of an element by a key of a type parameter, viewed through
/// its constraint.
fn nested_generic_element_operand(k: usize) -> String {
    nested_called(
        "interface I {\n  x: number;\n}\n",
        "function f<K extends \"x\">(i: I, k: K): number",
        k,
        ("(i[k] + 1)", "f({ x: 2 }, \"x\")", "3"),
    )
}

/// A narrowed `this`'s member read below `k` additions: its own property,
/// by its view (`Sequence { const #own_n = #member_n } #own_n.z`), in a
/// dispatch by class (INT-075).
fn nested_own_read(k: usize) -> String {
    nested_narrowed_this(k, "(this.z ?? 1)", "new C().t()", "1")
}

/// A narrowed `this`'s member written as a value below `k` additions, the
/// own property's write on its view (INT-075).
fn nested_own_write(k: usize) -> String {
    nested_narrowed_this(k, "(this.z = 2)", "new C().t()", "2")
}

/// The script of `nested_own_read` and `nested_own_write`: a guard of a
/// member of `undefined`, `inner` below `k` additions, `call` the run.
fn nested_narrowed_this(k: usize, inner: &str, call: &str, result: &str) -> String {
    format!(
        "// result: {result}\n// trusts its guards: the bound is of the reads they narrow\nclass C {{\n  isZ(): this is {{ z?: number }} {{\n    return true;\n  }}\n  t(): number {{\n    if (this.isZ()) {{\n      return {}{inner}{};\n    }}\n    return 0;\n  }}\n}}\nclass D extends C {{\n  z?: number = 5;\n}}\nfunction main(): number {{\n  return {call};\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A guard's method of a narrowed `this` called below `k` additions: the
/// own property's function held before the call, the subclass's method
/// (INT-075).
fn nested_own_call(k: usize) -> String {
    format!(
        "// result: 3\n// trusts its guards: the bound is of the reads they narrow\ninterface G {{\n  g(): number;\n}}\nclass C {{\n  isG(): this is G {{\n    return \"g\" in this;\n  }}\n  t(): number {{\n    if (this.isG()) {{\n      return {}this.g(){};\n    }}\n    return 0;\n  }}\n}}\nclass D extends C {{\n  g(): number {{\n    return 3;\n  }}\n}}\nfunction main(): number {{\n  return new D().t();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A call through `super` by a key that is no literal below `k`
/// additions: the key's `EffectThen` the call (INT-075, I-403).
fn nested_super_key_call(k: usize) -> String {
    format!(
        "// result: 1\nfunction key<T extends string>(k: T): T {{\n  return k;\n}}\nclass A {{\n  m(): number {{\n    return 1;\n  }}\n}}\nclass B extends A {{\n  override m(): number {{\n    return {}super[key(\"m\")](){};\n  }}\n}}\nfunction main(): number {{\n  return new B().m();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A class's optional method called through `?.` below `k` additions: the
/// property's value read off the receiver's object view, held, tested and
/// called with the receiver (INT-084, I-387).
fn nested_own_property_call(k: usize) -> String {
    format!(
        "// result: 3\nclass C {{\n  m?(): number {{\n    return 3;\n  }}\n}}\nfunction main(): number {{\n  const c = new C();\n  return {}(c.m?.() ?? 1){};\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A call of a member ending a chain in parentheses under `!` below `k`
/// additions: the call in the chain's branch that found a value, the `!`
/// of `undefined` in the other (INT-084, I-396).
fn nested_asserted_chain_call(k: usize) -> String {
    format!(
        "// result: 4\nfunction f(x: {{ g?: (i: number) => number }} | undefined): number {{\n  return {}(x?.g!)(4){};\n}}\nfunction main(): number {{\n  return f({{ g: (i: number) => i }});\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A dispatched call a chain goes on after below `k` additions: the rest
/// of the chain in the dispatch's branch that calls, on the held value
/// (INT-084, I-394).
fn nested_dispatched_link(k: usize) -> String {
    format!(
        "// result: 2\ntype H = {{ at?: (i: number) => string | undefined }};\nfunction f(h: H): number {{\n  return {}(h.at?.(1)?.length ?? 1){};\n}}\nfunction main(): number {{\n  return f({{ at: (i: number) => \"ab\" }});\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A `?.` call through a cast of an interface's optional method below `k`
/// additions: the member held and called through the cast's view
/// (INT-084, I-415).
fn nested_cast_optional_call(k: usize) -> String {
    format!(
        "// result: 6\ninterface I {{\n  m?(x: number): number;\n}}\nfunction f(a: I): number {{\n  return {}((a.m as ((x: number) => number) | undefined)?.(3) ?? 1){};\n}}\nfunction main(): number {{\n  return f({{ m: (x: number) => x * 2 }});\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A `!` call of a member some classes have as a method and others not
/// below `k` additions: the property read off the object view, asserted
/// present and called with the receiver (INT-084, I-375).
fn nested_own_asserted_union_call(k: usize) -> String {
    format!(
        "// result: 1\nclass A {{\n  m?(): number {{\n    return 1;\n  }}\n}}\nclass B {{\n  m?: () => number;\n}}\nfunction f(u: A | B): number {{\n  return {}u.m!(){};\n}}\nfunction main(): number {{\n  return f(new A());\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A `!` call of a class's optional method below `k` additions (INT-084,
/// I-387).
fn nested_own_asserted_call(k: usize) -> String {
    format!(
        "// result: 3\nclass C {{\n  m?(): number {{\n    return 3;\n  }}\n}}\nfunction main(): number {{\n  const c = new C();\n  return {}c.m!(){};\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A `!` call of a narrowed `this`'s member below `k` additions (INT-084,
/// I-375).
fn nested_own_asserted_this_call(k: usize) -> String {
    format!(
        "// result: 4\n// trusts its guards: the bound is of the reads they narrow\ninterface G {{\n  g?(): number;\n}}\nclass C {{\n  isG(): this is G {{\n    return true;\n  }}\n  t(): number {{\n    if (this.isG()) {{\n      return {}this.g!(){};\n    }}\n    return 0;\n  }}\n}}\nclass D extends C {{\n  g(): number {{\n    return 4;\n  }}\n}}\nfunction main(): number {{\n  return new D().t();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A `delete` through a dispatched call of the property read below `k`
/// additions: `true` where no value holds a function (INT-084, I-394).
fn nested_own_delete_link(k: usize) -> String {
    format!(
        "// result: 1\nclass N {{\n  p?: number = 3;\n}}\nclass A {{\n  n = new N();\n  k?(): N {{\n    return this.n;\n  }}\n}}\nclass B {{\n  k?: () => N;\n}}\nfunction f(u: A | B): number {{\n  return {}(delete u.k?.().p ? 1 : 0){};\n}}\nfunction main(): number {{\n  return f(new A());\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// An element of a union of classes' instances by a key of several names
/// below `k` additions: the receiver and the key held, the key's names
/// tested, each read by the dispatch by class (INT-085, I-376).
fn nested_class_union_key_read(k: usize) -> String {
    format!(
        "// result: 2\nclass A {{\n  x = 1;\n  y = 2;\n}}\nclass B {{\n  x = 3;\n  y = 4;\n}}\nfunction f(u: A | B, k: \"x\" | \"y\"): number {{\n  return {}u[k]{};\n}}\nfunction main(): number {{\n  return f(new A(), \"y\");\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A write to an element of a union of classes' instances by a key of
/// several names below `k` additions: each name's write by class
/// (INT-085, D-507). (PRF-021, D-935: row `union-member-write`, O-25,
/// rejects the write through the union, so the receiver is narrowed to
/// each class before its keyed write; the bound, 1014 through the union,
/// is 1016 in this form.)
fn nested_class_union_key_write(k: usize) -> String {
    format!(
        "// result: 5\nclass A {{\n  x = 1;\n  y = 2;\n}}\nclass B {{\n  x = 3;\n  y = 4;\n}}\nfunction f(u: A | B, k: \"x\" | \"y\"): number {{\n  return {}(u instanceof A ? (u[k] = 5) : (u[k] = 5)){};\n}}\nfunction main(): number {{\n  return f(new A(), \"y\");\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A call by a key of several names of a method and a field's function
/// below `k` additions: the field's function held where the key names it,
/// called with the receiver (INT-085, I-413).
fn nested_key_field_call(k: usize) -> String {
    format!(
        "// result: 8\nclass P {{\n  v = 1;\n  a(x: number): number {{\n    return this.v + x;\n  }}\n  b = (x: number): number => 7 + x;\n}}\nfunction f(o: P, k: \"a\" | \"b\"): number {{\n  return {}o[k](1){};\n}}\nfunction main(): number {{\n  return f(new P(), \"b\");\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A `?.` call by a key of several names of a method and a field that may
/// hold none below `k` additions: the held function tested where the key
/// names it (INT-085, I-413).
fn nested_key_optional_call(k: usize) -> String {
    format!(
        "// result: 3\nclass P {{\n  v = 3;\n  a?: () => number;\n  b(): number {{\n    return this.v;\n  }}\n}}\nfunction f(o: P, k: \"a\" | \"b\"): number {{\n  return {}(o[k]?.() ?? 1){};\n}}\nfunction main(): number {{\n  return f(new P(), \"b\");\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A `?.` call by a key of several names of a class's optional methods
/// below `k` additions: each name's property read off the object view,
/// tested and called (INT-085, D-507, D-502).
fn nested_key_own_call(k: usize) -> String {
    format!(
        "// result: 4\nclass C {{\n  v = 4;\n  m?(): number {{\n    return this.v;\n  }}\n  n(): number {{\n    return 9;\n  }}\n}}\nfunction f(c: C, k: \"m\" | \"n\"): number {{\n  return {}(c[k]?.() ?? 1){};\n}}\nfunction main(): number {{\n  return f(new C(), \"m\");\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A call through a cast past a union's member of methods and properties
/// below `k` additions: a property's function viewed as the cast's
/// signature's (INT-085, I-416).
fn nested_cast_field_view_call(k: usize) -> String {
    format!(
        "// result: 103\nclass A {{\n  k = 1;\n  m(x: 1): number {{\n    return this.k + x;\n  }}\n}}\nclass B {{\n  m = (x: 1, y?: string): number => 100 + x + (y === undefined ? 0 : y.length);\n}}\nfunction f(u: A | B): number {{\n  return {}(u.m as (x: 1, y: string) => number)(1, \"qq\"){};\n}}\nfunction main(): number {{\n  return f(new B());\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A plain call of a script interface's method beside an object type's
/// property below `k` additions: the property read by name off the
/// object view, called with the receiver (INT-087, I-441).
fn nested_interface_own_call(k: usize) -> String {
    format!(
        "// result: 3\ninterface I {{\n  m(x: number): number;\n}}\ntype B = {{ m: (x: number) => number }};\nclass C implements I {{\n  v = 2;\n  m(x: number): number {{\n    return x + this.v;\n  }}\n}}\nfunction f(u: I | B): number {{\n  return {}u.m(1){};\n}}\nfunction main(): number {{\n  return f(new C());\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A plain call of a property of a union of function types beside a
/// method below `k` additions: the held function viewed as the call's
/// signature's (INT-087, I-446).
fn nested_union_property_call(k: usize) -> String {
    format!(
        "// result: 100\nclass A {{\n  k = 1;\n  m(x: 1): number {{\n    return this.k + x;\n  }}\n}}\nclass B {{\n  m: ((x: 1) => number) | ((x: 1, y?: string) => number) = (x: 1, y?: string): number => 100;\n}}\nfunction f(u: A | B): number {{\n  return {}u.m(1){};\n}}\nfunction main(): number {{\n  return f(new B());\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A call through a cast past a union's member of methods and properties
/// with a spread below `k` additions: the spread's arguments bound by the
/// cast's signature (INT-087, I-446).
fn nested_cast_field_view_spread(k: usize) -> String {
    format!(
        "// result: 103\nclass A {{\n  k = 1;\n  m(x: 1): number {{\n    return this.k + x;\n  }}\n}}\nclass B {{\n  m = (x: 1, y?: string): number => 100 + x + (y === undefined ? 0 : y.length);\n}}\nconst xs: [string] = [\"qq\"];\nfunction f(u: A | B): number {{\n  return {}(u.m as (x: 1, y: string) => number)(1, ...xs){};\n}}\nfunction main(): number {{\n  return f(new B());\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A call of a member ending a chain in parentheses under `!` that the
/// chain goes on after below `k` additions: the `!` of `undefined` in the
/// inner chain's branch, `undefined` in the later ones (INT-087, I-438).
fn nested_asserted_link(k: usize) -> String {
    format!(
        "// result: 1\nfunction f(x: {{ h: string }} | undefined): number {{\n  return {}((x?.h.at!)?.(0)?.length ?? 5){};\n}}\nfunction main(): number {{\n  return f({{ h: \"ab\" }});\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A call by a key of a type parameter of one name of a union of classes'
/// method below `k` additions (INT-085, I-400).
fn nested_generic_key_call(k: usize) -> String {
    format!(
        "// result: 20\nclass A {{\n  v = 1;\n  m(): number {{\n    return this.v;\n  }}\n}}\nclass B {{\n  w = 2;\n  m(): number {{\n    return this.w * 10;\n  }}\n}}\nfunction f<K extends \"m\">(c: A | B, k: K): number {{\n  return {}c[k](){};\n}}\nfunction main(): number {{\n  return f(new B(), \"m\");\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A `delete` of a narrowed `this`'s member its class does not declare
/// below `k` additions: the dispatch over the subclass's view and the
/// rest's own view, each a `DeleteField` (INT-086, I-430).
fn nested_narrowed_this_delete(k: usize) -> String {
    format!(
        "// result: 1\n// trusts its guards: the bound is of the reads they narrow\nclass C {{\n  isZ(): this is {{ z?: number }} {{\n    return true;\n  }}\n  t(): number {{\n    if (this.isZ()) {{\n      return {}(delete this.z ? 1 : 0){};\n    }}\n    return 0;\n  }}\n}}\nclass D extends C {{\n  z?: number = 4;\n}}\nfunction main(): number {{\n  return new D().t();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A member of a `this` narrowed twice in a branch no value reaches below
/// `k` additions: `this` narrowed to the class that has it (INT-086,
/// I-431).
fn nested_unreached_this_read(k: usize) -> String {
    format!(
        "// result: 7\nclass Other {{\n  a = 1;\n}}\nclass Third {{\n  t = 2;\n}}\nclass C {{\n  m(): number {{\n    if (this instanceof Other && this instanceof Third) {{\n      return {}this.a{};\n    }}\n    return 7;\n  }}\n}}\nfunction main(): number {{\n  return new C().m();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A narrowed `this`'s member by a key of one literal type below `k`
/// additions: the key run after the held `this`, the read by the value's
/// class (INT-086, I-434).
fn nested_narrowed_this_key_read(k: usize) -> String {
    format!(
        "// result: 3\n// trusts its guards: the bound is of the reads they narrow\nconst K = \"z\";\nclass C {{\n  isZ(): this is {{ z?: number }} {{\n    return true;\n  }}\n  t(): number {{\n    if (this.isZ()) {{\n      return {}(this[K] ?? 0){};\n    }}\n    return 0;\n  }}\n}}\nclass D extends C {{\n  z?: number = 3;\n}}\nfunction main(): number {{\n  return new D().t();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A value of a `this` in a branch no value reaches whose place only the
/// intersection fits, below `k` additions: `this` viewed as the part, then
/// checked as the place's type (INT-090, I-448).
fn nested_unreached_checked_value(k: usize) -> String {
    format!(
        "// result: 9\nclass Other {{\n  a = 1;\n}}\nfunction both(o: {{ a: number; c: number }}): number {{\n  return o.a + o.c;\n}}\nclass C {{\n  c = 3;\n  m(): number {{\n    if (this instanceof Other) {{\n      return {}both(this){};\n    }}\n    return 9;\n  }}\n}}\nfunction main(): number {{\n  return new C().m();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// An assignment pattern of names of two candidates of a `this` in a
/// branch no value reaches, below `k` additions: each name read off its
/// own view of the held value (INT-090, I-448).
fn nested_unreached_pattern(k: usize) -> String {
    format!(
        "// result: 5\nclass Other {{\n  k = 1;\n}}\nclass C {{\n  j = 2;\n  m(): number {{\n    if (this instanceof Other) {{\n      let j = 0;\n      let k = 0;\n      return {}(({{ j, k }} = this), j + k){};\n    }}\n    return 5;\n  }}\n}}\nfunction main(): number {{\n  return new C().m();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A use of a member two parts declare at two types (TypeScript's
/// `never`), below `k` additions: the view of `this` checked at the
/// argument's place (INT-093, D-543). (A generic part's member, which
/// TypeScript types `any`, is row `any-ban`'s error, STC0065.)
fn nested_unreached_checked_use(k: usize) -> String {
    format!(
        "// result: 7\nclass Other {{\n  a = 1;\n}}\nclass Third {{\n  a = \"x\";\n}}\nfunction size(n: number): number {{\n  return n;\n}}\nclass C {{\n  m(): number {{\n    if (this instanceof Other && this instanceof Third) {{\n      return {}size(this.a){};\n    }}\n    return 7;\n  }}\n}}\nfunction main(): number {{\n  return new C().m();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// An assignment pattern of a name the class and a part declare at two
/// types, below `k` additions: that name's read checked at `never`, the
/// other read off its part (INT-093, D-543).
fn nested_unreached_checked_pattern(k: usize) -> String {
    format!(
        "// result: 5\nclass Other {{\n  k = 1;\n  j = \"s\";\n}}\nclass C {{\n  j = 2;\n  m(): number {{\n    if (this instanceof Other) {{\n      let j: never;\n      let k = 0;\n      return {}(({{ j, k }} = this), k){};\n    }}\n    return 5;\n  }}\n}}\nfunction main(): number {{\n  return new C().m();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A member of a `this` in a branch no value reaches by a key of several
/// names, below `k` additions: the part that has each (INT-090, I-448).
fn nested_unreached_key_read(k: usize) -> String {
    format!(
        "// result: 5\nclass Other {{\n  a = 1;\n}}\nclass Third {{\n  a = 2;\n  t = 3;\n  s = \"x\";\n}}\nclass C {{\n  m(key: \"a\" | \"t\"): number {{\n    if (this instanceof Other && this instanceof Third) {{\n      return {}this[key]{};\n    }}\n    return 5;\n  }}\n}}\nfunction main(): number {{\n  return new C().m(\"t\");\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A limit: its name, a script of size `k`, the largest size within it, and
/// what one size more gives.
type Limit<'a> = (&'a str, fn(usize) -> String, usize, &'a str);

/// A value below `k` additions in the body of a `for` (INT-022): the
/// `for`, its body's block, the `return` and the additions.
fn nested_in_for(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(): number {{\n  for (let i = 0; i < 1; i++) {{\n    return {}7{};\n  }}\n  return 0;\n}}\nfunction main(): number {{\n  return f();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// The same in the body of a `do`…`while`, whose end no path reaches (a
/// statement after it is TypeScript's unreachable code, TS7027, INT-008).
fn nested_in_do(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(): number {{\n  do {{\n    return {}7{};\n  }} while (false);\n}}\nfunction main(): number {{\n  return f();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A `for…of`'s loop variable below `k` additions in its body.
fn nested_in_for_of(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(): number {{\n  for (const x of [7]) {{\n    return {}x{};\n  }}\n  return 0;\n}}\nfunction main(): number {{\n  return f();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// The same of a head that names a variable declared outside the loop:
/// the body is the block of its write and the written body, a level more.
fn nested_in_for_of_outside(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(): number {{\n  let x = 0;\n  for (x of [7]) {{\n    return {}x{};\n  }}\n  return 0;\n}}\nfunction main(): number {{\n  return f();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A `for…in`'s key below `k` additions in its body: the block of the
/// held object and the `for…of`, then its body.
fn nested_in_for_in(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(): number {{\n  for (const k in {{ abcdefg: 1 }}) {{\n    return {}k.length{};\n  }}\n  return 0;\n}}\nfunction main(): number {{\n  return f();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A `let` without an initializer read below `k` additions: its read
/// viewed as its type, `k + 4` levels.
fn nested_unassigned_let(k: usize) -> String {
    nested_after(
        "function f(): number",
        "  let v: number;\n  v = 7;\n",
        k,
        "v",
        "f()",
        "7",
    )
}

/// A field of an object literal below `k` additions: the read, the
/// literal, the field's origin (a level of the contract's measure that no
/// node stands for) and its value, `k + 6` levels (INT-019).
fn nested_object_literal(k: usize) -> String {
    nested_after("function f(): number", "", k, "{ v: 7 }.v", "f()", "7")
}

/// A field of an object literal with a spread below `k` additions: the
/// read, the literal, the property's own source, its field's origin and
/// its value, `k + 7` levels.
fn nested_spread_source(k: usize) -> String {
    nested_after(
        "function f(e: {}): number",
        "",
        k,
        "{ ...e, v: 7 }.v",
        "f({})",
        "7",
    )
}

/// A value two optional spreads keep as their field's fallback, below `k`
/// additions: the read, the literal, and the value at the end of its
/// field's chain of three origins, `k + 8` levels.
fn nested_fallback_chain(k: usize) -> String {
    nested_after(
        "function f(m: { v?: number }): number",
        "",
        k,
        "{ v: 7, ...m, ...m }.v",
        "f({})",
        "7",
    )
}

/// A field that three optional spreads write and nothing ends, read by a
/// `??`, below `k` additions: the coalescing, the read, the literal, and
/// its field's chain of three origins, `k + 8` levels.
fn nested_spread_chain(k: usize) -> String {
    nested_after(
        "function f(m: { v?: number }): number",
        "",
        k,
        "({ ...m, ...m, ...m }.v ?? 7)",
        "f({})",
        "7",
    )
}

/// An element at a key of a string literal type that names a number,
/// below `k` additions: the read, the index (the key, then the number) and
/// the key, `k + 5` levels.
fn nested_named_index(k: usize) -> String {
    nested_after(
        "function f(xs: number[]): number",
        "  const k = \"0\";\n",
        k,
        "xs[k]",
        "f([7])",
        "7",
    )
}

/// An element of a `Record` of number keys below `k` additions: the read,
/// the key's `ToString` and the key, `k + 5` levels.
fn nested_property_key(k: usize) -> String {
    nested_after(
        "function f(r: Record<number, number>, n: number): number",
        "",
        k,
        "r[n]",
        "f({ 1: 7 }, 1)",
        "7",
    )
}

/// The length of an array of a string's characters below `k` additions:
/// the read, the array, the collection by `Array.from` and the string,
/// `k + 6` levels.
fn nested_collected_spread(k: usize) -> String {
    nested_after(
        "function f(s: string): number",
        "",
        k,
        "[...s].length",
        "f(\"abcdefg\")",
        "7",
    )
}

/// An element of an array literal below `k` additions: the read, the
/// array and the element, `k + 5` levels.
fn nested_array_element(k: usize) -> String {
    nested_after("function f(): number", "", k, "[7][0]", "f()", "7")
}

/// A narrowed field below `k` additions: the `Narrowed`, the field's
/// read and the receiver, `k + 5` levels (INT-030).
fn nested_narrowed_field(k: usize) -> String {
    nested_after(
        "function f(o: { v: number | null }): number",
        "  if (o.v === null) {\n    return 0;\n  }\n",
        k,
        "o.v",
        "f({ v: 7 })",
        "7",
    )
}

/// A property its literal key names, narrowed inside the indexed access,
/// below `k` additions: `k + 5` levels. (A tuple's element is no narrowed
/// read: row `stable-predicate-reference`, PRF-028.)
fn nested_narrowed_element(k: usize) -> String {
    nested_after(
        "function f(t: { a: number | string }): number",
        "  if (typeof t[\"a\"] === \"string\") {\n    return 0;\n  }\n",
        k,
        "t[\"a\"]",
        "f({ a: 7 })",
        "7",
    )
}

/// `x.length` of a `string | string[]` below `k` additions: the
/// `Sequence`, its `Ternary`, a branch's read, its view and the
/// temporary's read, `k + 7` levels (the held receiver is `k + 5`).
fn nested_dispatched_read(k: usize) -> String {
    nested_after(
        "function f(x: string | string[]): number",
        "",
        k,
        "x.length",
        "f(\"abcdefg\")",
        "7",
    )
}

/// `x.toString().length` of a `string | number | boolean` below `k`
/// additions: three groups, a `Ternary` in the other's `else`, `k + 9`
/// levels.
fn nested_dispatched_call(k: usize) -> String {
    nested_after(
        "function f(x: string | number | boolean): number",
        "",
        k,
        "x.toString().length",
        "f(1234567)",
        "7",
    )
}

/// `o.f()` of a field that holds a function below `k` additions: the
/// call, the field's read and the receiver, `k + 5` levels.
fn nested_field_call(k: usize) -> String {
    format!(
        "// result: 7\nfunction seven(): number {{\n  return 7;\n}}\n{}",
        nested_after(
            "function f(o: { g: () => number }): number",
            "",
            k,
            "o.g()",
            "f({ g: seven })",
            "7"
        )
        .split_once('\n')
        .map_or("", |(_, rest)| rest)
    )
}

/// `x.toUpperCase().length` of a `string | { toUpperCase: () => string }`
/// below `k` additions: the read, the `Sequence`, its `Ternary`, the
/// object's call, the field's read, its view and the temporary's read,
/// `k + 9` levels.
fn nested_dispatched_field_call(k: usize) -> String {
    nested_after(
        "function f(x: string | { toUpperCase: () => string }): number",
        "",
        k,
        "x.toUpperCase().length",
        "f(\"abcdefg\")",
        "7",
    )
}

/// `n in r ? 7 : 0` below `k` additions: the conditional, the `in`, the
/// key's `ToString` and the key, `k + 6` levels.
fn nested_in_key(k: usize) -> String {
    nested_after(
        "function f(r: Record<number, number>, n: number): number",
        "",
        k,
        "(n in r ? 7 : 0)",
        "f({ 1: 1 }, 1)",
        "7",
    )
}

/// `delete o.p` (INT-035) tested below `k` additions: the conditional,
/// the `DeleteField` and its receiver, `k + 4` levels.
fn nested_delete(k: usize) -> String {
    nested_after(
        "function f(o: { p?: number }): number",
        "",
        k,
        "(delete o.p ? 7 : 0)",
        "f({ p: 1 })",
        "7",
    )
}

/// `delete o[K]` with `K = "p"` tested below `k` additions: the receiver
/// held while the key runs, its `Sequence`, its statements and the
/// receiver and the key two levels below the `DeleteField`, `k + 6`
/// levels.
fn nested_held_delete(k: usize) -> String {
    nested_after(
        "function f(o: { p?: number }): number",
        "  const K = \"p\";\n",
        k,
        "(delete o[K] ? 7 : 0)",
        "f({ p: 1 })",
        "7",
    )
}

/// `xs[L]` with `L = "length"` below `k` additions: the read, the held
/// receiver's `Sequence`, its statements and the receiver and the key,
/// `k + 6` levels (INT-031).
fn nested_held_key(k: usize) -> String {
    nested_after(
        "function f(xs: number[]): number",
        "  const L = \"length\";\n",
        k,
        "xs[L]",
        "f([1, 2, 3, 4, 5, 6, 7])",
        "7",
    )
}

/// `id(xs)[L]` below `k` additions: the receiver's call is a level deeper
/// than the key, so its argument, held two levels below the hold, is the
/// tree's deepest, `k + 7` levels (INT-031).
fn nested_held_call_receiver(k: usize) -> String {
    format!(
        "// result: 7\nfunction id(a: number[]): number[] {{\n  return a;\n}}\n{}",
        nested_after(
            "function f(xs: number[]): number",
            "  const L = \"length\";\n",
            k,
            "id(xs)[L]",
            "f([1, 2, 3, 4, 5, 6, 7])",
            "7"
        )
        .split_once('\n')
        .map_or("", |(_, rest)| rest)
    )
}

/// `x[K]` of a `string | string[]`, `K = "length"`, below `k` additions:
/// a dispatch whose held receiver is followed by the key, `k + 7` levels
/// (INT-031).
fn nested_dispatched_held_key(k: usize) -> String {
    nested_after(
        "function f(x: string | string[]): number",
        "  const K = \"length\";\n",
        k,
        "x[K]",
        "f(\"abcdefg\")",
        "7",
    )
}

/// `id(xs, <k additions>)[L] = 1`, `L = "length"`: a write whose receiver,
/// held after it is built for its key, is deeper than the key (INT-031,
/// review round 4).
fn nested_held_written_receiver(k: usize) -> String {
    format!(
        "// result: 1\nfunction id(a: number[], n: number): number[] {{\n  return a;\n}}\nfunction f(xs: number[]): number {{\n  const L = \"length\";\n  id(xs, {}0{})[L] = 1;\n  return xs.length;\n}}\nfunction main(): number {{\n  return f([1, 2, 3]);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// `id(x, <k additions>)[K]` of a `number[] & { extra?: number }`, `K =
/// "extra"`: a read by name whose receiver, held after it is built for
/// its key, is deeper than the key (INT-031, review round 4).
fn nested_held_read_receiver(k: usize) -> String {
    format!(
        "// result: 0\ntype X = number[] & {{ extra?: number }};\nfunction id(a: X, n: number): X {{\n  return a;\n}}\nfunction f(x: X): number | undefined {{\n  const K = \"extra\";\n  return id(x, {}0{})[K];\n}}\nfunction main(): number {{\n  return 0;\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// `x[k].length` of a `string | string[]` by a `k: `${number}``, below `k`
/// additions: a dispatched element whose index is the held key by its
/// name, `k + 12` levels (INT-031, review round 7).
fn nested_dispatched_key_index(k: usize) -> String {
    nested_after(
        "function f(x: string | string[], i: `${number}`): number",
        "",
        k,
        "x[i].length",
        "f([\"abcdefg\"], \"0\")",
        "7",
    )
}

/// `xs[k]` with `k: `${number}`` below `k` additions: the read, the key's
/// `Sequence`, its `Ternary`, the test, the name, the number and the held
/// key's read, `k + 9` levels (INT-031).
fn nested_key_index(k: usize) -> String {
    nested_after(
        "function f(xs: number[], k: `${number}`): number",
        "",
        k,
        "xs[k]",
        "f([7], \"0\")",
        "7",
    )
}

/// `x[i].length` of a `string | string[]` below `k` additions: the read,
/// the `Sequence`, its `Ternary`, a branch's element, its view and the
/// temporary's read, `k + 8` levels (INT-031).
fn nested_dispatched_element(k: usize) -> String {
    nested_after(
        "function f(x: string | string[], i: number): number",
        "",
        k,
        "x[i].length",
        "f([\"abcdefg\"], 0)",
        "7",
    )
}

/// `x.length` of a `number[] & { extra?: number }` below `k` additions:
/// the read, the part's view and the receiver, `k + 5` levels (INT-031).
fn nested_part_view(k: usize) -> String {
    nested_after(
        "function f(x: number[] & { extra?: number }): number",
        "",
        k,
        "x.length",
        "f([1, 2, 3, 4, 5, 6, 7])",
        "7",
    )
}

/// `xs[k]` of a `number[]` with `k: "length" | 0` below `k` additions: the
/// read's `Sequence`, the key's test's `Ternary`, the element, its index's
/// `Ternary`, the test, the name, the number and the held key's read, `k +
/// 10` levels (INT-033).
fn nested_member_key(k: usize) -> String {
    nested_after(
        "function f(xs: number[], k: \"length\" | 0): number",
        "",
        k,
        "xs[k]",
        "f([7], 0)",
        "7",
    )
}

/// `String(x[k]).length` of a `string | string[]` with `k: "length" | 0`
/// below `k` additions: the length, the call, then as
/// [`nested_member_key`] with the element decided by the value's tag (its
/// `Ternary`) between the key's test and the element, `k + 13` levels
/// (INT-033).
fn nested_dispatched_member_key(k: usize) -> String {
    nested_after(
        "function f(x: string | string[], k: \"length\" | 0): number",
        "",
        k,
        "String(x[k]).length",
        "f([\"abcdefg\"], 0)",
        "7",
    )
}

/// `x[i]` of a `(number[] & { e?: number }) | number[]` below `k`
/// additions: the element, the receiver's view as the union of its parts
/// and the receiver, `k + 5` levels (INT-033).
fn nested_parts_view(k: usize) -> String {
    nested_after(
        "function f(x: (number[] & { e?: number }) | number[], i: number): number",
        "",
        k,
        "x[i]",
        "f([7], 0)",
        "7",
    )
}

/// `(x.a ?? 7)` of a `string & { a?: number }` below `k` additions: the
/// `??`, the read's `Sequence`, the held receiver's declaration and its
/// value, `k + 6` levels (INT-033).
fn nested_brand_member(k: usize) -> String {
    nested_after(
        "function f(x: string & { a?: number }): number",
        "",
        k,
        "(x.a ?? 7)",
        "f(\"s\")",
        "7",
    )
}

/// `x.a` of a `T & { e?: number }`, `T extends { a: number }`, below `k`
/// additions: the read, the view of the value as its constraint and the
/// value, `k + 5` levels (INT-033).
fn nested_constraint_field(k: usize) -> String {
    nested_after(
        "function f<T extends { a: number }>(x: T & { e?: number }): number",
        "",
        k,
        "x.a",
        "f({ a: 7 })",
        "7",
    )
}

/// A written field of an object literal of a union type below `k`
/// additions: the read, the view as the union, the literal built by name
/// and the field's value, `k + 6` levels (INT-032).
fn nested_literal_by_name(k: usize) -> String {
    nested_after(
        "function f(v: { a: number } | { b: number }): number",
        "",
        k,
        "{ ...v, w: 7 }.w",
        "f({ a: 1 })",
        "7",
    )
}

/// The interface field a spread of an interface's value copies, below `k`
/// additions: the read, the literal and the field's origin, a level of the
/// contract's measure beside the spread's value, `k + 5` levels (INT-032).
fn nested_interface_spread(k: usize) -> String {
    nested_after(
        "interface P { w: number }\nfunction f(p: P): number",
        "",
        k,
        "{ ...p }.w",
        "f({ w: 7 })",
        "7",
    )
}

/// A template's conversion of a number below `k` additions: the read of
/// its `length`, the template's concatenation, the conversion and the
/// value (INT-020).
fn nested_template(k: usize) -> String {
    nested_after(
        "function f(x: number): number",
        "",
        k,
        "`a${x}`.length",
        "f(7)",
        "2",
    )
}

/// A template of eight parts below `k` additions: their balanced
/// concatenation, three levels of `+` under the template's own (INT-020).
fn nested_long_template(k: usize) -> String {
    nested_after(
        "function f(s: string): number",
        "",
        k,
        "`${s}${s}${s}${s}${s}${s}${s}${s}`.length",
        "f(\"x\")",
        "8",
    )
}

/// `+` of a string and a number, held to the primitives and converted, below
/// `k` additions (INT-020, PRF-034).
fn nested_concatenation(k: usize) -> String {
    nested_after(
        "function f(x: number): number",
        "",
        k,
        "(\"a\" + x).length",
        "f(7)",
        "2",
    )
}

/// `typeof x` as a value below `k` additions: the sequence, its held
/// operand and the chain of six tests (INT-020).
fn nested_typeof_value(k: usize) -> String {
    nested_after(
        "function f(x: unknown): number",
        "",
        k,
        "(typeof x).length",
        "f(null)",
        "6",
    )
}

/// An assignment used as a value below `k` additions: the sequence, the
/// held value and its write (INT-020).
fn nested_assignment_value(k: usize) -> String {
    nested_after(
        "function f(): number",
        "  let y = 0;\n",
        k,
        "(y = 7)",
        "f()",
        "7",
    )
}

/// A compound assignment used as a value below `k` additions: the
/// sequence, the held operator and its operands (INT-020).
fn nested_compound_value(k: usize) -> String {
    nested_after(
        "function f(): number",
        "  let y = 6;\n",
        k,
        "(y += 1)",
        "f()",
        "7",
    )
}

/// A prefix update used as a value below `k` additions: the sequence,
/// the held addition, its read's conversion, the read and the one (INT-020,
/// PRF-034).
fn nested_prefix_update(k: usize) -> String {
    nested_after(
        "function f(): number",
        "  let y = 6;\n",
        k,
        "(++y)",
        "f()",
        "7",
    )
}

/// A postfix update below `k` additions: the update alone (INT-020).
fn nested_postfix_update(k: usize) -> String {
    nested_after(
        "function f(): number",
        "  let y = 7;\n",
        k,
        "(y++)",
        "f()",
        "7",
    )
}

/// A logical assignment used as a value below `k` additions (INT-020).
fn nested_logical_value(k: usize) -> String {
    nested_after(
        "function f(): number",
        "  let y: number | undefined = undefined;\n",
        k,
        "(y ??= 7)",
        "f()",
        "7",
    )
}

/// The comma below `k` additions: the value after the call (INT-020).
fn nested_comma(k: usize) -> String {
    nested_after(
        "function h(): number {\n  return 1;\n}\nfunction f(): number",
        "",
        k,
        "(h(), 7)",
        "f()",
        "7",
    )
}

/// `void` below `k` additions: `undefined` after the call, compared
/// (INT-020).
fn nested_void(k: usize) -> String {
    nested_after(
        "function h(): number {\n  return 1;\n}\nfunction f(): number",
        "",
        k,
        "(void h() === undefined ? 7 : 0)",
        "f()",
        "7",
    )
}

/// `fromString` through an interface that extends `BigIntConstructor`
/// below `k` additions: the intrinsic after its receiver (INT-020).
fn nested_from_string(k: usize) -> String {
    nested_after(
        "interface P extends BigIntConstructor {}\nfunction f(p: P): number",
        "",
        k,
        "(p.fromString(\"7\") === 7n ? 7 : 0)",
        "f(BigInt)",
        "7",
    )
}

/// `typeof` of `typeof` … of `x`, `k` deep: each a sequence whose held
/// operand is two levels below it, deeper than its chain of tests (INT-020,
/// review round 2).
fn nested_typeof_operand(k: usize) -> String {
    format!(
        "// result: 6\nfunction f(x: unknown): number {{\n  return ({}x).length;\n}}\nfunction main(): number {{\n  return f(null);\n}}\n",
        "typeof ".repeat(k)
    )
}

/// A compound assignment of a field used as a value below `k` additions:
/// the sequence, the held receiver, the held operator, the field's read
/// and the held receiver's read (INT-034).
fn nested_field_compound(k: usize) -> String {
    nested_after(
        "type O = { p: number };\nfunction f(o: O): number",
        "",
        k,
        "(o.p += 6)",
        "f({ p: 1 })",
        "7",
    )
}

/// A compound assignment of an element by a held key below `k` additions
/// (INT-034).
fn nested_element_compound(k: usize) -> String {
    nested_after(
        "function f(xs: number[], i: number): number",
        "",
        k,
        "(xs[i] *= 7)",
        "f([1], 0)",
        "7",
    )
}

/// A postfix update of a field below `k` additions: the held read, the
/// held step, its operand's conversion and that one's (INT-034, PRF-034).
fn nested_field_postfix(k: usize) -> String {
    nested_after(
        "type O = { p: number };\nfunction f(o: O): number",
        "",
        k,
        "(o.p++)",
        "f({ p: 7 })",
        "7",
    )
}

/// A prefix update of an element below `k` additions (INT-034).
fn nested_element_prefix(k: usize) -> String {
    nested_after(
        "function f(xs: number[]): number",
        "",
        k,
        "(++xs[0])",
        "f([6])",
        "7",
    )
}

/// An assignment of a field used as a value below `k` additions
/// (INT-034).
fn nested_field_assignment(k: usize) -> String {
    nested_after(
        "type O = { p: number };\nfunction f(o: O): number",
        "",
        k,
        "(o.p = 7)",
        "f({ p: 1 })",
        "7",
    )
}

/// A logical assignment of a field below `k` additions: the operator,
/// the conditional write's sequence, its held value and its write
/// (INT-034).
fn nested_field_logical(k: usize) -> String {
    nested_after(
        "type O = { p?: number };\nfunction f(o: O): number",
        "",
        k,
        "(o.p ??= 7)",
        "f({})",
        "7",
    )
}

/// An update of a value that may be a number or a bigint below `k`
/// additions: the held read, the step's test and its branches' views
/// (INT-034, I-189).
fn nested_mixed_update(k: usize) -> String {
    nested_after(
        "function f(x: number | bigint): number",
        "",
        k,
        "(x++ === 7 ? 7 : 0)",
        "f(7)",
        "7",
    )
}

/// A write by a key that may name a member below `k` additions: the
/// chain of the key's tests, its blocks, the element's store and its
/// index by the key's name (INT-034, I-181).
fn nested_keyed_write(k: usize) -> String {
    nested_after(
        "function pick(): \"length\" | 0 {\n  return 0;\n}\nfunction f(xs: number[]): number",
        "",
        k,
        "(xs[pick()] = 7)",
        "f([1])",
        "7",
    )
}

/// A compound assignment of a narrowed field below `k` additions: the
/// narrowed read of the held receiver (INT-034).
fn nested_narrowed_compound(k: usize) -> String {
    nested_after(
        "type O = { p?: number };\nfunction f(o: O): number",
        "  if (o.p === undefined) {\n    return 0;\n  }\n",
        k,
        "(o.p += 6)",
        "f({ p: 1 })",
        "7",
    )
}

/// A closure called where it is written below `k` additions: the call,
/// the closure and its body's value, `k + 5` levels (INT-021).
fn nested_closure_expression(k: usize) -> String {
    nested_in("function main(): number", k, "(() => 7)()", "7")
}

/// A closure of a block called below `k` additions: the call, the closure,
/// its block, the `return` and its value, `k + 7` levels.
fn nested_closure_block(k: usize) -> String {
    nested_in("function main(): number", k, "(() => { return 7; })()", "7")
}

/// `k` closures, each called where it is written and the value of the one
/// around it: a call and a closure each, `2k + 3` levels with the
/// innermost's value.
fn nested_closures(k: usize) -> String {
    format!(
        "// result: 7\nfunction main(): number {{\n  return {}7{};\n}}\n",
        "(() => ".repeat(k),
        ")()".repeat(k)
    )
}

/// A nested function whose `return` holds `k` additions: the function's
/// body, the assignment of its closure, the closure, its block, the
/// `return`, the additions and a literal, `k + 6` levels.
fn nested_function_body(k: usize) -> String {
    format!(
        "// result: 7\nfunction main(): number {{\n  function f(): number {{\n    return {}7{};\n  }}\n  return f();\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A nested function that waits for a local, in `k` blocks: the body, the
/// blocks, then the assignment of the function's closure after the
/// local's declaration, the closure, its block, the `return` and the
/// read, `k + 6` levels (the function's `let` and its placeholder are
/// fewer).
fn nested_waiting_function(k: usize) -> String {
    format!(
        "// result: 7\nfunction main(): number {{\n  let r = 0;\n  {}function f(): number {{ return v; }} const v = 7; r = f();{}\n  return r;\n}}\n",
        "{ ".repeat(k),
        " }".repeat(k)
    )
}

/// A call of the function an element holds below `k` additions: the call,
/// the element read, its receiver and index, `k + 5` levels.
fn nested_element_call(k: usize) -> String {
    format!(
        "// result: 7\nfunction main(): number {{\n  const fs = [(): number => 7];\n  return {}fs[0](){};\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A call of a value of a union of function types below `k` additions:
/// the conversion, the call, the cast to the union's signature and the
/// callee's read (INT-042).
fn nested_union_call(k: usize) -> String {
    nested_after(
        "function f(g: ((x: number) => number) | ((x: number) => string)): number",
        "",
        k,
        "Number(g(7))",
        "f((x: number) => x)",
        "7",
    )
}

/// A call of a value of a type parameter through its bound below `k`
/// additions: the call, the view and the callee's read (INT-042).
fn nested_bounded_call(k: usize) -> String {
    nested_after(
        "function f<F extends (x: number) => number>(g: F): number",
        "",
        k,
        "g(7)",
        "f((x: number) => x)",
        "7",
    )
}

/// A call of a field that holds a union of function types below `k`
/// additions: the conversion, the call, the cast, the field's read and its
/// receiver (INT-042).
fn nested_union_field_call(k: usize) -> String {
    nested_after(
        "function f(h: { g: ((x: number) => number) | ((x: number) => string) }): number",
        "",
        k,
        "Number(h.g(7))",
        "f({ g: (x: number) => x })",
        "7",
    )
}

/// The same field of a dispatch's objects below `k` additions: the
/// `Sequence`, its chain, the call, the cast, the assertion and the held
/// callee's read (INT-042).
fn nested_dispatched_union_field_call(k: usize) -> String {
    nested_after(
        "function f(x: string | { toUpperCase: (() => string) | (() => number) }): number",
        "",
        k,
        "String(x.toUpperCase()).length",
        "f(\"abcdefg\")",
        "7",
    )
}

/// An operand of a type parameter's value viewed through its bound below
/// `k` additions: the operator, the view and the read (INT-042, I-193).
fn nested_operand_view(k: usize) -> String {
    nested_after(
        "function f<T extends number>(t: T): number",
        "",
        k,
        "t * 1",
        "f(7)",
        "7",
    )
}

/// A call of a union with an interface's call signature below `k`
/// additions: `Object`'s call signature on the value (INT-042).
fn nested_object_call(k: usize) -> String {
    nested_after(
        "function f(g: StringConstructor | ((s: string) => string)): number",
        "",
        k,
        "g(\"abcdefg\").length",
        "f(String)",
        "7",
    )
}

/// A `new` of a value of a union of constructors below `k` additions:
/// `Object`'s construct signature on the value (INT-043, CD-015).
fn nested_union_new(k: usize) -> String {
    nested_after(
        "function f(c: typeof RegExp | typeof TextEncoder): number",
        "",
        k,
        "String(new c(\"abcdefg\")).length",
        "f(RegExp)",
        "9",
    )
}

/// The same `new` of a type parameter's value, viewed through its bound
/// (INT-043).
fn nested_bounded_union_new(k: usize) -> String {
    nested_after(
        "function f<C extends typeof RegExp | typeof TextEncoder>(c: C): number",
        "",
        k,
        "String(new c(\"abcdefg\")).length",
        "f(RegExp)",
        "9",
    )
}

/// A call of a branded primitive's brand's method below `k` additions, in
/// a function nothing calls (its run throws `TypeError`): the dispatch's
/// `Sequence`, the branch's held `undefined` and the call of it, the
/// assertion and the read (INT-042, I-184).
fn nested_brand_call(k: usize) -> String {
    nested_after(
        "interface I {\n  m?(): number;\n}\nfunction f(x: string & I): number",
        "",
        k,
        "x.m!()",
        "7",
        "7",
    )
}

/// A value below `k` additions in a case of a `switch` (INT-055): the
/// `switch`, the case's block, the `return` and the additions.
fn nested_in_switch(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(n: number): number {{\n  switch (n) {{\n    case 1:\n      return {}7{};\n    default:\n      return 0;\n  }}\n}}\nfunction main(): number {{\n  return f(1);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// The same in a `switch` whose discriminant is held for an expression
/// label: a level deeper, the block of its hold.
fn nested_in_held_switch(k: usize) -> String {
    format!(
        "// result: 7\nconst one = 1;\nfunction f(n: number): number {{\n  switch (n) {{\n    case one:\n      return {}7{};\n    default:\n      return 0;\n  }}\n}}\nfunction main(): number {{\n  return f(1);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// The same in a clause of a `switch` that runs on: the block, the frame,
/// its `default`'s block, the `if` and its block. The clause before it ends
/// in an `if` of two `return`s, which the lowering runs on from (no clause
/// runs into the next: that is TypeScript's TS7029 in submilli mode,
/// INT-008).
fn nested_in_switch_that_runs_on(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(n: number): number {{\n  switch (n) {{\n    case 1:\n      if (n > 1) {{\n        return 0;\n      }} else {{\n        return f(2);\n      }}\n    case 2:\n      return {}7{};\n  }}\n  return 0;\n}}\nfunction main(): number {{\n  return f(1);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// An expression label below `k` additions: its comparison of the held
/// discriminant holds it.
fn nested_in_switch_label(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(n: number): number {{\n  switch (n) {{\n    case {}7{}:\n      return 7;\n    default:\n      return 0;\n  }}\n}}\nfunction main(): number {{\n  return f(7);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// The contract's own measure of the tree we publish for `source`
/// (`tree_height::check_typed`, as the engine's `desugar` takes it): its
/// failure, `None` where it holds or nothing is published.
fn contract_measure(source: &str) -> Option<String> {
    let parsed = FRONT_END.parse_script(source.to_string(), contract::FileId(0));
    let stdlib = stdlib();
    let stdlib: Vec<&contract::PackageDeclaration> = stdlib.iter().collect();
    let checked = parsed.check(&up::script_request(&stdlib)).ok()?;
    up::tree_height::check_typed(&checked.typed_ast, up::CompilerStage::Infer)
        .err()
        .map(|failure| format!("{failure:?}"))
}

/// What `source` gives past a bound: ours, each error printed.
fn refused(source: &str) -> Vec<String> {
    let parsed = FRONT_END.parse_script(source.to_string(), contract::FileId(0));
    let stdlib = stdlib();
    let stdlib: Vec<&contract::PackageDeclaration> = stdlib.iter().collect();
    match parsed.check(&up::script_request(&stdlib)) {
        Ok(checked) => vec![format!("Ok({:?})", checked.diagnostics)],
        Err(error) => match error.fatal {
            Some(contract::compiler_error::CompilerFailure::Limit { message, .. }) => {
                vec![format!("Limit: {message}")]
            }
            Some(other) => vec![format!("{other:?}")],
            None => error
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.clone())
                .collect(),
        },
    }
}

/// Whether `errors` is the one error `expected` (or, for a type's text the
/// checker shortens, starts with it).
fn is_only(errors: &[String], expected: &str) -> bool {
    matches!(errors, [only] if only.starts_with(expected))
}

const TYPED_HEIGHT: &str =
    "Limit: lowered expression nesting exceeds the compiler limit of 1024 levels";
const TYPE_NODES: &str = "Limit: type is larger than the compiler limit of 65536 parts";
const TYPE_DEPTH: &str = "Limit: type nesting exceeds the compiler limit of 512 levels";

/// A loop's name, its shape, our bound and the back end's.
type LoopHeight<'a> = (&'a str, fn(usize) -> String, usize, usize);

/// The loops (INT-022): the shape, the most additions our lowering takes
/// (the contract's measure, `tree_height::check_typed`, at infer's end),
/// and the most the pinned back end runs, whose `desugar` makes a loop's
/// body deeper (a `while` of a block of an `if`) before codegen measures
/// it again: a tree between the two is one the contract takes and the back
/// end stops with its height limit, an upstream defect (I-280, D-190;
/// its run test waits for the issue's id, D-219).
const LOOP_HEIGHTS: [LoopHeight<'_>; 5] = [
    ("a for", nested_in_for, 1019, 1016),
    ("a do", nested_in_do, 1019, 1017),
    ("a for-of", nested_in_for_of, 1019, 1015),
    (
        "a for-of of a head outside",
        nested_in_for_of_outside,
        1018,
        1014,
    ),
    ("a for-in", nested_in_for_in, 1017, 1013),
];

#[test]
fn a_loop_is_within_the_contracts_height_and_runs_below_the_back_ends() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (name, shape, ours, runs) in LOOP_HEIGHTS {
            if !is_only(&refused(&shape(ours)), "Ok([])") {
                failures.push(format!("{name}: ours refuses {ours}"));
            }
            if !is_only(&refused(&shape(ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{name}: ours takes {}", ours + 1));
            }
            let source = shape(runs);
            match run_ours(&source, "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{name} at {runs}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The `switch`es (INT-055): the shape, the most additions our lowering
/// takes, and the most the pinned back end runs, the same: a `switch`
/// reaches codegen as it is, which measures its height alike.
const SWITCH_HEIGHTS: [LoopHeight<'_>; 4] = [
    ("a switch", nested_in_switch, 1019, 1019),
    ("a held switch", nested_in_held_switch, 1018, 1018),
    (
        "a switch that runs on",
        nested_in_switch_that_runs_on,
        1016,
        1016,
    ),
    ("an expression label", nested_in_switch_label, 1019, 1019),
];

/// `throw` and `try` (INT-056): a chain of additions returned from a
/// `try`'s block, from its catch clause and from its `finally`, each a
/// level below the `try` (as a case's body is below its `switch`), and
/// one in the value a `throw` throws (an `Error`'s message: two calls
/// deeper).
fn nested_in_try(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(n: number): number {{\n  try {{\n    return {}7{};\n  }} catch {{\n    return 0;\n  }}\n}}\nfunction main(): number {{\n  return f(1);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_in_catch(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(n: number): number {{\n  try {{\n    throw new Error(\"e\");\n  }} catch (e) {{\n    return {}7{};\n  }}\n}}\nfunction main(): number {{\n  return f(1);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_in_finally(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(n: number): number {{\n  try {{\n    n = 0;\n  }} finally {{\n    return {}7{};\n  }}\n}}\nfunction main(): number {{\n  return f(1);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_in_thrown(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(n: number): number {{\n  try {{\n    throw new Error(String({}7{}));\n  }} catch (e) {{\n    return String(e) === \"Error: 7\" ? 7 : 0;\n  }}\n}}\nfunction main(): number {{\n  return f(1);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

const TRY_HEIGHTS: [LoopHeight<'_>; 4] = [
    ("a try's block", nested_in_try, 1019, 1019),
    ("a catch clause", nested_in_catch, 1019, 1019),
    ("a finally", nested_in_finally, 1019, 1019),
    ("a thrown value", nested_in_thrown, 1017, 1017),
];

/// Labels (INT-058): a chain of additions returned from a labeled block's
/// frame (the `switch`, its `default`'s block, the `return`), from a
/// labeled `if`'s frame (a block of the `default` around the `if` and its
/// block), after a flagged `break` (the block of the flag, the loop and its
/// block), and from a `finally` that holds a flag (its block of the hold
/// around the source's block).
fn nested_in_labeled_block(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(n: number): number {{\n  l: {{\n    if (n > 5) break l;\n    return {}7{};\n  }}\n  return 0;\n}}\nfunction main(): number {{\n  return f(1);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_in_labeled_if(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(n: number): number {{\n  l: if (n > 0) {{\n    if (n > 5) break l;\n    return {}7{};\n  }}\n  return 0;\n}}\nfunction main(): number {{\n  return f(1);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_after_flagged_break(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(n: number): number {{\n  o: for (;;) {{\n    for (;;) {{\n      if (n > 5) break o;\n      break;\n    }}\n    return {}7{};\n  }}\n  return 0;\n}}\nfunction main(): number {{\n  return f(1);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_in_holding_finally(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(n: number): number {{\n  o: for (;;) {{\n    try {{\n      for (;;) {{\n        break o;\n      }}\n    }} finally {{\n      return {}7{};\n    }}\n  }}\n  return 0;\n}}\nfunction main(): number {{\n  return f(1);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// The flagged jumps in `k` blocks: a `break` and a `continue` of an outer
/// loop, the deepest path the jump's write of its flag.
fn in_blocks_flagged_break(k: usize) -> String {
    nested_blocks(
        k,
        "n: number",
        "o: for (;;) {\nfor (;;) {\nbreak o;\n}\n}\nreturn 7;",
        "f(1)",
    )
}

fn in_blocks_flagged_continue(k: usize) -> String {
    nested_blocks(
        k,
        "n: number",
        "let t = 0;\no: for (let i = 0; i < 7; i++) {\nswitch (n) {\ncase 1:\nfor (;;) {\nt++;\ncontinue o;\n}\n}\n}\nreturn t;",
        "f(1)",
    )
}

/// The shape, the most additions (or blocks) our lowering takes, and the
/// most the pinned back end runs: a frame reaches codegen as it is; a loop
/// is made deeper by the back end's `desugar` (I-280), a level per loop.
const LABEL_HEIGHTS: [LoopHeight<'_>; 6] = [
    ("a labeled block", nested_in_labeled_block, 1019, 1019),
    ("a labeled if", nested_in_labeled_if, 1017, 1017),
    (
        "after a flagged break",
        nested_after_flagged_break,
        1018,
        1017,
    ),
    ("a holding finally", nested_in_holding_finally, 1015, 1014),
    ("a flagged break", in_blocks_flagged_break, 1015, 1013),
    ("a flagged continue", in_blocks_flagged_continue, 1013, 1009),
];

/// Casts (INT-023): a chain of casts, each a `Cast` a level above its
/// operand (checked from `unknown` to a union, then to a member of it, a
/// proven upcast back to the union, and so on); a chain of additions each
/// under a `satisfies` or a cast to its own type, neither of which is a
/// node of the tree (`casts`' `transparent_operand`, stepped through in `lower_expression`'s loop), so they are as deep as
/// the additions alone; and a non-null assertion's write of a chain of
/// additions (`x! = …`, I-195), whose target adds no level.
fn nested_casts(k: usize) -> String {
    let mut value = "u".to_string();
    for level in 0..k {
        let target = if level.is_multiple_of(2) {
            "number | string"
        } else {
            "number"
        };
        value = format!("({value} as {target})");
    }
    let result = if k.is_multiple_of(2) {
        "number"
    } else {
        "number | string"
    };
    format!(
        "// result: 7\nfunction f(u: unknown): {result} {{\n  return {value};\n}}\nfunction main(): number {{\n  return f(7) as number;\n}}\n"
    )
}

fn nested_satisfies(k: usize) -> String {
    format!(
        "// result: 7\nfunction main(): number {{\n  return {}7{};\n}}\n",
        "0 + (".repeat(k),
        " satisfies number)".repeat(k)
    )
}

fn nested_identity_casts(k: usize) -> String {
    format!(
        "// result: 7\nfunction main(): number {{\n  return {}7{};\n}}\n",
        "0 + (".repeat(k),
        " as number)".repeat(k)
    )
}

fn nested_non_null_write(k: usize) -> String {
    format!(
        "// result: 7\nfunction main(): number {{\n  let x: number | undefined;\n  x! = {}7{};\n  return x;\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

const CAST_HEIGHTS: [LoopHeight<'_>; 4] = [
    ("a chain of casts", nested_casts, 1021, 1021),
    ("additions under `satisfies`", nested_satisfies, 1021, 1021),
    // (The innermost cast, of the literal `7` to `number`, is a node.)
    (
        "additions cast to their own type",
        nested_identity_casts,
        1020,
        1020,
    ),
    ("a write through `!`", nested_non_null_write, 1021, 1021),
];

/// Optional chains (INT-062): a chain of additions in a held form's rest
/// (an argument of a method called through `?.`, two levels below the
/// held form, the view of the held value beside it), and a chain of
/// testing `?.`s, each a held form two levels below the next.
fn nested_in_optional_call(k: usize) -> String {
    format!(
        "// result: 7\ninterface G {{\n  g(n: number): number;\n}}\nfunction f(o: G | undefined): number | undefined {{\n  return o?.g({}7{});\n}}\nfunction main(): number {{\n  return f({{ g: (n: number): number => n }}) ?? 0;\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn optional_steps(k: usize) -> String {
    format!(
        "// result: 7\ninterface Deep {{\n  d?: Deep;\n  v: number;\n}}\nfunction f(a: Deep | undefined): number | undefined {{\n  return a{}?.v;\n}}\nfunction main(): number {{\n  const a: Deep = {{ v: 7 }};\n  a.d = a;\n  return f(a) ?? 0;\n}}\n",
        "?.d".repeat(k)
    )
}

/// A chain of `k` calls' `?.`s of members after a testing `?.` (`a?.d.f?.()
/// .d.f?.()…`), each holding its receiver, the rest of the chain nested in
/// the earlier `?.`'s rest (INT-054, D-433).
fn receiver_calls(k: usize) -> String {
    format!(
        "// result: 7\nclass R {{\n  v = 7;\n  d: R = this;\n  f?: () => R = () => this;\n}}\nfunction g(a: R | undefined): number | undefined {{\n  return a?{}.v;\n}}\nfunction main(): number {{\n  return g(new R()) ?? 0;\n}}\n",
        ".d.f?.()".repeat(k)
    )
}

const CHAIN_HEIGHTS: [LoopHeight<'_>; 3] = [
    (
        "additions in a chain's call",
        nested_in_optional_call,
        1018,
        1018,
    ),
    ("testing `?.`s", optional_steps, 508, 508),
    ("calls that hold their receivers", receiver_calls, 508, 508),
];

#[test]
fn an_optional_chain_is_within_the_contracts_height_and_runs_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (name, shape, ours, runs) in CHAIN_HEIGHTS {
            if !is_only(&refused(&shape(ours)), "Ok([])") {
                failures.push(format!("{name}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&shape(ours)) {
                failures.push(format!(
                    "{name}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&shape(ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{name}: ours takes {}", ours + 1));
            }
            match run_ours(&shape(runs), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{name} at {runs}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_cast_is_within_the_contracts_height_and_runs_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (name, shape, ours, runs) in CAST_HEIGHTS {
            if !is_only(&refused(&shape(ours)), "Ok([])") {
                failures.push(format!("{name}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&shape(ours)) {
                failures.push(format!(
                    "{name}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&shape(ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{name}: ours takes {}", ours + 1));
            }
            match run_ours(&shape(runs), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{name} at {runs}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Binding patterns (INT-057): a chain of additions in an element's
/// default, its test and its read a level below the choice (the default
/// is the choice's branch), of a local's pattern, of a parameter's (its
/// prologue a block around the body) and of a `for…of`'s head (its
/// statements in a block of the body), which runs where upstream's
/// `desugar` keeps the loop within the height (I-280).
fn nested_in_pattern_default(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(o: {{ a?: number }}): number {{\n  const {{ a = {}7{} }} = o;\n  return a;\n}}\nfunction main(): number {{\n  return f({{}});\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_in_parameter_pattern(k: usize) -> String {
    format!(
        "// result: 7\nfunction f({{ a = {}7{} }}: {{ a?: number }}): number {{\n  return a;\n}}\nfunction main(): number {{\n  return f({{}});\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_in_loop_pattern(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(os: {{ a?: number }}[]): number {{\n  let t = 0;\n  for (const {{ a = {}7{} }} of os) {{\n    t = a;\n  }}\n  return t;\n}}\nfunction main(): number {{\n  return f([{{}}]);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// Assignment patterns (INT-059): the same chain in an element's default,
/// of a statement's pattern (its statements in a block), of one used as a
/// value (in a sequence's block) and of a `for…of`'s head (in a block of
/// the body).
fn nested_in_assigned_default(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(o: {{ a?: number }}): number {{\n  let a = 0;\n  ({{ a = {}7{} }} = o);\n  return a;\n}}\nfunction main(): number {{\n  return f({{}});\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_in_pattern_key(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(r: Record<string, number>): number {{\n  const {{ [{}7{}]: a }} = r;\n  return a;\n}}\nfunction main(): number {{\n  return f({{ \"7\": 7 }});\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_in_assigned_key(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(r: Record<string, number>): number {{\n  let a = 0;\n  ({{ [{}7{}]: a }} = r);\n  return a;\n}}\nfunction main(): number {{\n  return f({{ \"7\": 7 }});\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_blocks(k: usize, parameters: &str, body: &str, call: &str) -> String {
    format!(
        "// result: 7\nfunction f({parameters}): number {{\n{}{body}\n{}}}\nfunction main(): number {{\n  return {call};\n}}\n",
        "{\n".repeat(k),
        "}\n".repeat(k)
    )
}

fn in_blocks_key_on_union(k: usize) -> String {
    nested_blocks(
        k,
        "w: string | string[], t: `${number}`",
        "const { [t]: v } = w;\nreturn v.length + 6;",
        "f(\"abc\", \"1\")",
    )
}

fn in_blocks_defaulted_key(k: usize) -> String {
    nested_blocks(
        k,
        "xs: number[], t: `${number}`",
        "const { [t]: v = 7 } = xs;\nreturn v;",
        "f([1], \"5\")",
    )
}

fn in_blocks_step(k: usize) -> String {
    nested_blocks(
        k,
        "s: Set<number>",
        "const [a = 6, ...r] = s;\nreturn a + r.length + 1;",
        "f(new Set<number>())",
    )
}

fn in_blocks_string_default(k: usize) -> String {
    nested_blocks(
        k,
        "s: string, i: number",
        "const { [i]: c = \"abcdefg\" } = s;\nreturn c.length;",
        "f(\"\", 0)",
    )
}

fn in_blocks_member_key(k: usize) -> String {
    nested_blocks(
        k,
        "xs: number[], k: \"length\" | \"0\"",
        "const { [k]: v } = xs;\nreturn v + 5;",
        "f([1, 2], \"length\")",
    )
}

/// The read by a key of a type of no literal (`number`) is the end of the
/// chain on the member's literal (`"length"`), its deepest path.
fn in_blocks_member_key_end(k: usize) -> String {
    nested_blocks(
        k,
        "s: string, k: \"length\" | number",
        "const { [k]: v = 5 } = s;\nreturn typeof v === \"number\" ? v + 2 : 0;",
        "f(\"ab\", 9)",
    )
}

fn in_blocks_keyed_rest(k: usize) -> String {
    nested_blocks(
        k,
        "o: { a: number; b: number }, k: \"a\" | \"b\"",
        "const { [k]: v, ...rest } = o;\nreturn v + 6;",
        "f({ a: 1, b: 2 }, \"a\")",
    )
}

fn in_blocks_tuple_rest(k: usize) -> String {
    nested_blocks(
        k,
        "t: [number, string?]",
        "const [a, ...r] = t;\nreturn a + r.length;",
        "f([6, \"s\"])",
    )
}

fn in_blocks_union_rest(k: usize) -> String {
    nested_blocks(
        k,
        "u: { a: number; b: number } | { a: number; c: string }",
        "const { a, ...rest } = u;\nreturn a + JSON.stringify(rest).length;",
        "f({ a: 0, b: 2 })",
    )
}

fn in_blocks_dictionary_rest(k: usize) -> String {
    nested_blocks(
        k,
        "o: Record<string, number>, k: string",
        "const { [k]: v, ...rest } = o;\nreturn v + JSON.stringify(rest).length;",
        "f({ b: 0, a: 1 }, \"b\")",
    )
}

fn in_blocks_bound_steps(k: usize) -> String {
    format!(
        "// result: 7\nfunction f<A extends number[]>(a: A): number {{\n{}const [m = 6, n = 1] = a;\nreturn m + n;\n{}}}\nfunction main(): number {{\n  return f([]);\n}}\n",
        "{\n".repeat(k),
        "}\n".repeat(k)
    )
}

fn in_blocks_union_default(k: usize) -> String {
    nested_blocks(
        k,
        "w: string | string[]",
        "const { \"0\": z = \"abcdefg\" } = w;\nreturn z.length;",
        "f([])",
    )
}

fn in_blocks_decided_default(k: usize) -> String {
    nested_blocks(
        k,
        "v: string | Record<string, number>",
        "const { length = 7 } = v;\nreturn length;",
        "f({})",
    )
}

fn in_blocks_decided_read(k: usize) -> String {
    nested_blocks(
        k,
        "w: string | string[]",
        "const { length } = w;\nreturn length + 4;",
        "f(\"abc\")",
    )
}

fn nested_in_assigned_value(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(o: {{ a?: number }}): number {{\n  let a = 0;\n  const r = ({{ a = {}7{} }} = o);\n  return a;\n}}\nfunction main(): number {{\n  return f({{}});\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

fn nested_in_assigned_loop_head(k: usize) -> String {
    format!(
        "// result: 7\nfunction f(os: {{ a?: number }}[]): number {{\n  let a = 0;\n  for ({{ a = {}7{} }} of os) {{}}\n  return a;\n}}\nfunction main(): number {{\n  return f([{{}}]);\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

const PATTERN_HEIGHTS: [LoopHeight<'_>; 22] = [
    ("a local's pattern", nested_in_pattern_default, 1020, 1020),
    (
        "a parameter's pattern",
        nested_in_parameter_pattern,
        1020,
        1020,
    ),
    // (The back end's `desugar` deepens the loop: I-280.)
    ("a loop head's pattern", nested_in_loop_pattern, 1018, 1015),
    (
        "an assignment's pattern",
        nested_in_assigned_default,
        1018,
        1018,
    ),
    (
        "an assignment's pattern as a value",
        nested_in_assigned_value,
        1016,
        1016,
    ),
    (
        "a loop head's assignment pattern",
        nested_in_assigned_loop_head,
        1017,
        1015,
    ),
    // A computed key's expression, held before the element's read (INT-060).
    (
        "a pattern's computed key",
        nested_in_pattern_key,
        1021,
        1021,
    ),
    (
        "an assignment pattern's computed key",
        nested_in_assigned_key,
        1019,
        1019,
    ),
    // In nested blocks: a key's canonical index in a dispatch's branch, the
    // `in` test of a defaulted key, a read decided by the value (review
    // round 2).
    (
        "a key of a union's values",
        in_blocks_key_on_union,
        1012,
        1012,
    ),
    (
        "a defaulted key's test",
        in_blocks_defaulted_key,
        1013,
        1013,
    ),
    (
        "a read decided by the value",
        in_blocks_decided_read,
        1017,
        1017,
    ),
    // In nested blocks: an iterator's step and the rest's steps, a
    // string's defaulted element by a key, a union's defaulted element in
    // its dispatch, a default through an index signature the value
    // decides, a key that may name a member, a rest beside a key of
    // literals, an optional tuple's rest and a union's object rest
    // (INT-061).
    ("an iterator's steps", in_blocks_step, 1012, 1012),
    (
        "a string's defaulted element by a key",
        in_blocks_string_default,
        1018,
        1018,
    ),
    (
        "a union's defaulted element",
        in_blocks_union_default,
        1016,
        1016,
    ),
    (
        "a default the value decides",
        in_blocks_decided_default,
        1016,
        1016,
    ),
    // (A held key's canonical index, `keyed::key_index`, counts its
    // `Sequence`'s result a level deeper than it sits: I-302.)
    (
        "a key that may name a member",
        in_blocks_member_key,
        1013,
        1013,
    ),
    (
        "a member key's chain end",
        in_blocks_member_key_end,
        1011,
        1011,
    ),
    (
        "a rest beside a key of literals",
        in_blocks_keyed_rest,
        1019,
        1019,
    ),
    ("an optional tuple's rest", in_blocks_tuple_rest, 1019, 1019),
    ("a union's object rest", in_blocks_union_rest, 1018, 1018),
    // A type parameter's value of an array's bound, by its `values()`; a
    // dictionary's rest beside a key of no literal type, a `for…of` over
    // its entries (the back end's `desugar` deepens the loop: I-280).
    ("a bound's steps", in_blocks_bound_steps, 1013, 1013),
    (
        "a dictionary rest's copy",
        in_blocks_dictionary_rest,
        1017,
        1014,
    ),
];

#[test]
fn a_pattern_is_within_the_contracts_height_and_runs_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (name, shape, ours, runs) in PATTERN_HEIGHTS {
            if !is_only(&refused(&shape(ours)), "Ok([])") {
                failures.push(format!("{name}: ours refuses {ours}"));
            }
            // (Our bound is the contract's own measure: the tree we publish
            // at it is within `tree_height::check_typed`, INT-061.)
            if let Some(measured) = contract_measure(&shape(ours)) {
                failures.push(format!(
                    "{name}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&shape(ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{name}: ours takes {}", ours + 1));
            }
            match run_ours(&shape(runs), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{name} at {runs}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_try_is_within_the_contracts_height_and_runs_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (name, shape, ours, runs) in TRY_HEIGHTS {
            if !is_only(&refused(&shape(ours)), "Ok([])") {
                failures.push(format!("{name}: ours refuses {ours}"));
            }
            if !is_only(&refused(&shape(ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{name}: ours takes {}", ours + 1));
            }
            match run_ours(&shape(runs), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{name} at {runs}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_label_is_within_the_contracts_height_and_runs_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (name, shape, ours, runs) in LABEL_HEIGHTS {
            if !is_only(&refused(&shape(ours)), "Ok([])") {
                failures.push(format!("{name}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&shape(ours)) {
                failures.push(format!(
                    "{name}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&shape(ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{name}: ours takes {}", ours + 1));
            }
            match run_ours(&shape(runs), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{name} at {runs}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_switch_is_within_the_contracts_height_and_runs_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (name, shape, ours, runs) in SWITCH_HEIGHTS {
            if !is_only(&refused(&shape(ours)), "Ok([])") {
                failures.push(format!("{name}: ours refuses {ours}"));
            }
            if !is_only(&refused(&shape(ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{name}: ours takes {}", ours + 1));
            }
            match run_ours(&shape(runs), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{name} at {runs}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn at_each_bound_our_tree_runs_and_past_it_ours_is_the_limit() {
    let limits: [Limit<'_>; 149] = [
        ("typed height, left-deep", left_chain, 1022, TYPED_HEIGHT),
        (
            "typed height, right-nested",
            right_nested,
            1021,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a callee",
            nested_closure_call,
            1020,
            TYPED_HEIGHT,
        ),
        ("typed height, a global", global_chain, 1023, TYPED_HEIGHT),
        (
            "typed height, a compound assignment",
            nested_compound_assignment,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a rest parameter's array",
            nested_rest_array,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a rest parameter's argument",
            nested_rest_argument,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a rest union's viewed argument",
            nested_viewed_rest_argument,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a view through a bound",
            nested_bound_view,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a chain through a bound",
            nested_bound_chain,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a narrowed read",
            nested_narrowed_read,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a narrowed global",
            nested_narrowed_global,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a conditional",
            nested_conditional,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a coalescing",
            nested_coalesce,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a non-null assertion",
            nested_non_null,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a typeof test",
            nested_typeof_test,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a negated typeof test",
            nested_negated_typeof_test,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a test of a tag no value has",
            nested_symbol_test,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a narrowed callee",
            nested_narrowed_callee,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an operand TypeScript leaves out",
            nested_left_out_operand,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a cast operand TypeScript leaves out",
            nested_cast_left_out_operand,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an element of a missing value typed never",
            nested_missing_never,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an operator that may give a boolean",
            nested_stale_negation,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an element of a value TypeScript rules out",
            nested_ruled_out_receiver,
            1011,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a string TypeScript rules out",
            nested_ruled_out_string,
            1013,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an optional number TypeScript rules out",
            nested_ruled_out_number,
            1013,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a string of a deferred type",
            nested_deferred_string,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an object literal",
            nested_object_literal,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a property's own source",
            nested_spread_source,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a chain of spreads' fallbacks",
            nested_fallback_chain,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a chain of spreads alone",
            nested_spread_chain,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a key that names a number",
            nested_named_index,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a key's property name",
            nested_property_key,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a collected spread",
            nested_collected_spread,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an array literal",
            nested_array_element,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a narrowed field",
            nested_narrowed_field,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a property narrowed inside its indexed access",
            nested_narrowed_element,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a read decided by the value",
            nested_dispatched_read,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a call decided by the value",
            nested_dispatched_call,
            1015,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a field's function called",
            nested_field_call,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a field's call decided by the value",
            nested_dispatched_field_call,
            1015,
            TYPED_HEIGHT,
        ),
        ("typed height, an `in`", nested_in_key, 1018, TYPED_HEIGHT),
        (
            "typed height, a `delete`",
            nested_delete,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a `delete` by a key held after its receiver",
            nested_held_delete,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a key held after its receiver",
            nested_held_key,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a held receiver deeper than its key",
            nested_held_call_receiver,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a key held in a dispatch",
            nested_dispatched_held_key,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a written receiver held for its key",
            nested_held_written_receiver,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an element decided by the value by a key's name",
            nested_dispatched_key_index,
            1012,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a key's index by its name",
            nested_key_index,
            1015,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an element decided by the value",
            nested_dispatched_element,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a part's view",
            nested_part_view,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a key that may name a member",
            nested_member_key,
            1014,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a key that may name a member of a union",
            nested_dispatched_member_key,
            1011,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a union's receiver viewed as its parts",
            nested_parts_view,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a branded primitive's brand",
            nested_brand_member,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a field through a constraint's view",
            nested_constraint_field,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a literal built by name",
            nested_literal_by_name,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a spread of an interface's value",
            nested_interface_spread,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a template's conversion",
            nested_template,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a template's balanced parts",
            nested_long_template,
            1015,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a concatenation's conversion",
            nested_concatenation,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, `typeof` as a value",
            nested_typeof_value,
            1012,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an assignment used as a value",
            nested_assignment_value,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a compound assignment used as a value",
            nested_compound_value,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a prefix update",
            nested_prefix_update,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a postfix update",
            nested_postfix_update,
            1021,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a logical assignment used as a value",
            nested_logical_value,
            1018,
            TYPED_HEIGHT,
        ),
        ("typed height, the comma", nested_comma, 1020, TYPED_HEIGHT),
        ("typed height, `void`", nested_void, 1018, TYPED_HEIGHT),
        (
            "typed height, an intrinsic after its receiver",
            nested_from_string,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, `typeof` of a deeper operand",
            nested_typeof_operand,
            507,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a field's compound assignment",
            nested_field_compound,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an element's compound assignment",
            nested_element_compound,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a field's postfix update",
            nested_field_postfix,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an element's prefix update",
            nested_element_prefix,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a field's assignment used as a value",
            nested_field_assignment,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a field's logical assignment",
            nested_field_logical,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an update of a number or a bigint",
            nested_mixed_update,
            1014,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a write by a key's name",
            nested_keyed_write,
            1013,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a narrowed field's compound assignment",
            nested_narrowed_compound,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a default",
            nested_default,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a body under a prologue",
            nested_under_prologue,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a closure's parameter initialization",
            nested_closure_prologue,
            1015,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a closure's body after its parameter initialization",
            nested_closure_body_after_prologue,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an omitted argument",
            nested_omitted_argument,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a script's rest parameter's argument",
            nested_script_rest,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a spread into a rest parameter",
            nested_rest_spread,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a spread into a fixed parameter",
            nested_fixed_spread,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a spread before a rest parameter",
            nested_spread_tail,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a spread into no parameter",
            nested_discarded_spread,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a call of a rest parameter of a tuple's type",
            nested_tuple_rest,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a closure called where it is written",
            nested_closure_expression,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a closure of a block",
            nested_closure_block,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, closures in closures",
            nested_closures,
            510,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a nested function's body",
            nested_function_body,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a nested function that waits for a local",
            nested_waiting_function,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a call of an element's function",
            nested_element_call,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a call of a union's value",
            nested_union_call,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a call through a bound",
            nested_bounded_call,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a call of a field's union",
            nested_union_field_call,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a dispatched call of a field's union",
            nested_dispatched_union_field_call,
            1014,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an operand through a bound",
            nested_operand_view,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a call through `Object`'s signature",
            nested_object_call,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a call of a brand's method",
            nested_brand_call,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a `new` of a union's value",
            nested_union_new,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a `new` through a bound",
            nested_bounded_union_new,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a let without an initializer",
            nested_unassigned_let,
            1020,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a name's member by a key of several names",
            nested_named_key_call,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a name's member by a key of a literal type",
            nested_literal_type_key_call,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a method by a key of a literal type",
            nested_keyed_method_call,
            1018,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a delete by a key of several names",
            nested_key_delete,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a generic element's call",
            nested_generic_element_call,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a generic element's operand",
            nested_generic_element_operand,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a narrowed this's own property read",
            nested_own_read,
            1013,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a narrowed this's own property written",
            nested_own_write,
            1013,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a narrowed this's member called",
            nested_own_call,
            1013,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a call through super by a key of no literal",
            nested_super_key_call,
            1019,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an optional method's property called",
            nested_own_property_call,
            1015,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an asserted chain's call",
            nested_asserted_chain_call,
            1015,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a dispatched call a chain goes on after",
            nested_dispatched_link,
            1012,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a cast's optional method called",
            nested_cast_optional_call,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a union's member's property asserted and called",
            nested_own_asserted_union_call,
            1015,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an optional method's property asserted and called",
            nested_own_asserted_call,
            1015,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a narrowed this's property asserted and called",
            nested_own_asserted_this_call,
            1013,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a delete through a dispatched call's link",
            nested_own_delete_link,
            1014,
            TYPED_HEIGHT,
        ),
        ("type nodes, shared", typeof_chain, 9, TYPE_NODES),
        ("type nodes, exactly", exact_type_nodes, 253, TYPE_NODES),
        ("type depth", returned_function_types, 511, TYPE_DEPTH),
        (
            "type depth, a view through a bound",
            bound_view_depth,
            511,
            TYPE_DEPTH,
        ),
        (
            "typed height, an element of classes by a key of names",
            nested_class_union_key_read,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a write of classes' element by a key of names",
            nested_class_union_key_write,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a field's function called by a key",
            nested_key_field_call,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a `?.` call by a key of a field",
            nested_key_optional_call,
            1014,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a `?.` call by a key of optional methods",
            nested_key_own_call,
            1014,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a property's function called through a cast",
            nested_cast_field_view_call,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a call by a key of a type parameter",
            nested_generic_key_call,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a narrowed this's member deleted",
            nested_narrowed_this_delete,
            1013,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a member of this in a branch no value reaches",
            nested_unreached_this_read,
            1017,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a narrowed this's member by a key",
            nested_narrowed_this_key_read,
            1013,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a value of this checked as its place",
            nested_unreached_checked_value,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a pattern of this read off two candidates",
            nested_unreached_pattern,
            1011,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a use of this checked at its place",
            nested_unreached_checked_use,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a pattern's name of this checked at never",
            nested_unreached_checked_pattern,
            1011,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a member of this by a key of several names",
            nested_unreached_key_read,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an interface's method beside a property called",
            nested_interface_own_call,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a union of function types beside a method called",
            nested_union_property_call,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a spread through a cast of a mixed member",
            nested_cast_field_view_spread,
            1016,
            TYPED_HEIGHT,
        ),
        (
            "typed height, an asserted link a chain goes on after",
            nested_asserted_link,
            1013,
            TYPED_HEIGHT,
        ),
    ];
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (name, shape, bound, past) in limits {
            let source = shape(bound);
            match run_ours(&source, "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_))
                    if Some(run.value().unwrap_or(""))
                        == source
                            .lines()
                            .next()
                            .and_then(|line| line.strip_prefix("// result: ")) => {}
                other => failures.push(format!(
                    "{name} at {bound}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
            let beyond = refused(&shape(bound + 1));
            if !is_only(&beyond, past) {
                failures.push(format!(
                    "{name} at {}: {}",
                    bound + 1,
                    format!("{beyond:?}").chars().take(600).collect::<String>()
                ));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

const WIDE: &str = "@acme/wide";

/// A caller's package `@acme/wide` whose callables have `parameters`
/// parameters, each a closure to the back end: an interface's method
/// (`Wide#run`), a member's function type (`Holder#callback`), a rest
/// parameter's element (`each`), a callable in a callee's parameter types
/// (`g`, `viaInterface`, `viaObject`, `second`) and a compiled package's
/// function, which has a physical signature (`compiled`).
fn wide(parameters: usize) -> contract::PackageDeclaration {
    let mangled = |name: &str| contract::mangle::package_symbol(WIDE, name);
    let reference = |name: &str| contract::Type::InterfaceRef {
        mangled: mangled(name),
        package: contract::Package(WIDE.to_string()),
        name: name.to_string(),
        args: Vec::new(),
    };
    let function_type = contract::Type::Function {
        generics: contract::GenericParameters::default(),
        params: vec![contract::Type::Number; parameters],
        optional: 0,
        ret: Box::new(contract::Type::Number),
        predicate: None,
        has_rest: false,
    };
    let property = |ty| contract::PropertySig {
        ty,
        readonly: true,
        optional: false,
        intrinsic: false,
        doc: None,
    };
    let interface =
        |name: &str,
         methods: Vec<(&str, contract::MethodSig)>,
         properties: Vec<(&str, contract::Type)>| contract::TypeSymbol {
            name: name.to_string(),
            mangled_name: mangled(name),
            declaration_span: contract::Span::at(contract::FileId(0)),
            kind: contract::TypeKind::Interface {
                call: None,
                construct: None,
                extends: Vec::new(),
                more_indexes: Vec::new(),
                generics: contract::GenericParameters::default(),
                methods: methods
                    .into_iter()
                    .map(|(name, sig)| (name.to_string(), sig))
                    .collect(),
                properties: properties
                    .into_iter()
                    .map(|(name, ty)| (name.to_string(), property(ty)))
                    .collect(),
                index: None,
                dispatch: contract::Dispatch::VTable,
                doc: None,
            },
            type_only: false,
        };
    let run = contract::MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: contract::GenericParameters::default(),
        params: (0..parameters)
            .map(|index| contract::Param::new(format!("p{index}"), contract::Type::Number))
            .collect(),
        ret: contract::Type::Number,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    };
    let mut declaration = contract::PackageDeclaration::with_package(WIDE);
    for symbol in [
        interface(
            "Wide",
            vec![("run", run)],
            vec![("level", contract::Type::Number)],
        ),
        interface(
            "Holder",
            Vec::new(),
            vec![
                ("level", contract::Type::Number),
                ("callback", function_type.clone()),
            ],
        ),
    ] {
        declaration.types.insert(symbol.name.clone(), symbol);
    }
    let optional = |ty: contract::Type| {
        contract::Param::optional(
            "x",
            contract::Type::union(vec![ty, contract::Type::Undefined]),
        )
    };
    let taking = |params: Vec<contract::Param>| contract::ValueKind::Function {
        overloads: Vec::new(),
        generics: contract::GenericParameters::default(),
        params,
        ret: contract::Type::Number,
        type_predicate: None,
        doc: None,
    };
    let holding = contract::Type::Object {
        more_indexes: Vec::new(),
        fields: [(
            "cb".to_string(),
            contract::ObjectField {
                ty: function_type.clone(),
                optional: false,
                readonly: false,
                method: false,
            },
        )]
        .into_iter()
        .collect(),
        index: None,
    };
    declaration.runtime_functions.insert(
        mangled("compiled"),
        contract::package_declaration::RuntimeFunction {
            params: vec![contract::Type::Number; parameters],
            ret: contract::Type::Number,
            generic_count: 0,
            has_rest: false,
        },
    );
    for (name, kind) in [
        ("g", taking(vec![optional(function_type.clone())])),
        ("viaInterface", taking(vec![optional(reference("Wide"))])),
        ("viaObject", taking(vec![optional(holding)])),
        (
            "second",
            taking(vec![
                contract::Param::new("n", contract::Type::Number),
                optional(function_type.clone()),
            ]),
        ),
        (
            "compiled",
            taking(
                (0..parameters)
                    .map(|index| contract::Param::new(format!("p{index}"), contract::Type::Number))
                    .collect(),
            ),
        ),
        (
            "wide",
            contract::ValueKind::Const {
                ty: reference("Wide"),
                doc: None,
            },
        ),
        (
            "holder",
            contract::ValueKind::Const {
                ty: reference("Holder"),
                doc: None,
            },
        ),
        (
            "each",
            contract::ValueKind::Function {
                overloads: Vec::new(),
                generics: contract::GenericParameters::default(),
                params: vec![contract::Param::rest(
                    "fs",
                    contract::Type::Array(Box::new(function_type)),
                )],
                ret: contract::Type::Number,
                type_predicate: None,
                doc: None,
            },
        ),
    ] {
        declaration.values.insert(
            name.to_string(),
            contract::ValueSymbol {
                name: name.to_string(),
                mangled_name: mangled(name),
                declaration_span: contract::Span::at(contract::FileId(0)),
                kind,
                type_only: false,
            },
        );
    }
    declaration
}

/// The uses of `@acme/wide`'s callables, by the name the ledger lists
/// each under (`limits/closure-arity/<name>`).
fn wide_uses(parameters: usize) -> Vec<(&'static str, String)> {
    let arguments = vec!["1"; parameters].join(", ");
    vec![
        ("an interface's value", "const w = wide.wide;".to_string()),
        (
            "an interface's property",
            "const n = wide.wide.level;".to_string(),
        ),
        (
            "an interface's method",
            format!("const n = wide.wide.run({arguments});"),
        ),
        (
            "a member's function type",
            "const h = wide.holder;".to_string(),
        ),
        (
            "a rest parameter's element",
            "const n = wide.each();".to_string(),
        ),
        ("a parameter's type", "const n = wide.g();".to_string()),
        (
            "a parameter's interface",
            "const n = wide.viaInterface();".to_string(),
        ),
        (
            "a parameter's object type",
            "const n = wide.viaObject();".to_string(),
        ),
        (
            "a later parameter's type",
            "const n = wide.second(1);".to_string(),
        ),
        (
            "a compiled package's function",
            format!("const n = wide.compiled({arguments});"),
        ),
    ]
}

#[test]
fn a_callers_callables_compile_at_the_closure_abis_bound_and_past_it_are_the_back_ends() {
    // The callables a tree takes from a caller's declarations (INT-014).
    // With 255 parameters upstream's back end compiles our tree to a
    // module its engine takes (there is no implementation of the package
    // to run it against). TypeScript has no such bound: with 256 our
    // front end gives the tree all the same, and what the pinned back
    // end's closure ABI makes of it is upstream's defect (D-190, row
    // `closure-arity`), each use held to the failure the ledger records
    // for it.
    let failures = on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let ledger = Ledger::read();
        let mut failures = Vec::new();
        let mut held = Vec::new();
        for parameters in [255, 256] {
            let package = wide(parameters);
            for (name, body) in wide_uses(parameters) {
                let source = format!(
                    "import * as wide from \"@acme/wide\";\nfunction main(): number {{\n  {body}\n  return 0;\n}}\n"
                );
                let run = load_ours_with(&source, &engine, &declarations, &package);
                let loaded = run == Run::Loaded;
                let outcome = if parameters == 255 {
                    // Within the bound nothing is listed.
                    match run {
                        Run::Loaded => Ok(()),
                        other => Err(format!("{other:?}")),
                    }
                } else {
                    let case = format!("limits/closure-arity/{name}");
                    let outcome = ledger.hold(&case, &run, loaded);
                    held.push(case);
                    outcome
                };
                if let Err(failure) = outcome {
                    failures.push(format!(
                        "{parameters} parameters, {name}: {}",
                        failure.chars().take(600).collect::<String>()
                    ));
                }
            }
        }
        // Every case the ledger lists for this test is one it holds.
        for listed in ledger
            .tests()
            .filter(|test| test.starts_with("limits/closure-arity/"))
            .filter(|test| !held.iter().any(|case| case == test))
        {
            failures.push(format!("the ledger lists no case `{listed}`"));
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A caller's package `@acme/wide` with a host function `f` of
/// `parameters` parameters: one with no physical signature, which the
/// back end imports.
fn host_function(parameters: usize) -> contract::PackageDeclaration {
    let mut declaration = contract::PackageDeclaration::with_package(WIDE);
    declaration.values.insert(
        "f".to_string(),
        contract::ValueSymbol {
            name: "f".to_string(),
            mangled_name: contract::mangle::package_symbol(WIDE, "f"),
            declaration_span: contract::Span::at(contract::FileId(0)),
            kind: contract::ValueKind::Function {
                overloads: Vec::new(),
                generics: contract::GenericParameters::default(),
                params: (0..parameters)
                    .map(|index| contract::Param::new(format!("p{index}"), contract::Type::Number))
                    .collect(),
                ret: contract::Type::Number,
                type_predicate: None,
                doc: None,
            },
            type_only: false,
        },
    );
    declaration
}

/// The one case of the ledger this file holds for row `module-limits`.
const HOST_PARAMETERS: &str = "limits/module-limits/a host function's parameters";

#[test]
fn a_host_function_past_the_engines_parameters_is_the_back_ends() {
    // A call of a caller's host function of 1,000 parameters compiles to
    // a module upstream's engine takes. With 1,001 our tree is the same
    // call, and upstream's codegen refuses it as a `Limit` (since
    // `b13b1727`, `MAX_FUNCTION_PARAMS`; before, it returned a module its
    // engine did not load), a limit of the back end on a program
    // TypeScript accepts: upstream's defect (D-190, row `module-limits`),
    // held to the failure the ledger records.
    let failures = on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let ledger = Ledger::read();
        let mut failures = Vec::new();
        for parameters in [1000, 1001] {
            let source = format!(
                "import * as wide from \"@acme/wide\";\nfunction main(): number {{\n  const n = wide.f({});\n  return 0;\n}}\n",
                vec!["1"; parameters].join(", ")
            );
            let run = load_ours_with(&source, &engine, &declarations, &host_function(parameters));
            let outcome = if parameters == 1000 {
                match run {
                    Run::Loaded => Ok(()),
                    other => Err(format!("{other:?}")),
                }
            } else {
                ledger.hold(HOST_PARAMETERS, &run, run == Run::Loaded)
            };
            if let Err(failure) = outcome {
                failures.push(format!(
                    "{parameters} parameters: {}",
                    failure.chars().take(600).collect::<String>()
                ));
            }
        }
        // Every case of the ledger belongs to a test of this file.
        for listed in ledger.tests().filter(|test| {
            test.starts_with("limits/")
                && !test.starts_with("limits/closure-arity/")
                && *test != HOST_PARAMETERS
                && *test != VALIDATOR_STEPS
                && *test != CLASS_CHAIN
        }) {
            failures.push(format!("the ledger lists no case `{listed}`"));
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The case of the ledger for row `validator-steps`.
const VALIDATOR_STEPS: &str = "limits/validator-steps/a fan of interfaces";

/// The case of the ledger for row `module-limits`'s chain of classes.
const CLASS_CHAIN: &str = "limits/module-limits/a chain of classes";

/// `@acme/types`: `levels` interfaces `F0`, `F1`, …, each with two
/// members of the next one's type, the last one's numbers.
fn fan_of_interfaces(levels: usize) -> contract::PackageDeclaration {
    let package = "@acme/types";
    let mut declaration = contract::PackageDeclaration::with_package(package);
    for level in 0..levels {
        let member = if level + 1 < levels {
            let name = format!("F{}", level + 1);
            contract::Type::InterfaceRef {
                mangled: contract::mangle::package_symbol(package, &name),
                package: contract::Package(package.to_string()),
                name,
                args: Vec::new(),
            }
        } else {
            contract::Type::Number
        };
        let name = format!("F{level}");
        let property = || contract::PropertySig {
            ty: member.clone(),
            readonly: false,
            optional: false,
            intrinsic: false,
            doc: None,
        };
        declaration.types.insert(
            name.clone(),
            contract::TypeSymbol {
                name: name.clone(),
                mangled_name: contract::mangle::package_symbol(package, &name),
                declaration_span: contract::Span::at(contract::FileId(0)),
                kind: contract::TypeKind::Interface {
                    call: None,
                    construct: None,
                    extends: Vec::new(),
                    more_indexes: Vec::new(),
                    generics: contract::GenericParameters::default(),
                    methods: std::collections::BTreeMap::new(),
                    properties: [("l".to_string(), property()), ("r".to_string(), property())]
                        .into(),
                    index: None,
                    dispatch: contract::Dispatch::VTable,
                    doc: None,
                },
                type_only: false,
            },
        );
    }
    declaration
}

/// `@acme/types`: `classes` classes `K0 extends K1 extends …`, each with
/// one number field.
fn chain_of_classes(classes: usize) -> contract::PackageDeclaration {
    let package = "@acme/types";
    let mut declaration = contract::PackageDeclaration::with_package(package);
    for index in 0..classes {
        let name = format!("K{index}");
        let extends = (index + 1 < classes).then(|| contract::ClassExtends {
            parent: contract::mangle::package_symbol(package, &format!("K{}", index + 1)),
            args: Vec::new(),
        });
        declaration.types.insert(
            name.clone(),
            contract::TypeSymbol {
                name: name.clone(),
                mangled_name: contract::mangle::package_symbol(package, &name),
                declaration_span: contract::Span::at(contract::FileId(0)),
                kind: contract::TypeKind::Class {
                    abstract_class: false,
                    generics: contract::GenericParameters::default(),
                    fields: [(
                        format!("f{index}"),
                        contract::FieldSig {
                            private_name: false,
                            ty: contract::Type::Number,
                            visibility: contract::Visibility::Public,
                            readonly: false,
                            optional: false,
                            method: false,
                            over_prototype: false,
                            abstract_property: false,
                            inherited_from: None,
                            doc: None,
                        },
                    )]
                    .into(),
                    narrowing_checks: std::collections::BTreeMap::new(),
                    methods: std::collections::BTreeMap::new(),
                    method_visibility: std::collections::BTreeMap::new(),
                    accessors: Vec::new(),
                    constructor: Vec::new(),
                    constructor_visibility: contract::Visibility::Public,
                    statics: std::collections::BTreeMap::new(),
                    static_visibility: std::collections::BTreeMap::new(),
                    static_fields: std::collections::BTreeMap::new(),
                    extends,
                    implements: Vec::new(),
                    doc: None,
                    static_accessors: Vec::new(),
                },
                type_only: false,
            },
        );
    }
    declaration
}

#[test]
fn a_callers_types_past_the_back_ends_limits_are_the_back_ends() {
    // Two limits of the back end that a reference to a caller's types
    // reaches (D-190: each an upstream defect, held to the failure the
    // ledger records). The run-time check of an interface is built
    // inline, member by member: ten levels of two members each compile
    // and run, twelve pass codegen's 32,768 steps (row
    // `validator-steps`), though the script tests no value against the
    // interface. A class is a subtype of its parent in the module: 62
    // classes in a chain load, 63 pass the engine's subtype depth (row
    // `module-limits`).
    let failures = on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let ledger = Ledger::read();
        let mut failures = Vec::new();
        let fan = "import * as types from \"@acme/types\";\nfunction f(c: types.F0 | undefined): string {\n  return String(c);\n}\nfunction main(): string {\n  return f(undefined);\n}\n";
        for levels in [10, 12] {
            let run = run_ours_with(fan, &engine, &declarations, &fan_of_interfaces(levels))
                .expect("a run");
            let passes = run.value() == Some("undefined");
            let outcome = if levels == 10 {
                passes.then_some(()).ok_or_else(|| format!("{run:?}"))
            } else {
                ledger.hold(VALIDATOR_STEPS, &run, passes)
            };
            if let Err(failure) = outcome {
                failures.push(format!(
                    "{levels} levels: {}",
                    failure.chars().take(600).collect::<String>()
                ));
            }
        }
        let chain = "import * as types from \"@acme/types\";\nfunction g(c: types.K0): types.K0 {\n  return c;\n}\nfunction main(): number {\n  return 0;\n}\n";
        for classes in [62, 63] {
            let run = load_ours_with(chain, &engine, &declarations, &chain_of_classes(classes));
            let outcome = if classes == 62 {
                (run == Run::Loaded)
                    .then_some(())
                    .ok_or_else(|| format!("{run:?}"))
            } else {
                ledger.hold(CLASS_CHAIN, &run, run == Run::Loaded)
            };
            if let Err(failure) = outcome {
                failures.push(format!(
                    "{classes} classes: {}",
                    failure.chars().take(600).collect::<String>()
                ));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn past_a_held_keys_bound_every_height_is_ours_the_limit() {
    // A read that fails at a level before it takes its held key gives its
    // own limit, not a refusal (INT-031, review round 1): each height past
    // the bound, not only the first.
    let failures = on_big_stack(|| {
        let mut failures = Vec::new();
        for k in 1018..=1022 {
            let errors = refused(&nested_dispatched_held_key(k));
            if !is_only(&errors, TYPED_HEIGHT) {
                failures.push(format!("{k}: {errors:?}"));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_read_by_name_held_for_its_key_is_ours_at_its_bound() {
    // The read of an intersection's object field by a key that is a name,
    // its receiver held after it is built (the back end's by-name read of
    // an array's field failed until `00c48549`, SUB-2341's form, so the
    // bound is checked on our side: our tree at the bound, our limit past
    // it; review round 4).
    let failures = on_big_stack(|| {
        let mut failures = Vec::new();
        let at = refused(&nested_held_read_receiver(1017));
        if !matches!(at.as_slice(), [only] if only == "Ok([])") {
            failures.push(format!("1017: {at:?}"));
        }
        for k in 1018..=1020 {
            let errors = refused(&nested_held_read_receiver(k));
            if !is_only(&errors, TYPED_HEIGHT) {
                failures.push(format!("{k}: {errors:?}"));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The forms INT-089 lowers (D-530), each at the bottom of `k` additions:
/// an instantiation expression of a value that may be absent, kept where it
/// is (one kind tested, two, `void`, a type argument of a generic alias
/// since row `void-position` rejects a union written with `void`, D-920),
/// or of a type parameter's value through its bound; a copy of a union of
/// tuples; a built-in's member by a key of one name at its constraint, and
/// through `?.`; a call by a key of a bound of classes; a member of classes
/// by a key of a number; and `Object`'s member of a union's objects.
fn int089_shape(form: &str, k: usize) -> String {
    let (declarations, value) = match form {
        "undefined" | "null" | "both" | "void" | "bounded" | "bounded-undefined" => {
            let parameter = match form {
                "undefined" => "h: typeof id | undefined",
                "null" => "h: typeof id | null",
                "both" => "h: typeof id | null | undefined",
                "void" => "h: OrId<void>",
                "bounded" => "h: F",
                _ => "h: F | undefined",
            };
            (
                format!(
                    "type OrId<T> = typeof id | T;\ntype OrNumber<T> = ((x: number) => number) | null | undefined | T;\nfunction id<T>(x: T): T {{\n  return x;\n}}\nfunction g(f: OrNumber<void>): number {{\n  return typeof f === \"function\" ? 7 : 0;\n}}\nfunction run<F extends typeof id>({parameter}): number {{\n  return {{VALUE}};\n}}\n"
                ),
                "g(h<number>)",
            )
        }
        "copy" => (
            "function count(...xs: [number] | [string, string]): number {\n  return xs.length * 3 + 4;\n}\nfunction run(v: [number] | [string, string]): number {\n  return {VALUE};\n}\n".to_string(),
            "count(...[...v])",
        ),
        "constraint" => (
            "function run<K extends \"length\">(xs: number[], k: K): number {\n  return {VALUE};\n}\n".to_string(),
            "xs[k]",
        ),
        "constraint-chain" => (
            "function run<K extends \"length\">(xs: number[] | undefined, k: K): number {\n  return {VALUE};\n}\n".to_string(),
            "(xs?.[k] ?? 0)",
        ),
        "bound-classes" => (
            "class A {\n  m(): number {\n    return 7;\n  }\n  n(): number {\n    return 1;\n  }\n}\nclass B {\n  m(): number {\n    return 2;\n  }\n  n(): number {\n    return 3;\n  }\n}\nfunction run<T extends A | B, K extends \"m\" | \"n\">(c: T, k: K): number {\n  return {VALUE};\n}\n".to_string(),
            "c[k]()",
        ),
        "number-key" => (
            "class A {\n  0 = 7;\n  x = 1;\n}\nclass B {\n  0 = 2;\n  x = 3;\n}\nfunction run<K extends 0>(u: A | B, k: K): number {\n  return {VALUE};\n}\n".to_string(),
            "u[k]",
        ),
        _ => (
            "interface T {\n  toString(): string;\n}\ntype O = { toString: () => string };\nfunction run(u: T | O): number {\n  return {VALUE};\n}\n".to_string(),
            "u.toString().length",
        ),
    };
    let call = match form {
        "copy" => "run([7])",
        "constraint" | "constraint-chain" => "run([1, 2, 3, 4, 5, 6, 7], \"length\")",
        "bound-classes" => "run(new A(), \"m\")",
        "number-key" => "run(new A(), 0)",
        "object-member" => "run({ toString: () => \"abcdefg\" })",
        _ => "run(id)",
    };
    let nested = format!("{}{value}{}", "0 + (".repeat(k), ")".repeat(k));
    format!(
        "// result: 7\n{}function main(): number {{\n  return {call};\n}}\n",
        declarations.replace("{VALUE}", &nested)
    )
}

/// INT-089's forms (D-530): the shape of [`int089_shape`] and the most
/// additions our lowering takes (the contract's measure holds there), each
/// run there.
const INT089_HEIGHTS: [(&str, usize); 12] = [
    ("undefined", 1016),
    ("null", 1016),
    ("both", 1015),
    ("void", 1016),
    ("bounded", 1018),
    ("bounded-undefined", 1015),
    ("copy", 1014),
    ("constraint", 1017),
    ("constraint-chain", 1014),
    ("bound-classes", 1016),
    ("number-key", 1016),
    ("object-member", 1013),
];

#[test]
fn int089s_forms_are_within_the_contracts_height_and_run_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (form, ours) in INT089_HEIGHTS {
            if !is_only(&refused(&int089_shape(form, ours)), "Ok([])") {
                failures.push(format!("{form}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&int089_shape(form, ours)) {
                failures.push(format!(
                    "{form}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&int089_shape(form, ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{form}: ours takes {}", ours + 1));
            }
            match run_ours(&int089_shape(form, ours), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{form} at {ours}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The forms INT-100 lowers (D-591), each at the bottom of `k` additions:
/// a member of a generic mapped type of the script, of a utility over a
/// primitive's bound, of a utility read by its members, and of an aliased
/// indexed access of a mapped type; a getter's read of a narrowed utility;
/// and the instantiation expressions of an interface's generic call
/// signature (of a value, through a bound, that may be absent, both), of a
/// value made non-nullable, of `F & {}` and of an indexed access.
fn int100_shape(form: &str, k: usize) -> String {
    let (declarations, value, call) = match form {
        "mapped" => (
            "type M<T> = { [K in keyof T]: T[K] };\nfunction run<T extends { w: number }>(o: M<T>): number {\n  return {VALUE};\n}\n",
            "o.w",
            "run({ w: 7 })",
        ),
        "primitive" => (
            "function run<T extends string>(o: Readonly<T>): number {\n  return {VALUE};\n}\n",
            "(o.length ?? 0)",
            "run(\"abcdefg\")",
        ),
        "members" => (
            "function run<T extends { w?: number }>(o: Partial<T & { a: (x: T) => void }>): number {\n  return {VALUE};\n}\n",
            "(o.w ?? 0)",
            "run({ w: 7 })",
        ),
        "aliased-access" => (
            "type V = { a: number; b: string };\ntype U<K extends keyof V> = { [P in K]: { v: V[P]; f: (v: V[P]) => number } }[K];\nfunction run<K extends keyof V>(rec: U<K>): number {\n  return {VALUE};\n}\n",
            "rec.f(rec.v)",
            "run<\"a\">({ v: 6, f: (v: number): number => v + 1 })",
        ),
        "narrowed-getter" => (
            "function run<T extends { length: number } | number[]>(o: Readonly<T>): number {\n  return Array.isArray(o) ? {VALUE} : 0;\n}\n",
            "o.length",
            "run([1, 2, 3, 4, 5, 6, 7])",
        ),
        "interface"
        | "interface-bounded"
        | "interface-undefined"
        | "interface-bounded-undefined" => (
            match form {
                "interface" => {
                    "interface Gen {\n  <T>(x: T): T;\n}\nfunction id<T>(x: T): T {\n  return x;\n}\nfunction run(h: Gen): number {\n  return {VALUE};\n}\n"
                }
                "interface-bounded" => {
                    "interface Gen {\n  <T>(x: T): T;\n}\nfunction id<T>(x: T): T {\n  return x;\n}\nfunction run<F extends Gen>(h: F): number {\n  return {VALUE};\n}\n"
                }
                "interface-undefined" => {
                    "interface Gen {\n  <T>(x: T): T;\n}\nfunction id<T>(x: T): T {\n  return x;\n}\nfunction g(f: ((x: number) => number) | undefined): number {\n  return f ? f(7) : 0;\n}\nfunction run(h: Gen | undefined): number {\n  return {VALUE};\n}\n"
                }
                _ => {
                    "interface Gen {\n  <T>(x: T): T;\n}\nfunction id<T>(x: T): T {\n  return x;\n}\nfunction g(f: ((x: number) => number) | undefined): number {\n  return f ? f(7) : 0;\n}\nfunction run<F extends Gen | undefined>(h: F): number {\n  return {VALUE};\n}\n"
                }
            },
            if form.ends_with("undefined") {
                "g(h<number>)"
            } else {
                "(h<number>)(7)"
            },
            "run(id)",
        ),
        "non-nullable" => (
            "function id<T>(x: T): T {\n  return x;\n}\nfunction run<F extends typeof id | null>(h: NonNullable<F>): number {\n  return {VALUE};\n}\n",
            "(h<number>)(7)",
            "run(id)",
        ),
        "intersection" => (
            "function id<T>(x: T): T {\n  return x;\n}\nfunction run<F extends typeof id>(h: F & {}): number {\n  return {VALUE};\n}\n",
            "(h<number>)(7)",
            "run(id)",
        ),
        _ => (
            "function id<T>(x: T): T {\n  return x;\n}\nfunction run<F extends typeof id, K extends \"a\">(o: { a: F }, k: K): number {\n  return {VALUE};\n}\n",
            "(o[k]<number>)(7)",
            "run({ a: id }, \"a\")",
        ),
    };
    let nested = format!("{}{value}{}", "0 + (".repeat(k), ")".repeat(k));
    format!(
        "// result: 7\n{}function main(): number {{\n  return {call};\n}}\n",
        declarations.replace("{VALUE}", &nested)
    )
}

/// INT-100's forms (D-591): the shape of [`int100_shape`] and the most
/// additions our lowering takes (the contract's measure holds there), each
/// run there.
const INT100_HEIGHTS: [(&str, usize); 12] = [
    ("mapped", 1018),
    ("primitive", 1017),
    ("members", 1017),
    ("aliased-access", 1018),
    ("narrowed-getter", 1016),
    ("interface", 1020),
    ("interface-bounded", 1019),
    ("interface-undefined", 1015),
    ("interface-bounded-undefined", 1014),
    ("non-nullable", 1019),
    ("intersection", 1019),
    ("access", 1017),
];

#[test]
fn int100s_forms_are_within_the_contracts_height_and_run_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (form, ours) in INT100_HEIGHTS {
            if !is_only(&refused(&int100_shape(form, ours)), "Ok([])") {
                failures.push(format!("{form}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&int100_shape(form, ours)) {
                failures.push(format!(
                    "{form}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&int100_shape(form, ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{form}: ours takes {}", ours + 1));
            }
            match run_ours(&int100_shape(form, ours), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{form} at {ours}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A form of INT-101 (D-1706, D-1707) below `k` additions, run with 7 as
/// each script's result: an instantiation of a value told apart by its kind,
/// alone, of a bound with a part that has its function, and of one that may
/// be `void`; of a value made non-nullable twice, of an intersection and of
/// a conditional type; and a member of a utility over a primitive's bound,
/// of a `Record` by the members known, and of a narrowed array.
fn int101_shape(form: &str, k: usize) -> String {
    const ID: &str = "function id<T>(x: T): T {\n  return x;\n}\ntype Or<T> = typeof id | T;\nfunction take(f: unknown): number {\n  return typeof f === \"function\" ? 7 : 0;\n}\n";
    let (declarations, value, call) = match form {
        "beside" => (
            "function run<F extends Or<number>>(h: F): number {\n  return {VALUE};\n}\n",
            "take(h<number>)",
            "run(id)",
        ),
        "beside-part" => (
            "interface Gen {\n  <T>(x: T): T;\n}\nfunction both<F extends typeof id>(h: F): F & Gen {\n  return h;\n}\nfunction run<F extends (typeof id & Gen) | number>(h: F): number {\n  return {VALUE};\n}\n",
            "take(h<number>)",
            "run(both(id))",
        ),
        "beside-interface" => (
            "interface Gen {\n  <T>(x: T): T;\n}\nfunction run<F extends Gen | number>(h: F): number {\n  return {VALUE};\n}\n",
            "take(h<number>)",
            "run(id)",
        ),
        "beside-void" => (
            "function run<F extends Or<void>>(h: F): number {\n  return {VALUE};\n}\n",
            "take(h<number>)",
            "run(id)",
        ),
        "twice" => (
            "function run<F extends typeof id | null>(h: NonNullable<NonNullable<F>>): number {\n  return {VALUE};\n}\n",
            "take(h<number>)",
            "run<typeof id | null>(id)",
        ),
        "part" => (
            "interface Gen {\n  <T>(x: T): T;\n}\nfunction both<F extends typeof id>(h: F): F & Gen {\n  return h;\n}\nfunction run<F extends typeof id>(h: F & Gen): number {\n  return {VALUE};\n}\n",
            "take(h<number>)",
            "run(both(id))",
        ),
        "interface-part" => (
            "interface Gen {\n  <T>(x: T): T;\n}\nfunction both<F extends typeof id>(h: F): Gen & F {\n  return h;\n}\nfunction run<F extends typeof id>(h: Gen & F): number {\n  return {VALUE};\n}\n",
            "take(h<number>)",
            "run(both(id))",
        ),
        "conditional" => (
            "type Fn<F> = F extends typeof id ? F : never;\nfunction run<F extends typeof id | string>(h: Fn<F>): number {\n  return {VALUE};\n}\n",
            "take(h<number>)",
            "run<typeof id>(id as Fn<typeof id>)",
        ),
        "optional" => (
            "function run<T extends string>(o: Partial<T>): number {\n  return {VALUE};\n}\n",
            "(o.length ?? 0)",
            "run<string>(\"abcdefg\")",
        ),
        "record" => (
            "function run<K extends string>(o: Record<K | \"w\", number>): number {\n  return {VALUE};\n}\n",
            "o.w",
            "run<\"q\">({ q: 1, w: 7 })",
        ),
        _ => (
            "function run<T extends string[] | string>(o: Readonly<T>): number {\n  return Array.isArray(o) ? {VALUE} : 0;\n}\n",
            "o.length",
            "run([\"1\", \"2\", \"3\", \"4\", \"5\", \"6\", \"7\"])",
        ),
    };
    let nested = format!("{}{value}{}", "0 + (".repeat(k), ")".repeat(k));
    format!(
        "// result: 7\n{ID}{}function main(): number {{\n  return {call};\n}}\n",
        declarations.replace("{VALUE}", &nested)
    )
}

/// INT-101's forms: the shape of [`int101_shape`] and the most additions our
/// lowering takes (the contract's measure holds there), each run there.
const INT101_HEIGHTS: [(&str, usize); 11] = [
    ("beside", 1016),
    ("beside-part", 1016),
    ("beside-interface", 1015),
    ("beside-void", 1016),
    ("twice", 1018),
    ("part", 1018),
    ("interface-part", 1017),
    ("conditional", 1018),
    ("optional", 1015),
    ("record", 1019),
    ("narrowed-array", 1016),
];

#[test]
fn int101s_forms_are_within_the_contracts_height_and_run_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (form, ours) in INT101_HEIGHTS {
            if !is_only(&refused(&int101_shape(form, ours)), "Ok([])") {
                failures.push(format!("{form}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&int101_shape(form, ours)) {
                failures.push(format!(
                    "{form}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&int101_shape(form, ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{form}: ours takes {}", ours + 1));
            }
            match run_ours(&int101_shape(form, ours), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{form} at {ours}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A form of INT-097 (D-595) below `k` additions, in a branch no value
/// reaches beside a method that returns 7 (each script's result): a
/// pattern of a held `this & Other & Third`, a pattern of a computed name
/// of `this`, a key of several names off a held value, a part's `this`
/// as a comma's value checked at its place, and a member target of
/// a pattern.
fn int097_shape(form: &str, k: usize) -> String {
    let value = match form {
        "held-pattern" => "((u) => {\n        const { t } = u;\n        return t;\n      })(this)",
        "computed" => "(({ [\"t\"]: v }) => v)(this)",
        "keys" => {
            "((u, key: \"t\" | \"c\") => {\n        const { [key]: v } = u;\n        return v;\n      })(this, \"t\")"
        }
        "comma" => "size((size(1), this.a))",
        _ => "(([this.a] = [1 as never]), 1)",
    };
    // (The comma's form narrows to a class of its own: a generic class's
    // narrowing, `Box<any>`, is row `any-ban`'s error, STC0065.)
    let guard = if form == "comma" {
        "this instanceof Box"
    } else {
        "this instanceof Other && this instanceof Third"
    };
    let nested = format!("{}{value}{}", "0 + (".repeat(k), ")".repeat(k));
    format!(
        "// result: 7\nclass Other {{\n  a = 1;\n  t = 5;\n}}\nclass Third {{\n  a = \"x\";\n  t = 2;\n}}\nclass Box {{\n  a = \"x\";\n}}\nfunction size(n: unknown): number {{\n  return typeof n === \"number\" ? n : 0;\n}}\nclass C {{\n  c = 3;\n  m(): number {{\n    if ({guard}) {{\n      return {nested};\n    }}\n    return 7;\n  }}\n}}\nfunction main(): number {{\n  return new C().m();\n}}\n"
    )
}

/// INT-097's forms (D-595): the shape of [`int097_shape`] and the most
/// additions our lowering takes (the contract's measure holds there), each
/// run there.
const INT097_HEIGHTS: [(&str, usize); 5] = [
    ("held-pattern", 1012),
    ("computed", 1012),
    ("keys", 1011),
    ("comma", 1015),
    ("target", 1013),
];

#[test]
fn int097s_forms_are_within_the_contracts_height_and_run_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (form, ours) in INT097_HEIGHTS {
            if !is_only(&refused(&int097_shape(form, ours)), "Ok([])") {
                failures.push(format!("{form}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&int097_shape(form, ours)) {
                failures.push(format!(
                    "{form}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&int097_shape(form, ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{form}: ours takes {}", ours + 1));
            }
            match run_ours(&int097_shape(form, ours), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{form} at {ours}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A use of a class's outer binding (INT-121, I-425) below `k` additions,
/// in a function a static initializer of the class could call: the use
/// read after its guard (`EffectThen`), an `instanceof` of the class
/// (`Ternary` of the test, each arm the guard and the answer), a
/// statement that writes a static (`Block` of the guard and the write),
/// and a pattern's target (the guard a statement of the pattern's block).
fn int121_shape(form: &str, k: usize) -> String {
    let nested = |inner: &str| format!("{}{inner}{}", "0 + (".repeat(k), ")".repeat(k));
    let body = match form {
        "use" => format!("return {};", nested("D.t")),
        "instanceof" => format!("return {};", nested("(o instanceof D ? 0 : 7)")),
        "statement" => format!("D.t = {};\n  return D.t;", nested("7")),
        _ => format!("[D.t] = [{}];\n  return D.t;", nested("7")),
    };
    format!(
        "// result: 7\nconst o: object = {{}};\nfunction f(): number {{\n  {body}\n}}\nclass D {{\n  static t: number = 7;\n  static x: number = D.m();\n  static m(): number {{\n    return o === undefined ? f() : 1;\n  }}\n}}\nfunction main(): number {{\n  return f() + (o instanceof D ? 0 : 0);\n}}\n"
    )
}

/// INT-121's forms: the shape of [`int121_shape`] and the most additions
/// our lowering takes (the contract's measure holds there), each run there.
const INT121_HEIGHTS: [(&str, usize); 4] = [
    ("use", 1020),
    ("instanceof", 1018),
    ("statement", 1020),
    ("pattern", 1019),
];

#[test]
fn int121s_forms_are_within_the_contracts_height_and_run_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (form, ours) in INT121_HEIGHTS {
            if !is_only(&refused(&int121_shape(form, ours)), "Ok([])") {
                failures.push(format!("{form}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&int121_shape(form, ours)) {
                failures.push(format!(
                    "{form}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&int121_shape(form, ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{form}: ours takes {}", ours + 1));
            }
            match run_ours(&int121_shape(form, ours), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{form} at {ours}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// INT-071's forms below `k` additions: `x instanceof Map` of a class the
/// host makes the objects of (the `InstanceOf`, its value a level below),
/// a class of the global scope read as a value (`ClassValue`, an operand),
/// a `super` call of a generic method (`SuperMethodCall` with its type
/// arguments), and a subclass of a host class's `super` call and `super`
/// accessor. (`x instanceof Object` is the pin's TS2359 under the
/// runtime's prelude, an error since PRF-002 hides none.)
fn int071_shape(form: &str, k: usize) -> String {
    let nested = |inner: &str| format!("{}{inner}{}", "0 + (".repeat(k), ")".repeat(k));
    let (declared, body) = match form {
        "host" => (
            String::new(),
            format!("return {};", nested("(x instanceof Map ? 0 : 7)")),
        ),
        "value" => (
            String::new(),
            format!("return {};", nested("(x === Map ? 0 : 7)")),
        ),
        "super-generic" => (
            format!(
                "class A {{\n  same<T>(v: T): T {{\n    return v;\n  }}\n}}\nclass B extends A {{\n  run(): number {{\n    return {};\n  }}\n}}\n",
                nested("super.same<number>(7)")
            ),
            "return new B().run();".to_string(),
        ),
        "super-host" => (
            format!(
                "class C extends Map<string, number> {{\n  run(): number {{\n    return {};\n  }}\n}}\n",
                nested("(super.has(\"a\") ? 0 : 7)")
            ),
            "return new C().run();".to_string(),
        ),
        _ => (
            format!(
                "class C extends Map<string, number> {{\n  run(): number {{\n    return {};\n  }}\n}}\n",
                nested("(super.size + 7)")
            ),
            "return new C().run();".to_string(),
        ),
    };
    format!(
        "// result: 7\n{declared}function f(x: unknown): number {{\n  {body}\n}}\nfunction main(): number {{\n  return f(1);\n}}\n"
    )
}

/// INT-071's forms: the shape of [`int071_shape`] and the most additions
/// our lowering takes (the contract's measure holds there), each run there.
const INT071_HEIGHTS: [(&str, usize); 5] = [
    ("host", 1019),
    ("value", 1019),
    ("super-generic", 1020),
    ("super-host", 1019),
    ("super-accessor", 1020),
];

#[test]
fn int071s_forms_are_within_the_contracts_height_and_run_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (form, ours) in INT071_HEIGHTS {
            if !is_only(&refused(&int071_shape(form, ours)), "Ok([])") {
                failures.push(format!("{form}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&int071_shape(form, ours)) {
                failures.push(format!(
                    "{form}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&int071_shape(form, ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{form}: ours takes {}", ours + 1));
            }
            match run_ours(&int071_shape(form, ours), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{form} at {ours}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// INT-130's forms at `k` additions: a private field read, a private
/// method called, a private field read through a union of subclasses
/// (viewed as the declaring class), the brand check of an instance's
/// private name (`InstanceOf`) and of a private static (`o === C &&` its
/// `PrivateStaticDefined`, one level more, SUB-2659), and an
/// auto-accessor read through its getter.
fn int130_shape(form: &str, k: usize) -> String {
    let nested = |inner: &str| format!("{}{inner}{}", "0 + (".repeat(k), ")".repeat(k));
    let run = "new C().run(new D(), new C(), [1])";
    let (inner, probe, call) = match form {
        "read" => (nested("this.#x"), "7".to_string(), run),
        "call" => (nested("this.#m()"), "7".to_string(), run),
        "union" => (nested("o.#x"), "7".to_string(), run),
        "brand" => (nested("(#x in o ? 7 : 0)"), "7".to_string(), run),
        "static-brand" => (nested("(#s in o ? 0 : 7)"), "7".to_string(), run),
        // A brand check guarded for the four primitive tags `object` may
        // hold (an interface holding a primitive assigned to it; `{}` is
        // no `object` since PRF-004, row `empty-object-type`), and for the
        // one of `{ length: number }` (D-748 (c)).
        "guarded-four" => (nested("(#x in p ? 7 : 0)"), "7".to_string(), run),
        "guarded-one" => (nested("(#x in l ? 0 : 7)"), "7".to_string(), run),
        // A private name read on an intersection: a checked view.
        "checked-view" => ("7".to_string(), nested("q.#x"), "C.probe(new D())"),
        // A private static through a subclass's `this`, which throws. (The
        // two forms of `probe` are each two levels under a `try`.)
        "thrown-static" => ("7".to_string(), nested("this.#t()"), "D.probe(new D())"),
        _ => (nested("this.a"), "7".to_string(), run),
    };
    format!(
        "// result: 7\nclass C {{\n  #x = 7;\n  static #s = 0;\n  accessor a = 7;\n  static #t(): number {{\n    return 0;\n  }}\n  #m(): number {{\n    return 7;\n  }}\n  run(o: C | D, p: object, l: {{ length: number }}): number {{\n    return {inner};\n  }}\n  static probe(q: C & {{ k: number }}): number {{\n    try {{\n      return {probe};\n    }} catch (e) {{\n      return 7;\n    }}\n  }}\n}}\nclass D extends C {{\n  d = 1;\n  k = 1;\n}}\nfunction main(): number {{\n  return {call};\n}}\n"
    )
}

/// INT-130's forms: the shape of [`int130_shape`] and the most additions
/// our lowering takes (the contract's measure holds there), each run there.
const INT130_HEIGHTS: [(&str, usize); 10] = [
    ("read", 1020),
    ("call", 1020),
    ("union", 1019),
    ("brand", 1019),
    ("static-brand", 1018),
    ("guarded-four", 1010),
    ("guarded-one", 1013),
    ("checked-view", 1017),
    ("thrown-static", 1014),
    ("auto", 1020),
];

#[test]
fn int130s_forms_are_within_the_contracts_height_and_run_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (form, ours) in INT130_HEIGHTS {
            if !is_only(&refused(&int130_shape(form, ours)), "Ok([])") {
                failures.push(format!("{form}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&int130_shape(form, ours)) {
                failures.push(format!(
                    "{form}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&int130_shape(form, ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{form}: ours takes {}", ours + 1));
            }
            match run_ours(&int130_shape(form, ours), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{form} at {ours}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A view of a call that leaves arguments out, or a cast by members (INT-459),
/// under `k` additions, by `form`: the function `f` of `parameters` returns
/// `inner`, called with `arguments`. A `K` of `inner` is where the additions are
/// instead, under the value cast.
fn int459_shape(form: &str, k: usize) -> String {
    let function = "(...xs: unknown[]) => 7 + xs.length";
    let of_field = format!("{{ m: {function} }}");
    let text = "\"1234567\"".to_string();
    let (parameters, inner, arguments) = match form {
        "function" => ("(p: (a?: number) => number)", "p()", function.to_string()),
        "union" => (
            "(p: ((a?: string) => number) | ((a?: string, b?: number) => number))",
            "p()",
            function.to_string(),
        ),
        "intersection" => (
            "(p: ((a?: number) => number) & { tag?: number })",
            "p()",
            function.to_string(),
        ),
        "interface" => ("(o: { m?: Called })", "o.m?.()!", of_field),
        "dispatched" => (
            "(o: { m: (a?: string) => number } | { m: (a?: string, b?: number) => number; z: 1 })",
            "o.m()",
            of_field,
        ),
        "cast" => (
            "<T extends number>(u: unknown)",
            "(u as { length: T }).length",
            text,
        ),
        "cast-null" => (
            "<T extends number>(u: unknown)",
            "(u as { length: T } | null)!.length",
            text,
        ),
        "cast-value" => (
            "<T extends number>(u: string)",
            "((u + K) as unknown as { length: T }).length",
            "\"123456\"".to_string(),
        ),
        _ => (
            "<T extends number>(u: string)",
            "parsed.length",
            "\"12345\"".to_string(),
        ),
    };
    let (open, close) = ("0 + (".repeat(k), ")".repeat(k));
    let (before, value) = match form {
        "cast-value" => (
            String::new(),
            inner.replace('K', &format!("({open}7{close})")),
        ),
        "annotated" => (
            format!(
                "const parsed: {{ length: T }} = JSON.parse(\"\\\"\" + u + ({open}10{close}) + \"\\\"\");\n  "
            ),
            inner.to_string(),
        ),
        _ => (String::new(), format!("{open}{inner}{close}")),
    };
    format!(
        "// result: 7\ninterface Called {{\n  (a?: number): number;\n}}\nfunction f{parameters}: number {{\n  {before}return {value};\n}}\nfunction main(): number {{\n  return f({arguments});\n}}\n"
    )
}

/// INT-459's forms: the shape of [`int459_shape`] and the most additions our
/// lowering takes (the contract's measure holds there), each run there.
const INT459_HEIGHTS: [(&str, usize); 9] = [
    ("function", 1019),
    ("union", 1018),
    ("intersection", 1018),
    ("interface", 1014),
    ("dispatched", 1017),
    ("cast", 1012),
    ("cast-null", 1011),
    ("cast-value", 1014),
    ("annotated", 1015),
];

#[test]
fn int459s_forms_are_within_the_contracts_height_and_run_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (form, ours) in INT459_HEIGHTS {
            if !is_only(&refused(&int459_shape(form, ours)), "Ok([])") {
                failures.push(format!("{form}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&int459_shape(form, ours)) {
                failures.push(format!(
                    "{form}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&int459_shape(form, ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{form}: ours takes {}", ours + 1));
            }
            match run_ours(&int459_shape(form, ours), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{form} at {ours}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// What an element of an empty array is read through (INT-574), under `k` additions, by `form`.
fn int574_shape(form: &str, k: usize) -> String {
    let inner = match form {
        "member" => "Number(r[\"a\"])",
        "template" => "`${h}aaaaaa`.length",
        "declared" => "(() => { const { a } = r; return Number(a); })()",
        "assigned" => "(() => { let y = h; ({ a: y } = r); return Number(y); })()",
        "chained" => "(() => { return Number(h?.toString()); })()",
        _ => "(() => { try { throw h; } catch (e) { return 7; } })()",
    };
    let (holder, value, other) = match form {
        "template" => ("string | number", "1", "\"none\""),
        "thrown" => ("Error | number", "1", "new Error(\"none\")"),
        _ => ("string | number", "7", "\"none\""),
    };
    let (open, close) = ("0 + (".repeat(k), ")".repeat(k));
    format!(
        "// result: 7\nfunction f(w: boolean): number {{\n  let o: ({holder})[] = [];\n  const c = (o = []);\n  o.push({value});\n  const h = w ? c[0]! : {other};\n  const r = Object.fromEntries([[\"a\", h]]);\n  return {open}{inner}{close};\n}}\nfunction main(): number {{\n  return f(true);\n}}\n"
    )
}

/// INT-574's forms: the shape of [`int574_shape`] and the most additions our lowering takes (the
/// contract's measure holds there), each run there.
const INT574_HEIGHTS: [(&str, usize); 6] = [
    ("member", 1015),
    ("template", 1017),
    ("declared", 1012),
    ("assigned", 1010),
    ("chained", 1015),
    ("thrown", 1012),
];

#[test]
fn int574s_forms_are_within_the_contracts_height_and_run_at_it() {
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let stdlib = stdlib();
        let mut failures = Vec::new();
        for (form, ours) in INT574_HEIGHTS {
            if !is_only(&refused(&int574_shape(form, ours)), "Ok([])") {
                failures.push(format!("{form}: ours refuses {ours}"));
            }
            if let Some(measured) = contract_measure(&int574_shape(form, ours)) {
                failures.push(format!(
                    "{form}: the contract's measure at {ours}: {measured}"
                ));
            }
            if !is_only(&refused(&int574_shape(form, ours + 1)), TYPED_HEIGHT) {
                failures.push(format!("{form}: ours takes {}", ours + 1));
            }
            match run_ours(&int574_shape(form, ours), "limit.ts", &runtime, &stdlib) {
                Ok(run @ Run::Ran(_)) if run.value() == Some("7") => {}
                other => failures.push(format!(
                    "{form} at {ours}: {}",
                    format!("{other:?}").chars().take(600).collect::<String>()
                )),
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn many_casts_by_many_members_run() {
    // (I-711.) A cast tests by member what a string may have alone, so that
    // one of a type of many members takes few locals more than any other.
    let members: String = (0..200).map(|index| format!(" m{index}?: T;")).collect();
    let reads = vec!["(u as Many<T>).length"; 20].join(", ");
    let source = format!(
        "// result: 60\ntype Many<T> = {{ length: T;{members} }};\nfunction f<T>(u: unknown): T[] {{\n  return [{reads}];\n}}\nfunction main(): number {{\n  return f<number>(\"abc\").reduce((sum, length) => sum + length, 0);\n}}\n"
    );
    let ran = on_big_stack(move || {
        let runtime = Runtime::new();
        match run_ours(&source, "limit.ts", &runtime, &stdlib()) {
            Ok(run @ Run::Ran(_)) => run.value().map(str::to_string),
            other => Some(format!("{other:?}").chars().take(600).collect()),
        }
    });
    assert_eq!(ran.as_deref(), Some("60"));
}

/// A package of a root module and a module `z` it does not import (or does,
/// `evaluated`), whose last statement adds `k` reads of `x`.
fn package_chain(k: usize, evaluated: bool) -> Vec<(contract::ModulePath, String)> {
    let terms = vec!["x"; k].join(" + ");
    let root = if evaluated {
        "import \"./z\";\nexport const r: number = 1;\n"
    } else {
        "export const r: number = 1;\n"
    };
    vec![
        (contract::ModulePath::from("lib"), root.to_string()),
        (
            contract::ModulePath::from("z"),
            format!("let x: number = 1;\nexport let y: number = 0;\ny = {terms};\n"),
        ),
    ]
}

/// Ours of the package [`package_chain`] at `k` (its messages, or `Ok`
/// with the contract's measure of the tree, `tree_height::check_typed`).
fn package_height(k: usize, evaluated: bool, for_tests: bool) -> String {
    let modules = package_chain(k, evaluated);
    let modules: Vec<(contract::ModulePath, &str)> = modules
        .iter()
        .map(|(path, text)| (path.clone(), text.as_str()))
        .collect();
    let stdlib = stdlib();
    let checked = common::back_end::check_package_with_options(
        &FRONT_END,
        "@t/h",
        &modules,
        &stdlib,
        (&[], &[]),
        &common::back_end::PackageOptions {
            for_tests,
            ..Default::default()
        },
    );
    match checked {
        Ok(checked) if checked.diagnostics.is_empty() => {
            match up::tree_height::check_typed(&checked.typed_ast, up::CompilerStage::Infer) {
                Ok(()) => "Ok".to_string(),
                Err(failure) => format!("the contract's measure: {failure:?}"),
            }
        }
        Ok(checked) => format!("{:?}", checked.diagnostics),
        Err(run) => format!("{run:?}"),
    }
}

#[test]
fn an_unevaluated_modules_statement_is_within_the_contracts_height() {
    // The block that never runs (D-716 (2)) holds an unevaluated module's
    // statements two levels deeper than an evaluated one's. In a
    // build for the package's tests the function that evaluates the module
    // holds them three levels deeper (INT-151).
    let failures = on_big_stack(move || {
        let mut failures = Vec::new();
        for (evaluated, for_tests, ours) in [
            (true, false, 1023),
            (false, false, 1021),
            (false, true, 1020),
        ] {
            let at = package_height(ours, evaluated, for_tests);
            if at != "Ok" {
                failures.push(format!(
                    "evaluated {evaluated}, for tests {for_tests}, at {ours}: {at}"
                ));
            }
            let past = package_height(ours + 1, evaluated, for_tests);
            if !past
                .contains("lowered expression nesting exceeds the compiler limit of 1024 levels")
            {
                failures.push(format!(
                    "evaluated {evaluated}, for tests {for_tests}, at {}: {past}",
                    ours + 1
                ));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
