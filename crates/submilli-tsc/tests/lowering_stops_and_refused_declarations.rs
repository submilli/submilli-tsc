//! The stops and refused declarations left of INT-107 and INT-110 (INT-112,
//! D-643; I-540, I-542, I-546, I-549's class forms): a type parameter's
//! bound, an interface's base, a class's base or implemented interface, or
//! a generic closure's own type of contextual type parameters, that an
//! error covers or that is rooted at a refused alias, is a stop the rest is
//! walked past; a declaration refused for such stops alone (or only
//! through such declarations) is a root its uses are rooted at, and a class
//! so refused has its bodies walked; the covering forms around a class
//! walked past its stop are refused as the fixed program refuses them.
//! Each case is held to what the fixed program refuses: the error fixed
//! (`f` of a typed parameter), or the alias (`type S = number`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

const IMPLICIT_ANY: &str = "Parameter 'x' implicitly has an 'any' type.";

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    typecheck_to_typed_ast(source, FILE)
        .1
        .iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn is_refusal(message: &str) -> bool {
    message.starts_with("this compiler cannot lower")
}

/// The places (source texts) of the refusals of `found`, sorted.
fn refused_at(found: &[(String, String)]) -> Vec<String> {
    let mut places: Vec<String> = found
        .iter()
        .filter(|(_, message)| is_refusal(message))
        .map(|(text, _)| text.clone())
        .collect();
    places.sort();
    places
}

/// Asserts that no diagnostic of `found` (of `source`) is an internal
/// failure, and that no refusal is reported twice at one place.
fn sound(source: &str, found: &[(String, String)]) {
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("internal compiler failure")),
        "{source}\n{found:#?}"
    );
    let mut seen = Vec::new();
    for diagnostic in typecheck_to_typed_ast(source, FILE).1 {
        if !is_refusal(&diagnostic.message) {
            continue;
        }
        let key = (
            diagnostic.span.start,
            diagnostic.span.end,
            diagnostic.message,
        );
        assert!(!seen.contains(&key), "{source}: reported twice\n{found:#?}");
        seen.push(key);
    }
}

/// `k`, of two numbers.
const K: &str = "function k(a: number, b: number): number { return a + b; }\n";

fn program(body: &str) -> String {
    format!("{body}\n{K}function main(): void {{}}\n")
}

/// The refusal places of `body` beside `const f = (x) => x;` and of its
/// fixed form (`(x: number) => x`), each checked [`sound`].
fn covered_places(body: &str) -> (Vec<String>, Vec<String>) {
    let source = program(&format!("const f = (x) => x;\n{body}"));
    let found = located(&source);
    assert!(
        found
            .iter()
            .any(|(text, message)| text == "x" && message == IMPLICIT_ANY),
        "{source}\n{found:#?}"
    );
    sound(&source, &found);
    let fixed = program(&format!("const f = (x: number) => x;\n{body}"));
    let fixed_found = located(&fixed);
    sound(&fixed, &fixed_found);
    (refused_at(&found), refused_at(&fixed_found))
}

/// The refusal places of `body` beside a refused `type S = symbol` (its
/// own refusal taken out) and once it is fixed (`type S = number`), each
/// checked [`sound`].
fn rooted_places(body: &str) -> (Vec<String>, Vec<String>) {
    let source = program(&format!("type S = symbol;\n{body}"));
    let mut found = located(&source);
    sound(&source, &found);
    let alias = ("symbol".to_string(), not_lowered("the type `symbol`"));
    let Some(position) = found.iter().position(|diagnostic| *diagnostic == alias) else {
        panic!("{source}\n{found:#?}");
    };
    found.remove(position);
    let fixed = program(&format!("type S = number;\n{body}"));
    let fixed_found = located(&fixed);
    sound(&fixed, &fixed_found);
    (refused_at(&found), refused_at(&fixed_found))
}

/// Asserts that `body` beside the error refuses what its fixed program
/// refuses, something.
fn covered_as_fixed(body: &str) {
    let (found, fixed) = covered_places(body);
    assert!(
        !fixed.is_empty(),
        "{body}: the fixed program refuses nothing"
    );
    assert_eq!(found, fixed, "{body}");
}

/// Asserts that `body` beside the alias refuses what its fixed program
/// refuses, something.
fn rooted_as_fixed(body: &str) {
    let (found, fixed) = rooted_places(body);
    assert!(
        !fixed.is_empty(),
        "{body}: the fixed program refuses nothing"
    );
    assert_eq!(found, fixed, "{body}");
}

const SYM: &str = "(1 as unknown as symbol)";
const CAST: &str = "(1 as unknown as S)";
/// A refusal of a body's own, which the fixed program reports too (the
/// `symbol[]` of the array; an evolving array's `[]` until INT-119).
const OWN_REFUSAL: &str = "const a = [1 as unknown as symbol];";

/// A use that refuses a part of its own (`symbol[]`) after another.
fn r() -> String {
    format!("[{SYM}].length")
}

// ---------------------------------------------------------------------
// Stops walked past (I-540)
// ---------------------------------------------------------------------

#[test]
fn a_bound_covered_or_rooted_is_walked_past() {
    // A top-level function's, a closure's, a class method's bound; the
    // rest of the header and the body are walked.
    for body in [
        format!("function g<T extends S>(t: T): number {{ const z = [{SYM}]; return 1; }}"),
        format!("const g = <T extends S>(t: T) => {{ const z = [{SYM}]; return 1; }};"),
        format!("class K {{ m<T extends S>(t: T): number {{ const z = [{SYM}]; return 1; }} }}"),
        "function g<T extends S>(t: T, u: symbol): number { return 1; }".to_string(),
        format!(
            "function g<T extends S, U extends {{ a: T }}>(t: T, u: U): number {{ const z = [{SYM}]; return 1; }}"
        ),
    ] {
        rooted_as_fixed(&body);
    }
    for body in [
        format!("function g<T extends typeof f>(t: T): number {{ const z = [{SYM}]; return 1; }}"),
        format!("const g = <T extends typeof f>(t: T) => {{ const z = [{SYM}]; return 1; }};"),
        format!(
            "class K {{ m<T extends typeof f>(t: T): number {{ const z = [{SYM}]; return 1; }} }}"
        ),
    ] {
        covered_as_fixed(&body);
    }
}

#[test]
fn a_bound_refused_for_itself_after_a_stopped_one_ends_the_function() {
    // The second bound's refusal is its own: reported as the fixed program
    // reports it, the body not walked past it.
    rooted_as_fixed(&format!(
        "function g<T extends S, U extends symbol>(t: T, u: U): number {{ const z = [{SYM}]; return 1; }}"
    ));
    let (found, fixed) = rooted_places(
        "function g<T extends S, U extends symbol>(t: T, u: U): number { return 1; }",
    );
    assert_eq!(found, fixed);
    assert_eq!(fixed, ["symbol".to_string()]);
}

#[test]
fn a_generic_closure_of_contextual_type_parameters_is_walked_past_its_rooted_type() {
    for body in [
        format!("const g: <T>(y: T, s: S) => T = (y, s) => {{ const z = [{SYM}]; return y; }};"),
        format!(
            "const g: <T, U>(y: T, u: U, s: S) => T = (y, u, s) => {{ const z = [{SYM}]; return y; }};"
        ),
        format!(
            "function h(cb: <T>(y: T, s: S) => T): number {{ return 1; }}\nconst w = k(h((y, s) => {{ const z = [{SYM}]; return y; }}), 1);"
        ),
    ] {
        rooted_as_fixed(&body);
    }
}

#[test]
fn an_interface_base_covered_or_rooted_is_walked_past() {
    covered_as_fixed("interface I extends Array<typeof f> { b: symbol }");
    rooted_as_fixed(&format!(
        "interface I {{ a: S }}\ninterface J extends I {{ b: number }}\nfunction g(j: J): number {{ return k(j.b, {}); }}",
        r()
    ));
    rooted_as_fixed("interface I { a: S }\ninterface J extends I { b: symbol }");
}

#[test]
fn a_function_with_properties_rooted_at_the_alias_is_refused_at_its_name() {
    // O-84's rule reports the write (PRF-013), which covers the refusal of
    // the function, beside the alias and once it is fixed alike.
    for body in [
        "function g(x: S): number { return 1; }\ng.p = 1;",
        "function g(): S { return 1 as unknown as S; }\ng.p = 1;",
    ] {
        let (found, fixed) = rooted_places(body);
        assert!(found.is_empty() && fixed.is_empty(), "{found:?} {fixed:?}");
        let source = program(&format!("type S = symbol;\n{body}"));
        assert!(
            located(&source).contains(&(
                "g.p".to_string(),
                "Properties on functions are excluded from this language profile.".to_string()
            )),
            "{source}"
        );
    }
    // (Of no property, its rooted signature is the alias's.)
    let (found, fixed) = rooted_places("function g(x: S): number { return 1; }");
    assert!(found.is_empty() && fixed.is_empty(), "{found:?} {fixed:?}");
}

// ---------------------------------------------------------------------
// Declarations refused for a covered or rooted stop alone (I-542)
// ---------------------------------------------------------------------

#[test]
fn a_read_of_a_declaration_refused_for_a_rooted_member_is_a_rooted_use() {
    let r = r();
    for body in [
        format!(
            "interface I {{ a: S }}\nfunction g(i: I): number {{ return 1; }}\nconst w = k(g({{ a: {CAST} }}), {r});"
        ),
        format!(
            "interface I {{ (s: S): void }}\nfunction h(cb: I): number {{ return 1; }}\nconst w = k(h((s) => {{}}), {r});"
        ),
        format!(
            "class K {{ m2(s: S): number {{ return 1; }} n(): number {{ return 1; }} }}\nconst w = k(new K().n(), {r});"
        ),
        format!(
            "interface I {{ a: S; b: number }}\nfunction g(i: I): number {{ return k(i.b, {r}); }}"
        ),
        format!(
            "type A = {{ s: S }};\ninterface I {{ a: A; b: number }}\nfunction g(i: I): number {{ return k(i.b, {r}); }}"
        ),
        format!(
            "interface I {{ a: S }}\ntype U = I | number;\nfunction g(u: U): number {{ return k(1, {r}); }}"
        ),
        format!(
            "interface I {{ a: S }}\nfunction g(u: I | number, v: I[], w: {{ i: I }}): number {{ return k(1, {r}); }}"
        ),
        format!("interface I {{ a: S }}\nconst v = {{}} as I;\nconst w = k(1, {r});"),
        format!(
            "class K {{ s!: S; constructor(n: number) {{}} }}\nconst w = new K([{SYM}].length);"
        ),
        format!("class K {{ a!: S; static s = 1; }}\nconst w = k(K.s, {r});"),
        format!(
            "class K {{ a!: S; }}\nfunction g(x: unknown): number {{ return x instanceof K ? k(1, {r}) : 1; }}"
        ),
        format!(
            "class K {{ a!: S; n() {{ return 1; }} }}\nclass L extends K {{ m() {{ return k(super.n(), {r}); }} }}"
        ),
        format!(
            "class C {{ a!: S; b = 1; }}\nclass D extends C {{ c = 1; }}\nfunction g(d: D): number {{ return k(d.c, {r}); }}"
        ),
        format!(
            "interface I {{ a: S }}\nclass C implements I {{ a!: S; b = 1; }}\nconst w = k(new C().b, {r});"
        ),
        format!(
            "interface I {{ a: S }}\nclass C implements I {{ a!: S; b = 1; m() {{ const z = [{SYM}]; }} }}"
        ),
    ] {
        rooted_as_fixed(&body);
    }
}

#[test]
fn a_declaration_refused_for_its_own_is_no_root() {
    // A part of its own beside the rooted member: its uses are refused as
    // the fixed program refuses them.
    for body in [
        "interface I { a: S; b: symbol }\nfunction g(i: I): number { return 1; }".to_string(),
        "interface I { a: symbol }\nclass C implements I { a!: symbol; s!: S; }".to_string(),
        "interface I { a: symbol }\ninterface J extends I { b: S }\nfunction g(j: J): number { return 1; }".to_string(),
        format!("class C {{ a!: symbol; }}\nclass D extends C {{ s!: S; m() {{ {OWN_REFUSAL} return 1; }} }}"),
        // A generic `toString`, of no lowering whatever its parts are.
        "interface I {\n  toString<T>(): string;\n  k: S;\n}\nfunction f(i: I): void {}".to_string(),
        "interface I {\n  toString<T>(): string;\n  k: S;\n}\ninterface J { i: I }\nfunction f(j: J): void {}".to_string(),
    ] {
        rooted_as_fixed(&body);
    }
}

#[test]
fn a_class_refused_through_a_declaration_refused_for_a_rooted_member_is_walked() {
    for body in [
        format!(
            "type A = {{ s: S }};\nclass C {{ b: A | undefined = undefined; m() {{ {OWN_REFUSAL} return 1; }} }}"
        ),
        format!(
            "class C {{ b: A | undefined = undefined; m() {{ {OWN_REFUSAL} return 1; }} }}\ntype A = {{ c: C; s: S }};"
        ),
        format!(
            "interface I {{ c: C; s: S }}\nclass C {{ b: I | undefined = undefined; m() {{ {OWN_REFUSAL} return 1; }} }}"
        ),
        format!("class C {{ a!: S; }}\nclass D extends C {{ m() {{ {OWN_REFUSAL} return 1; }} }}"),
    ] {
        rooted_as_fixed(&body);
    }
    for body in [
        format!(
            "class C {{ a = f(1); }}\nclass D extends C {{ m() {{ {OWN_REFUSAL} return 1; }} }}"
        ),
        format!(
            "class C {{ a = f(1); m() {{ return new D().b + {}; }} }}\nclass D {{ a = f(1); b = 1; n() {{ return new C().a + {}; }} }}",
            r(),
            r()
        ),
        format!(
            "class D {{ a = f(1); b = 1; }}\nfunction g(d: D) {{ return k(d.b, {}); }}",
            r()
        ),
        format!(
            "class C {{ a = f(1); b = 1; }}\nconst c = new C();\nconst w = k(c.b, {});",
            r()
        ),
    ] {
        covered_as_fixed(&body);
    }
}

#[test]
fn a_declaration_refused_through_one_refused_for_its_own_is_no_root() {
    // `K` is refused for its own (`symbol`); `J`, through `K` and `I`, is
    // no root, so its uses are refused as the fixed program refuses them.
    for body in [
        "interface I { a: S }\ninterface J { i: I; k: K }\ninterface K { j: J; s: symbol }\nfunction g(j: J): number { return 1; }",
        "interface I { a: S }\ninterface J { i: I; k: K }\ninterface K { s: symbol }\nfunction g(j: J): number { return 1; }",
    ] {
        rooted_as_fixed(body);
    }
    // A component of an alias of an error of its own: the base's one error,
    // the declarations left to it not built again.
    let source = program(
        "interface A<X, Y> {\n  p: B[];\n  m: new () => A<number, B>;\n}\ntype B = { k: Partial<A<B, { f0: null }>> };",
    );
    let found = located(&source);
    sound(&source, &found);
    assert_eq!(
        refused_at(&found),
        ["{ k: Partial<A<B, { f0: null }>> }".to_string()]
    );
}

#[test]
fn a_class_value_of_a_rooted_class_is_refused_as_the_fixed_program_refuses_it() {
    rooted_as_fixed("class K { a!: S; }\nconst c = K;");
    rooted_as_fixed("class K { a!: S; }\nconst c = [K];");
    // A member of a namespace merged with the class, read through its name:
    // the namespace's (its refusal the root), as in the fixed program.
    rooted_as_fixed(
        "class C { a!: S; constructor(n: number) {} }\nnamespace C { export const x = 1; }\nconst c = new C(C.x);",
    );
    covered_as_fixed(
        "class C { a = f(1); constructor(n: number) {} }\nnamespace C { export const x = 1; }\nconst c = new C(C.x);",
    );
}

// ---------------------------------------------------------------------
// Covering forms around a walked class (I-546)
// ---------------------------------------------------------------------

#[test]
fn a_setter_before_a_stopped_getter_is_the_getters() {
    // The setter's parameter, of no written type, is typed by the later
    // getter's result: covered, or rooted, it is that getter's stop.
    covered_as_fixed(&format!(
        "class C {{ set a(v) {{ {OWN_REFUSAL} }} get a() {{ return f(1); }} }}"
    ));
    covered_as_fixed(&format!(
        "class C {{ static set a(v) {{ {OWN_REFUSAL} }} static get a() {{ return f(1); }} }}"
    ));
    rooted_as_fixed(&format!(
        "class C {{ set a(v) {{ const z = [{SYM}]; }} get a(): S {{ return {CAST}; }} }}"
    ));
    // (A getter whose result lowers, or one of a written type that lowers:
    // the setter's own refusals stand.)
    covered_as_fixed(&format!(
        "class C {{ set a(v) {{ {OWN_REFUSAL} }} get a(): number {{ return 1; }} }}"
    ));
    covered_as_fixed(&format!(
        "class C {{ a0 = f(1); set z(v) {{ const q = [{SYM}]; }} get z() {{ return this.a0; }} }}"
    ));
    // A getter of a result refused for itself: the setter's parameter is
    // refused as the fixed program refuses it.
    let (found, fixed) = covered_places(&format!(
        "class C {{ set a(v) {{ }} get a() {{ return {SYM}; }} }}"
    ));
    assert_eq!(found, fixed);
    assert!(!fixed.is_empty());
}

#[test]
fn a_rooted_binding_of_a_for_of_is_searched_past() {
    let r = r();
    rooted_as_fixed(&format!(
        "function g() {{ for (const {{ b }} of [{{ b: 1, s: {CAST} }}]) {{ return k(b, {r}); }} return 1; }}"
    ));
    covered_as_fixed(&format!(
        "class C {{ a = f(1); b = 1; m() {{ for (const {{ b }} of [this]) {{ return k(b, {r}); }} return 1; }} }}"
    ));
    // (A binding refused for its own type ends the loop as there.)
    rooted_as_fixed(&format!(
        "function g() {{ for (const b of [{SYM}]) {{ return k(1, {r}); }} return k({CAST}, 1); }}"
    ));
}

#[test]
fn a_directives_error_type_result_is_refused_as_any() {
    // `// @ts-ignore` hides the checker's error: the fixed program refuses
    // the result as `any`.
    covered_as_fixed(&format!(
        "class C {{ a = f(1);\n // @ts-ignore\n m() {{ const z = [{SYM}]; return this.q; }} }}"
    ));
    covered_as_fixed(
        "class C { a = f(1); m() {\n // @ts-ignore\n const q = this.zz; return 1; } }",
    );
    // (Outside a class, the same: the function's result is the `any`.)
    let source = program("const o = { b: 1 };\nfunction g() {\n // @ts-ignore\n return o.q; }");
    let found = located(&source);
    sound(&source, &found);
    assert_eq!(refused_at(&found), ["g".to_string()], "{found:#?}");
    // A hidden error in a nested function's body is that function's, not
    // the outer one's, whose error type is of an error reported elsewhere
    // (a missing base, `super.m1()`): the outer result is the contract's
    // `Error`, the closure refused as the fixed program (the base
    // declared) refuses it.
    let body = "class Foo extends Bar { m1() { const h = () => {\n // @ts-ignore\n return this.zz; }; return super.m1(); } }";
    let source = program(body);
    let found = located(&source);
    sound(&source, &found);
    let fixed = program(&format!("class Bar {{ m1() {{ return 1; }} }}\n{body}"));
    let fixed_found = located(&fixed);
    assert_eq!(refused_at(&found), refused_at(&fixed_found), "{found:#?}");
    assert!(
        !refused_at(&found).contains(&"m1".to_string()),
        "{found:#?}"
    );
    // A result whose error type an error reported in the program covers
    // (`return nope`, of no such name), beside a hidden one: the error's
    // cover, no refusal of its own, as the fixed program (the name
    // declared) refuses nothing there; in a function and in a method.
    for body in [
        "function g() {\n // @ts-ignore\n const z = o.q;\n return nope; }",
        "class C { m() {\n // @ts-ignore\n const z = o.q;\n return nope; } }",
    ] {
        let source = program(&format!("const o = {{ b: 1 }};\n{body}"));
        let found = located(&source);
        sound(&source, &found);
        let fixed = program(&format!("const o = {{ b: 1 }};\nconst nope = 1;\n{body}"));
        let fixed_found = located(&fixed);
        assert_eq!(refused_at(&found), refused_at(&fixed_found), "{found:#?}");
        for name in ["g", "m"] {
            assert!(
                !refused_at(&found).contains(&name.to_string()),
                "{found:#?}"
            );
        }
    }
}

#[test]
fn a_method_read_through_a_walked_classes_this_is_refused_as_a_value() {
    let r = r();
    for body in [
        format!(
            "class C {{ a = f(1); n() {{ return 1; }} m() {{ return k((this as C).n.length, {r}); }} }}"
        ),
        format!(
            "class C {{ a = f(1); n() {{ return 1; }} m() {{ return k(C.prototype.n.length, {r}); }} }}"
        ),
        format!(
            "class C {{ a = f(1); n() {{ return 1; }} m() {{ const {{ n }} = this; return {r}; }} }}"
        ),
    ] {
        covered_as_fixed(&body);
    }
    // A pattern of a field alone: nothing of its own.
    let (found, fixed) = covered_places(
        "class C { a = f(1); b = 1; n() { return 1; } m() { const { b } = this; return b; } }",
    );
    assert_eq!(found, fixed);
}

#[test]
fn generator_async_and_private_members_of_a_covered_class_are_refused_once() {
    for body in [
        "class C { a = f(1); *g() { yield 1; } }",
        "class C { a = f(1); async g() { await 1; return 1; } }",
        "class C { a = f(1); #p = 1; static accessor #s: number; h(o: C) { return #p in o; } }",
    ] {
        covered_as_fixed(body);
    }
}

// ---------------------------------------------------------------------
// Class forms around a rooted read (I-549)
// ---------------------------------------------------------------------

#[test]
fn a_class_fields_initializer_past_a_rooted_read_is_walked_with_its_class() {
    for body in [
        "class Bar { num!: S; Value = (this as Bar).num; }",
        "class Bar<T> { num!: S; m(): void { const v = [(this as Bar<any>).num]; } }",
    ] {
        let (found, fixed) = rooted_places(body);
        assert_eq!(found, fixed, "{body}");
    }
}

#[test]
fn a_cast_of_a_rooted_operand_is_refused_for_its_written_type() {
    rooted_as_fixed(&format!(
        "function g(a: unknown, b: unknown): void {{}}\ng({CAST} as S | symbol, {SYM});"
    ));
    // In a class walked past its rooted member (I-543's form).
    rooted_as_fixed("class C { a!: S; m() { const v = (this as unknown as symbol); return 1; } }");
    rooted_as_fixed(
        "class C { a!: S; m() { const v = [(this as unknown as symbol)]; return 1; } }",
    );
    // (A `const` assertion's type is its operand's.)
    let (found, fixed) = rooted_places(&format!("const v = [{CAST}] as const;"));
    assert_eq!(found, fixed);
}

// ---------------------------------------------------------------------
// Forms beside each stop (the guard audit; each as its fixed program)
// ---------------------------------------------------------------------

/// Places a body beside its stop (`covered_places` or `rooted_places`).
type Places = fn(&str) -> (Vec<String>, Vec<String>);

const COVERED: Places = covered_places;
const ROOTED: Places = rooted_places;

/// Asserts that each body beside its stop refuses what its fixed program
/// refuses (nothing, for some).
fn each_as_fixed(cases: &[(Places, &str)]) {
    for (places, body) in cases {
        let (found, fixed) = places(body);
        assert_eq!(found, fixed, "{body}");
    }
}

#[test]
fn a_declaration_refused_for_its_own_part_beside_a_rooted_one_is_no_root() {
    // A part of its own after (or before) a rooted one, a silent through-refusal
    // included: the declaration is no root, its uses refused as the fixed
    // program refuses them.
    each_as_fixed(&[
        (
            ROOTED,
            "interface I { a: S }\ninterface Q { s: symbol }\ninterface J { i: I; q: Q }\nfunction g(j: J): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { a: S }\ninterface Q { s: symbol }\ninterface J extends Q, I { b: number }\nfunction g(j: J): number { return k(j.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { a: S }\ninterface Q { s: symbol }\nclass J { i!: I; q!: Q; b = 1; m() { return k(1, [1 as unknown as symbol].length); } }",
        ),
        (
            ROOTED,
            "interface I { a: S }\ninterface Q { s: symbol }\ntype J = { i: I; q: Q };\nfunction g(j: J): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { a: S }\ninterface Q { s: symbol }\nclass J implements I, Q { a!: S; s!: symbol; b = 1; m() { return k(1, [1 as unknown as symbol].length); } }",
        ),
        (
            ROOTED,
            "class I { a!: S; }\ninterface Q { s: symbol }\nclass J extends I implements Q { s!: symbol; b = 1; m() { return k(1, [1 as unknown as symbol].length); } }",
        ),
        (
            ROOTED,
            "interface Q { s: symbol }\ninterface I { a: S }\nfunction g<T extends I, U extends Q>(t: T, u: U): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            COVERED,
            "interface Q { s: symbol }\ninterface J { a: typeof f; q: Q }\nfunction g(j: J): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            COVERED,
            "interface Q { s: symbol }\ninterface J extends Array<typeof f>, Q { b: number }\nfunction g(j: J): number { return k(j.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface Q { s: symbol }\ninterface I { a: S }\ntype J = I | Q;\nfunction g(j: J): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface Q { s: symbol }\ninterface I { a: S }\ninterface J { m(i: I, q: Q): void }\nfunction g(j: J): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface Q { s: symbol }\ninterface I { a: S }\nclass J { i!: I; m(q: Q): number { return 1; } }\nfunction g(j: J): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { b: symbol; a: S }\nfunction g(i: I): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { b!: symbol; a!: S; }\nfunction g(x: K): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "type A = { b: symbol; s: S };\nfunction g(x: A): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { /** d */ b: number; a: S }\nfunction g(i: I): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { new (): I; a: S }\nfunction g(i: I): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { get b(): number; a: S }\nfunction g(i: I): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { [\"b\" + \"c\"]: number; a: S }\nfunction g(i: I): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { a: S; new (): I }\nfunction g(i: I): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "/** doc */\ninterface I { a: S }\nfunction g(i: I): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { b(): number; b(x: number): number; a: S }\nfunction g(i: I): number { return k(1, [1 as unknown as symbol].length); }",
        ),
    ]);
}

#[test]
fn a_class_past_a_stopped_base_or_interface_keeps_its_own_checks() {
    // Implemented interfaces after a rooted one, abstract and redeclared
    // members past a stopped base.
    each_as_fixed(&[
        (
            ROOTED,
            "interface I { a: S }\ninterface Q { s: symbol }\nclass J implements I, Q { a!: S; s!: symbol; b = 1; m() { return k(1, [1 as unknown as symbol].length); } }",
        ),
        (
            ROOTED,
            "class I { a!: S; }\ninterface Q { s: symbol }\nclass J extends I implements Q { s!: symbol; b = 1; m() { return k(1, [1 as unknown as symbol].length); } }",
        ),
        (
            ROOTED,
            "abstract class B { a!: S; abstract n(): number; }\nclass D extends B { m() { const a = [1 as unknown as symbol]; return 1; } }",
        ),
        (
            ROOTED,
            "class B { a!: S; n() { return 1; } }\nclass D extends B { n = 1; m() { const a = [1 as unknown as symbol]; return 1; } }",
        ),
        (
            ROOTED,
            "abstract class B { a!: S; abstract n(): number; }\nclass D extends B { n() { return 1; } m() { const a = [1 as unknown as symbol]; return 1; } }",
        ),
        (
            COVERED,
            "class B { a = f(1); }\nclass D extends B { z!: symbol; m() { const a = [1 as unknown as symbol]; return 1; } }",
        ),
    ]);
}

#[test]
fn a_setter_beside_a_getter_is_taken_back_only_for_the_getters_stop() {
    // Decorated, documented, `this`-typed and written setters.
    each_as_fixed(&[
        (
            COVERED,
            "function dec(t: any, c: any): void {}\nclass C { @dec set a(v) {} get a() { return f(1); } }",
        ),
        (
            COVERED,
            "function dec(t: any, c: any): void {}\nclass C { a0 = f(1); @dec set a(v) {} get a(): number { return 1; } }",
        ),
        (
            COVERED,
            "class C { set a(this: C, v) { const z = [(1 as unknown as symbol)]; } get a() { return f(1); } }",
        ),
        (
            ROOTED,
            "class C { set a(v) { const z = [(1 as unknown as symbol)]; } get a(): S | symbol { return (1 as unknown as S); } }",
        ),
        (
            COVERED,
            "class C { /** The a. */ set a(v) {} get a() { return f(1); } }",
        ),
        (
            ROOTED,
            "class C { /** The a. */ set a(v) {} get a(): S { return (1 as unknown as S); } }",
        ),
        (
            COVERED,
            "function dec(t: any, c: any): void {}\nclass C { @dec set a(v) {} get a() { return f(1); } m() { return 1; } }\nconst w = k(1, [1 as unknown as symbol].length);",
        ),
        (
            COVERED,
            "class C { set a(v: number | symbol) {} get a() { return f(1); } }",
        ),
    ]);
}

#[test]
fn bounds_and_parameters_past_a_stopped_bound_are_asked_as_the_fixed_program_asks() {
    // Bounds before and after a stopped one, its parameters, contextual
    // closures.
    each_as_fixed(&[
        (
            COVERED,
            "function g<T extends typeof f, U extends symbol>(t: T, u: U): number { const z = [(1 as unknown as symbol)]; return 1; }",
        ),
        (
            COVERED,
            "class K { m<T extends typeof f, U extends symbol>(t: T, u: U): number { const z = [(1 as unknown as symbol)]; return 1; } }",
        ),
        (
            ROOTED,
            "function g<U extends symbol, T extends S>(t: T, u: U): number { const z = [(1 as unknown as symbol)]; return 1; }",
        ),
        (
            ROOTED,
            "class C { s!: S; m<T extends S>(t: T): number { return k(1, [1 as unknown as symbol].length); } }",
        ),
        (
            COVERED,
            "class C { a = f(1); m<T extends typeof f>(t: T) { return k(1, [1 as unknown as symbol].length); } }",
        ),
        (
            COVERED,
            "class C { a = f(1); m<T extends symbol>(t: T) { return k(1, [1 as unknown as symbol].length); } }",
        ),
        (
            ROOTED,
            "class K { m<T extends S>(this: K, t: T): number { const z = [(1 as unknown as symbol)]; return 1; } }",
        ),
        (
            ROOTED,
            "const o = { m<T extends S>(t: T) { const z = [(1 as unknown as symbol)]; return 1; } };",
        ),
        (
            ROOTED,
            "function g<T extends S = S>(t: T): number { const z = [(1 as unknown as symbol)]; return 1; }",
        ),
        (
            ROOTED,
            "const g: <T extends symbol>(y: T, s: S) => T = (y, s) => { const z = [(1 as unknown as symbol)]; return y; };",
        ),
        (
            ROOTED,
            "const g: <T>(y: T, s: S, u: symbol) => T = (y, s, u) => { const z = [(1 as unknown as symbol)]; return y; };",
        ),
        (
            ROOTED,
            "const g: <T extends S>(y: T) => T = (y) => { const z = [(1 as unknown as symbol)]; return y; };",
        ),
        (
            ROOTED,
            "const g: <T>(y: T, s: S) => T = (y, s) => { const h: <U>(u: U, s: S) => U = (u, s) => { const q = [(1 as unknown as symbol)]; return u; }; return y; };",
        ),
        (
            ROOTED,
            "const g: <T>(y: T) => S = (y) => { const z = [(1 as unknown as symbol)]; return (1 as unknown as S); };",
        ),
        (
            ROOTED,
            "class K { m<T extends S>(t: T, s: S): number { const z = [(1 as unknown as symbol)]; return 1; } }",
        ),
        (
            ROOTED,
            "class K { m<T extends S>(t: T, u: symbol): number { const z = [(1 as unknown as symbol)]; return 1; } }",
        ),
        (
            COVERED,
            "class K { m<T extends typeof f>(t: T, u = f(2)): number { const z = [(1 as unknown as symbol)]; return 1; } }",
        ),
        (
            COVERED,
            "class K { m<T extends typeof f>(t: T, u: symbol): number { const z = [(1 as unknown as symbol)]; return 1; } }",
        ),
    ]);
}

#[test]
fn interface_bases_and_functions_with_properties_past_a_stop() {
    // Several bases, a merged interface, a class base of an interface, and
    // functions with properties.
    each_as_fixed(&[
        (
            ROOTED,
            "interface I { a: S }\ninterface Q { s: symbol }\ninterface J extends I, Q { b: number }\nfunction g(j: J): number { return k(j.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { a: S }\ninterface J extends I, Array<symbol> { b: number }",
        ),
        (
            ROOTED,
            "interface I { a: S }\ninterface J extends I { b: number }\ninterface J { c: symbol }",
        ),
        (
            COVERED,
            "interface J extends Array<typeof f> { b: number }\nfunction g(j: J): number { return k(j.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { a!: S; b = 1; }\ninterface J extends K { c: number }\nfunction g(j: J): number { return k(j.c, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "function g(x: S, y: symbol): number { return 1; }\ng.p = 1;",
        ),
        (
            ROOTED,
            "function g<T extends S>(t: T): number { return 1; }\ng.p = 1;",
        ),
        (
            ROOTED,
            "function g(x: S): number;\nfunction g(x: number): number;\nfunction g(x: any): number { return 1; }\ng.p = 1;",
        ),
        (
            ROOTED,
            "function g(x: S): number { const z = [(1 as unknown as symbol)]; return 1; }\ng.p = 1;",
        ),
    ]);
}

#[test]
fn uses_and_receivers_of_root_declarations_are_rooted_uses() {
    // Aliases, merged interfaces, `keyof`, indexed accesses and receivers
    // (unions, members, constraints, elements, non-null) of a root.
    each_as_fixed(&[
        (
            ROOTED,
            "interface I { a: S }\ntype A = I;\nfunction g(a: A): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            COVERED,
            "interface I { a: typeof f; b: number }\nfunction g(i: I): number { return k(i.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { a: S }\ninterface I { b: number }\nfunction g(i: I): number { return k(i.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { a: S; b: number }\nfunction g<K extends keyof I>(i: I, x: K): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface I { a: S; b: number }\nfunction g<K extends keyof I>(x: I[K]): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { a!: S; b = 1; }\nclass D { c!: K; m() { const a = [1 as unknown as symbol]; return 1; } }",
        ),
        (
            ROOTED,
            "class K { a!: S; static s = 1; }\nconst w = k((K as any).s, [1 as unknown as symbol].length);",
        ),
        (
            ROOTED,
            "interface I { a: S; b: number }\nfunction g(i: I): symbol { return k(i.b, [1 as unknown as symbol].length) as unknown as symbol; }",
        ),
        (
            ROOTED,
            "interface I { a: S; b: number }\nconst o: { i: I } | undefined = undefined;\nconst w = k(1, [1 as unknown as symbol].length);",
        ),
        (
            ROOTED,
            "class K { a!: S; b = 1; }\nfunction g(v: K | { b: number }): number { return k(v.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { a!: S; b = 1; }\nfunction g(v: { c: K }): number { return k(v.c.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { a!: S; b = 1; }\nfunction g<T extends K>(v: T): number { return k(v.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { a!: S; b = 1; }\nfunction g(v: K[]): number { return k(v[0].b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { a!: S; b = 1; }\nclass L { b = 2; }\nfunction g(v: K | L): number { return k(v.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { a!: S; b = 1; n(): number { return 1; } }\nfunction g(v: K | undefined): number { return k(v!.n(), [1 as unknown as symbol].length); }",
        ),
    ]);
}

#[test]
fn an_enum_covered_for_a_member_is_no_root() {
    // Its uses are refused through it, as at the base (the member's own
    // refusal hidden, I-551): a use is no rooted one that walks the body
    // past it, which the fixed program, the enum refused for its member,
    // does not walk.
    let (found, fixed) = covered_places(
        "enum E { A = f(1), B = 2 }\nfunction g(e: E): number { return [1 as unknown as symbol].length; }",
    );
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(fixed, ["A = f(1)".to_string()]);
    // (An interface of such a member is a root: its use walks the body.)
    covered_as_fixed(
        "interface I { a: typeof f }\nfunction g(i: I): number { return [1 as unknown as symbol].length; }",
    );
}

#[test]
fn an_accessor_read_outside_its_class_is_typed_by_its_getter() {
    // A setter of no written type before its getter: the property is the
    // getter's (`getTypeOfAccessors`), covered where the getter's result
    // is, as the fixed program lowers it.
    let r = "[1 as unknown as symbol].length";
    each_as_fixed(&[
        (
            COVERED,
            &format!(
                "class C {{ set a(v) {{ }} get a() {{ return f(1); }} }}\nfunction g(c: C) {{ return k(c.a, {r}); }}"
            ),
        ),
        (
            COVERED,
            &format!(
                "class C {{ set a(v) {{ }} get a() {{ return f(1); }} }}\nconst c = new C(); c.a = 2; const w = k(1, {r});"
            ),
        ),
        (
            COVERED,
            &format!(
                "class C {{ get a() {{ return f(1); }} set a(v) {{ }} }}\nfunction g(c: C) {{ return k(c.a, {r}); }}"
            ),
        ),
        (
            COVERED,
            &format!(
                "class C {{ static set a(v) {{ }} static get a() {{ return f(1); }} }}\nconst w = k(C.a, {r});"
            ),
        ),
        // (A setter of a written type, or a getter of a written result:
        // the property is theirs.)
        (
            COVERED,
            &format!(
                "class C {{ set a(v: number) {{ }} get a() {{ return f(1); }} }}\nfunction g(c: C) {{ return k(c.a, {r}); }}"
            ),
        ),
        (
            COVERED,
            &format!(
                "class C {{ set a(v) {{ }} get a(): number {{ return 1; }} }}\nfunction g(c: C) {{ return k(c.a, {r}); }}"
            ),
        ),
    ]);
}

#[test]
fn an_abstract_member_left_past_a_stopped_base_is_the_nearest_classes() {
    // The fixed program's refusal: the first unimplemented abstract member
    // of the nearest class that declares one.
    for (body, member, class) in [
        (
            "abstract class A { x!: S; abstract n(): number; }\nabstract class M extends A { abstract m(): number; }\n// @ts-ignore\nclass B extends M { }",
            "m",
            "M",
        ),
        (
            "abstract class A { abstract n(): number; }\nabstract class M extends A { x!: S; abstract m(): number; }\n// @ts-ignore\nclass B extends M { }",
            "m",
            "M",
        ),
        (
            "abstract class A { x!: S; abstract n(): number; abstract p(): number; }\nabstract class M extends A { p() { return 1; } }\n// @ts-ignore\nclass B extends M { }",
            "n",
            "A",
        ),
    ] {
        let message = not_lowered(&format!(
            "the class `B`, which implements no `{member}` of the abstract class `{class}`"
        ));
        for alias in ["symbol", "number"] {
            let source = program(&format!("type S = {alias};\n{body}"));
            let found = located(&source);
            sound(&source, &found);
            assert!(
                found.contains(&("B".to_string(), message.clone())),
                "{source}\n{found:#?}"
            );
        }
    }
}

#[test]
fn a_patterns_method_keys_of_a_walked_classes_this_are_each_refused() {
    // Each method element (two methods, a key after a computed one, a
    // computed string key, a computed key of a `const`'s literal, string
    // and number keys, computed number keys), in an
    // arrow function's `this` too, and an unknown member of an instance's
    // `this` under `@ts-ignore`: as the fixed program refuses them.
    let r = "[1 as unknown as symbol].length";
    each_as_fixed(&[
        (
            COVERED,
            &format!(
                "class C {{ a = f(1); n() {{ return 1; }} o() {{ return 2; }} m() {{ const {{ n, o }} = this; return {r}; }} }}"
            ),
        ),
        (
            COVERED,
            &format!(
                "class C {{ a = f(1); \"n m\"() {{ return 1; }} 1() {{ return 2; }} m() {{ const {{ \"n m\": q, 1: w }} = this; return {r}; }} }}"
            ),
        ),
        (
            COVERED,
            &format!(
                "class C {{ a = f(1); b = 1; n() {{ return 1; }} m() {{ const {{ [\"b\"]: q, n }} = this; return {r}; }} }}"
            ),
        ),
        (
            COVERED,
            &format!(
                "class C {{ a = f(1); n() {{ return 1; }} m() {{ const {{ [\"n\"]: q }} = this; return {r}; }} }}"
            ),
        ),
        (
            COVERED,
            &format!(
                "class C {{ a = f(1); n() {{ return 1; }} m() {{ const k2 = \"n\"; const {{ [k2]: q }} = this; return {r}; }} }}"
            ),
        ),
        (
            COVERED,
            &format!(
                "class C {{ a = f(1); 1() {{ return 1; }} 2.5() {{ return 2; }} m() {{ const k2 = 1; const {{ [k2]: q, [2.50]: w }} = this; return {r}; }} }}"
            ),
        ),
        (
            COVERED,
            &format!(
                "class C {{ a = f(1); n() {{ return 1; }} m() {{ const h = () => {{ const {{ n }} = this; return 1; }}; return {r}; }} }}"
            ),
        ),
        (
            COVERED,
            "class C { a = f(1); m() {\n // @ts-ignore\n const q = this.zz; return 1; } }",
        ),
    ]);
}

#[test]
fn a_static_this_of_a_walked_class_is_no_instance() {
    // A static block's, a static field's initializer's, a static method's
    // or accessor's `this` is the class: no instance's unknown member, no pattern of a
    // value of the type `this` (the fixed program refuses the `this`
    // itself, which these hide, as at the base: I-551).
    for (places, body) in [
        (
            COVERED,
            "class C { a = f(1); static {\n // @ts-ignore\n const q = this.zz; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); static b = k(\n // @ts-ignore\n this.zz, 1); }",
        ),
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } static n() { return 1; } static { const { n } = this; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); static n() { return 1; } static m() { const { n } = this; return 1; } }",
        ),
        (
            ROOTED,
            "class C { a!: S; static {\n // @ts-ignore\n const q = this.zz; } }",
        ),
        (
            ROOTED,
            "class C { a!: S; n() { return 1; } static n() { return 1; } static { const { n } = this; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); static get g() {\n // @ts-ignore\n const q = this.zz; return 1; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); static set g(v: number) {\n // @ts-ignore\n const q = this.zz; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } static n() { return 1; } static get g() { const { n } = this; return 1; } }",
        ),
    ] as [(Places, &str); 9]
    {
        let (found, _) = places(body);
        assert!(found.is_empty(), "{body}: {found:?}");
    }
}

#[test]
fn a_value_merged_with_a_root_interface_is_no_class() {
    // `const I` shares the symbol of the interface refused for its rooted
    // member: its read is no class read as a value (its refusal is the
    // interface's; the root it hides is I-551's).
    let source = program(
        "type S = symbol;\ninterface I { s: S }\nconst I = { v: 1 };\nconst w = k(I.v, [1 as unknown as symbol].length);",
    );
    let found = located(&source);
    sound(&source, &found);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("read as a value")),
        "{found:#?}"
    );
}

#[test]
fn members_a_root_inherits_are_rooted_uses() {
    // Read or written through a binding rooted at the root (a parameter, a
    // `const`, a union with an object type), or through the root's
    // subclass beside another; beside an error, through a walked class.
    each_as_fixed(&[
        (
            ROOTED,
            "class K { b = 1; }\nclass D extends K { a!: S; }\nfunction g(d: D): number { return k(d.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { static s = 1; }\nclass D extends K { a!: S; }\nconst w = k(D.s, [1 as unknown as symbol].length);",
        ),
        (
            ROOTED,
            "class K { b = 1; }\nclass D extends K { a!: S; }\nclass E extends K { z!: symbol; }\nfunction g(v: D | E): number { return k(v.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { b = 1; }\nclass D extends K { a!: S; }\nfunction g(v: D | { b: number }): number { return k(v.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { b = 1; }\nclass D extends K { a!: S; }\nfunction g(d: D): number { return k(d.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { b = 1; }\nclass D extends K { a!: S; }\nfunction g(v: D | { b: number }): number { return k(v.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { b = 1; n() { return 1; } }\nclass D extends K { a!: S; }\nfunction g(d: D): number { return k(d.n(), [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { b = 1; }\nclass D extends K { a!: S; }\nconst d = new D();\nconst w = k(d.b, [1 as unknown as symbol].length);",
        ),
        (
            ROOTED,
            "class K { b = 1; }\nclass D extends K { a!: S; }\nfunction g(d: D): number { const e = d; return k(e.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { b = 1; }\nclass D extends K { z!: symbol; }\nfunction g(d: D): number { return k(d.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class K { b = 1; }\nclass D extends K { a!: S; }\nfunction g(d: D): number { d.b = 2; return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "const t = (1 as unknown as S);\nconst w = k(t.toString().length, [1 as unknown as symbol].length);",
        ),
        (
            COVERED,
            "class K { b = 1; }\nclass D extends K { a = f(1); }\nfunction g(d: D): number { return k(d.b, [1 as unknown as symbol].length); }",
        ),
        (
            COVERED,
            "class K { b = 1; }\nclass D extends K { a = f(1); m() { return 1; } }\nconst d = new D();\nconst w = k(d.b, [1 as unknown as symbol].length);",
        ),
    ]);
}

#[test]
fn prototype_reads_of_a_walked_or_rooted_class() {
    // Method values and calls through `C.prototype`.
    each_as_fixed(&[
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } m() { return k(C.prototype.n.length, [1 as unknown as symbol].length); } }",
        ),
        (
            ROOTED,
            "class C { a!: S; n() { return 1; } }\nconst w = k(C.prototype.n.length, [1 as unknown as symbol].length);",
        ),
        (
            ROOTED,
            "class C { a!: S; n() { return 1; } }\nconst w = k((C.prototype).n.length, [1 as unknown as symbol].length);",
        ),
        (
            ROOTED,
            "class C { a!: S; n() { return 1; } }\nconst w = k(C.prototype[\"n\"].length, [1 as unknown as symbol].length);",
        ),
        (
            ROOTED,
            "class C { a!: S; b = 1; }\nconst w = k(C.prototype.b, [1 as unknown as symbol].length);",
        ),
        (
            ROOTED,
            "class C { a!: S; n() { return 1; } }\nconst w = k(C.prototype.n(), [1 as unknown as symbol].length);",
        ),
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } m() { const g = C.prototype.n; return [1 as unknown as symbol].length; } }",
        ),
        (
            ROOTED,
            "class C { a!: S; n() { return 1; } }\nconst g = C.prototype.n;\nconst w = k(1, [1 as unknown as symbol].length);",
        ),
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } m() { const g = (C).prototype.n; return [1 as unknown as symbol].length; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } m() { const p = C.prototype; return [1 as unknown as symbol].length; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } m() { const key = \"n\" as const; const g = C.prototype[key]; return [1 as unknown as symbol].length; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } m() { const g = C.prototype?.n; return [1 as unknown as symbol].length; } }",
        ),
    ]);
}

#[test]
fn patterns_of_this_in_a_walked_class() {
    // Method keys (identifiers, string literals, renamed, defaulted, inherited,
    // quoted method names), rests and nested patterns.
    each_as_fixed(&[
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } m() { const { \"n\": q } = this; return [1 as unknown as symbol].length; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } m() { const { n, ...rest } = this; return [1 as unknown as symbol].length; } }",
        ),
        (
            COVERED,
            "class B { n() { return 1; } }\nclass C extends B { a = f(1); m() { const { n } = this; return [1 as unknown as symbol].length; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); b = 1; n() { return 1; } m() { const { b, n } = this; return [1 as unknown as symbol].length; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); get n() { return 1; } m() { const { n } = this; return k(n, [1 as unknown as symbol].length); } }",
        ),
        (
            COVERED,
            "class C { a = f(1); b = 1; n() { return 1; } m() { const { b, ...rest } = this; return [1 as unknown as symbol].length; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); b = 1; n() { return 1; } m() { const { [\"b\"]: q } = this; return [1 as unknown as symbol].length; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } m() { const { n: { length } } = this; return k(length, [1 as unknown as symbol].length); } }",
        ),
        (
            COVERED,
            "class C { a = f(1); n = 1; n2() { return 1; } m() { const { n } = this; return k(n, [1 as unknown as symbol].length); } }",
        ),
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } m() { const { n: q } = this; return [1 as unknown as symbol].length; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); n() { return 1; } m() { const { n = () => 2 } = this; return [1 as unknown as symbol].length; } }",
        ),
        (
            COVERED,
            "class C { a = f(1); 'n'() { return 1; } m() { const { n } = this; return [1 as unknown as symbol].length; } }",
        ),
    ]);
}

#[test]
fn directive_hidden_errors_outside_this() {
    // `@ts-ignore`d reads through `this` in closures and outside classes.
    each_as_fixed(&[
        (
            COVERED,
            "class C { a = f(1); m() { const h = () => {\n // @ts-ignore\n const q = this.zz; return 1; }; return 1; } }",
        ),
        (
            COVERED,
            "const o = { b: 1 };\nfunction g() {\n // @ts-ignore\n return o.q; }",
        ),
        (
            COVERED,
            "const o = { b: 1 };\nconst h = () => {\n // @ts-ignore\n return o.q; };",
        ),
        (COVERED, "function g() { return nope; }"),
        (
            COVERED,
            "class C { a = 1;\n // @ts-ignore\n get n() { return this.q; } }",
        ),
    ]);
}

#[test]
fn casts_and_satisfies_of_a_rooted_operand() {
    // Casts of either form, `satisfies` and `as const` around a rooted operand.
    each_as_fixed(&[
        (
            COVERED,
            "function g(): number {\n // @ts-ignore\n return o.q; }",
        ),
        (ROOTED, "const g = (C as S | symbol);"),
        (ROOTED, "const g = <S | symbol>(1 as unknown as S);"),
        (ROOTED, "const g = [(1 as unknown as S) satisfies S];"),
        (
            ROOTED,
            "const g = ((1 as unknown as S) as unknown as symbol);",
        ),
        (
            ROOTED,
            "class C { a!: S; m() { const v = (this as any).a; return 1; } }",
        ),
        (ROOTED, "const g = [((1 as unknown as S) as number)];"),
        (
            ROOTED,
            "class C { a!: S; m() { const v = [this as C]; return 1; } }",
        ),
        (
            ROOTED,
            "const g = [(1 as unknown as S)] as const;\nconst w = k(1, [1 as unknown as symbol].length);",
        ),
        (ROOTED, "const g = [((1 as unknown as S) satisfies S)];"),
        (
            ROOTED,
            "const g = [((1 as unknown as S) satisfies S | symbol)];",
        ),
        (
            ROOTED,
            "class C { a!: S; m() { const v = [this] as const; return 1; } }",
        ),
        (
            ROOTED,
            "const v = { a: (1 as unknown as S) } as const;\nconst w = k(1, [1 as unknown as symbol].length);",
        ),
    ]);
}

#[test]
fn a_generic_declaration_left_to_a_root_keeps_its_type_parameters() {
    // A generic interface, class or alias rebuilt past the root it was left
    // to reads its own type parameters (a property's, a method's, an
    // array's of one, an optional one's) as the fixed program does.
    for body in [
        "type A = { s: S; b: B<number> };\ninterface B<T> { a: A; n: T }",
        "type A = { s: S; b: B<number> };\ninterface B<T> { a: A; m(t: T): T }",
        "type A = { s: S; b: B<number> };\ninterface B<T> { a: A; n: T[] }",
        "type A = { s: S; b: B<number> };\nclass B<T> { a?: A; n?: T; }",
        "type A = { s: S; b: B<number> };\ntype B<T> = { a: A; n: T };",
        "type A = { s: S; b: B<number> };\ninterface B<T> { n: T; a: A }",
    ] {
        let (found, fixed) = rooted_places(body);
        assert_eq!(found, fixed, "{body}");
        assert!(
            found.iter().all(|place| !place.starts_with('T')),
            "{body}: {found:?}"
        );
    }
}

#[test]
fn components_of_declarations_left_to_rooted_aliases() {
    // Classes and interfaces whose failures were left to an alias rooted at
    // `S`, through chains, cycles and aliases refused for their own.
    each_as_fixed(&[
        (
            ROOTED,
            "class C { b: A | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype A = { c: C; s: S };\ntype B = { a: A; c: C };\nfunction g(b: B): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            COVERED,
            "class C { b: A | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype A = { c: C; s: typeof f };",
        ),
        (
            ROOTED,
            "class C { b: A | undefined = undefined; z!: symbol; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype A = { c: C; s: S };",
        ),
        (
            ROOTED,
            "class C { b: A | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype A = { c: C; s: S; t: symbol };",
        ),
        (
            ROOTED,
            "class C { b: A | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype A = { d: D; s: S };\nclass D { b: A | undefined = undefined; n() { const a = [1 as unknown as symbol]; return 1; } }",
        ),
        (COVERED, "interface I { a: typeof f; b: symbol; new (): I }"),
        (COVERED, "interface I { a: typeof f; new (): I; b: symbol }"),
        (
            COVERED,
            "class C { a = f(1); b!: symbol; [k: string]: any }",
        ),
        (
            ROOTED,
            "class X { i!: I; q!: Q; m() { const a = [1 as unknown as symbol]; return 1; } }\ninterface I { x: X; a: S }\ninterface Q { x: X; s: symbol }\nfunction g(x: X): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class X { i!: I; j!: J; m() { const a = [1 as unknown as symbol]; return 1; } }\ninterface I { x: X; a: S }\ninterface J { x: X; b: S }\nfunction g(x: X): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface X { i: I; j: J }\ninterface I { x: X; a: S }\ninterface J { x: X; b: S }\nfunction g(x: X): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "interface X { i: I; q: Q }\ninterface I { x: X; a: S }\ninterface Q { x: X; s: symbol }\nfunction g(x: X): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class C { b: A1 | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype A1 = { a2: A2 };\ntype A2 = { c: C; s: S };",
        ),
        (
            ROOTED,
            "class C { b: A1 | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype A1 = { a2: A2; c: C };\ntype A2 = { a1: A1; s: S };",
        ),
        (
            ROOTED,
            "interface I { a: A; z: number }\ntype A = { i: I; s: S };\nclass C { i!: I; m() { const a = [1 as unknown as symbol]; return 1; } }",
        ),
        (
            ROOTED,
            "type X = { y: Y };\ntype Y = { z: Z; x: X };\ntype Z = { x: X; s: S };\nfunction g(x: X): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "type X = { y: Y | null } | null;\ntype Y = { z: Z | null; x: X } | null;\ntype Z = { x: X; s: S } | null;\nfunction g(x: X): number { return k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class C { x: X | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype X = { y: Y; c: C };\ntype Y = { z: Z; x: X };\ntype Z = { x: X; s: S };",
        ),
        (
            ROOTED,
            "class C { x: X | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype X = { y: Y; c: C };\ntype Y = { x: X; s: S };\nclass D { x: X | undefined = undefined; n() { const a = [1 as unknown as symbol]; return 1; } }",
        ),
        (
            ROOTED,
            "interface I { x: X; b: number }\ntype X = { i: I; y: Y };\ntype Y = { x: X; s: S };\nfunction g(i: I): number { return k(i.b, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class C { x: X | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype X = { c: C; s: S; t: T };\ntype T = { c: C; s: symbol };",
        ),
        (
            ROOTED,
            "class C { x: X | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype X = { c: C; s: S; t: T };\ntype T = { c: C; s: symbol };",
        ),
        (
            ROOTED,
            "class C { x: X | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype X = { c: C; s: S; t: T };\ntype T = { s: symbol };",
        ),
        (
            ROOTED,
            "class C { x: X | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype X = { c: C; t: T };\ntype T = { c: C; s: symbol };",
        ),
        (
            ROOTED,
            "class C { x: X | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }\ntype X = { s: S; t: T };\ntype T = { c: C; s: symbol };",
        ),
        (
            ROOTED,
            "type X = { c: C; s: S; t: T };\ntype T = { c: C; s: symbol };\nclass C { x: X | undefined = undefined; m() { const a = [1 as unknown as symbol]; return 1; } }",
        ),
    ]);
}

#[test]
fn class_field_initializers_and_for_of_bindings_around_a_rooted_read() {
    // Field initializers and `for…of` bindings beside a rooted read.
    each_as_fixed(&[
        (
            ROOTED,
            "class C { z!: symbol; a: S = (1 as unknown as S); b = k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "class C { a: S = (k(1, [1 as unknown as symbol].length) as unknown as S); z!: symbol; }",
        ),
        (
            ROOTED,
            "class C { a: S = (k(1, [1 as unknown as symbol].length) as unknown as S); }",
        ),
        (
            ROOTED,
            "class C { static a: S = (k(1, [1 as unknown as symbol].length) as unknown as S); }",
        ),
        (
            ROOTED,
            "class C { a = (1 as unknown as S); b = k(1, [1 as unknown as symbol].length); }",
        ),
        (
            ROOTED,
            "const o = { a: (1 as unknown as S), b: k(1, [1 as unknown as symbol].length) };",
        ),
        (
            ROOTED,
            "class C { a = [(1 as unknown as S)]; m() { return 1; } }\nconst w = k(1, [1 as unknown as symbol].length);",
        ),
        (
            ROOTED,
            "class C { a = { s: (1 as unknown as S), t: [(1 as unknown as symbol)] }; }",
        ),
        (
            ROOTED,
            "function g() { for (const b of [(1 as unknown as S)]) { return k(1, [1 as unknown as symbol].length); } return 1; }",
        ),
        (
            ROOTED,
            "function g() { for (const [a, b] of [[(1 as unknown as S), 1] as [S, number]]) { return k(b, [1 as unknown as symbol].length); } return 1; }",
        ),
        (
            ROOTED,
            "function g() { for (const { b, s } of [{ b: 1, s: (1 as unknown as S) }]) { return k(b, [1 as unknown as symbol].length); } return 1; }",
        ),
        (
            ROOTED,
            "function g() { for (const { b } of [{ b: 1, s: (1 as unknown as S), t: (1 as unknown as symbol) }]) { return k(b, [1 as unknown as symbol].length); } return 1; }",
        ),
    ]);
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

fn bounded(source: &str) -> Vec<(String, String)> {
    let started = Instant::now();
    let found = located(source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    sound(source, &found);
    found
}

#[test]
fn many_bounds_and_contextual_type_parameters_are_bounded() {
    let count = 2_000;
    let mut source = String::from("type S = symbol;\nfunction g<");
    for index in 0..count {
        let _ = write!(source, "T{index} extends S, ");
    }
    source.push_str("Z>(): number { const z = [(1 as unknown as symbol)]; return 1; }\n");
    source.push_str("function main(): void {}\n");
    let found = bounded(&source);
    assert_eq!(
        refused_at(&found),
        [
            "[(1 as unknown as symbol)]".to_string(),
            "symbol".to_string()
        ]
    );
}

#[test]
fn long_chains_of_declarations_refused_through_rooted_ones_are_bounded() {
    // A chain of interfaces each refused through the one before, the first
    // for its rooted member, in a cycle with the last; a class at the end.
    let count = 2_000;
    let mut source = String::from("type S = symbol;\ninterface I0 { s: S; last: L }\n");
    for index in 1..count {
        let _ = writeln!(source, "interface I{index} {{ p: I{} }}", index - 1);
    }
    let _ = writeln!(source, "interface L {{ p: I{} }}", count - 1);
    let _ = writeln!(
        source,
        "class C {{ b: L | undefined = undefined; m() {{ const z = [(1 as unknown as symbol)]; return 1; }} }}"
    );
    source.push_str("function g(l: L): number { return [(1 as unknown as symbol)].length; }\n");
    source.push_str("function main(): void {}\n");
    let found = bounded(&source);
    assert_eq!(
        refused_at(&found),
        [
            "[(1 as unknown as symbol)]".to_string(),
            "[(1 as unknown as symbol)]".to_string(),
            "symbol".to_string()
        ]
    );
}

#[test]
fn many_aliases_left_to_rooted_ones_are_bounded() {
    // Many classes each in a cycle with an alias of the rooted member.
    let count = 1_000;
    let mut source = String::from("type S = symbol;\n");
    for index in 0..count {
        let _ = writeln!(
            source,
            "class C{index} {{ b: A{index} | undefined = undefined; m() {{ return 1; }} }}\ntype A{index} = {{ c: C{index}; s: S }};"
        );
    }
    source.push_str("function main(): void {}\n");
    let found = bounded(&source);
    assert_eq!(refused_at(&found), ["symbol".to_string()]);
}

#[test]
fn many_setters_before_their_getters_are_bounded() {
    let count = 2_000;
    let mut source = String::from("const f = (x) => x;\nclass C {\n");
    for index in 0..count {
        let _ = writeln!(
            source,
            "  set a{index}(v) {{}}\n  get a{index}() {{ return f({index}); }}"
        );
    }
    source.push_str("  m() { const z = [(1 as unknown as symbol)]; return 1; }\n}\n");
    source.push_str("function main(): void {}\n");
    let found = bounded(&source);
    assert_eq!(
        refused_at(&found),
        ["[(1 as unknown as symbol)]".to_string()]
    );
}

#[test]
fn a_wide_type_naming_rooted_declarations_is_bounded() {
    // A union of many rooted interfaces, and an object type of many
    // members each of one: past the cap of parts, the base's refusal.
    let count = 2_000;
    let mut source = String::from("type S = symbol;\n");
    for index in 0..count {
        let _ = writeln!(source, "interface I{index} {{ s: S }}");
    }
    let union: Vec<String> = (0..count).map(|index| format!("I{index}")).collect();
    let _ = writeln!(
        source,
        "function g(u: {}): number {{ return [(1 as unknown as symbol)].length; }}",
        union.join(" | ")
    );
    let members: Vec<String> = (0..count)
        .map(|index| format!("m{index}: I{index}"))
        .collect();
    let _ = writeln!(
        source,
        "function h(o: {{ {} }}): number {{ return 1; }}",
        members.join("; ")
    );
    source.push_str("function main(): void {}\n");
    let found = bounded(&source);
    assert!(
        refused_at(&found).contains(&"symbol".to_string()),
        "{found:?}"
    );
}

/// A union of `count` interfaces rooted at the alias, as a parameter's
/// type and as an object type's members, beside a body that refuses an
/// array of its own: the refusal places beside the alias (its own taken
/// out) and in the fixed program.
fn wide_rooted_places(count: usize) -> (Vec<String>, Vec<String>) {
    let mut body = String::new();
    for index in 0..count {
        let _ = writeln!(body, "interface I{index} {{ s: S }}");
    }
    let union: Vec<String> = (0..count).map(|index| format!("I{index}")).collect();
    let _ = writeln!(
        body,
        "function g(u: {}): number {{ return [(1 as unknown as symbol)].length; }}",
        union.join(" | ")
    );
    let members: Vec<String> = (0..count)
        .map(|index| format!("m{index}: I{index}"))
        .collect();
    let _ = writeln!(
        body,
        "function h(o: {{ {} }}): number {{ return [(1 as unknown as symbol)].length; }}",
        members.join("; ")
    );
    rooted_places(&body)
}

#[test]
fn a_type_of_rooted_declarations_is_a_rooted_use_up_to_the_cap_of_parts() {
    // At most 256 parts taken in: a rooted use, the bodies walked past it
    // as the fixed program walks them.
    let array = "[(1 as unknown as symbol)]".to_string();
    let (found, fixed) = wide_rooted_places(200);
    assert_eq!(fixed, [array.clone(), array.clone()]);
    assert_eq!(found, fixed);
    // Past the cap: the declarations' refusal, the root, as at the base.
    let (found, fixed) = wide_rooted_places(300);
    assert_eq!(fixed, [array.clone(), array]);
    assert!(found.is_empty(), "{found:?}");
}
