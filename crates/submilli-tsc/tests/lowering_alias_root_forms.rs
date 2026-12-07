//! The alias-root walk's forms left of INT-106 (INT-111, D-643, D-649,
//! D-650): a call's result of the arguments its written return type names,
//! an object literal's methods, accessors and spreads, a read through a
//! written source, a declaration's flow, the operators an application
//! forwards, decides or indexes (I-535); a type that lowers beside a
//! refused alias that decides it (I-536); a cast and the operands a
//! construct lowers each, searched past a rooted use (I-537); an
//! application of a declaration refused through the alias, beside an
//! argument of its own (I-539). Each case is held to what the fixed
//! program (`type S = number`) refuses; the forms the walk leaves fail-safe
//! are held to their cascade (D-650).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

/// Diagnostics, each with the source text it is at.
type Located = Vec<(String, String)>;

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = typecheck_to_typed_ast(source, FILE)
        .1
        .iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect();
    found.sort();
    found
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn program(body: &str) -> String {
    format!("{body}\nfunction main(): void {{}}\n")
}

const SYMBOL: &str = "type S = symbol;\n";
const NUMBER: &str = "type S = number;\n";

/// A value of the alias, which the fixed program lowers.
const C: &str = "(1 as unknown as S)";
/// A value of a part of its own, refused for itself in both programs.
const Y: &str = "(1 as unknown as symbol)";

/// The refusal of the alias `S` of `symbol`, at its body.
fn alias_refusal() -> (String, String) {
    ("symbol".to_string(), not_lowered("the type `symbol`"))
}

/// The diagnostics of `body` beside a refused `type S = symbol` (its own
/// refusal taken out) and once it is fixed (`type S = number`); asserts
/// that neither has an internal failure.
fn diagnostics(body: &str) -> (Located, Located) {
    let source = program(&format!("{SYMBOL}{body}"));
    let mut found = located(&source);
    let alias = found
        .iter()
        .position(|diagnostic| *diagnostic == alias_refusal());
    let Some(alias) = alias else {
        panic!("{source}\n{found:#?}");
    };
    found.remove(alias);
    let fixed = located(&program(&format!("{NUMBER}{body}")));
    for (_, message) in found.iter().chain(&fixed) {
        assert!(!message.contains("internal"), "{source}\n{message}");
    }
    (found, fixed)
}

/// The places of [`diagnostics`].
fn places(body: &str) -> (Vec<String>, Vec<String>) {
    let (found, fixed) = diagnostics(body);
    let at = |found: &[(String, String)]| found.iter().map(|(at, _)| at.clone()).collect();
    (at(&found), at(&fixed))
}

/// Asserts that `body` beside a refused `type S = symbol` gives the
/// alias's refusal and what the fixed program refuses, at the same places.
fn as_once_fixed(body: &str) {
    let (found, fixed) = places(body);
    assert_eq!(found, fixed, "{body}");
}

/// [`as_once_fixed`] of a `body` the fixed program refuses something of.
fn refused_as_once_fixed(body: &str) {
    let (found, fixed) = places(body);
    assert!(
        !fixed.is_empty(),
        "{body}: the fixed program refuses nothing"
    );
    assert_eq!(found, fixed, "{body}");
}

/// [`as_once_fixed`] of a `body` the fixed program refuses nothing of.
fn rooted_at_alias(body: &str) {
    let (found, fixed) = places(body);
    assert!(fixed.is_empty(), "{body}: {fixed:?}");
    assert!(found.is_empty(), "{body}: {found:?}");
}

/// Asserts that `body` stays refused at `at` beside the alias where the
/// fixed program refuses nothing: a fail-safe cascade the walk does not
/// take apart (no root hidden, D-650).
fn refused_beside_the_alias(body: &str, at: &str) {
    let (found, fixed) = places(body);
    assert!(fixed.is_empty(), "{body}: {fixed:?}");
    assert_eq!(found, [at.to_string()], "{body}");
}

/// Asserts that `body` beside the alias gives what the fixed program
/// refuses and `beyond` too: the search past a rooted use reports a
/// sibling the fixed program's walk stops before, or a part the walk
/// takes as reaching (a fail-safe cascade, D-650).
fn refused_beyond_the_fixed(body: &str, beyond: &[&str]) {
    let (found, mut fixed) = places(body);
    assert!(
        !fixed.is_empty(),
        "{body}: the fixed program refuses nothing"
    );
    fixed.extend(beyond.iter().map(ToString::to_string));
    fixed.sort();
    assert_eq!(found, fixed, "{body}");
}

/// Asserts that `source` gives its diagnostics in under 20 seconds.
fn bounded(source: &str) -> Vec<(String, String)> {
    let started = Instant::now();
    let found = located(source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    found
}

/// [`as_once_fixed`] of a large `body`, whose program beside the alias
/// gives its diagnostics in under 20 seconds.
fn bounded_as_once_fixed(body: &str) {
    let mut found = bounded(&program(&format!("{SYMBOL}{body}")));
    let alias = found.iter().position(|found| *found == alias_refusal());
    found.remove(alias.unwrap());
    let fixed = located(&program(&format!("{NUMBER}{body}")));
    let at = |found: &[(String, String)]| -> Vec<String> {
        found.iter().map(|(at, _)| at.clone()).collect()
    };
    assert_eq!(at(&found), at(&fixed));
}

// ---------------------------------------------------------------------
// Calls: the arguments a written return type names (I-535)
// ---------------------------------------------------------------------

#[test]
fn a_calls_result_is_of_the_arguments_its_return_type_names() {
    for body in [
        // `T` alone reaches the result: the `symbol` argument is refused
        // for itself, as the fixed program refuses it, and the result is
        // the alias's.
        &format!("function mk<T>(x: T, y: symbol): T {{ return x; }}\nconst v = [mk({C}, {Y})];"),
        // Of two type parameters, the one the result names.
        &format!(
            "function mk<T, U>(x: T, y: U, z: symbol): T {{ return x; }}\nconst v = [mk({C}, {Y}, {Y})];"
        ),
        // A rest parameter's arguments are one parameter's.
        &format!(
            "function mk<T>(x: T, ...y: symbol[]): T {{ return x; }}\nconst v = [mk({C}, {Y}, {Y})];"
        ),
        // A method of an object's literal type, of no type parameter of
        // its receiver's.
        &format!(
            "const o = {{ mk<T>(x: T, y: symbol): T {{ return x; }} }};\nconst v = [o.mk({C}, {Y})];"
        ),
    ] {
        as_once_fixed(body);
    }
}

#[test]
fn a_calls_result_of_an_argument_of_its_own_stays_refused() {
    for body in [
        // The result names the `symbol` argument's parameter.
        &format!(
            "function mk<T, U>(x: T, y: U): [T, U] {{ return [x, y]; }}\nconst v = [mk({C}, {Y})];"
        ),
        // The result is the `symbol` argument's parameter alone.
        &format!("function mk<T, U>(x: T, y: U): U {{ return y; }}\nconst v = [mk({C}, {Y})];"),
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn an_instance_calls_result_reaches_its_receiver_by_the_classs_type_parameters() {
    for body in [
        // The result names the class's `T`: the receiver reaches.
        &format!(
            "class B<T> {{ t: T; constructor(t: T) {{ this.t = t; }} get(): T {{ return this.t; }} }}\nconst b = new B({Y});\nconst v = [b.get()];"
        ),
        // The result names `this`.
        &format!(
            "class B {{ s = {Y}; me(): this {{ return this; }} }}\nconst b = new B();\nconst v = [b.me()];"
        ),
    ] {
        refused_as_once_fixed(body);
    }
    // A result of no type parameter of the class: the receiver does not.
    as_once_fixed(&format!(
        "class B<T> {{ t: T; constructor(t: T) {{ this.t = t; }} k(): S {{ return {C}; }} }}\nconst b = new B({Y});\nconst v = [b.k()];"
    ));
}

#[test]
fn a_recursive_function_of_no_written_return_type_is_of_its_returned_values() {
    as_once_fixed(&format!(
        "function mk(n: number) {{ if (n === 0) return {C}; return mk(n - 1); }}\nconst v = [mk(1)];"
    ));
    refused_as_once_fixed(&format!(
        "function mk(n: number) {{ if (n === 0) return {Y}; return mk(n - 1); }}\nconst v = [mk(1)];"
    ));
}

// ---------------------------------------------------------------------
// Object literals: methods, accessors, spreads (I-535)
// ---------------------------------------------------------------------

#[test]
fn an_object_literals_methods_and_accessors_are_its_parts() {
    for body in [
        &format!("const o = {{ a: {C}, get g() {{ return 1; }} }};\nconst v = [o];"),
        &format!("const o = {{ a: {C}, m() {{ return 1; }} }};\nconst v = [o];"),
        &format!("const o = {{ a: {C}, async m() {{ return 1; }} }};"),
        &format!("const o = {{ a: {C}, m() {{ return this; }} }};"),
    ] {
        as_once_fixed(body);
    }
    // An accessor of its own: the fixed program refuses it too.
    refused_as_once_fixed(&format!(
        "const o = {{ a: {C}, get g() {{ return {Y}; }} }};\nconst v = [o];"
    ));
    // A generator is refused for itself (row `generators`).
    refused_as_once_fixed(&format!("const o = {{ a: {C}, *m() {{ yield 1; }} }};"));
}

#[test]
fn a_spreads_members_overridden_later_are_no_part() {
    // The spread's `j` of its own is overridden by the alias's.
    as_once_fixed(&format!(
        "const s = {{ j: {Y} }};\nconst o = {{ ...s, j: {C} }};\nconst v = [o.j];"
    ));
    // Not overridden: the spread's member reaches.
    refused_as_once_fixed(&format!(
        "const s = {{ j: {Y}, k: 1 }};\nconst o = {{ ...s, k: {C} }};\nconst v = [o];"
    ));
    // Overridden before it: the spread's member is the later one.
    refused_as_once_fixed(&format!(
        "const s = {{ j: {Y} }};\nconst o = {{ j: {C}, ...s }};\nconst v = [o];"
    ));
}

#[test]
fn a_shorthand_of_a_default_is_of_its_default() {
    as_once_fixed(&format!("const v = {{ a: {C}, t = 1 }};"));
}

// ---------------------------------------------------------------------
// Reads: through a written source, a binding, a member (I-535)
// ---------------------------------------------------------------------

#[test]
fn a_binding_or_a_member_read_is_of_its_written_sources_member() {
    for body in [
        &format!("const o = {{ k: {C}, j: {Y} }};\nconst {{ k }} = o;\nconst v = [k];"),
        &format!("const t: [S, symbol] = [{C}, {Y}];\nconst v = [t[0]];"),
        &format!("const o = {{ k: {C}, j: {Y} }};\nconst v = [o.k];"),
        &format!("const o = {{ k: {C}, j: {Y} }};\nconst v = [o[\"k\"]];"),
        &format!("const o = {{ k: {C}, j: {Y} }};\nfunction f(x: typeof o.k): void {{}}"),
        &format!("function mk() {{ return {{ k: {C}, j: {Y} }}; }}\nconst v = [mk().k];"),
        &"function mk(): { k: S; j: symbol } { return null!; }\nconst v = [mk().k];".to_string(),
        &format!(
            "const o = {{ k: {C}, j: {Y} }} satisfies {{ k: S; j: symbol }};\nconst v = [o.k];"
        ),
        &format!("const o = ({{ k: {C}, j: {Y} }});\nconst p = o;\nconst v = [p.k];"),
        &format!("function mk<T>(t: T) {{ return {{ k: {C}, t }}; }}\nconst v = [mk({Y}).k];"),
    ] {
        as_once_fixed(body);
    }
    // The member of its own selected: refused in both.
    for body in [
        &format!("const o = {{ k: {C}, j: {Y} }};\nconst v = [o.j];"),
        &format!("const t: [S, symbol] = [{C}, {Y}];\nconst v = [t[1]];"),
        &format!(
            "const o = {{ k: {C}, j: {Y} }};\nconst i = 0 as number;\nconst t = [{C}, {Y}];\nconst v = [t[i]];"
        ),
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_declarations_value_is_of_the_flow_that_reaches_its_read() {
    for body in [
        // A union annotation narrowed by its initializer.
        &format!("let x: S | symbol = {C};\nconst v = [x];"),
        // By its last assignment.
        &format!("let x: S | symbol = {Y};\nx = {C};\nconst v = [x];"),
        // An evolving variable: the flow's last assignment.
        &format!("let x;\nx = {C};\nx = {Y};\nx = {C};\nconst v = [x];"),
        // A pattern of a union annotation narrowed by its initializer.
        &format!("const {{ k }}: {{ k: S | symbol }} = {{ k: {C} }};\nconst v = [k];"),
        &format!("const [k]: [S | symbol] = [{C}];\nconst v = [k];"),
        // Through a condition.
        &format!(
            "declare const c: boolean;\nlet x: S | symbol = {Y};\nif (c) {{}}\nx = {C};\nconst v = [x];"
        ),
    ] {
        as_once_fixed(body);
    }
    for body in [
        // An assignment of its own on one branch reaches the read.
        &format!(
            "declare const c: boolean;\nlet x: S | symbol = {C};\nif (c) {{ x = {Y}; }}\nconst v = [x];"
        ),
        // A loop's back edge reaches the read.
        &format!(
            "let x: S | symbol = {C};\nfor (let i = 0; i < 2; i++) {{ const v = [x]; x = {Y}; }}"
        ),
        // An evolving variable's last assignment of its own.
        &format!("let x;\nx = {C};\nx = {Y};\nconst v = [x];"),
        // A closure's read: the flow at its start is its declaration's.
        &format!("let x: S | symbol = {C};\nx = {Y};\nconst g = () => [x];"),
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_catch_binding_and_a_binding_default_are_their_parts() {
    as_once_fixed("try {} catch ({ k }) { const v = [k]; }");
    as_once_fixed(&format!(
        "const {{ k = {C} }} = {{ k: undefined as S | undefined }};\nconst v = [k];"
    ));
}

#[test]
fn a_typeof_of_a_function_is_of_its_declaration() {
    as_once_fixed("function mk(x: S) { return 1; }\nfunction f(x: typeof mk): void {}");
}

// ---------------------------------------------------------------------
// Operators: forwarded, decided, indexed (I-535)
// ---------------------------------------------------------------------

#[test]
fn an_operators_parts_are_those_its_result_keeps() {
    // (The fixed program refuses the alias's body, nothing of the use.)
    as_once_fixed(
        "type Ap<T> = T extends (...args: [infer A, ...any[]]) => any ? A : never;\nfunction f(x: Ap<(a: S, b: symbol) => void>): void {}",
    );
    as_once_fixed(
        "type F<T> = T extends [infer A, ...infer B] ? A : never;\nfunction f(x: F<[S, symbol]>): void {}",
    );
    // A branch decided by an argument of no alias (the fixed program
    // refuses the alias's `symbol`, nothing of the use).
    as_once_fixed(
        "type F<T, U> = U extends symbol ? T : [U];\nfunction f(x: F<S, symbol>): void {}",
    );
    // A tuple of another length matches no `infer`: nothing taken.
    rooted_at_alias(
        "type Ap<T> = T extends [infer A] ? A : never;\nfunction f(x: Ap<[S, symbol]>): void {}",
    );
    refused_as_once_fixed(
        "type Ap<T> = T extends [infer A, infer B] ? B : never;\nfunction f(x: Ap<[S, symbol]>): void {}",
    );
    for body in [
        "function f(x: Readonly<{ a: S; b: symbol }>[\"a\"]): void {}",
        "type U = S | keyof { a: symbol };\nfunction f(x: U): void {}",
        "type F<T> = T extends (x: infer A) => infer R ? R : never;\nfunction f(x: F<(x: symbol) => S>): void {}",
        "type F<T, U> = [T, U] extends [infer A, infer B] ? A : never;\nfunction f(x: F<S, symbol>): void {}",
        // Forwarded through another alias.
        "type H<T> = T extends { a: infer A } ? A : never;\ntype F<T> = H<T>;\nfunction f(x: F<{ a: S; b: symbol }>): void {}",
        // An indexed access of literal keys.
        "type F<T, K extends keyof T> = T[K];\nfunction f(x: F<{ a: S; b: symbol }, \"a\">): void {}",
    ] {
        rooted_at_alias(body);
    }
    for body in [
        // The part of its own kept: refused in both.
        "function f(x: Readonly<{ a: S; b: symbol }>[\"b\"]): void {}",
        "type F<T, U> = [T, U] extends [infer A, infer B] ? B : never;\nfunction f(x: F<S, symbol>): void {}",
        "type F<T, K extends keyof T> = T[K];\nfunction f(x: F<{ a: S; b: symbol }, \"b\">): void {}",
        "type F<T, U> = U extends symbol ? [U] : T;\nfunction f(x: F<S, symbol>): void {}",
        "type U = S | keyof { [k: symbol]: number };\nfunction f(x: U): void {}",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn an_unlowered_string_mapping_is_refused_for_itself() {
    refused_as_once_fixed(
        "type G<T> = Uppercase<T & string>;\nfunction f(x: [S, G<symbol>]): void {}",
    );
}

// ---------------------------------------------------------------------
// Generic scopes and composites (I-535)
// ---------------------------------------------------------------------

#[test]
fn a_composite_in_a_generic_scope_is_told_by_its_parts() {
    for body in [
        &format!("const g = <T>(t: T) => {{ const v = [{C}, {{ k: 1 }}]; return t; }};"),
        &format!("const g = <T>(t: T) => {{ const v = [{C}, [1, 2]]; return t; }};"),
        &format!(
            "const g = <T>(t: T) => {{ const v = [{C}, [1, \"a\"] as [number, string]]; return t; }};"
        ),
    ] {
        as_once_fixed(body);
    }
    // A part of its own is told so.
    refused_as_once_fixed(&format!(
        "const g = <T>(t: T) => {{ const v = [{C}, {{ k: {Y} }}]; return t; }};"
    ));
}

#[test]
fn a_part_no_answer_tells_beside_the_alias_is_refused() {
    for body in [
        "const g = <T>(t: T) => { const v: [S, Uppercase<T & string>] = null!; return t; };",
        "class G<T> { k: [S, Uppercase<T & string>] = null!; }",
        "interface G<T> { k: [S, Uppercase<T & string>] }",
        "type G<T> = [S, Uppercase<T & string>];",
    ] {
        refused_as_once_fixed(body);
    }
}

// ---------------------------------------------------------------------
// A type that lowers beside the alias that decides it (I-536)
// ---------------------------------------------------------------------

#[test]
fn a_type_the_alias_decides_beside_a_part_of_its_own_is_refused() {
    for body in [
        "function f(x: Exclude<S | symbol, S>): void {}",
        "function f(x: S extends number ? any : 1): void {}",
        "type F<T> = T extends number ? any : T;\nfunction f(x: F<S>): void {}",
        "const v: Exclude<S | symbol, S> = null!;",
        "let v: S extends number ? any : 1 = 1;",
        "function f(x: number): S extends number ? any : 1 { return 1; }",
        "class K { p: Exclude<S | symbol, S> = null!; }",
        "function g(u: unknown): void { const v = u as Exclude<S | symbol, S>; }",
        "function g(u: unknown): void { const v = u as S extends number ? any : 1; }",
        "function g(u: unknown): void { const v = <Exclude<S | symbol, S>>u; }",
        // Beside an error of the program's.
        "function f(x: Exclude<S | symbol, S>): void { const n: number = \"a\"; }",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_type_the_alias_decides_names_its_written_text() {
    let (found, _) = diagnostics("function f(x: Exclude<S | symbol, S>): void {}");
    assert_eq!(
        found,
        [(
            "Exclude<S | symbol, S>".to_string(),
            not_lowered("the type `Exclude<S | symbol, S>`")
        )]
    );
}

#[test]
fn a_type_the_alias_decides_of_no_part_of_its_own_lowers() {
    for body in [
        "function f(x: S extends number ? 1 : 2): void {}",
        "function f(x: Exclude<S, S>): void {}",
        "function f(x: { a: S } extends { a: symbol } ? 1 : 2): void {}",
        "function f(x: NonNullable<S>): void {}",
        "function g(u: unknown): void { const v = u as S extends number ? 1 : 2; }",
        "function g(u: unknown): void { const v = u satisfies unknown; }",
    ] {
        rooted_at_alias(body);
    }
}

// ---------------------------------------------------------------------
// Searched past a rooted use (I-537)
// ---------------------------------------------------------------------

#[test]
fn a_cast_past_a_rooted_use_is_refused_for_its_written_type() {
    for body in [
        &format!("const v = [{C}] as (S | symbol)[];"),
        &format!("const o = {{ k: {C}, k2: 1 }} as {{ k: S | symbol, k2: number }};"),
        &format!("const {{ k }} = {{ k: {C}, k2: 1 }} as {{ k: S | symbol, k2: number }};"),
        &format!("const {{ k2 }} = {{ k: {C}, k2: 1 }} as {{ k: S | symbol, k2: number }};"),
        &format!(
            "const {{ k }} = {{ k: {C}, k2: 1 }} as {{ k: S | symbol, k2: number }};\nconst v = [k];"
        ),
        &format!("for (const k of [{C}] as (S | symbol)[]) {{ }}"),
        &format!("for (const k of [{C}] as (S | symbol)[]) {{ const v = [k]; }}"),
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn an_operand_a_construct_lowers_beside_others_is_searched_past_its_rooted_use() {
    for body in [
        &format!("declare const c: boolean;\nconst v = c ? {C} as S | symbol : {Y};"),
        &format!("const v = [{C} as S | symbol, {Y}];"),
        &format!("const v = {{ a: {C} as S | symbol, b: {Y} }};"),
        &format!(
            "function t(x: unknown): boolean {{ return true; }}\nif (t({C} as S | symbol)) {{ const v = [{Y}]; }}"
        ),
        &format!(
            "function t(x: unknown): boolean {{ return true; }}\nwhile (t({C} as S | symbol)) {{ const v = [{Y}]; }}"
        ),
        &format!(
            "function t(x: unknown): boolean {{ return true; }}\ndo {{ const v = [{Y}]; }} while (t({C} as S | symbol));"
        ),
        &format!(
            "function t(x: unknown): boolean {{ return true; }}\nfor (; t({C} as S | symbol); ) {{ const v = [{Y}]; }}"
        ),
        &format!("for (const k in {{ a: {C} as S | symbol }}) {{ const v = [{Y}]; }}"),
        &format!(
            "function t(x: unknown): boolean {{ return true; }}\nswitch (t({C} as S | symbol)) {{ case true: const v = [{Y}]; }}"
        ),
        &format!("let n: unknown;\nconst v = (n = {C} as S | symbol, {Y});"),
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_node_above_a_refused_operand_is_not_refused_for_its_own_type() {
    // The fixed program stops at the cast, never at the `??` of it.
    refused_as_once_fixed(&format!(
        "declare const n: number | undefined;\nconst v = n ?? ({C} as S | symbol);"
    ));
    refused_as_once_fixed(&format!("const v = [[[{C} as S | symbol]]];"));
    // A unit searched first, then the statement around it: the `&&` above
    // the refused operand stays unrefused on the second search.
    for body in [
        format!("function h(): void {{\n  if ([{C}].length > 0 && {Y}) {{\n  }}\n}}"),
        format!("function h(): void {{\n  while ([{C}].length > 0 && {Y}) {{\n  }}\n}}"),
        format!(
            "function h(c: boolean): void {{\n  const v = c ? ([{C}].length > 0 && {Y}) : 1;\n}}"
        ),
    ] {
        refused_as_once_fixed(&body);
    }
}

// ---------------------------------------------------------------------
// An application of a declaration refused through the alias (I-539)
// ---------------------------------------------------------------------

#[test]
fn an_application_of_a_refused_declaration_to_a_part_of_its_own_is_refused() {
    for body in [
        "interface I<T> { a: S; b: T }\nfunction f(x: I<symbol>): void {}",
        "class B<T> { a: S = null!; b: T = null!; }\nfunction f(x: B<symbol>): void {}",
        "type G<T> = [S, T];\nfunction f(x: G<symbol>): void {}",
        &format!("class B<T> {{ k: S = {C}; j: T = null!; }}\nconst b = new B<symbol>();"),
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "interface I<T> { a: S; b: T }\nfunction f(x: I<number>): void {}",
        "class B<T> { a: S = null!; b: T = null!; }\nfunction f(x: B<string>): void {}",
        "type G<T> = [S, T];\nfunction f(x: G<number>): void {}",
        &format!(
            "class B<T> {{ k: S = {C}; j: T = null!; }}\nconst b = new B<number>();\nconst v = [b.k];"
        ),
    ] {
        as_once_fixed(body);
    }
}

// ---------------------------------------------------------------------
// Fail-safe: the walk keeps the cascade (D-650)
// ---------------------------------------------------------------------

#[test]
fn a_result_the_alias_decides_away_stays_refused_beside_it() {
    // `never` once fixed, `symbol` here.
    refused_beside_the_alias("function f(x: S & symbol): void {}", "S & symbol");
    // The untaken branch is of its own.
    refused_beside_the_alias(
        "function f(x: S extends number ? 1 : symbol): void {}",
        "S extends number ? 1 : symbol",
    );
    refused_beside_the_alias(
        "function f(x: Exclude<S | symbol, symbol>): void {}",
        "Exclude<S | symbol, symbol>",
    );
    refused_beside_the_alias(
        "type F<T> = T extends { a: infer A } ? A : never;\nfunction f(x: F<{ a: S } & { a: symbol }>): void {}",
        "F<{ a: S } & { a: symbol }>",
    );
}

#[test]
fn a_search_past_a_rooted_use_reports_what_the_fixed_walk_stops_before() {
    // The fixed program stops at the getter; the search reports the
    // setter too.
    refused_beyond_the_fixed(
        &format!(
            "const o = {{ a: {C}, get g() {{ return 1; }}, set g(x: number) {{}} }};\nconst v = [o];"
        ),
        &["set g(x: number) {}"],
    );
    // The fixed program stops at the first argument, and so does the
    // program beside the alias: the cast of a rooted operand is refused
    // for its written type (INT-112).
    refused_as_once_fixed(&format!(
        "function g(a: unknown, b: unknown): void {{}}\ng({C} as S | symbol, {Y});"
    ));
    // A computed member after a spread is not taken as overriding.
    refused_beyond_the_fixed(
        &format!(
            "const key = \"j\";\nconst s = {{ j: {Y} }};\nconst o = {{ ...s, [key]: {C} }};\nconst v = [o];"
        ),
        &["[o]", "{ ...s, [key]: (1 as unknown as S) }"],
    );
    // A return type the function infers, or one of a `typeof`: every
    // argument reaches.
    refused_beyond_the_fixed(
        &format!("function mk<T>(x: T, y: symbol) {{ return x; }}\nconst v = [mk({C}, {Y})];"),
        &["[mk((1 as unknown as S), (1 as unknown as symbol))]"],
    );
    refused_beyond_the_fixed(
        &format!(
            "const k = {C};\nfunction mk<T>(x: T, y: symbol): T | typeof k {{ return x; }}\nconst v = [mk({C}, {Y})];"
        ),
        &["[mk((1 as unknown as S), (1 as unknown as symbol))]"],
    );
    // A later spread's members are not taken as overriding.
    refused_beyond_the_fixed(
        &format!(
            "const s = {{ j: {Y} }};\nconst t = {{ j: {C} }};\nconst o = {{ ...s, ...t }};\nconst v = [o.j];"
        ),
        &["{ ...s, ...t }"],
    );
}

// ---------------------------------------------------------------------
// The guard audit's arms (each guard's sides, by its program)
// ---------------------------------------------------------------------

#[test]
fn a_conditional_checked_on_an_argument_is_of_the_branch_it_takes() {
    // Decided: the false branch, of the alias alone or of its own.
    rooted_at_alias(
        "type F<T, U> = U extends string ? [U] : T;\nfunction f(x: F<S, symbol>): void {}",
    );
    refused_as_once_fixed(
        "type F<T, U> = U extends string ? T : [U];\nfunction f(x: F<S, symbol>): void {}",
    );
    // A default's argument decides as a written one.
    refused_as_once_fixed(
        "type F<T, U = symbol> = U extends string ? T : [U];\nfunction f(x: F<S>): void {}",
    );
    // Not decided: an argument of type variables, of a value's type, a
    // check of the parameter itself, of a default, of a conditional.
    rooted_at_alias(
        "type F<T, U> = U extends string ? [U] : T;\nfunction g<X>(x: F<S, X>): void {}",
    );
    rooted_at_alias(
        "const k = 1;\ntype F<T, U> = U extends number ? T : [U];\nfunction f(x: F<S, typeof k>): void {}",
    );
    rooted_at_alias("type F<T> = T extends T ? 1 : 2;\nfunction f(x: F<S>): void {}");
    // (A default is lowered with its alias since CD-036, so it is one of
    // the subset: `symbol`'s would be refused in the fixed program too.)
    rooted_at_alias("type F<T, U = boolean> = T extends U ? 1 : 2;\nfunction f(x: F<S>): void {}");
    rooted_at_alias(
        "type F<T> = (T extends number ? 1 : 2) extends 1 ? 3 : 4;\nfunction f(x: F<S>): void {}",
    );
}

#[test]
fn an_alias_a_generic_alias_writes_decides_its_application() {
    // The `S` of `F`'s extends type decides the branch `F<symbol>` is.
    refused_as_once_fixed("type F<T> = T extends S ? 1 : [T];\nfunction f(x: F<symbol>): void {}");
    refused_as_once_fixed(
        "type F<T> = T extends [S] ? 1 : [T];\nfunction f(x: F<[symbol]>): void {}",
    );
    // Through another alias it applies.
    refused_as_once_fixed(
        "type F<T> = T extends S ? 1 : [T];\ntype G<T> = F<T>;\nfunction f(x: G<symbol>): void {}",
    );
    // An alias found to write it, met again through another.
    refused_as_once_fixed(
        "type F<T> = T extends S ? 1 : [T];\ntype G<T> = F<T>;\nfunction f(x: F<symbol>): void {}\nfunction g(x: G<symbol>): void {}",
    );
    // An alias found to write none, met again.
    rooted_at_alias(
        "type F<T> = T extends string ? 1 : [T];\ntype G<T> = F<T>;\nfunction f(x: G<[number]>): void {}\nfunction g(x: F<[number]>): void {}",
    );
    // An argument of no part of its own lowers.
    rooted_at_alias("type F<T> = T extends S ? 1 : [T];\nfunction f(x: F<number>): void {}");
}

#[test]
fn an_indexed_access_into_an_application_keeps_a_member_of_no_written_name() {
    refused_as_once_fixed(r#"function f(x: Readonly<{ a: S; ["b"]: symbol }>["b"]): void {}"#);
    refused_as_once_fixed(r#"function f(x: Partial<{ a: S; ["b"]: symbol }>["b"]): void {}"#);
    // Kept beside another key (fail-safe, I-549).
    refused_beside_the_alias(
        r#"function f(x: Readonly<{ a: S; ["b"]: symbol }>["a"]): void {}"#,
        r#"Readonly<{ a: S; ["b"]: symbol }>["a"]"#,
    );
    // A method member at another key, an intrinsic mapping that lowers.
    rooted_at_alias(r#"function f(x: Readonly<{ a: S; m(): symbol }>["a"]): void {}"#);
    rooted_at_alias(r#"function f(x: [S, Uppercase<"a">]): void {}"#);
}

#[test]
fn a_forwarding_body_is_the_application_it_forwards_to() {
    // The forwarded application refused; a written argument of no
    // parameter; a parameter given no argument (its default).
    refused_as_once_fixed(
        "type F<T extends string> = Uppercase<T>;\nfunction f(x: [S, F<string & { b: 1 }>]): void {}",
    );
    refused_as_once_fixed(
        "type H<T, U> = [T, U];\ntype F<T> = H<T, symbol>;\nfunction f(x: F<S>): void {}",
    );
    rooted_at_alias(
        "type H<T, U> = [T, U];\ntype F<T> = H<T, number>;\nfunction f(x: F<S>): void {}",
    );
    refused_as_once_fixed(
        "type H<T> = [T];\ntype F<T, U = symbol> = H<U>;\nfunction f(x: F<S>): void {}",
    );
    // A body applying no alias.
    rooted_at_alias("type F<T> = Array<T>;\nfunction f(x: F<S>): void {}");
}

#[test]
fn an_indexed_access_of_literal_keys_is_of_the_members_named() {
    // A union of keys, a numeric key, overloads at the key.
    rooted_at_alias(
        r#"type F<T, K extends keyof T> = T[K];
function f(x: F<{ a: S; b: symbol; c: S }, "a" | "c">): void {}"#,
    );
    rooted_at_alias(
        "type F<T, K extends keyof T> = T[K];\nfunction f(x: F<{ 0: S; 1: symbol }, 0>): void {}",
    );
    refused_as_once_fixed(
        r#"type F<T, K extends keyof T> = T[K];
function f(x: F<{ m(): S; m(x: number): symbol }, "m">): void {}"#,
    );
    // An alias of a type literal read at a key.
    refused_as_once_fixed(
        r#"type P = { k: S; j: symbol };
function f(x: P["k"]): void {}"#,
    );
    // An `infer` of a rest takes the rest (a variadic tuple, lowered
    // since INT-091: the fixed program refuses nothing).
    rooted_at_alias(
        "type F<T> = T extends [infer A, ...infer B] ? A : never;\nfunction f(x: F<[S, symbol]>): void {}",
    );
}

#[test]
fn the_alias_decides_a_branch_through_its_wrappers() {
    for body in [
        "let v: (S) extends number ? any : 1 = 1;",
        "let v: [a: S] extends [number] ? any : 1 = 1;",
        "let v: [S?] extends [number?] ? any : 1 = 1;",
        "let v: [...S[]] extends number[] ? any : 1 = 1;",
        "let v: S[] extends number[] ? any : 1 = 1;",
        "function g<X>(x: X extends number ? any : S): void {}",
        // A check type of the alias's value in any form (D-649).
        "type W<T> = T;\nfunction f(x: W<S> extends number ? any : 1): void {}",
        "function f(x: { a: S } extends { a: number } ? any : 1): void {}",
        "function f(x: ReturnType<() => S> extends number ? any : 1): void {}",
        "function f(x: { a: S }[\"a\"] extends number ? any : 1): void {}",
        "function f(x: [S][0] extends number ? any : 1): void {}",
        "type IsNum<T> = T extends number ? true : false;\nfunction f(x: IsNum<S> extends true ? any : 1): void {}",
        // A function type where no `infer` takes its parts.
        "function f(x: (() => S) extends (() => number) ? any : 1): void {}",
        "function f(x: ((y: S) => void) extends ((y: number) => void) ? any : 1): void {}",
        "function f(x: { m(): S } extends { m(): number } ? any : 1): void {}",
        // A conditional the alias decides, inline.
        "function f(x: (S extends number ? 1 : 2) extends 1 ? any : 1): void {}",
        "function f(x: ({ a: S } extends { a: number } ? 1 : 2) extends 1 ? any : 1): void {}",
        "function f(x: ([S] extends [number] ? 1 : 2) extends 1 ? any : 1): void {}",
        "function f(x: ((() => S) extends (() => number) ? 1 : 2) extends 1 ? any : 1): void {}",
    ] {
        refused_as_once_fixed(body);
    }
    // A function type's result need not decide it: `ReturnType`'s `infer`
    // takes it whatever it is.
    rooted_at_alias("function f(x: ReturnType<(y: symbol) => S>): void {}");
}

#[test]
fn an_application_is_weighed_by_its_arguments_only_through_the_alias() {
    // An argument of nothing refused.
    rooted_at_alias(
        "interface I<T> { a: S; b: T }\nfunction f(x: I<Map<string, number>>): void {}",
    );
    // An argument refused for another declaration's own part.
    refused_as_once_fixed(
        "interface J<T> { s: symbol; t: T }\ninterface I<T> { a: S; b: T }\nfunction f(x: I<J<number>>): void {}",
    );
    // A class refused for its own part, not through the alias.
    refused_as_once_fixed(
        "class B<T> { s: symbol = null!; t: T = null!; }\nconst b = new B<number>();",
    );
}

#[test]
fn a_calls_arguments_reach_as_its_result_names_their_parameters() {
    // A result of `this` reaches the receiver.
    refused_as_once_fixed(&format!(
        "class B<T> {{ t: T; constructor(t: T) {{ this.t = t; }} me(): this {{ return this; }} }}\nconst b = new B({Y});\nconst v = [b.me()];"
    ));
    // Written type arguments: no argument infers them.
    rooted_at_alias(&format!(
        "function mk<T, U extends T>(x: T, y: U): U {{ return y; }}\nconst v = [mk<S, S>({C}, {C})];"
    ));
    rooted_at_alias(&format!(
        "class B<T, U extends T> {{ m(x: T, y: U): U {{ return y; }} }}\nfunction h(b: B<S, S>): void {{ const v = [b.m({C}, {C})]; }}"
    ));
    // A generic function of more than one returned value, or of type
    // arguments, read at a member.
    rooted_at_alias(&format!(
        "function mk(c: boolean) {{ if (c) {{ return {{ k: {C}, j: 1 }}; }} return {{ k: {C}, j: 2 }}; }}\nconst v = [mk(true).k];"
    ));
    refused_as_once_fixed(&format!(
        "function mk<T>() {{ return {{ k: {C}, j: {Y} }}; }}\nconst v = [mk<number>().k];"
    ));
}

#[test]
fn reads_and_flows_the_walk_follows_by_their_forms() {
    for body in [
        // An array spread's members, a template key.
        format!("const o = {{ ...[{Y}], k: {C} }};\nconst v = [o.k];"),
        format!("const o = {{ k: {C}, j: {Y} }};\nconst v = [o[`k`]];"),
        // A switch's clauses, a call on the way, a parenthesized target,
        // no initializer, a parameter's pattern default.
        format!(
            "function g(c: number): void {{\nlet x: S | symbol = {Y};\nswitch (c) {{ case 1: x = {C}; break; default: x = {C}; }}\nconst v = [x];\n}}"
        ),
        format!(
            "function h(): void {{}}\nlet x: S | symbol = {Y};\nx = {C};\nh();\nconst v = [x];"
        ),
        format!("let x: S | symbol = {C};\n(x) = {C};\nconst v = [x];"),
        format!("let x: S | symbol;\nx = {C};\nconst v = [x];"),
        format!(
            "function g({{ k }}: {{ k: S | symbol }} = {{ k: {C} }}): void {{ const v = [k]; }}"
        ),
    ] {
        refused_as_once_fixed(&body);
    }
}

#[test]
fn each_operand_a_construct_lowers_is_a_unit_past_a_rooted_use() {
    for body in [
        format!(
            "function t(x: unknown): boolean {{ return true; }}\nfor (; ; t({C} as S | symbol)) {{ const v = [{Y}]; break; }}"
        ),
        format!("function g(c: boolean): void {{ const v = (({C} as S | symbol) ? 1 : 2); }}"),
        format!("let n: unknown;\nconst v = ({Y}, n = {C} as S | symbol);"),
        format!("function g(n: number | undefined): void {{ const v = n ?? (<S | symbol>{C}); }}"),
        format!(
            "function g(n: number | undefined): void {{ const v = n ?? ({C} as S | symbol)!; }}"
        ),
        format!(
            "function g(c: boolean, o: {{ [k: string]: number }}): void {{\nfor (const k in (c ? o : ({C} as S | symbol as any))) {{ const v = [{Y}]; }}\n}}"
        ),
    ] {
        refused_as_once_fixed(&body);
    }
}

#[test]
fn the_forms_the_walk_takes_whole_stay_refused_beside_the_alias() {
    // Fail-safe (I-549): a conditional of a union argument, an indexed
    // access of no literal key of a parameter, into a tuple or of a
    // default key, `keyof` of a computed name, a rest `infer` of another
    // length.
    for (body, at) in [
        (
            "type F<T, U> = U extends string ? [U] : T;\nfunction f(x: F<S, symbol | number>): void {}",
            "F<S, symbol | number>",
        ),
        (
            r#"type F<T, K extends keyof T = "a" & keyof T> = T[K];
function f(x: F<{ a: S; b: symbol }>): void {}"#,
            "F<{ a: S; b: symbol }>",
        ),
        (
            "type F<T, K extends keyof T> = T[K];\nfunction f(x: F<{ a: S; b: symbol }, keyof { a: 1 }>): void {}",
            "F<{ a: S; b: symbol }, keyof { a: 1 }>",
        ),
        (
            r#"type F<T, K extends keyof T> = T[K];
function f(x: F<[S, symbol], "0">): void {}"#,
            r#"F<[S, symbol], "0">"#,
        ),
        (
            r#"function f(x: Readonly<[S, symbol]>["0"]): void {}"#,
            r#"Readonly<[S, symbol]>["0"]"#,
        ),
        (
            r#"function f(x: [S, symbol]["0"]): void {}"#,
            r#"[S, symbol]["0"]"#,
        ),
        (
            r#"type U = S | keyof { ["a"]: symbol };
function f(x: U): void {}"#,
            r#"S | keyof { ["a"]: symbol }"#,
        ),
    ] {
        refused_beside_the_alias(body, at);
    }
    // (The fixed program reports TypeScript's TS2536 at `T["a"]`.)
    refused_beyond_the_fixed(
        r#"type F<T> = T["a"];
function f(x: F<{ a: S; b: symbol }>): void {}"#,
        &["F<{ a: S; b: symbol }>"],
    );
    refused_beyond_the_fixed(
        r#"type F<K extends "a" | "b"> = { a: S; b: symbol }[K];
function f(x: F<"a">): void {}"#,
        &[r#"F<"a">"#],
    );
    refused_beside_the_alias(
        "type F<T> = T extends [infer A, ...infer B] ? A : never;\nfunction f(x: F<[S, symbol, number]>): void {}",
        "F<[S, symbol, number]>",
    );
    // Where no answer is kept: a composite past the told depth, a literal
    // of methods, a tuple of an optional element.
    for part in [
        "[[[[[1]]]]]",
        "{ m() { return 1; } }",
        "[1, 2] as [number, number?]",
    ] {
        refused_beside_the_alias(
            &format!("const g = <T>(t: T) => {{ const v = [{C}, {part}]; return t; }};"),
            &format!("[{C}, {part}]"),
        );
    }
    // A call inferring a parameter of a bound, a parameter of no
    // annotation.
    refused_beside_the_alias(
        &format!(
            "function mk<T, U extends T>(x: T, y: U): U {{ return y; }}\nconst v = [mk({C}, {C})];"
        ),
        "[mk((1 as unknown as S), (1 as unknown as S))]",
    );
    refused_beside_the_alias(
        &format!(
            "const k = {C};\nfunction mk<T, U extends typeof k>(x: T, y: U): T {{ return x; }}\nconst v = [mk({C}, {C})];"
        ),
        "[mk((1 as unknown as S), (1 as unknown as S))]",
    );
    refused_beyond_the_fixed(
        &format!("function mk<T>(x: T, y = {Y}): T {{ return x; }}\nconst v = [mk({C}, {Y})];"),
        &["[mk((1 as unknown as S), (1 as unknown as symbol))]"],
    );
    // (A receiver of a part of its own is refused where it is declared.)
    refused_as_once_fixed(&format!(
        "class B<T, U extends T> {{ m(x: T): U {{ return null!; }} }}\nfunction h(b: B<S | symbol, S>): void {{ const v = [b.m({Y})]; }}"
    ));
    // A spread of no written members; an evolving array's mutation and
    // assignments of no written value.
    refused_beyond_the_fixed(
        &format!(
            "function mk(c: boolean) {{ if (c) {{ return {{ j: {Y} }}; }} return {{ j: 1 }}; }}\nconst o = {{ ...mk(true), j: {C} }};\nconst v = [o.j];"
        ),
        &["{ ...mk(true), j: (1 as unknown as S) }"],
    );
    // (The fixed program's `x` of `x.push` lowers since INT-119, D-665.)
    refused_beside_the_alias(
        &format!("let x;\nx = [];\nx.push({C});\nconst v = [x];"),
        "[x]",
    );
    for assigned in [format!("x ||= {C};"), format!("[x] = [{C}];")] {
        refused_beyond_the_fixed(
            &format!("let x: S | symbol = {C};\n{assigned}\nconst v = [x];"),
            &["[x]"],
        );
    }
    refused_beyond_the_fixed(
        &format!("let x: S | symbol = {C};\nfor (x of [{C}]) {{}}\nconst v = [x];"),
        &["[x]", "x"],
    );
}

// ---------------------------------------------------------------------
// Round 1's findings
// ---------------------------------------------------------------------

#[test]
fn a_declarations_type_the_alias_decides_is_refused_once_the_types_are_settled() {
    for body in [
        // Asked while the script's types are declared, where no answer is
        // kept: a class member's parameter (its entry and its body agree),
        // an interface's member, a class's field, an alias's body.
        "class K { m(x: S extends number ? symbol : 1): void {} }",
        "class K { constructor(x: S extends number ? symbol : 1) {} }",
        "class K { static m(x: S extends number ? symbol : 1): void {} }",
        "class K { set m(x: S extends number ? symbol : 1) {} }",
        "class K<T> { m(x: (S extends number ? symbol : 1)[]): void {} }",
        "class K { m(): S extends number ? symbol : 1 { return null!; } }",
        "class K { m(x: S extends number ? symbol : 1): void {} n(): void {} }\nconst k = new K();\nk.n();",
        "interface I { m: S extends number ? symbol : 1 }",
        "interface I { m(x: S extends number ? symbol : 1): void }",
        "class K { m: S extends number ? symbol : 1 = null!; }",
        "type Q = S extends number ? symbol : 1;",
        "type Q = S extends number ? symbol : 1;\nfunction f(q: Q): void {}",
        "type Q = Exclude<S | symbol, S>;",
        "type R = { [K in Exclude<S | symbol, S>]: 1 };\nconst r: R = null!;",
    ] {
        refused_as_once_fixed(body);
    }
    // Of no part of its own: nothing.
    rooted_at_alias("class K { m(x: S extends number ? 1 : 2): void {} }");
    rooted_at_alias("type Q = S extends number ? 1 : 2;");
    // In a generic signature's names, at the written type (the fixed
    // program refuses the closure, D-650).
    let (found, fixed) = places("const v = <T,>(x: T): (S extends number ? symbol : 1) => null!;");
    assert_eq!(found, ["(S extends number ? symbol : 1)"]);
    assert_eq!(
        fixed,
        ["<T,>(x: T): (S extends number ? symbol : 1) => null!"]
    );
}

#[test]
fn a_cast_to_a_declaration_refused_through_the_alias_is_weighed_by_its_arguments() {
    for body in [
        "interface I<T> { a: S; b: T }\nconst x = null! as I<symbol>;",
        "interface I<T> { a: S; b: T }\nconst x = <I<symbol>>null!;",
    ] {
        refused_as_once_fixed(body);
    }
    rooted_at_alias("interface I<T> { a: S; b: T }\nconst x = null! as I<number>;");
}

#[test]
fn a_calls_parameters_and_receiver_are_read_as_arguments_pass_them() {
    // A `this` parameter takes no argument.
    as_once_fixed(&format!(
        "function f<T>(this: void, x: T, y: number): T {{ return x; }}\nconst r = [f({C}, 1)];"
    ));
    // A type literal's method: its receiver reaches.
    rooted_at_alias("type Box<T> = { get(): T };\nconst b: Box<S> = null!;\nconst r = [b.get()];");
    rooted_at_alias(
        "type Box<T> = { get: () => T };\nconst b: Box<S> = null!;\nconst r = [b.get()];",
    );
    rooted_at_alias(&format!(
        "type Box<T> = {{ get(): T }};\nfunction mkb<T>(x: T): Box<T> {{ return null!; }}\nconst r = [mkb({C}).get()];"
    ));
}

#[test]
fn a_wide_call_of_a_generic_function_is_bounded() {
    // Each argument's parameter read at once (no walk of the parameters
    // per argument).
    let n = 100_000;
    let mut body = String::from("function f<T>(p0: T");
    for index in 1..n {
        write!(body, ", p{index}: T").unwrap();
    }
    body.push_str("): T { return p0; }\n");
    for call in 0..2 {
        write!(body, "const r{call} = [f({C}").unwrap();
        for _ in 1..n {
            write!(body, ", {C}").unwrap();
        }
        body.push_str(")];\n");
    }
    // (Past the walks' budget, which so many arguments spend, the calls
    // are refused beside the alias, fail-safe.)
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert!(found.contains(&alias_refusal()), "{:?}", found.first());
}

#[test]
fn many_annotations_of_no_refused_alias_do_not_spend_the_walks_budget() {
    // The I-536 gate's reading of each annotation is no walk of the
    // alias's: a use of the alias after them is still rooted at it.
    let mut nested = String::from("number");
    for _ in 0..20 {
        nested = format!("Array<{nested}>");
    }
    let mut body = String::new();
    for index in 0..30_000 {
        writeln!(body, "let a{index}: {nested} = [];").unwrap();
    }
    writeln!(body, "const z = [{C}];").unwrap();
    bounded_as_once_fixed(&body);
}

#[test]
fn a_function_whose_header_the_gate_refuses_is_no_function_of_the_tree() {
    // Its calls and reads are refused with the header's refusal as their
    // root, as the fixed program's are (no call names a function the tree
    // lacks).
    for body in [
        "function f(x: Exclude<S | symbol, S>): void {}\nfunction h(): void { f(null!); }",
        "function f(x: S extends number ? symbol : 1): void {}\nfunction h(): void { f(null!); }",
        "function f(): S extends number ? symbol : 1 { return null!; }\nfunction h(): void { f(); }",
        "function f<T extends (S extends number ? symbol : 1)>(x: T): void {}\nfunction h(): void { f(null!); }",
        "function f(...r: (S extends number ? symbol : 1)[]): void {}\nfunction h(): void { f(); }",
        "function h(): void { f(null!); }\nfunction f(x: [S extends number ? symbol : 1]): void {}",
        "export function f(x: Exclude<S | symbol, S>): void {}\nfunction h(): void { f(null!); }",
        "type F<T> = T extends S ? 1 : [T];\nfunction f(x: F<symbol>): void {}\nfunction h(): void { f(null!); }",
        "function f<T>(x: T, y: Exclude<S | symbol, S>): void {}\nfunction h(): void { f(1, null!); }",
    ] {
        refused_as_once_fixed(body);
    }
    // A read of it is that refusal's too, with no internal failure (the
    // fixed program refuses the read of a function of a `symbol`
    // parameter for itself as well: a later read, recorded in I-549).
    for body in [
        "function f(x?: Exclude<S | symbol, S>): void {}\nconst g = [f];",
        "function f(x: Exclude<S | symbol, S>): void {}\nfunction h(): void { const g = f; }",
    ] {
        let (found, _) = places(body);
        assert_eq!(found, ["Exclude<S | symbol, S>"], "{body}");
    }
}

#[test]
fn an_any_argument_of_an_application_through_the_alias_is_its_own() {
    for body in [
        "interface I<T> { a: S; b: T }\nfunction f(x: I<any>): void {}",
        "type G<T> = [S, T];\nfunction f(x: G<any>): void {}",
        "class B<T> { a: S = null!; b: T = null!; }\nconst b = new B<any>();",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn an_alias_the_alias_decides_is_read_through() {
    // `Q` lowers beside the alias: the conditional of it is decided by `S`.
    refused_as_once_fixed(
        "class K { m(x: Q extends 1 ? symbol : 1): void {} }\ntype Q = S extends number ? 1 : 2;",
    );
    // A generic alias's body.
    refused_as_once_fixed("type A<T> = { p: Exclude<S | symbol, S>; q: T };");
}

#[test]
fn many_annotations_of_nested_conditional_check_types_are_bounded() {
    // Each nested conditional is read once for its `infer`s and the alias,
    // whichever conditionals around it ask: the walks' budget lasts for
    // every annotation the fixed program refuses.
    for (depth, count) in [(5, 2000), (20, 500), (200, 50)] {
        let mut checked = String::from("S");
        for _ in 0..depth {
            checked = format!("(({checked}) extends 1 ? (() => S) : (() => number))");
        }
        let mut body = String::new();
        for index in 0..count {
            writeln!(
                body,
                "function f{index}(x: {checked} extends (() => number) ? any : 1): void {{}}"
            )
            .unwrap();
        }
        bounded_as_once_fixed(&body);
    }
}

#[test]
fn many_annotations_of_nested_conditional_extends_types_are_bounded() {
    // A conditional's `infer`s are read once per node, whichever
    // conditionals around it ask: an extends type of no `infer` is
    // answered at once.
    // (With an `infer` at the bottom too: a nested conditional's extends
    // type declares its own, which the one around it does not read. Half
    // as many annotations: each charges the `infer`'s match too, and the
    // walks' budget is the program's, D-650.)
    for (start, depth, count) in [
        ("S", 5, 2000),
        ("S", 20, 500),
        ("S", 200, 50),
        ("(S extends [infer X] ? X : 2)", 5, 1000),
        ("(S extends [infer X] ? X : 2)", 20, 250),
        ("(S extends [infer X] ? X : 2)", 200, 25),
    ] {
        let mut extends = String::from(start);
        for _ in 0..depth {
            extends = format!("(1 extends ({extends}) ? (() => S) : 2)");
        }
        let mut body = String::new();
        for index in 0..count {
            writeln!(
                body,
                "function g{index}(x: {extends} extends 2 ? any : 1): void {{}}"
            )
            .unwrap();
        }
        bounded_as_once_fixed(&body);
    }
}

#[test]
fn many_declared_types_of_member_annotations_are_bounded() {
    // The I-536 gate asks each member while the types are declared; with
    // no refused alias yet, in constant time.
    let mut body = String::new();
    for index in 0..60_000 {
        writeln!(
            body,
            "interface I{index} {{ a: number; m(x: number): void }}"
        )
        .unwrap();
    }
    bounded_as_once_fixed(&body);
    let mut source = String::new();
    for index in 0..60_000 {
        writeln!(
            source,
            "interface I{index} {{ a: number; m(x: number): void }}"
        )
        .unwrap();
    }
    source.push_str("function main(): void {}\n");
    assert!(bounded(&source).is_empty());
}

#[test]
fn many_types_asked_once_settled_beside_many_refusals_are_bounded() {
    // Each type asked at the end is looked up among the refusals by a
    // binary search.
    let mut body = String::new();
    for index in 0..40_000 {
        writeln!(
            body,
            "type A{index} = Exclude<S | number, S>;\ntype B{index} = symbol;"
        )
        .unwrap();
    }
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert!(found.contains(&alias_refusal()));
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn many_spreads_of_many_members_are_bounded() {
    let mut source = String::from(SYMBOL);
    let mut spreads = String::new();
    for index in 0..300 {
        write!(source, "const s{index} = {{").unwrap();
        for member in 0..60 {
            write!(source, " m{member}: {member},").unwrap();
        }
        source.push_str(" };\n");
        write!(spreads, "...s{index}, ").unwrap();
    }
    writeln!(source, "const o = {{ {spreads}k: {C} }};\nconst v = [o.k];").unwrap();
    let found = bounded(&program(&source));
    assert!(found.contains(&alias_refusal()), "{found:?}");
}

#[test]
fn a_long_flow_of_assignments_and_branches_is_bounded() {
    // Under TypeScript's flow-analysis limit, a read after each branch:
    // each read's walk takes the values a walk before it found.
    let mut body =
        String::from("function g(c: boolean): void {\nlet x: S | symbol = (1 as unknown as S);\n");
    for index in 0..400 {
        writeln!(
            body,
            "if (c) {{ x = {C}; }} else {{ x = {C}; }}\nconst v{index} = [x];"
        )
        .unwrap();
    }
    body.push_str("}\n");
    bounded_as_once_fixed(&body);
}

#[test]
fn a_return_type_of_many_type_parameters_is_bounded() {
    // What the written result names, found once for every call.
    let mut body = String::from("function mk<T0");
    for index in 1..100 {
        write!(body, ", T{index}").unwrap();
    }
    body.push_str(">(a0: T0");
    for index in 1..100 {
        write!(body, ", a{index}: T{index}").unwrap();
    }
    body.push_str("): T99 { return null!; }\n");
    for call in 0..100 {
        write!(body, "const v{call} = [mk({C}").unwrap();
        for _ in 1..100 {
            write!(body, ", {C}").unwrap();
        }
        body.push_str(")];\n");
    }
    bounded_as_once_fixed(&body);
}

#[test]
fn a_long_chain_of_forwarding_aliases_is_bounded() {
    let mut source = String::from(SYMBOL);
    for index in 0..300 {
        writeln!(source, "type H{index}<T> = H{}<T>;", index + 1).unwrap();
    }
    source.push_str("type H300<T> = T extends { a: infer A } ? A : never;\n");
    for index in 0..200 {
        writeln!(
            source,
            "function f{index}(x: H0<{{ a: S; b: symbol }}>): void {{}}"
        )
        .unwrap();
    }
    let found = bounded(&program(&source));
    assert!(found.contains(&alias_refusal()), "{found:?}");
}

#[test]
fn many_annotations_the_alias_decides_are_bounded() {
    let mut source = String::from(SYMBOL);
    source.push_str("type Big = { ");
    for member in 0..500 {
        write!(source, "m{member}: number; ").unwrap();
    }
    source.push_str("};\n");
    for index in 0..2000 {
        writeln!(
            source,
            "function f{index}(x: S extends number ? Big : [Big, Big]): void {{}}"
        )
        .unwrap();
    }
    let found = bounded(&program(&source));
    assert!(found.contains(&alias_refusal()), "{found:?}");
}

#[test]
fn many_applications_of_a_chain_of_aliases_writing_the_alias_are_bounded() {
    // Each alias of the chain applied, and its head many times: each walk
    // ends at an alias found before.
    let mut body = String::new();
    for index in 0..300 {
        writeln!(body, "type H{index}<T> = H{}<T>;", index + 1).unwrap();
    }
    body.push_str("type H300<T> = T extends S ? 1 : [T];\n");
    for index in 0..300 {
        writeln!(body, "function f{index}(x: H{index}<number>): void {{}}").unwrap();
    }
    for index in 0..2000 {
        writeln!(body, "function g{index}(x: H0<number>): void {{}}").unwrap();
    }
    bounded_as_once_fixed(&body);
}

#[test]
fn past_the_walks_budget_a_type_the_alias_decides_is_the_bases() {
    // The budget spent by interfaces each reading the end of a long chain
    // before the types are declared: the annotations after it lower, as
    // the base lowers them (a generic alias's too).
    let n = 16_000;
    let mut body = String::from("const s0 = 1 as unknown as S;\n");
    for i in 1..n {
        writeln!(body, "const s{i} = s{};", i - 1).unwrap();
    }
    for i in 0..200 {
        writeln!(body, "interface I{i} {{\n  k: typeof s{};\n}}", n - 1).unwrap();
    }
    body.push_str("type F<T> = T extends S ? 1 : [T];\n");
    body.push_str("function f(x: Exclude<S | symbol, S>): void {}\n");
    body.push_str("function g(x: F<symbol>): void {}\n");
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert_eq!(found.first(), Some(&alias_refusal()));
    assert!(
        found
            .iter()
            .skip(1)
            .all(|(at, _)| at == &format!("typeof s{}", n - 1)),
        "{:#?}",
        found.iter().rev().take(5).collect::<Vec<_>>()
    );
}

#[test]
fn a_deep_cast_chain_past_a_rooted_use_is_bounded() {
    // Each cast of the alias alone is rooted: the search goes through them
    // to the innermost, of its own, which the fixed program refuses.
    let mut value = format!("({C} as S | symbol)");
    for _ in 0..150 {
        value = format!("({value} as S)");
    }
    bounded_as_once_fixed(&format!("const v = [{value}];\n"));
}

#[test]
fn a_large_told_composite_in_a_generic_scope_is_bounded() {
    let mut literal = String::from("{");
    for member in 0..3000 {
        write!(literal, " m{member}: {member},").unwrap();
    }
    literal.push_str(" }");
    let mut source = String::from(SYMBOL);
    for index in 0..50 {
        writeln!(
            source,
            "const g{index} = <T>(t: T) => {{ const v = [{C}, {literal}]; return t; }};"
        )
        .unwrap();
    }
    let found = bounded(&program(&source));
    assert!(found.contains(&alias_refusal()), "{found:?}");
}
