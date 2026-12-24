//! The member and container variance hooks (PRF-020, D-933): rows
//! `array-invariance` (O-20: a mutable array, tuple or prelude container
//! relates its elements invariantly, a readonly one covariantly),
//! `writable-member-invariance` (O-21: a writable property relates
//! invariantly, a readonly one covariantly, a method as the pin's),
//! `readonly-member-view` (O-22: a readonly member does not satisfy a
//! writable one), `index-variance` (O-47: a mutable index signature
//! relates invariantly) and `optional-member-width` (O-33: a source
//! declares each optional member of the target, or is a fresh literal),
//! as hooks of PRF-004's strict check: in `submilli` mode, where the pin
//! holds a relation it reports (an assignment, an argument, a return), the
//! strict relation turns it false and reports the pin's TS code naming the
//! row; `pin` mode is unchanged. A literal is held only where it is
//! written, so it relates as the pin's, unless the site's value passes
//! through an assignment's value (I-766).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{ExprId, FileId, PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::Diagnostic;

const ARRAY_INVARIANCE: &str = "array-invariance";
const WRITABLE_MEMBER_INVARIANCE: &str = "writable-member-invariance";
const READONLY_MEMBER_VIEW: &str = "readonly-member-view";
const INDEX_VARIANCE: &str = "index-variance";
const OPTIONAL_MEMBER_WIDTH: &str = "optional-member-width";

/// The product's structured diagnostics of `source` and the pin's of the
/// same program (`submilli_tsc::oracle`).
fn both(source: &str) -> (Vec<Diagnostic>, Vec<Diagnostic>) {
    (ours(source), checked(source, true))
}

/// The product's structured diagnostics of `source` alone.
fn ours(source: &str) -> Vec<Diagnostic> {
    checked(source, false)
}

/// The structured diagnostics of `source`, the pin's where `pin`, else
/// the product's.
fn checked(source: &str, pin: bool) -> Vec<Diagnostic> {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    if pin {
        return submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    }
    submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error")
}

/// The time the product's check of `source` takes, its diagnostics
/// asserted by `expect`.
fn timed(source: &str, expect: impl FnOnce(&[Diagnostic])) -> Duration {
    let started = Instant::now();
    let diagnostics = ours(source);
    let elapsed = started.elapsed();
    expect(&diagnostics);
    elapsed
}

/// A diagnostic as the tests read it: its code, the text it spans, its
/// row.
type Seen = (String, String, Option<&'static str>);

fn seen(source: &str, diagnostics: &[Diagnostic]) -> Vec<Seen> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                diagnostic.code.to_string(),
                source[start..end].to_string(),
                diagnostic.rule,
            )
        })
        .collect()
}

fn error(code: &str, at: &str, row: &'static str) -> Seen {
    (code.to_string(), at.to_string(), Some(row))
}

/// The diagnostic's message and its chain, one text.
fn text(diagnostic: &Diagnostic) -> String {
    format!("{diagnostic:?}")
}

/// Asserts that `source` has exactly the errors `expected` in `submilli`
/// mode and no diagnostic in `pin` mode; gives the errors.
fn rejected_with(source: &str, expected: &[Seen]) -> Vec<Diagnostic> {
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    assert_eq!(seen(source, &ours), expected, "{source}");
    ours
}

/// Asserts that `source` has exactly the error `code` at `at` naming `row`
/// in `submilli` mode, and no diagnostic in `pin` mode; gives the error.
fn rejected(source: &str, code: &str, at: &str, row: &'static str) -> Diagnostic {
    rejected_with(source, &[error(code, at, row)])
        .into_iter()
        .next()
        .unwrap()
}

/// Asserts that `source` has no diagnostic in either mode.
fn accepted(source: &str) {
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    assert_eq!(seen(source, &ours), [], "{source}");
}

const ANIMALS: &str = "class Animal {\n  name = \"a\";\n}\nclass Dog extends Animal {\n  bark(): string {\n    return \"w\";\n  }\n}\n";

fn animals(rest: &str) -> String {
    format!("{ANIMALS}{rest}")
}

// ---------------------------------------------------------------------
// array-invariance (O-20)
// ---------------------------------------------------------------------

#[test]
fn a_mutable_array_at_a_wider_mutable_array_is_rejected() {
    let error = rejected(
        "const nums: number[] = [1, 2];\nconst wide: (number | string)[] = nums;\nwide.push(\"s\");\n",
        "TS2322",
        "wide",
        ARRAY_INVARIANCE,
    );
    assert!(
        text(&error).contains("Type 'string | number' is not assignable to type 'number'"),
        "{error:#?}"
    );
    rejected(
        "function f(xs: unknown[]): number {\n  return xs.length;\n}\nconst nums: number[] = [1];\nf(nums);\n",
        "TS2345",
        "nums",
        ARRAY_INVARIANCE,
    );
    rejected(
        "function f(): (number | string)[] {\n  const nums: number[] = [1];\n  return nums;\n}\nf();\n",
        "TS2322",
        "return",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn an_array_at_its_own_type_a_readonly_view_or_a_literal_is_accepted() {
    accepted("const nums: number[] = [1, 2];\nconst same: number[] = nums;\n");
    accepted("const nums: number[] = [1, 2];\nconst view: readonly (number | string)[] = nums;\n");
    accepted("const wide: (number | string)[] = [1, 2];\nconst none: unknown[] = [];\n");
    accepted(
        "function f(xs: unknown[]): number {\n  return xs.length;\n}\nf([1, \"a\"]);\nf([]);\n",
    );
}

#[test]
fn a_mutable_tuple_at_a_wider_mutable_tuple_is_rejected() {
    rejected(
        "const t: [number, string] = [1, \"a\"];\nconst u: [number | string, string] = t;\n",
        "TS2322",
        "u",
        ARRAY_INVARIANCE,
    );
    rejected(
        "const t: [number, number] = [1, 2];\nconst a: (number | string)[] = t;\n",
        "TS2322",
        "a",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn a_tuple_at_a_readonly_view_or_its_own_element_type_is_accepted() {
    accepted(
        "const t: [number, string] = [1, \"a\"];\nconst u: readonly [number | string, string] = t;\n",
    );
    accepted("const t: [number, number] = [1, 2];\nconst a: readonly (number | string)[] = t;\n");
    accepted("const t: [number, number] = [1, 2];\nconst a: number[] = t;\n");
    accepted("const u: [number | string, string] = [1, \"a\"];\n");
}

#[test]
fn an_array_nested_in_a_readonly_one_is_still_mutable() {
    rejected(
        "const nn: number[][] = [[1]];\nconst view: readonly (number | string)[][] = nn;\n",
        "TS2322",
        "view",
        ARRAY_INVARIANCE,
    );
    accepted("const nn: number[][] = [[1]];\nconst view: readonly number[][] = nn;\n");
}

#[test]
fn a_prelude_container_at_a_wider_one_is_rejected() {
    rejected(
        &animals("const m = new Map<string, Dog>();\nconst ma: Map<string, Animal> = m;\n"),
        "TS2322",
        "ma",
        ARRAY_INVARIANCE,
    );
    rejected(
        &animals("const s = new Set<Dog>();\nconst sa: Set<Animal> = s;\n"),
        "TS2322",
        "sa",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn a_prelude_container_at_its_readonly_view_is_accepted() {
    accepted(&animals(
        "const m = new Map<string, Dog>();\nconst ma: ReadonlyMap<string, Animal> = m;\nconst same: Map<string, Dog> = m;\n",
    ));
    accepted(&animals(
        "const s = new Set<Dog>();\nconst sa: ReadonlySet<Animal> = s;\n",
    ));
}

#[test]
fn a_rest_s_packed_arguments_are_held_by_the_call_alone() {
    // The call packs its arguments into an array of its own (a spread
    // copies), so the rest's array relates as a literal; each argument is
    // its value, held by the caller too.
    accepted(
        "function g(...xs: unknown[]): number {\n  return xs.length;\n}\nconst nums: number[] = [1];\ng(1, \"a\");\ng(...nums);\n",
    );
    rejected(
        "function g(...xs: unknown[][]): number {\n  return xs.length;\n}\nconst nums: number[] = [1];\ng(nums);\n",
        "TS2345",
        "nums",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn an_empty_array_an_assignment_also_holds_is_related_by_its_elements() {
    // I-766: `a` and `b` hold the one array.
    rejected(
        "let a: unknown[] = [1];\nconst b: number[] = (a = []);\na.push(\"s\");\n",
        "TS2322",
        "b",
        ARRAY_INVARIANCE,
    );
    rejected(
        "let a: unknown[] = [1];\nconst b: number[] = (a = [1]);\n",
        "TS2322",
        "b",
        ARRAY_INVARIANCE,
    );
    rejected(
        "let a: unknown[] = [1];\nconst b: number[] = (a &&= []);\n",
        "TS2322",
        "b",
        ARRAY_INVARIANCE,
    );
    rejected(
        "let a: unknown[] = [1];\nfunction f(xs: number[]): number {\n  return xs.length;\n}\nf((a = []));\n",
        "TS2345",
        "a = []",
        ARRAY_INVARIANCE,
    );
    rejected(
        "let o1: { p: unknown } = { p: 1 };\nconst o2: { p: number } = (o1 = { p: 1 });\n",
        "TS2322",
        "o2",
        WRITABLE_MEMBER_INVARIANCE,
    );
}

#[test]
fn an_assignment_s_value_at_its_own_type_is_accepted() {
    accepted("let a: number[] = [1];\nconst b: number[] = (a = []);\n");
    accepted("let a: number[] = [1];\nconst b: readonly unknown[] = (a = []);\n");
    accepted("let a: unknown[] = [1];\nconst b: unknown[] = (a = [1]);\n");
}

#[test]
fn a_joined_array_is_related_where_the_join_absorbs_it() {
    // I-767: the conditional's union absorbs `boolean[]` into
    // `unknown[]`, whose `push` writes `b`.
    rejected(
        "function main(c: boolean): boolean {\n  const b: boolean[] = [true];\n  const xs: unknown[] = [];\n  const y = c ? xs : b;\n  y.push(99);\n  return b[b.length - 1];\n}\nmain(false);\n",
        "TS2322",
        "b",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn a_type_argument_at_a_mutable_array_constraint_is_rejected() {
    // Code calls and writes through the constraint (`x.push("s")`), so a
    // type argument at it is a site (D-918, D-933).
    rejected(
        "function f<T extends unknown[]>(x: T): number {\n  return x.length;\n}\nconst nums: number[] = [1];\nf<number[]>(nums);\n",
        "TS2344",
        "number[]",
        ARRAY_INVARIANCE,
    );
    accepted(
        "function f<T extends readonly unknown[]>(x: T): number {\n  return x.length;\n}\nconst nums: number[] = [1];\nf<number[]>(nums);\nf(nums);\n",
    );
}

#[test]
fn a_local_class_of_a_container_s_name_is_no_container() {
    // A module's own `Set` is no prelude container: its members decide.
    accepted(&animals(
        "class Set<T> {\n  constructor(readonly first: T) {}\n}\nconst s = new Set<Dog>(new Dog());\nconst sa: Set<Animal> = s;\nexport {};\n",
    ));
}

#[test]
fn a_cast_relates_as_the_pin_s() {
    // A cast's comparability, and its proof, run none of the hooks.
    accepted(
        "const nums: number[] = [1];\nconst wide = nums as (number | string)[];\nconst back = wide as number[];\n",
    );
}

#[test]
fn a_literal_inside_an_aliased_value_is_related_by_its_own_type() {
    // The array literal holds `o1`'s value, which `o1` holds at
    // `{ p: unknown }`: the literal is held at another place too, so the
    // assignment's own site holds no literal's exemption.
    rejected(
        "let o1: { p: unknown } = { p: 1 };\nconst arr: { p: number }[] = [(o1 = { p: 1 })];\n",
        "TS2322",
        "o1 = { p: 1 }",
        WRITABLE_MEMBER_INVARIANCE,
    );
    for value in [
        "c ? (o1 = { p: 1 }) : { p: 2 }",
        "[...[(o1 = { p: 1 })]][0]",
        "{ q: (o1 = { p: 1 }) }.q",
    ] {
        rejected(
            &format!(
                "function g(c: boolean): number {{\n  let o1: {{ p: unknown }} = {{ p: 0 }};\n  const b: {{ p: number }} = {value};\n  return b.p;\n}}\ng(true);\n"
            ),
            "TS2322",
            "o1",
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
    // A value an assignment's value discards, or holds at its target and
    // the site alone, is no flowing one.
    accepted(
        "let o1: { p: unknown } = { p: 0 };\no1 = { p: 1 };\n(o1 = { p: 2 }), 0;\nconst q: { p: unknown } = (o1 = { p: 3 });\n",
    );
    rejected_with(
        "let a: any = 0;\nconst b: number[] = (a = []);\n",
        &[
            error("TS2322", "b", ARRAY_INVARIANCE),
            error("STC0065", "any", "any-ban"),
        ],
    );
    for value in [
        "((a = []))",
        "(a = []) as never[]",
        "c ? (a = []) : []",
        "(a = []) || []",
        "(a.length, (a = []))",
    ] {
        rejected(
            &format!(
                "function g(c: boolean): number {{\n  let a: unknown[] = [1];\n  const b: number[] = {value};\n  return a.length + b.length;\n}}\ng(true);\n"
            ),
            "TS2322",
            "b",
            ARRAY_INVARIANCE,
        );
    }
}

#[test]
fn an_assigned_value_of_primitives_or_a_destructuring_is_held_at_the_site() {
    accepted(
        "function f(xs: number[], i: number): number {\n  const v = (xs[i] = 2);\n  return v;\n}\nf([1], 0);\n",
    );
    accepted(
        "let a = 0;\nlet b = 0;\nconst r: number[] = ([a, b] = [1, 2]);\nconst s = a + b + r.length;\n",
    );
    // An assigned type the pin relates only from the site's: either
    // place's writes hold at the other.
    accepted("let a: number[] | string = \"\";\nconst b: number[] = (a = []);\n");
}

// ---------------------------------------------------------------------
// writable-member-invariance (O-21) and readonly-member-view (O-22)
// ---------------------------------------------------------------------

#[test]
fn a_writable_property_at_a_wider_writable_property_is_rejected() {
    let error = rejected(
        "const s: { a: 1 } = { a: 1 };\nconst t: { a: number } = s;\n",
        "TS2322",
        "t",
        WRITABLE_MEMBER_INVARIANCE,
    );
    assert!(
        text(&error).contains("Types of property 'a' are incompatible"),
        "{error:#?}"
    );
    rejected(
        &animals(
            "interface Kennel {\n  pet: Animal;\n}\nconst dogs: { pet: Dog } = { pet: new Dog() };\nconst k: Kennel = dogs;\n",
        ),
        "TS2322",
        "k",
        WRITABLE_MEMBER_INVARIANCE,
    );
}

#[test]
fn a_property_at_its_own_type_a_readonly_view_or_a_fresh_literal_is_accepted() {
    accepted("const s: { a: 1 } = { a: 1 };\nconst t: { readonly a: number } = s;\n");
    accepted("const t: { a: number } = { a: 1 };\nconst u: { a: number } = t;\n");
    accepted(&animals("const k: { pet: Animal } = { pet: new Dog() };\n"));
}

#[test]
fn a_fresh_literal_below_a_unions_member_is_accepted() {
    // I-855: the literal's own members are what the union's member is
    // compared with, at any depth.
    const PLACES: &str = "type U = string | { a: { b: string | number } };
function m(x: U): void {}
type Opt = { retry?: { max?: number; on?: (string | number)[] }; tags?: Record<string, string | number> };
function c(x: number | Opt): void {}
function xs(x: string | { xs: { v: string | number }[] }): void {}
";
    const INNER: &str = "const inner = { b: \"x\" };\nconst outer = { a: { b: \"x\" } };\nfunction mk(): { b: string } { return inner; }\n";
    for literal in [
        "m({ a: { b: \"x\" } });",
        "c({ retry: { max: 1, on: [\"a\"] }, tags: { k: \"v\" } });",
        "c({ retry: {} });",
        "xs({ xs: [{ v: 1 }] });",
        "const q: { r: U } = { r: { a: { b: 1 } } };",
        "const k: Opt | null = { retry: { on: [1] } };",
    ] {
        accepted(&format!("{PLACES}{literal}\n"));
    }
    // A value that something else holds is not.
    for (kept, code, at) in [
        ("m({ a: inner });", "TS2322", "a"),
        ("m(outer);", "TS2345", "outer"),
        ("m({ a: outer.a });", "TS2322", "a"),
        ("m({ a: mk() });", "TS2322", "a"),
        ("m({ ...outer });", "TS2345", "{ ...outer }"),
    ] {
        rejected(
            &format!("{PLACES}{INNER}{kept}\n"),
            code,
            at,
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
}

#[test]
fn the_literals_a_function_returns_are_held_by_no_other() {
    // One literal, or one on each way out: the function's caller alone
    // holds what it returns.
    const RUN: &str = "function run(h: () => { v: string | null }): void { h(); }
function all(h: () => (string | null)[]): void { h(); }
function parts(h: () => { a?: number; b?: number }): void { h(); }
const kept = { v: \"a\" };
const ks = [\"a\"];
";
    let call = |call: &str| format!("{RUN}function f(b: boolean): void {{ {call} }}\n");
    for held in [
        "run(() => { return { v: \"a\" }; });",
        "run(() => { if (b) { return { v: \"a\" }; } return { v: null }; });",
        "run(() => b ? { v: \"a\" } : { v: null });",
        "all(() => b ? [\"a\"] : [null]);",
        "parts(() => b ? { a: 1 } : { b: 2 });",
        "parts(() => { if (b) { return { a: 1 }; } return {}; });",
    ] {
        accepted(&call(held));
    }
    // One way out returns what something else holds.
    for (shared, code, at) in [
        (
            "run(() => { if (b) { return kept; } return { v: null }; });",
            "TS2345",
            "() => { if (b) { return kept; } return { v: null }; }",
        ),
        (
            "run(() => b ? kept : { v: null });",
            "TS2322",
            "b ? kept : { v: null }",
        ),
        (
            "run(() => b ? { v: null } : kept);",
            "TS2322",
            "b ? { v: null } : kept",
        ),
    ] {
        rejected(&call(shared), code, at, WRITABLE_MEMBER_INVARIANCE);
    }
    rejected(
        &call("all(() => b ? ks : [null]);"),
        "TS2322",
        "b ? ks : [null]",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn a_method_relates_as_the_pin_s() {
    // A method is no writable place: its calls dispatch.
    accepted(&animals(
        "interface Shelter {\n  adopt(): Animal;\n}\nclass Pound implements Shelter {\n  adopt(): Dog {\n    return new Dog();\n  }\n}\nconst s: Shelter = new Pound();\n",
    ));
    rejected(
        &animals(
            "interface Shelter {\n  adopt: () => Animal;\n}\nconst p: { adopt: () => Dog } = { adopt: () => new Dog() };\nconst s: Shelter = p;\n",
        ),
        "TS2322",
        "s",
        WRITABLE_MEMBER_INVARIANCE,
    );
}

#[test]
fn a_required_property_at_an_optional_writable_one_is_rejected() {
    // D-310: a `delete` is a write of the property it removes.
    rejected(
        "function rm(o: { p?: number }): boolean {\n  return delete o.p;\n}\nconst x: { p: number } = { p: 1 };\nrm(x);\n",
        "TS2345",
        "x",
        WRITABLE_MEMBER_INVARIANCE,
    );
    accepted(
        "function rm(o: { p?: number }): boolean {\n  return delete o.p;\n}\nconst x: { p?: number } = { p: 1 };\nrm(x);\nrm({ p: 1 });\n",
    );
}

#[test]
fn a_readonly_member_at_a_writable_one_is_rejected() {
    let error = rejected(
        "const r: { readonly a: number } = { a: 1 };\nconst w: { a: number } = r;\n",
        "TS2322",
        "w",
        READONLY_MEMBER_VIEW,
    );
    assert!(
        text(&error).contains("Cannot assign to 'a' because it is a read-only property"),
        "{error:#?}"
    );
    rejected(
        "class G {\n  get x(): number {\n    return 1;\n  }\n}\nconst w: { x: number } = new G();\n",
        "TS2322",
        "w",
        READONLY_MEMBER_VIEW,
    );
}

#[test]
fn a_readonly_member_at_a_readonly_one_or_an_accessor_pair_is_accepted() {
    accepted("const r: { readonly a: number } = { a: 1 };\nconst w: { readonly a: number } = r;\n");
    accepted(
        "class G {\n  #x = 1;\n  get x(): number {\n    return this.#x;\n  }\n  set x(v: number) {\n    this.#x = v;\n  }\n}\nconst w: { x: number } = new G();\n",
    );
}

#[test]
fn a_generic_type_the_program_declares_is_invariant_in_a_writable_member() {
    rejected(
        &animals(
            "interface Box<T> {\n  value: T;\n}\nconst d: Box<Dog> = { value: new Dog() };\nconst a: Box<Animal> = d;\n",
        ),
        "TS2322",
        "a",
        WRITABLE_MEMBER_INVARIANCE,
    );
    accepted(&animals(
        "interface Box<T> {\n  readonly value: T;\n}\nconst d: Box<Dog> = { value: new Dog() };\nconst a: Box<Animal> = d;\n",
    ));
}

// ---------------------------------------------------------------------
// index-variance (O-47)
// ---------------------------------------------------------------------

#[test]
fn a_mutable_index_signature_at_a_wider_one_is_rejected() {
    rejected(
        "const rec: Record<string, number> = {};\nconst wide: Record<string, number | string> = rec;\n",
        "TS2322",
        "wide",
        INDEX_VARIANCE,
    );
    rejected(
        "const o: { a: number } = { a: 1 };\nconst wide: { [k: string]: number | string } = o;\n",
        "TS2322",
        "wide",
        INDEX_VARIANCE,
    );
}

#[test]
fn an_index_signature_at_its_own_type_a_readonly_one_or_a_literal_is_accepted() {
    accepted(
        "const rec: Record<string, number> = {};\nconst view: Readonly<Record<string, number | string>> = rec;\nconst same: Record<string, number> = rec;\n",
    );
    accepted("const wide: { [k: string]: number | string } = { a: 1 };\n");
    accepted(
        "const o: { a: number } = { a: 1 };\nconst view: { readonly [k: string]: number | string } = o;\n",
    );
}

#[test]
fn a_readonly_member_at_a_mutable_index_signature_is_rejected() {
    let error = rejected(
        "const r: { readonly [k: string]: number } = {};\nconst w: { [k: string]: number } = r;\n",
        "TS2322",
        "w",
        READONLY_MEMBER_VIEW,
    );
    assert!(text(&error).contains("only permits reading"), "{error:#?}");
    rejected(
        "const r: { readonly a: number } = { a: 1 };\nconst w: { [k: string]: number } = r;\n",
        "TS2322",
        "w",
        READONLY_MEMBER_VIEW,
    );
    accepted(
        "const r: { readonly a: number } = { a: 1 };\nconst w: { readonly [k: string]: number } = r;\n",
    );
}

#[test]
fn a_generic_mapped_type_at_a_mutable_index_signature_is_related_back() {
    rejected(
        "function f<T>(x: { [K in keyof T]: number }): void {\n  const r: { [k: string]: number } = x;\n}\n",
        "TS2322",
        "r",
        READONLY_MEMBER_VIEW,
    );
    rejected(
        "function f<T>(x: { readonly [K in keyof T]: number }): void {\n  const r: { [k: string]: number } = x;\n}\n",
        "TS2322",
        "r",
        READONLY_MEMBER_VIEW,
    );
    accepted(
        "function f<T>(x: { -readonly [K in keyof T]: number }): void {\n  const r: { [k: string]: number } = x;\n}\n",
    );
    accepted(
        "function f<T>(x: { [K in keyof T]: number }): void {\n  const r: { readonly [k: string]: number } = x;\n}\n",
    );
    rejected(
        "function f<T>(x: { -readonly [K in keyof T]: 1 }): void {\n  const r: { [k: string]: number } = x;\n}\n",
        "TS2322",
        "r",
        INDEX_VARIANCE,
    );
}

#[test]
fn an_import_s_attributes_are_no_site() {
    let source =
        "import { get } from \"submilli:http\" with { type: \"json\" };\nconsole.log(get);\n";
    let rows = [
        ARRAY_INVARIANCE,
        WRITABLE_MEMBER_INVARIANCE,
        READONLY_MEMBER_VIEW,
        INDEX_VARIANCE,
        OPTIONAL_MEMBER_WIDTH,
    ];
    let diagnostics = ours(source);
    assert!(
        diagnostics
            .iter()
            .all(|d| d.rule.is_none_or(|rule| !rows.contains(&rule))),
        "{diagnostics:#?}"
    );
}

// ---------------------------------------------------------------------
// optional-member-width (O-33)
// ---------------------------------------------------------------------

#[test]
fn a_source_that_leaves_out_an_optional_member_is_rejected() {
    let error = rejected(
        "const short: { b: number } = { b: 1 };\nconst opt: { b: number; a?: string } = short;\n",
        "TS2322",
        "opt",
        OPTIONAL_MEMBER_WIDTH,
    );
    assert!(
        text(&error).contains("Property 'a' is missing in type '{ b: number; }'"),
        "{error:#?}"
    );
}

#[test]
fn a_source_that_declares_the_optional_member_or_a_fresh_literal_is_accepted() {
    accepted(
        "const long: { b: number; a?: string } = { b: 1 };\nconst opt: { b: number; a?: string } = long;\n",
    );
    accepted("const opt: { b: number; a?: string } = { b: 1 };\n");
    // A tuple's element `1` written through the view would be held past
    // the tuple's length (the pin's subtype relation exempts tuples; its
    // assignability requires no optional member).
    rejected(
        "const t: [number] = [1];\nconst opt: { 0: number; 1?: number } = t;\n",
        "TS2322",
        "opt",
        OPTIONAL_MEMBER_WIDTH,
    );
    accepted("const opt: { 0: number; 1?: number } = [1];\nconst n = opt[0];\n");
}

// ---------------------------------------------------------------------
// I-788: no members resolved where the pin's relation resolves none
// ---------------------------------------------------------------------

#[test]
fn a_class_whose_members_no_resolution_reached_has_the_pin_s_errors() {
    let source = "function mk(x: unknown) {\n  return class {\n    k = 1;\n  };\n}\nconst c = null as unknown as C;\nconst o: object = c;\nconst x = new C().k;\nclass C extends mk(x) {}\n";
    let (ours, pin) = both(source);
    let codes = |diagnostics: &[Diagnostic]| {
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code.to_string())
            .filter(|code| code.starts_with("TS"))
            .collect::<Vec<_>>()
    };
    assert_eq!(codes(&ours), codes(&pin), "{ours:#?}");
    assert!(
        !codes(&ours).iter().any(|code| code == "TS2310"),
        "{ours:#?}"
    );
}

#[test]
fn a_class_whose_bases_no_resolution_reached_has_the_pin_s_errors() {
    // The relation back of `C | { k: number }` to `C` (an element's, a
    // property's) would resolve `C`'s base types out of the pin's order
    // (a weak type's check, the normalization) and report a circularity
    // the pin does not (TS2310): it is decided at the file's end.
    for site in [
        "const c = null as unknown as C[];\nconst o: (C | { k: number })[] = c;\n",
        "const c = null as unknown as { p: C };\nconst o: { p: C | { k: number } } = c;\n",
    ] {
        let source = format!(
            "function mk(x: unknown) {{\n  return class {{\n    k = 1;\n  }};\n}}\n{site}const x = new C().k;\nclass C extends mk(x) {{}}\n"
        );
        let (ours, pin) = both(&source);
        let codes = |diagnostics: &[Diagnostic], rows: bool| {
            diagnostics
                .iter()
                .filter(|diagnostic| rows || diagnostic.rule.is_none())
                .map(|diagnostic| diagnostic.code.to_string())
                .filter(|code| code.starts_with("TS"))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            codes(&ours, false),
            codes(&pin, true),
            "{source}\n{ours:#?}"
        );
        assert!(
            ours.iter().any(|diagnostic| diagnostic.rule.is_some()),
            "{source}\n{ours:#?}"
        );
    }
}

#[test]
fn a_satisfies_holds_its_value_at_no_place() {
    // Its value is of the operand's own type (O-67): no member or
    // container hook runs there.
    accepted(
        "const nums: number[] = [1];\nconst routes = { home: nums } satisfies Record<string, unknown[]>;\nconst s: { a: 1 } = { a: 1 };\nconst y = s satisfies { a: number };\nconst z = nums satisfies unknown[];\nconst n = routes.home.length + y.a + z.length;\n",
    );
    // A place the satisfied value is held at is a site of its own.
    rejected(
        "const nums: number[] = [1];\nconst wide: unknown[] = nums satisfies unknown[];\n",
        "TS2322",
        "wide",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn a_literal_type_a_variable_holds_declares_every_optional_member_it_leaves_out() {
    // An evolving array's element and an auto-typed variable are of a
    // literal's type, but hold a value written elsewhere: two views of
    // it could write `e` at two types.
    rejected_with(
        "const xs = [];\nxs.push({ a: 1 });\nconst v: { a: number; e?: string } = xs[0];\nconst w: { a: number; e?: number } = xs[0];\n",
        &[
            error("TS2322", "v", OPTIONAL_MEMBER_WIDTH),
            error("TS2322", "w", OPTIONAL_MEMBER_WIDTH),
        ],
    );
    rejected(
        "let x;\nx = { a: 1 };\nconst v: { a: number; e?: string } = x;\n",
        "TS2322",
        "v",
        OPTIONAL_MEMBER_WIDTH,
    );
    // So is an array or an object an automatic variable holds, at a wider
    // container or writable member.
    rejected_with(
        "let x;\nx = [1];\nconst v: unknown[] = x;\nlet o;\no = { a: 1 };\nconst p: { a: number | string } = o;\nconst q: { a: number | string }[] = [o];\nconst xs = [];\nxs.push(1);\nconst w: unknown[] = xs;\n",
        &[
            error("TS2322", "v", ARRAY_INVARIANCE),
            error("TS2322", "p", WRITABLE_MEMBER_INVARIANCE),
            error("TS2322", "o", WRITABLE_MEMBER_INVARIANCE),
            error("TS2322", "w", ARRAY_INVARIANCE),
        ],
    );
    // A property's shorthand reads it too.
    rejected(
        "let o;\no = { a: 1 };\nconst p: { o: { a: number | string } } = { o };\n",
        "TS2322",
        "o",
        WRITABLE_MEMBER_INVARIANCE,
    );
    // A variable read in its own initializer's default: the read resolves
    // no type the pin did not (a circularity the pin reports once).
    let source = "function id<T>(x: T): T {\n  return x;\n}\nconst [s, t = id(s)] = id([\"x\"]);\nconst { k, l = id(k) } = id({ k: 5 } as { k: number; l?: number });\n";
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &ours), seen(source, &pin), "{source}");
    // The literals written at the site are held there alone.
    accepted(
        "function f(c: boolean): number {\n  const v: { a: number; e?: string } = c ? { a: 1 } : { a: 2 };\n  return v.a;\n}\nconst v: { a: number; e?: string } = f(true) > 0 ? { a: 1 } : { a: 2 };\nconst w: { a: number; e?: string }[] = [{ a: 1 }, { a: 2 }];\nconst n = v.a + w.length;\n",
    );
}

#[test]
fn an_empty_array_held_elsewhere_declares_every_optional_member() {
    rejected(
        "const o = { e: [] };\nconst v: never[] & { tag?: number } = o.e;\n",
        "TS2322",
        "v",
        OPTIONAL_MEMBER_WIDTH,
    );
    accepted("const v: never[] & { tag?: number } = [];\nconst n = v.length;\n");
}

#[test]
fn a_tuple_declares_every_optional_member_of_an_object_type() {
    rejected(
        "function first(x: [number, number] & { e?: number }): number {\n  return x[0];\n}\nconst p: [number, number] = [6, 7];\nfirst(p);\n",
        "TS2345",
        "p",
        OPTIONAL_MEMBER_WIDTH,
    );
    // A tuple literal written there; a tuple at a tuple of an optional
    // element (the pin's arity check).
    accepted(
        "function first(x: [number, number] & { e?: number }): number {\n  return x[0];\n}\nfirst([6, 7]);\nconst p: [number, number] = [6, 7];\nconst q: readonly [number, number, number?] = p;\n",
    );
}

#[test]
fn an_accessor_pair_s_write_is_related_back_by_its_setter() {
    // A write through the base's property reaches the setter: one that
    // takes the base's type holds it, whatever its getter gives.
    accepted(
        "abstract class A {\n  abstract v: string | number;\n}\nclass B extends A {\n  get v(): string {\n    return \"g\";\n  }\n  set v(x: string | number) {}\n}\nconst o: { v: string | number } = new B();\n",
    );
    rejected(
        "abstract class A {\n  abstract v: string | number;\n}\nclass B extends A {\n  get v(): string | number {\n    return \"g\";\n  }\n  set v(x: string) {}\n}\n",
        "TS2415",
        "B",
        WRITABLE_MEMBER_INVARIANCE,
    );
    // A getter alone over a base's pair is a read-only view of it.
    rejected(
        "class A {\n  get g(): number {\n    return 1;\n  }\n  set g(v: number) {}\n}\nclass R extends A {\n  get g(): number {\n    return 2;\n  }\n}\n",
        "TS2415",
        "R",
        READONLY_MEMBER_VIEW,
    );
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn many_writable_members_are_checked_in_linear_time() {
    // Many object types of many writable members, each held at a wider
    // type: each relation relates each member back once.
    let time = |count: usize| {
        let mut source = String::new();
        for i in 0..count {
            let _ = writeln!(
                source,
                "const s{i}: {{ a: {i}; b: string[]; c: {{ d: number }} }} = {{ a: {i}, b: [], c: {{ d: 1 }} }};"
            );
            let _ = writeln!(
                source,
                "const t{i}: {{ a: number; b: string[]; c: {{ d: number }} }} = s{i};"
            );
        }
        timed(&source, |ours| {
            assert_eq!(ours.len(), count, "{:#?}", ours.first());
        })
    };
    let small = time(250);
    let large = time(2_000);
    assert!(
        large < small * 16 + Duration::from_millis(100),
        "{small:?} {large:?}"
    );
}

#[test]
fn deeply_nested_containers_are_checked_in_linear_time() {
    // A mutable array nested `depth` deep, held at the same type and
    // at a wider one: each level relates its elements back
    // once.
    let time = |depth: usize| {
        let mut narrow = String::from("number");
        let mut wide = String::from("unknown");
        for _ in 0..depth {
            narrow = format!("Array<{narrow}>");
            wide = format!("Array<{wide}>");
        }
        let source = format!(
            "function f(v: {narrow}): void {{\n  const same: {narrow} = v;\n  const wide: {wide} = v;\n}}\nf([]);\n"
        );
        timed(&source, |ours| {
            assert_eq!(
                seen(&source, ours),
                [error("TS2322", "wide", ARRAY_INVARIANCE)],
                "{:#?}",
                ours.first()
            );
        })
    };
    let small = time(10);
    let large = time(80);
    assert!(
        large < small * 16 + Duration::from_millis(100),
        "{small:?} {large:?}"
    );
}

// ---------------------------------------------------------------------
// Values held at the site alone that the pin no longer marks fresh
// (D-933)
// ---------------------------------------------------------------------

#[test]
fn a_fresh_literal_at_a_union_is_held_at_the_site_alone() {
    // The pin relates the literal's regular type to the union's members.
    accepted(
        "const x: number | { t?: number } = {};\nconst y: { a: number } | { t?: number } = { t: 1 };\nfunction f(x: string | { a?: number; b: number }): void {}\nf({ a: 1, b: 2 });\nfunction g(): number | { t?: number } {\n  return {};\n}\n",
    );
    // Its parts are related by their own types.
    rejected(
        "const inner: { p: number } = { p: 1 };\nconst x: number | { q: { p: unknown } } = { q: inner };\n",
        "TS2322",
        "q",
        WRITABLE_MEMBER_INVARIANCE,
    );
    // A value of the literal's type held elsewhere is no literal.
    rejected(
        "const o = { t: 1 };\nconst x: number | { t: unknown } = o;\n",
        "TS2322",
        "x",
        WRITABLE_MEMBER_INVARIANCE,
    );
}

#[test]
fn a_function_whose_returns_are_literals_returns_a_value_held_by_the_call() {
    accepted(
        "const make: () => { a?: number } = () => ({ a: 1 });\nconst list: () => unknown[] = () => [1];\nconst body: () => { a?: number } = () => {\n  if (make()) {\n    return { a: 2 };\n  }\n  return { a: 3 };\n};\nfunction run(f: () => { a?: number }): number {\n  return f().a ?? 0;\n}\nrun(() => ({ a: 1 }));\n",
    );
    // A return of a value held elsewhere is related by its type.
    rejected(
        "const o = { a: 1 };\nconst make: () => { a: unknown } = () => o;\n",
        "TS2322",
        "o",
        WRITABLE_MEMBER_INVARIANCE,
    );
    rejected(
        "const xs: number[] = [1];\nconst make: () => unknown[] = () => {\n  if (xs.length > 0) {\n    return [1];\n  }\n  return xs;\n};\n",
        "TS2322",
        "make",
        ARRAY_INVARIANCE,
    );
    // A written return type is a view of the literals, which may leave out
    // members they hold: the return is related by that type.
    rejected(
        "function fr(): {} {\n  return { b: 5 };\n}\nconst fn: () => { b?: string } = fr;\n",
        "TS2322",
        "fn",
        OPTIONAL_MEMBER_WIDTH,
    );
    rejected(
        "function fs(): { a: number } {\n  return { a: 1, ...{ b: 5 } };\n}\nconst fn: () => { a: number; b?: string } = fs;\n",
        "TS2322",
        "fn",
        OPTIONAL_MEMBER_WIDTH,
    );
    rejected(
        "const arrow: () => { b?: string } = (): {} => ({ b: 5 });\n",
        "TS2322",
        "({ b: 5 })",
        OPTIONAL_MEMBER_WIDTH,
    );
    // A written type of an array literal that is no mutable array's hides
    // the array's members.
    rejected(
        "const view: () => { length: number; push?: string } = (): { length: number } => [1];\n",
        "TS2322",
        "[1]",
        OPTIONAL_MEMBER_WIDTH,
    );
    rejected(
        "const view: () => { length: number; push?: string } = (): readonly number[] => [1];\n",
        "TS2322",
        "[1]",
        OPTIONAL_MEMBER_WIDTH,
    );
    // The same function of no written return type returns its literals'
    // own type; a written mutable array type is an array literal's members.
    accepted(
        "function fr() {\n  return { b: \"s\" };\n}\nconst fn: () => { b?: string } = fr;\nconst list: () => unknown[] = (): number[] => [1];\nconst view: () => { length: number; foo?: string } = (): number[] => [1];\n",
    );
}

#[test]
fn a_function_expression_written_at_the_site_declares_every_optional_member() {
    // A function written there has no member but its type's, and no other
    // place holds it: as an argument, a declaration's initializer, or a
    // generic call's.
    accepted(
        "type Tagged = ((x: number) => number) & { tag?: 1 };\nfunction plain(k: Tagged): number {\n  return k(1);\n}\nfunction tagged<F extends (x: number) => number>(g: F & { tag?: 1 }): number {\n  return g(1);\n}\nplain((x: number): number => x);\nplain(function (x: number): number {\n  return x;\n});\ntagged((x: number): number => x);\nconst t: Tagged = (x: number): number => x;\n",
    );
    // A function a variable holds is held there too.
    rejected(
        "type Tagged = ((x: number) => number) & { tag?: 1 };\nfunction plain(k: Tagged): number {\n  return k(1);\n}\nconst double = (x: number): number => x * 2;\nplain(double);\n",
        "TS2345",
        "double",
        OPTIONAL_MEMBER_WIDTH,
    );
}

#[test]
fn a_primitive_declares_every_optional_member() {
    // A primitive reads `undefined` of a member its type leaves out.
    accepted(
        "function f<T extends string>(t: T & { e?: number }): number {\n  return 0;\n}\nf(\"abc\");\nconst s: string = \"a\";\nconst x: string & { e?: number } = s;\nconst y: number & { e?: number } = 1;\nconst z: boolean & { e?: number } = true;\n",
    );
    // An object of a primitive's wrapper type is no primitive.
    rejected(
        "interface Tagged {\n  length: number;\n}\nconst t: Tagged = { length: 1 };\nconst u: { length: number; e?: number } = t;\n",
        "TS2322",
        "u",
        OPTIONAL_MEMBER_WIDTH,
    );
}

#[test]
fn a_held_array_literal_s_methods_relate_as_the_pin_s() {
    // At an intersection the pin relates the literal's properties as one
    // object's, its methods' types of its elements' too.
    accepted(
        "function s(...xs: number[] & { tag?: 1 }): number {\n  return xs.length;\n}\ns(1, 2);\nconst a: number[] & { tag?: 1 } = [1, 2];\n",
    );
    // Its elements are related at its index signature by their types.
    rejected(
        "const inner: number[] = [1];\nconst a: unknown[][] & { tag?: 1 } = [inner];\n",
        "TS2322",
        "inner",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn a_spread_of_a_union_of_tuples_packs_the_call_s_own_array() {
    accepted(
        "function w(...xs: [number, number] | [number, string, string]): number {\n  return xs.length;\n}\nfunction main(v: [number] | [string, string]): number {\n  return w(1, ...v);\n}\n",
    );
}

#[test]
fn a_field_a_subclass_redeclares_is_checked_where_it_is_read() {
    // O-163 (D-450): the redeclaration stays accepted; its read is
    // checked at run time.
    accepted(
        "class B {\n  v: string | null = null;\n  w: (number | string)[] = [];\n  static s: string = \"b\";\n  static k: () => string | number = () => 1;\n}\nclass N extends B {\n  v: string = \"n\";\n  w: number[] = [];\n  static s: \"d\" = \"d\";\n  static k(): number {\n    return 2;\n  }\n}\nclass P extends B {\n  constructor(public v: string) {\n    super();\n  }\n}\n",
    );
    // A value of the subclass at the base's type outside the heritage
    // relates the same.
    accepted(
        "class B {\n  v: string | null = null;\n}\nclass N extends B {\n  v: string = \"n\";\n}\nconst b: B = new N();\n",
    );
    // An accessor is no storage O-163 checks: its type is related back.
    rejected(
        "abstract class A {\n  abstract v: string | number;\n}\nclass B extends A {\n  get v(): string {\n    return \"g\";\n  }\n  set v(x: string) {}\n}\n",
        "TS2415",
        "B",
        WRITABLE_MEMBER_INVARIANCE,
    );
    // A generic class's instances are no redeclaration.
    rejected(
        "class Box<T> {\n  item: T;\n  constructor(item: T) {\n    this.item = item;\n  }\n}\nconst d: Box<number> = new Box(1);\nconst w: Box<number | string> = d;\n",
        "TS2322",
        "w",
        WRITABLE_MEMBER_INVARIANCE,
    );
}

#[test]
fn a_call_s_this_of_no_argument_is_its_pair() {
    // (A call of no `this` argument has no value node: no internal
    // failure; the rules of `void` and of a `this` parameter speak.)
    rejected_with(
        "function g(this: void | { a: number }): number {\n  return 0;\n}\ng();\nfunction h(this: unknown): number {\n  return 1;\n}\nh();\n",
        &[
            error("STC0064", "void", "void-position"),
            error("STC0025", "this: unknown", "not-lowered"),
        ],
    );
}

#[test]
fn a_declaration_of_no_written_type_holds_its_value_at_the_pin_s_widened_view() {
    // The pin's normalization of an evolving array's literals: the
    // declaration's type is TypeScript's view of the value itself.
    accepted(
        "const xs = [];\nxs.push({ x: 0 });\nxs.push({ x: 1, p1: 1 });\nxs.push({ x: 2, p2: 1 });\nconst r = xs;\nconst n = r.length;\n",
    );
    // The other rows' hooks run (PRF-019's check of the evolving array's
    // write, at the write).
    rejected(
        "class K {\n  x = 1;\n}\nconst ys = [];\nys.push(new K());\nys.push({ x: 2 });\nconst s = ys;\n",
        "TS2322",
        "{ x: 2 }",
        "nominal-classes",
    );
    // A declaration of a written type is a site of the rows.
    rejected(
        "const xs: number[] = [1];\nlet r = xs;\nconst w: (number | string)[] = r;\n",
        "TS2322",
        "w",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn a_return_through_a_comma_is_its_last_operand_s() {
    accepted(
        "function g(): number {\n  return 1;\n}\nconst make: () => { a?: number } = () => (g(), { a: 1 });\n",
    );
    rejected(
        "function g(): number {\n  return 1;\n}\nconst o = { a: 1 };\nconst make: () => { a: unknown } = () => (g(), o);\n",
        "TS2322",
        "(g(), o)",
        WRITABLE_MEMBER_INVARIANCE,
    );
}

// ---------------------------------------------------------------------
// Guard sides (the audit of D-933's hooks)
// ---------------------------------------------------------------------

#[test]
fn a_comparability_runs_no_member_hook() {
    // A case clause's comparability and a cast's relate as the pin's: a
    // readonly member compares with a writable one.
    accepted(
        "const r: { readonly a: number } = { a: 1 };\nconst w: { a: number } = { a: 2 };\nswitch (w) {\n  case r:\n    break;\n}\nconst c = r as { a: number };\nconst n = c.a;\n",
    );
}

#[test]
fn a_cast_to_a_wider_mutable_array_is_proven() {
    // A cast's proof runs only the hooks of O-23, O-24 and O-121 (D-919):
    // the lowering tests nothing of the value.
    let source = "function f(nums: number[]): number {\n  const wide = nums as (number | string)[];\n  return wide.length;\n}\n";
    let (typed_ast, diagnostics) = common::typecheck_to_typed_ast(source, FileId(4));
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let checks: Vec<_> = (0..typed_ast.exprs_len())
        .filter_map(|index| {
            let id = ExprId(u32::try_from(index).unwrap());
            match &typed_ast.try_expr(id).unwrap().kind {
                TypedExprKind::Cast { check, .. } => Some(check.is_some()),
                _ => None,
            }
        })
        .collect();
    assert_eq!(checks, [false], "{typed_ast:#?}");
}

#[test]
fn an_object_literal_s_method_is_related_with_the_hooks() {
    // Only an array literal's methods relate as the pin's: an object
    // literal's method returns what its body returns.
    rejected(
        "const nums: number[] = [1];\nconst o: { m(): unknown[] } = {\n  m() {\n    return nums;\n  },\n};\nconst k = o.m().length;\n",
        "TS2322",
        "m",
        ARRAY_INVARIANCE,
    );
    accepted(
        "const o: { m(): unknown[] } = {\n  m() {\n    return [1];\n  },\n};\nconst k = o.m().length;\n",
    );
}

#[test]
fn a_tuple_literal_s_element_is_related_with_the_hooks() {
    // An element of a held array literal is no method: its value is held
    // at the element's place too.
    rejected(
        "const inner: number[] = [1];\nconst a: { 0: unknown[] } = [inner];\nconst k = a[0].length;\n",
        "TS2322",
        "inner",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn an_element_of_an_array_literal_declares_every_optional_member() {
    // The element's type is a literal's the pin has not widened, and no
    // other place holds the literal.
    accepted("const v: { a: number; e?: number } = [{ a: 1 }][0];\nconst k = v.a;\n");
}

#[test]
fn an_enum_object_at_a_writable_member_is_rejected() {
    // An enum member is readonly (O-22).
    rejected_with(
        "enum E {\n  A,\n  B,\n}\nconst w: { A: E } = E;\nconst k = w.A;\n",
        &[
            error("TS2322", "w", READONLY_MEMBER_VIEW),
            error("STC0025", "E", "not-lowered"),
        ],
    );
}

#[test]
fn an_auto_accessor_over_a_base_s_property_is_related_back() {
    // An auto-accessor is no storage O-163 checks.
    rejected(
        "abstract class A {\n  abstract v: string | number;\n}\nclass B extends A {\n  accessor v: string = \"g\";\n}\n",
        "TS2415",
        "B",
        WRITABLE_MEMBER_INVARIANCE,
    );
}

#[test]
fn an_instance_method_a_subclass_overrides_is_related_with_the_hooks() {
    // Only a static method's redeclaration is O-163's: an instance
    // method's result is related with the hooks.
    rejected(
        "class B {\n  m(): (string | number)[] {\n    return [];\n  }\n}\nclass N extends B {\n  private xs: number[] = [];\n  m(): number[] {\n    return this.xs;\n  }\n}\n",
        "TS2416",
        "m",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn a_mapped_type_of_no_type_s_members_is_no_readonly_one() {
    // `{ [K in T]: number }` maps no type's members (it is not
    // homomorphic), so none of its members is readonly.
    accepted(
        "function f<T extends string>(x: { [K in T]: number }): void {\n  const r: { [k: string]: number } = x;\n}\n",
    );
}

#[test]
fn a_bigint_declares_every_optional_member() {
    accepted(
        "const b: bigint & { e?: number } = 1n;\nfunction f(x: bigint): bigint & { tag?: 1 } {\n  return x;\n}\n",
    );
    // A module's own `BigInt` is no primitive's apparent type.
    rejected(
        "interface BigInt {\n  v: number;\n}\nconst t: BigInt = { v: 1 };\nconst u: BigInt & { e?: number } = t;\nexport {};\n",
        "TS2322",
        "u",
        OPTIONAL_MEMBER_WIDTH,
    );
}

#[test]
fn a_type_argument_s_hook_under_a_measured_variance_is_named_by_the_variance() {
    // `Box<T>` is invariant by its writable member (O-21): its type
    // arguments' relation meets O-20's hook first, the variance is the
    // cause; so for an alias.
    rejected(
        "interface Box<T> {\n  value: T;\n}\nconst d: Box<number[]> = { value: [1] };\nconst a: Box<unknown[]> = d;\n",
        "TS2322",
        "a",
        WRITABLE_MEMBER_INVARIANCE,
    );
    rejected_with(
        &animals(
            "type Box<T> = { value: T };\nconst d: Box<Dog> = { value: new Dog() };\nconst a: Box<Animal> = d;\nconst n: Box<number[]> = { value: [1] };\nconst u: Box<unknown[]> = n;\n",
        ),
        &[
            error("TS2322", "a", WRITABLE_MEMBER_INVARIANCE),
            error("TS2322", "u", WRITABLE_MEMBER_INVARIANCE),
        ],
    );
}

#[test]
fn a_prelude_alias_relates_structurally() {
    // `Partial` and `Pick` have the pin's variances, measured with none of
    // the hooks: their references relate by their members.
    rejected_with(
        &animals(
            "const d: Partial<{ a: Dog }> = {};\nconst a: Partial<{ a: Animal }> = d;\nconst p: Pick<{ a: Dog; b: number }, \"a\"> = { a: new Dog() };\nconst q: Pick<{ a: Animal; b: number }, \"a\"> = p;\n",
        ),
        &[
            error("TS2322", "a", WRITABLE_MEMBER_INVARIANCE),
            error("TS2322", "q", WRITABLE_MEMBER_INVARIANCE),
        ],
    );
    rejected(
        &animals(
            "const r: IteratorYieldResult<Dog> = { done: false, value: new Dog() };\nconst ir: IteratorYieldResult<Animal> = r;\n",
        ),
        "TS2322",
        "ir",
        WRITABLE_MEMBER_INVARIANCE,
    );
}

#[test]
fn an_object_literal_a_union_absorbed_is_held_at_its_operand() {
    // PRF-019 relates the literal at the member that absorbed it: the
    // literal is held there alone.
    accepted(
        "function f(c: boolean, o: { a: number; b?: number }): number {\n  const y = c ? { a: 1 } : o;\n  return y.a;\n}\n",
    );
}

#[test]
fn a_logical_assignment_s_value_is_held_at_its_target() {
    rejected_with(
        "function g(): number {\n  let a: number[] | undefined = undefined;\n  const b: (number | string)[] = (a ||= []);\n  return b.length;\n}\nfunction h(): number {\n  let a: number[] | undefined = undefined;\n  const c: (number | string)[] = (a ??= []);\n  return c.length;\n}\n",
        &[
            error("TS2322", "b", ARRAY_INVARIANCE),
            error("TS2322", "c", ARRAY_INVARIANCE),
        ],
    );
}

#[test]
fn an_assignment_inside_each_value_form_aliases_the_value() {
    // `b` and `a` hold the one array.
    for value in [
        "(a = []) satisfies unknown[]",
        "<never[]>(a = [])",
        "(a = [])!",
    ] {
        rejected(
            &format!(
                "function g(): number {{\n  let a: unknown[] = [1];\n  const b: number[] = {value};\n  return a.length + b.length;\n}}\ng();\n"
            ),
            "TS2322",
            "b",
            ARRAY_INVARIANCE,
        );
    }
    rejected(
        "function g(c: boolean): number {\n  let a: unknown[] = [1];\n  const b: number[] | false = c && (a = []);\n  return a.length;\n}\ng(true);\n",
        "TS2322",
        "b",
        ARRAY_INVARIANCE,
    );
    // An element, a spread's element, a property's value, a spread
    // object's property: the larger value's site relates the array (its
    // error elaborated in the literal, I-783).
    for (declared, value, at) in [
        ("number[][]", "[(a = [])]", "a = []"),
        ("number[][]", "[...[(a = [])]]", "...[(a = [])]"),
        ("{ q: number[] }", "{ q: (a = []) }", "q"),
        ("{ q: number[] }", "{ ...{ q: (a = []) } }", "b"),
    ] {
        rejected(
            &format!(
                "function g(): number {{\n  let a: unknown[] = [1];\n  const b: {declared} = {value};\n  return a.length;\n}}\ng();\n"
            ),
            "TS2322",
            at,
            ARRAY_INVARIANCE,
        );
    }
    // The union absorbs the assignment's value: its operand is the site.
    rejected(
        "function g(n: number[] | undefined): number {\n  let a: unknown[] = [1];\n  const b: number[] = n ?? (a = []);\n  return a.length + b.length;\n}\ng(undefined);\n",
        "TS2322",
        "(a = [])",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn an_assignment_whose_value_is_discarded_holds_no_site_s_value() {
    // A comma's left operand, a conditional's condition: the site's value
    // is not the assignment's. (A property read of the assignment is a use
    // of its value, fail-safe: `an_assignment_whose_value_is_used_holds_no_literal_s_exemption`.)
    accepted(
        "function g(): number {\n  let a: unknown[] = [1];\n  const b1: number[] = ((a = []), [1]);\n  const b2: number[] = (a = []) ? [1] : [2];\n  let o1: { p: unknown } = { p: 0 };\n  const b3 = (o1 = { p: 1 }) ? 1 : 2;\n  return a.length + b1.length + b2.length + b3;\n}\ng();\n",
    );
    rejected(
        "function g(): number {\n  let o1: { p: unknown } = { p: 0 };\n  const b4 = [(o1 = { p: 1 }).p];\n  return b4.length;\n}\ng();\n",
        "TS2322",
        "o1",
        WRITABLE_MEMBER_INVARIANCE,
    );
}

#[test]
fn an_assigned_type_neither_way_related_to_the_site_s_aliases_the_value() {
    // `unknown[] | string` and `number[] | boolean`: each has a member the
    // other lacks, so the value's own type is related, aliased.
    rejected(
        "function g(): number {\n  let a: unknown[] | string = \"\";\n  const b: number[] | boolean = (a = []);\n  return 0;\n}\ng();\n",
        "TS2322",
        "b",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn a_rest_s_argument_that_is_an_assignment_aliases_the_packed_array() {
    // A union of tuples is a rest's own pair: its packed array holds the
    // assigned array, related by its own type.
    let error = rejected(
        "function g(...xs: [number[]] | [string, string]): number {\n  return xs.length;\n}\nlet a: unknown[] = [1];\ng((a = []));\n",
        "TS2345",
        "a = []",
        ARRAY_INVARIANCE,
    );
    assert!(text(&error).contains("'[never[]]'"), "{error:#?}");
}

#[test]
fn a_function_s_returns_are_found_once_for_each_use() {
    rejected_with(
        "const mk = () => ({ a: 1 });\nconst x: () => { a: number; b?: number } = mk;\nconst y: () => { a: number; b?: number } = mk;\nconst o = { a: 1 };\nconst mo = () => o;\nconst p: () => { a: number; b?: number } = mo;\nconst q: () => { a: number; b?: number } = mo;\n",
        &[
            error("TS2322", "p", OPTIONAL_MEMBER_WIDTH),
            error("TS2322", "q", OPTIONAL_MEMBER_WIDTH),
        ],
    );
}

#[test]
fn a_tuple_an_assignment_also_holds_is_related_by_its_elements() {
    rejected(
        "function g(c: boolean): number {\n  let a: [number, number] = [0, 0];\n  const b: [number | string, number] = c ? (a = [1, 2]) : [3, 4];\n  return 0;\n}\ng(true);\n",
        "TS2322",
        "b",
        ARRAY_INVARIANCE,
    );
}

#[test]
fn a_readonly_container_view_relates_its_type_arguments_with_the_hooks() {
    // Covariantly, but a mutable array inside is still held by the map.
    rejected(
        "function f(m: Map<string, number[]>): ReadonlyMap<string, unknown[]> {\n  return m;\n}\n",
        "TS2322",
        "return",
        ARRAY_INVARIANCE,
    );
    // A module's own `ReadonlyMap` is no view of the prelude's: its
    // members relate.
    rejected(
        &animals(
            "interface ReadonlyMap<K, V> {\n  get(key: K): V | undefined;\n  last: V;\n}\nfunction f(m: Map<string, Dog> & { last: Dog }): number {\n  const r: ReadonlyMap<string, Animal> = m;\n  return 0;\n}\nexport {};\n",
        ),
        "TS2322",
        "r",
        WRITABLE_MEMBER_INVARIANCE,
    );
}

#[test]
fn classes_declared_after_the_site_are_related_back_at_the_file_s_end() {
    rejected(
        "const xs: C[] = [];\nconst ys: (C | D)[] = xs;\nclass C {\n  k = 1;\n}\nclass D {\n  k = 2;\n}\n",
        "TS2322",
        "ys",
        ARRAY_INVARIANCE,
    );
}

// ---------------------------------------------------------------------
// Review round 1 (PRF-020)
// ---------------------------------------------------------------------

#[test]
fn a_pin_relation_a_back_relation_starts_keeps_the_pin_s_answer() {
    // The pin's measure of `ReadonlySet`'s variances, which the strict
    // relation of the union's members starts inside a back relation, is
    // the pin's: `later` keeps the pin's acceptance, whichever comes
    // first (I-788's hooks act on the strict relater alone).
    let site = "type X = { x: number };\nfunction site(src: { p: ReadonlySet<number> | X }): void {\n  const dst: { p: ReadonlySet<number> | ReadonlySet<string> | X } = src;\n}\n";
    let later =
        "function later(a: ReadonlySet<string>): ReadonlySet<string | number> {\n  return a;\n}\n";
    for source in [format!("{site}{later}"), format!("{later}{site}")] {
        rejected(&source, "TS2322", "dst", WRITABLE_MEMBER_INVARIANCE);
    }
    accepted(later);
}

#[test]
fn a_generic_array_a_function_returns_is_held_there_alone() {
    // `(): T[] => [t]` holds its array at its return alone; `xs` is held
    // by its caller too, whichever relation of `T[]` to `U[]` comes
    // first (the held mark keys a generic pair too).
    let held = "  const f: () => U[] = (): T[] => [t];\n";
    let alias = "  const ys: U[] = xs;\n";
    for body in [format!("{held}{alias}"), format!("{alias}{held}")] {
        let source =
            format!("function g<U, T extends U>(t: T, xs: T[]): void {{\n{body}}}\ng(1, [1]);\n");
        rejected(&source, "TS2322", "ys", ARRAY_INVARIANCE);
    }
}

#[test]
fn an_assignment_valued_site_a_strict_run_meets_is_checked_after_the_run() {
    // Each link's `(z = (a = { v: n }))` is a site whose hold relates the
    // assignment's target type; met inside another site's run (through
    // `ReturnType<typeof f_next>`), it is deferred before that relation
    // runs, so no instantiation is circular (I-786).
    let count = 150;
    let mut source = String::new();
    for k in 1..count {
        let next = k + 1;
        let _ = writeln!(
            source,
            "export function f_{k}(n: number) {{\n  let a: {{ v: number; w?: ReturnType<typeof f_{next}> }} = {{ v: n }};\n  let z: {{ v: number; w?: \"a\" | \"b\" }} = {{ v: n }};\n  return (z = (a = {{ v: n }})) ? \"a\" : \"b\";\n}}"
        );
    }
    let _ = writeln!(
        source,
        "export function f_{count}(n: number): \"a\" | \"b\" {{\n  return \"a\";\n}}"
    );
    accepted(&source);
}

#[test]
fn nested_generics_a_hook_makes_invariant_are_reported_in_linear_time() {
    // `Box<T>`'s writable members make it invariant in the strict
    // measure (covariant in the pin's): its failure is elaborated by the
    // type arguments, not again structurally at each level.
    let time = |depth: usize| {
        let mut narrow = String::from("number");
        let mut wide = String::from("number | string");
        for _ in 0..depth {
            narrow = format!("Box<{narrow}>");
            wide = format!("Box<{wide}>");
        }
        let source = format!(
            "interface Box<T> {{\n  v: T;\n  w: T;\n}}\nfunction f(v: {narrow}): void {{\n  const w: {wide} = v;\n}}\n"
        );
        timed(&source, |ours| {
            assert_eq!(
                seen(&source, ours),
                [error("TS2322", "w", WRITABLE_MEMBER_INVARIANCE)],
                "{:#?}",
                ours.first()
            );
        })
    };
    let small = time(4);
    let large = time(28);
    assert!(
        large < small * 16 + Duration::from_millis(100),
        "{small:?} {large:?}"
    );
}

#[test]
fn an_inferred_type_argument_that_fails_its_constraint_aliases_its_arguments() {
    // `T` is inferred `number[]` (`{ p: number }`), which fails the
    // constraint strictly: the body writes through the constraint, and
    // the call's result keeps `T`, so the literal is held at both.
    rejected(
        "function g<T extends (number | string)[]>(t: T): T {\n  t.push(\"s\");\n  return t;\n}\nconst r = g([1]);\n",
        "TS2345",
        "[1]",
        ARRAY_INVARIANCE,
    );
    rejected(
        "type W = { p: number | string };\nfunction f<T extends W>(t: T): T {\n  t.p = \"s\";\n  return t;\n}\nconst r = f({ p: 1 });\n",
        "TS2345",
        "{ p: 1 }",
        WRITABLE_MEMBER_INVARIANCE,
    );
    // So where a callback is given the inferred type.
    rejected(
        "type W = { p: number | string };\nfunction each<T extends W>(t: T, f: (t: T) => void): void {\n  t.p = \"s\";\n  f(t);\n}\neach({ p: 1 }, (t) => t.p.toFixed());\n",
        "TS2345",
        "{ p: 1 }",
        WRITABLE_MEMBER_INVARIANCE,
    );
    // Where the parameter alone keeps the inferred type, the body's view
    // is the only one; a parameter of no such type argument holds its
    // literal alone; a readonly constraint holds the inferred type.
    accepted(
        "type W = { p: number | string };\nfunction q<T extends W>(t: T): number {\n  t.p = \"s\";\n  return 0;\n}\nq({ p: 1 });\n",
    );
    accepted(
        "type W = { p: number | string };\nfunction h<T extends W>(t: T, o: { kind: \"x\" | \"y\" }): T {\n  return t;\n}\nconst r = h({ p: \"a\" as string | number }, { kind: \"x\" });\n",
    );
    accepted(
        "function k<T extends readonly unknown[]>(t: T): T {\n  return t;\n}\nconst r = k([1, 2]);\n",
    );
}

#[test]
fn a_readonly_member_is_no_writable_one_wherever_the_value_is_held() {
    // A literal written at the site (a getter alone, whose feature the
    // syntax gate reports too), and a primitive's readonly member (a
    // string's `length`), at a writable member.
    for (source, at, getter) in [
        (
            "const o: { p: number } = { get p(): number { return 1; } };\n",
            "o",
            "get p",
        ),
        (
            "const d: { [k: string]: number } = { get a(): number { return 1; } };\n",
            "d",
            "get a",
        ),
    ] {
        rejected_with(
            source,
            &[
                error("TS2322", at, READONLY_MEMBER_VIEW),
                error("STC0049", getter, "feature:object-accessors"),
            ],
        );
    }
    rejected(
        "const f: { length: number } = (a: number): number => a;\n",
        "TS2322",
        "f",
        READONLY_MEMBER_VIEW,
    );
    rejected(
        "function clear(x: { length: number }): void {\n  x.length = 0;\n}\nclear(\"abc\");\n",
        "TS2345",
        "\"abc\"",
        READONLY_MEMBER_VIEW,
    );
    // At a readonly member, and a literal's writable member, as the pin.
    accepted(
        "function len(x: { readonly length: number }): number {\n  return x.length;\n}\nlen(\"abc\");\n",
    );
    accepted("const o: { p: number } = { p: 1 };\nconst d: { [k: string]: number } = { a: 1 };\n");
    // A const assertion makes a literal's own field readonly in its type
    // alone: written at the site, no other place holds it; held at
    // another place too, it is that place's readonly view.
    accepted(
        "const o: { p: number } = { p: 1 } as const;\nconst d: { [k: string]: number } = { a: 1 } as const;\n",
    );
    rejected(
        "const c = { p: 1 } as const;\nconst o: { p: number } = c;\n",
        "TS2322",
        "o",
        READONLY_MEMBER_VIEW,
    );
}

#[test]
fn a_tuple_at_a_longer_tuple_names_array_invariance() {
    rejected(
        "const t1: [number] = [1];\nconst t2: [number, string?] = t1;\n",
        "TS2322",
        "t2",
        ARRAY_INVARIANCE,
    );
    // A plain object's index signature at a wider one is index-variance's.
    rejected(
        "const a: { [k: number]: number } = { 0: 1 };\nconst b: { [k: number]: number | string } = a;\n",
        "TS2322",
        "b",
        INDEX_VARIANCE,
    );
}

#[test]
fn a_strict_run_resolves_no_function_return_type_the_pin_has_not() {
    // `T` is inferred from the literal and fails its constraint (`c`, O-33),
    // and the call's result holds the literal at the pin's `T` (I-808):
    // the strict check's runs make no type's text unreported, and a site
    // whose written function's return type the pin has not resolved is
    // checked as the file's check ends, so `b` keeps the pin's `() => 123`
    // (a `const` type parameter's context), not `() => number`.
    let source = "function TestConfig<const T extends { a?: unknown; b?: unknown; c?: unknown }>(config: T, k: keyof T): T {\n  return config;\n}\nTestConfig({ a: \"hello\", b: function () { return 123; } }, \"a\");\n";
    let error = rejected(
        source,
        "TS2345",
        "{ a: \"hello\", b: function () { return 123; } }",
        OPTIONAL_MEMBER_WIDTH,
    );
    assert!(text(&error).contains("b: () => 123"), "{error:#?}");
}

#[test]
fn a_contextually_typed_parameter_s_default_is_held_at_its_type() {
    // The parameter has the contextual parameter type, not its default's
    // widened type: the default is held at a wider writable type.
    rejected(
        "const nums: number[] = [1];\nconst f: (xs?: (number | string)[]) => void = (xs = nums) => {\n  xs.push(\"s\");\n};\n",
        "TS2322",
        "xs = nums",
        ARRAY_INVARIANCE,
    );
    rejected(
        "const o: { a: number } = { a: 1 };\nconst g: (p?: { a: number | string }) => void = function (p = o) {\n  p.a = \"s\";\n};\n",
        "TS2322",
        "p = o",
        WRITABLE_MEMBER_INVARIANCE,
    );
    rejected(
        "const nums: number[] = [1];\nconst obj: { m(xs?: (number | string)[]): void } = {\n  m(xs = nums) {\n    xs.push(\"s\");\n  },\n};\n",
        "TS2322",
        "xs = nums",
        ARRAY_INVARIANCE,
    );
    // A parameter of no context's type is its default's widened type; a
    // default written there is held there alone.
    accepted(
        "const nums: number[] = [1];\nfunction p(xs = nums): number {\n  return xs.length;\n}\nconst f = (xs = nums) => xs.length;\nconst g: (xs?: (number | string)[]) => void = (xs = [1]) => {\n  xs.push(\"s\");\n};\nconst n = p() + f();\n",
    );
}

#[test]
fn a_callback_given_the_inferred_type_argument_aliases_its_parameter_s_value() {
    // The parameter's callback receives the pin's inferred `number[]`,
    // which the body may give it after writing a string through `unknown[]`.
    // (Elaborated in the literal, at the member a hook fired on, I-783;
    // `cb` fails only as the strict inference falls back to the
    // constraint, no error of its own, D-937.)
    rejected_with(
        "function f<T extends unknown[]>(x: { arr: T; cb: (t: T) => number }): number {\n  x.arr.push(\"s\");\n  return x.cb(x.arr);\n}\nconst r: number = f({ arr: [1], cb: (t) => t.length });\n",
        &[error("TS2322", "arr", ARRAY_INVARIANCE)],
    );
    // No other view: the body's is the only one.
    accepted(
        "function q<T extends unknown[]>(x: { arr: T; n: number }): number {\n  x.arr.push(\"s\");\n  return x.n;\n}\nconst r: number = q({ arr: [1], n: 2 });\n",
    );
}

#[test]
fn a_rest_of_a_type_parameter_s_type_relates_its_packed_array() {
    // The call packs `1, "a"` into its own array, which the body writes
    // through `unknown[]` and the result keeps as `[number, string]`.
    rejected(
        "function tuple<T extends unknown[]>(...args: T): T {\n  args[0] = \"x\";\n  return args;\n}\nconst t = tuple(1, \"a\");\n",
        "TS2345",
        "1, \"a\"",
        ARRAY_INVARIANCE,
    );
    rejected(
        "function r<T extends (number | string)[]>(x: number, ...args: T): T {\n  return args;\n}\nconst t = r(0, 1, 2);\n",
        "TS2345",
        "1, 2",
        ARRAY_INVARIANCE,
    );
    // The packed array held by the body alone; the rest's arguments are
    // one parameter's, not two places.
    accepted(
        "function k<T extends unknown[]>(...args: T): number {\n  args.push(\"s\");\n  return args.length;\n}\nfunction g<T extends { a: unknown }[]>(...args: T): void {\n  args.push({ a: \"s\" });\n}\ng({ a: 1 }, { a: 2 });\nconst n = k(1, \"a\");\n",
    );
}

#[test]
fn an_empty_array_s_exemption_is_its_site_s_alone() {
    // `f()` gives the type of every empty array literal: a site that also
    // writes `[]` exempts neither, and its answer is no other site's,
    // whatever the order.
    let first = "type T = { length: number; a?: number };\nfunction f() {\n  return [];\n}\nconst y: T[] = [[], f()];\nconst z: T = f();\n";
    rejected_with(
        first,
        &[
            error("TS2322", "f()", OPTIONAL_MEMBER_WIDTH),
            error("TS2322", "z", OPTIONAL_MEMBER_WIDTH),
        ],
    );
    let second = "type T = { length: number; a?: number };\nfunction f() {\n  return [];\n}\nconst z: T = f();\nconst y: T[] = [[], f()];\n";
    rejected_with(
        second,
        &[
            error("TS2322", "z", OPTIONAL_MEMBER_WIDTH),
            error("TS2322", "f()", OPTIONAL_MEMBER_WIDTH),
        ],
    );
    // Written alone, or with literals only, it is exempt, and the site's
    // answer is no answer for a value held elsewhere.
    rejected(
        "type T = { length: number; a?: number };\nconst y: T[] = [[], []];\nconst w: T[] = [[], 1 > 0 ? [] : []];\nconst o = { e: [] };\nconst z: T = o.e;\n",
        "TS2322",
        "z",
        OPTIONAL_MEMBER_WIDTH,
    );
}

#[test]
fn a_generic_s_strict_variances_are_measured_as_no_site_s() {
    // Measured first where no member hook runs (a `satisfies`, a
    // redeclared field), the variances are still every hook's, and those
    // places still relate as the pin's.
    rejected(
        "interface Box<T> {\n  v: T;\n}\nfunction t(x: Box<number>): void {\n  x satisfies Box<number | string>;\n  const y: Box<number | string> = x;\n}\n",
        "TS2322",
        "y",
        WRITABLE_MEMBER_INVARIANCE,
    );
    rejected(
        "interface Box<T> {\n  v: T;\n}\nfunction t(x: Box<number>): void {\n  const y: Box<number | string> = x;\n  x satisfies Box<number | string>;\n}\n",
        "TS2322",
        "y",
        WRITABLE_MEMBER_INVARIANCE,
    );
    rejected(
        "interface Box<T> {\n  v: T;\n}\nconst x: Box<number> = { v: 1 };\nclass A {\n  b: Box<number | string> = { v: \"a\" };\n}\nclass B extends A {\n  override b: Box<number> = x;\n}\nconst y: Box<number | string> = x;\n",
        "TS2322",
        "y",
        WRITABLE_MEMBER_INVARIANCE,
    );
    accepted(
        "interface Box<T> {\n  v: T;\n}\nfunction t(x: Box<number>): void {\n  x satisfies Box<number | string>;\n}\n",
    );
}

#[test]
fn a_large_union_related_back_takes_linear_time() {
    // Each member of a union relates to the whole of the other: the
    // members' resolved bases are asked once per union.
    let time = |count: usize| {
        let keys: Vec<String> = (0..count).map(|key| format!("\"k{key}\"")).collect();
        let keys = keys.join(" | ");
        let source = format!(
            "interface Base {{\n  a: number;\n}}\ninterface D1 extends Base {{\n  b: number;\n}}\ntype U1 = {keys} | Base;\ntype U2 = {keys} | Base | D1;\nfunction f(m: U1[]): void {{\n  const w: U2[] = m;\n}}\n"
        );
        timed(&source, |ours| {
            assert_eq!(seen(&source, ours), [], "{:#?}", ours.first());
        })
    };
    let small = time(1_000);
    let large = time(24_000);
    assert!(
        large < small * 48 + Duration::from_millis(150),
        "{small:?} {large:?}"
    );
}

/// Interfaces `A0`..`A{depth}` and `B0`..`B{depth}`, each level's member
/// the level below's: a relation of `B{depth}` back to `A{depth}` goes
/// `depth` levels deep.
fn chains(depth: usize) -> String {
    let mut source =
        String::from("interface A0 {\n  v: number;\n}\ninterface B0 {\n  v: number;\n}\n");
    for level in 1..=depth {
        let below = level - 1;
        write!(
            source,
            "interface A{level} {{\n  a: A{below};\n}}\ninterface B{level} {{\n  a: B{below};\n}}\n"
        )
        .unwrap();
    }
    source
}

#[test]
fn a_relation_back_past_the_depth_limit_is_the_depth_s_failure() {
    // The pin relates `A105` to the union by identity; the relation back
    // of `B105` to `A105` goes past the depth limit (100), which fails it
    // as the depth's row, at a writable member and through a measured
    // variance.
    let member = format!(
        "{}function f(x: {{ p: A105 }}): void {{\n  const y: {{ p: A105 | B105 }} = x;\n}}\n",
        chains(105)
    );
    rejected(&member, "TS2322", "y", "relation-depth");
    let variance = format!(
        "{}interface Box<T> {{\n  v: T;\n}}\nfunction f(x: Box<A105>): void {{\n  const y: Box<A105 | B105> = x;\n}}\n",
        chains(105)
    );
    rejected(&variance, "TS2322", "y", "relation-depth");
    // Within the limit, the relation back holds (the chains are alike).
    accepted(&format!(
        "{}function f(x: {{ p: A20 }}): void {{\n  const y: {{ p: A20 | B20 }} = x;\n}}\n",
        chains(20)
    ));
}

#[test]
fn a_rest_of_a_type_parameter_s_array_type_relates_its_packed_array() {
    // `T` is inferred `string[]` (`[number, ...string[]]`), which the pin
    // relates argument by argument as an array's rest: the packed array,
    // the result's, is held at `unknown[]` by the body too.
    let f = "function f<T extends unknown[]>(...args: T): T {\n  args.push({});\n  return args;\n}\nfunction g(xs: string[]): void {\n";
    rejected(
        &format!("{f}  const r = f(...xs);\n}}\n"),
        "TS2345",
        "...xs",
        ARRAY_INVARIANCE,
    );
    rejected(
        &format!("{f}  const r = f(1, ...xs);\n}}\n"),
        "TS2345",
        "1, ...xs",
        ARRAY_INVARIANCE,
    );
    // Of no escaping type, or at a readonly bound, it is held by the body
    // alone, or read only.
    accepted(
        "function k<T extends unknown[]>(...args: T): number {\n  args.push({});\n  return args.length;\n}\nfunction m<T extends readonly unknown[]>(...args: T): T {\n  return args;\n}\nfunction g(xs: string[]): number {\n  return k(...xs) + m(...xs).length;\n}\n",
    );
}

#[test]
fn a_variance_measure_begun_in_a_relation_back_is_decided_at_the_file_s_end() {
    // `Box`'s strict measure first starts relating `Box<Cat>` back to
    // `Box<Dog>`: undecided there, the site is checked again as the
    // file's check ends, and both sites name the member's row.
    rejected_with(
        "interface Dog {\n  bark(): void;\n  name: string;\n}\ninterface Cat {\n  meow(): void;\n  name: string;\n}\ninterface Box<T> {\n  v: T;\n}\nfunction f(s: { p: Box<Dog> }, s2: Box<Dog>): void {\n  const t: { p: Box<Dog> | Box<Cat> } = s;\n  const t2: Box<Dog | Cat> = s2;\n}\n",
        &[
            error("TS2322", "t", WRITABLE_MEMBER_INVARIANCE),
            error("TS2322", "t2", WRITABLE_MEMBER_INVARIANCE),
        ],
    );
}

#[test]
fn nested_sites_walk_their_values_in_linear_time() {
    // Each `satisfies`, each assertion and each nested literal's
    // `satisfies` is a site whose value holds the inner sites': the walk
    // of a value is kept, so an enclosing site reads the inner one's.
    let time = |depth: usize, form: fn(usize) -> String| {
        let source = form(depth);
        timed(&source, |ours| {
            assert_eq!(seen(&source, ours), [], "{:#?}", ours.first());
        })
    };
    // (Twenty chains, the depth near the parser's nesting limit.)
    let satisfies = |depth: usize| {
        let chain = " satisfies { a: number }".repeat(depth);
        (0..20).fold(String::new(), |mut source, index| {
            writeln!(source, "const x{index} = {{ a: 1 }}{chain};").unwrap();
            source
        })
    };
    // (One chain, its depth below the lowering's nesting limit.)
    let casts = |depth: usize| {
        format!(
            "function f(xs: number[]): number {{\n  const ys = xs{};\n  return ys.length;\n}}\n",
            " as readonly number[] as number[]".repeat(depth)
        )
    };
    // (Twenty nests, each below the pin's relation depth; the lowering's
    // own time grows faster than the depth here, in the base too.)
    let nested = |depth: usize| {
        let mut value = String::from("1");
        for _ in 0..depth {
            value = format!("{{ a: {value} }} satisfies object");
        }
        (0..20).fold(String::new(), |mut source, index| {
            writeln!(source, "const x{index} = {value};").unwrap();
            source
        })
    };
    for (form, small, large) in [
        (satisfies as fn(usize) -> String, 250, 4_000),
        (casts as fn(usize) -> String, 30, 480),
        (nested as fn(usize) -> String, 6, 48),
    ] {
        let small = time(small, form);
        let large = time(large, form);
        assert!(
            large < small * 24 + Duration::from_millis(100),
            "{small:?} {large:?}"
        );
    }
}

#[test]
fn a_nest_whose_functions_resolve_site_by_site_is_walked_in_linear_time() {
    // At each level's `satisfies`, the pin's relation resolves the return
    // type of the arrow one level down: the kept spine below names a
    // function resolved since, and the walk moves past it alone, not over
    // the nest again. Against the same nest, each level `satisfies
    // object`, where no level's relation resolves another's.
    let nest = |resolving: bool| {
        let width = format!("[{}]", vec!["0"; 500].join(","));
        let mut value = String::from("{ g: () => 0 }");
        let mut held = "object";
        for level in 1..=1_000 {
            value = format!("{{ g: () => {level}, w: {width}, n: ({value} satisfies {held}) }}");
            if resolving {
                held =
                    "{ g: unknown; w: unknown; n: { g: () => number; w?: unknown; n?: unknown } }";
            }
        }
        format!("({value}) satisfies object;\n")
    };
    // (The type check alone, as `submilli-tsc check` runs it: the
    // lowering's own limits stop a nest this deep, I-810.)
    let dir = std::env::temp_dir().join(format!("member-variance-nest-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let time = |resolving: bool| {
        let path = dir.join(if resolving {
            "resolving.ts"
        } else {
            "alike.ts"
        });
        std::fs::write(&path, nest(resolving)).unwrap();
        let started = Instant::now();
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_submilli-tsc"))
            .arg("check")
            .arg(&path)
            .output()
            .unwrap();
        let elapsed = started.elapsed();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "");
        elapsed
    };
    let alike = time(false);
    let resolving = time(true);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        resolving < alike * 3 / 2 + Duration::from_millis(100),
        "{alike:?} {resolving:?}"
    );
}

#[test]
fn a_member_read_of_an_assigned_value_is_held_by_the_assignment_s_target() {
    // The member read is part of the value the assignment's target holds
    // (or of a literal one is part of): aliased, as the assignment itself.
    for value in [
        "(store = { q: { p: 1 } }).q",
        "((store = { q: { p: 1 } })).q",
    ] {
        rejected(
            &format!(
                "function f(store: {{ q: {{ p: number }} }}): void {{\n  const v: {{ p: number | string }} = {value};\n}}\n"
            ),
            "TS2322",
            "v",
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
    rejected(
        "function f(store: { p: number }[]): void {\n  const v: { p: number | string } = (store = [{ p: 1 }])[0];\n}\n",
        "TS2322",
        "v",
        WRITABLE_MEMBER_INVARIANCE,
    );
    for value in ["[(store = { p: 1 })][0]", "({ q: (store = { p: 1 }) }).q"] {
        rejected(
            &format!(
                "function f(store: {{ p: number }}): void {{\n  const v: {{ p: number | string }} = {value};\n}}\n"
            ),
            "TS2322",
            "v",
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
    rejected(
        "function f(store: number[]): void {\n  const v: (number | string)[] = ({ q: (store = [1]) }).q;\n}\n",
        "TS2322",
        "v",
        ARRAY_INVARIANCE,
    );
    // (The assignment's own site is O-33's too: its value is used, D-933
    // (13).)
    rejected_with(
        "function f(store: { q: { p: number; e?: number } }): void {\n  const v: { p: number; e?: string } = (store = { q: { p: 1 } }).q;\n}\n",
        &[
            error("TS2322", "v", OPTIONAL_MEMBER_WIDTH),
            error("TS2322", "q", OPTIONAL_MEMBER_WIDTH),
        ],
    );
    // A member read of a literal no other place holds is held at the site
    // alone.
    accepted(
        "const v: { p: number | string } = ({ q: { p: 1 } }).q;\nconst w: { p: number | string } = [{ p: 1 }][0];\n",
    );
}

#[test]
fn an_inferred_union_type_argument_is_related_to_its_constraint_by_its_members() {
    // The pin keeps no answer for a union of fewer than four members at
    // its constraint, nor for a primitive at a union of fewer than four
    // (`skipCaching`): it related their members, so the strict check
    // decides the union by them.
    let f = "function f<T extends unknown[]>(...args: T): T {\n  args.push({});\n  return args;\n}\nfunction one<T extends unknown[]>(x: T): T {\n  x.push({});\n  return x;\n}\n";
    rejected(
        &format!(
            "{f}function g(ut: [number] | [string, string]): void {{\n  const r = f(...ut);\n}}\n"
        ),
        "TS2345",
        "...ut",
        ARRAY_INVARIANCE,
    );
    rejected(
        &format!("{f}function g(arrs: number[] | string[]): void {{\n  const r = one(arrs);\n}}\n"),
        "TS2345",
        "arrs",
        ARRAY_INVARIANCE,
    );
    rejected(
        "enum E {\n  A = 0,\n  B = 1,\n}\nfunction h<T extends E | { p: 1 }>(x: T): T {\n  return x;\n}\nconst z = h(0);\n",
        "TS2345",
        "0",
        "nominal-enums",
    );
    // At a readonly bound, the union is read only.
    accepted(
        "function m<T extends readonly unknown[]>(x: T): T {\n  return x;\n}\nfunction g(arrs: number[] | string[]): number {\n  return m(arrs).length;\n}\n",
    );
}

#[test]
fn an_assignment_whose_value_is_used_holds_no_literal_s_exemption() {
    // The literal is held at the assignment's target and by the use, where
    // no site holds it: an access's object, a declaration of no written
    // type, an arrow's body or a function's return of no written type, a
    // template, a comma's last operand, a logical operator's operand, a
    // parameter's or a property's initializer of no written type (fail-safe,
    // D-933 (13)). Each is O-33's at the assignment. (A logical operator's
    // left operand is no object type: an absorbed literal is reported at
    // the literal too, I-811.)
    let s = "type S = { p: number; e?: number };\n";
    for body in [
        "const v = (s = { p: 1 }).p;",
        "const v = (s = { p: 1 });",
        "const g = () => (s = { p: 1 });",
        "function g() {\n    return (s = { p: 1 });\n  }",
        "const v = `${(s = { p: 1 })}`;",
        "let t;\n  t = s = { p: 1 };",
        "const t = ((c = !c), (s = { p: 1 }));",
        "const t = c && (s = { p: 1 });",
        "const t = c || (s = { p: 1 });",
        "const t = c ?? (s = { p: 1 });",
        "function g(x = (s = { p: 1 })) {}",
    ] {
        rejected(
            &format!("{s}function f(s: S, c: boolean | undefined): void {{\n  {body}\n}}\n"),
            "TS2322",
            "s",
            OPTIONAL_MEMBER_WIDTH,
        );
    }
    // A use that discards the value, or reads it, holds it nowhere; a site
    // of a written type relates the assignment's target type to its own.
    accepted(&format!(
        "{s}function keep(x: S): void {{}}\nfunction f(s: S, t: S): boolean {{\n  s = {{ p: 1 }};\n  void (s = {{ p: 1 }});\n  const n = ((s = {{ p: 1 }}), 0);\n  if ((s = {{ p: 1 }})) {{\n  }}\n  t = s = {{ p: 1 }};\n  const v: S = (s = {{ p: 1 }});\n  keep(s = {{ p: 1 }});\n  const g = (): S => (s = {{ p: 1 }});\n  return (s = {{ p: 1 }}) === s;\n}}\n"
    ));
    for body in [
        "const t = typeof (s = { p: 1 });",
        "const t = !(s = { p: 1 });",
        "while ((s = { p: 1 })) {\n    break;\n  }",
        "do {\n  } while ((s = { p: 1 }));",
        "for ((s = { p: 1 }); (s = { p: 1 }); (s = { p: 1 })) {\n    break;\n  }",
        "function g(x: S = (s = { p: 1 })) {}",
        "function g(): S {\n    return (s = { p: 1 });\n  }",
    ] {
        accepted(&format!("{s}function f(s: S): void {{\n  {body}\n}}\n"));
    }
    // A class's property, of the module's scope (a class in a function is
    // a gated feature).
    let top = format!("{s}let s: S = {{ p: 1, e: 1 }};\n");
    rejected(
        &format!("{top}class K {{\n  x = (s = {{ p: 1 }});\n}}\n"),
        "TS2322",
        "s",
        OPTIONAL_MEMBER_WIDTH,
    );
    accepted(&format!(
        "{top}class K {{\n  x: S = (s = {{ p: 1 }});\n}}\nclass N {{\n  constructor(x: S) {{}}\n}}\nnew N((s = {{ p: 1 }}));\n"
    ));
    // A call's callee is no argument: its value is used on (the pin
    // reports that a literal is no function, and the assignment's site is
    // O-33's beside it).
    let callee = format!("{s}function f(s: S): void {{\n  (s = {{ p: 1 }})();\n}}\n");
    let (ours, pin) = both(&callee);
    let pin = seen(&callee, &pin);
    assert_eq!(pin.len(), 1, "pin: {pin:?}");
    assert_eq!(pin[0].0, "TS2349", "pin: {pin:?}");
    let ours = seen(&callee, &ours);
    assert!(
        ours.contains(&pin[0]) && ours.contains(&error("TS2322", "s", OPTIONAL_MEMBER_WIDTH)),
        "{ours:?}"
    );
}

#[test]
fn a_site_whose_place_takes_the_value_s_own_type_relates_the_assignment_s_target() {
    // Where the site's type and the assignment's target type relate
    // neither way, or the site's place narrows to the value's own type on
    // assignment (`unknown`'s), that type is seen there: it is related at
    // the assignment's target too, aliased (D-933 (13)).
    let f =
        |body: &str| format!("function f(s: {{ p: number | string }}): void {{\n  {body}\n}}\n");
    for body in [
        "const v: { p: number } | string = (s = { p: 1 });",
        "let v: unknown;\n  v = (s = { p: 1 });",
        "const v: { p: number } = (s = { p: 1 });",
    ] {
        rejected(&f(body), "TS2322", "v", WRITABLE_MEMBER_INVARIANCE);
    }
    // The target's type at the site's own, wider: one view (a union
    // narrows on assignment to its own members).
    accepted(
        "function f(s: { p: number }): void {\n  const v: { p: number } | string = (s = { p: 1 });\n}\n",
    );
    accepted(
        "function f(a: number[] | undefined, b: number[] | undefined): number {\n  return (a ??= (b ??= [])).length;\n}\n",
    );
}
