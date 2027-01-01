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
    let mut found = checked(source, false);
    found.retain(|diagnostic| !common::is_unkept_predicate(&diagnostic.message));
    found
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
    submilli_tsc::oracle::check_submilli_with(common::WITH_DELETE, source, &request)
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
/// mode and no diagnostic in `pin` mode; gives the errors. (The errors of
/// guards that need not keep their predicates, which narrow the programs'
/// values, are left out: `predicate_rules.rs` tests them.)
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
        "let nums: number[] = [1, 2];\nconst wide: (number | string)[] = nums;\nwide.push(\"s\");\n",
        "TS2322",
        "wide",
        ARRAY_INVARIANCE,
    );
    assert!(
        text(&error).contains("Type 'string | number' is not assignable to type 'number'"),
        "{error:#?}"
    );
    rejected(
        "function f(xs: unknown[]): number {\n  return xs.push(\"a\");\n}\nlet nums: number[] = [1];\nf(nums);\n",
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
        "let t: [number, string] = [1, \"a\"];\nconst u: [number | string, string] = t;\n",
        "TS2322",
        "u",
        ARRAY_INVARIANCE,
    );
    rejected(
        "let t: [number, number] = [1, 2];\nconst a: (number | string)[] = t;\n",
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
        "let nn: number[][] = [[1]];\nconst view: readonly (number | string)[][] = nn;\n",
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
        "function g(...xs: unknown[][]): number {\n  return xs[0]?.push(\"a\") ?? 0;\n}\nlet nums: number[] = [1];\ng(nums);\n",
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
fn a_join_of_one_value_s_narrowed_types_holds_no_value_at_another() {
    // I-882: `c` is a `C` at every branch, whatever the tests left of it.
    let types = "class C { n = 0; }\nclass D extends C { z = 4; }\ninterface V { n: number; z: unknown }\ninterface N { n: number; z: number }\n";
    let program = |code: &str| format!("{types}{code}\n");
    for code in [
        "export function f(c: C): number { if (\"z\" in c) { if (c instanceof D) { console.log(c.z); } } return c.n; }",
        "export function f(c: C): number { if (\"z\" in c) { if (c instanceof D) { console.log(c.z); } return c.n; } return 0; }",
        "export function f(c: C | null): number { if (c !== null && \"z\" in c) { if (c instanceof D) { console.log(c.z); } return c.n; } return 0; }",
        "export function f(q: C | null, r: C): number { let c = q; c = r; if (\"z\" in c) { if (c instanceof D) { console.log(c.z); } return c.n; } return 0; }",
        "export function f(cs: C[]): number { let n = 0; for (const c of cs) { if (\"z\" in c) { while (n < 1) { if (c instanceof D) { n += c.z; } n += c.n; } } } return n; }",
        // (The branch of the test within has a loop that reads the value, and
        // joins of its own.)
        "export function f(c: C): number { if (\"z\" in c) { if (c instanceof D) { while (c.z < 1) { console.log(c.z); } if (c.z > 2) { console.log(1); } } return c.n; } return 0; }",
        // (Assigned before the tests, and in a loop entered at the type.)
        "export function f(q: C, r: C, k: number): number { let c = q; if (k > 1) { c = r; } if (\"z\" in c) { while (k < 1) { if (c instanceof D) { console.log(c.z); break; } } return c.n; } return 0; }",
        "class E extends D { e = 1; }\nexport function f(c: C): number { if (\"z\" in c) { if (c instanceof D) { if (c instanceof E) { console.log(c.e); } } return c.n; } return 0; }",
        "export function f(b: { readonly c: C }): number { if (\"z\" in b.c) { if (b.c instanceof D) { return b.c.z; } return b.c.n; } return 0; }",
    ] {
        accepted(&program(code));
    }
    // A member of a declared union is a type a value came at, by an
    // assignment or before the test, and a variable of no written type has
    // no other one.
    for (code, span) in [
        (
            "export function f(b: boolean, d: N, v: V): V { let x: N | V = v; if (b) { x = d; } else if (\"q\" in x) { console.log(1); } return x; }",
            "return",
        ),
        (
            "export function f(x: N | V): V { if (\"q\" in x) { console.log(1); } return x; }",
            "return",
        ),
        (
            "export function f(b: boolean, d: N, v: V): void { let x; if (b) { x = d; } else { x = v; } x.z = \"s\"; }",
            "x",
        ),
        // A view that a test left of one of its members.
        (
            "interface T { t: unknown }\nfunction isT(x: unknown): x is T { return true; }\ninterface P { v: string; a: number }\ninterface Q { v: string | null }\nexport function f(x: P | Q): void { if (\"a\" in x) { if (!isT(x)) { return; } } const y: Q = x; y.v = null; }",
            "x",
        ),
        // A view that a test on one way left, of a value that a test on the
        // other left at another one: the declared type is one type.
        (
            "function isT(m: { id: number }): m is { id: number; v: string } { return m.id === 1; }\nfunction isU(m: { id: number }): m is { id: number; v: string | null } { return m.id === 2; }\nexport function f(m: { id: number }): { id: number; v: string | null } | null { if (isT(m) || isU(m)) { return m; } return null; }",
            "m",
        ),
        (
            "class P extends C { v: string = \"k\"; }\nfunction isQ(x: C): x is C & { v: string | null } { return true; }\nexport function f(x: C): void { if (x instanceof P) { x.n; } else if (!isQ(x)) { return; } const y: { v: string | null } = x; y.v = null; }",
            "x",
        ),
        (
            "class P extends C { v: string = \"k\"; }\nfunction isQ(x: C): x is C & { v: string | null } { return true; }\nexport function f(x: C | null): void { if (x instanceof P) { x.n; } else if (x === null || !isQ(x)) { return; } const y: { v: string | null } = x; y.v = null; }",
            "x",
        ),
        (
            "function isT(m: object): m is { v: string } { return true; }\nfunction isU(m: object): m is { v: string | null } { return true; }\nexport function f(m: object): { v: string | null } | null { if (isT(m) || isU(m)) { return m; } return null; }",
            "m",
        ),
        // The same test at two places, of a value held at the view kept at
        // one of them only.
        (
            "export function f(c: C, b: boolean): { z: unknown } | null { if (b) { if (!(\"z\" in c)) { return null; } if (c instanceof D) { console.log(1); } } else if (!(c instanceof D)) { return null; } return c; }",
            "c",
        ),
        // A test that leaves a member the type had, of a value held at
        // another.
        (
            "interface K { id: number; v: string | null }\ninterface M { id: number; v: string }\ninterface W { id: number; w: number }\nfunction isK(x: { id: number }): x is K { return x.id === 2; }\nfunction isM(x: { id: number }): x is M { return x.id < 3; }\nfunction isW(x: { id: number }): x is W { return x.id === 1; }\nexport function f(x: { id: number }): K | null { if (x.id === 5) { if (!isK(x)) { return null; } } else { if (isK(x)) { if (!isM(x)) { return null; } } else if (!isW(x)) { return null; } if (!isM(x)) { return null; } } return x; }",
            "x",
        ),
        // An assignment on a way, after the test, or to the start of a loop.
        (
            "export function f(q: C, r: C, b: boolean): number { let c = q; if (\"z\" in c) { if (b) { c = r; if (!(c instanceof D)) { return 1; } } return c.n; } return 0; }",
            "c",
        ),
        (
            "export function f(q: C, r: C): number { let c = q; let i = 0; if (!(\"z\" in c)) { return 0; } while (i < 3) { i++; c = r; if (!(c instanceof D)) { return 1; } } return c.n; }",
            "c",
        ),
    ] {
        rejected(&program(code), "TS2322", span, WRITABLE_MEMBER_INVARIANCE);
    }
    // More members, and more types, than are of use to a proof.
    let mut names = String::from("type L = \"l\"");
    let mut guard = String::from("type G = { id: number; v: string }");
    for at in 0..70 {
        let _ = write!(names, " | \"l{at}\"");
        let _ = write!(guard, " | {{ g{at}: number }}");
    }
    for (declared, left) in [
        ("{ id: number } | L", "{ id: number; v: string }"),
        ("{ id: number }", "G"),
    ] {
        let ours = ours(&program(&format!(
            "{names};\n{guard};\nfunction isT(m: unknown): m is {left} {{ return true; }}\nfunction isU(m: unknown): m is {{ id: number; v: string | null }} {{ return m === 2; }}\nexport function f(m: {declared}): {{ id: number; v: string | null }} | null {{ if (isU(m)) {{ if (isT(m)) {{ console.log(1); }} }} else if (!isT(m)) {{ return null; }} if (typeof m === \"string\" || !(\"v\" in m)) {{ return null; }} return m; }}"
        )));
        assert!(
            ours.iter()
                .any(|diagnostic| diagnostic.rule == Some(WRITABLE_MEMBER_INVARIANCE)),
            "{declared}: {ours:#?}"
        );
    }
}

/// A value not known beside another is of weight only where a function written
/// at that place makes a value, which its type may stand for.
#[test]
fn an_unknown_function_beside_another_value_hides_what_it_may_be() {
    let program = |code: &str| {
        made(&format!(
            "type N = (n: number) => number;\ntype G = () => {{ v: string }};\nclass C {{ n = 1; go(): number {{ return this.n; }} }}\nconst mk = () => ({{ v: \"a\" }});\n{code}"
        ))
    };
    for code in [
        "function f(p: N, q: N): { a: () => V; b: N } { return { a: () => ({ v: \"a\" }), b: flag ? p : q }; }",
        "function f(p: N, q: N): { a: () => V; b: N[] } { return { a: mk, b: [p, q] }; }",
        "function f(p: C, q: C): { a: () => V; b: C[] } { return { a: mk, b: [p, q] }; }",
        "function f(p: { h: N }): { a: () => V; h: N } { return { ...p, a: mk }; }",
        // (The function written there gives a primitive.)
        "function f(p?: N): { a: () => V; b: N } { return { a: mk, b: p ?? ((n) => n) }; }",
        "function pair<T>(t: T, u: T) { return [t, u]; }\nconst x: { a: () => V; b: (t: number, u: number) => number[] } = { a: mk, b: pair };",
        "function f<T extends { n: number }>(t: T): { a: () => V; b: { id: number } } { return { a: mk, b: { id: 1, ...t } }; }",
    ] {
        accepted(&program(code));
    }
    for (code, span) in [
        (
            "function f(g: G): (() => V)[] { return [mk, g]; }",
            "return",
        ),
        (
            "function f(o: { h: G }): { h: () => V }[] { return [{ h: mk }, o]; }",
            "return",
        ),
        (
            "function f(p: { h: G }): { a: () => V } { const x: { a: () => V } = { a: mk, ...p }; return x; }",
            "a",
        ),
        (
            "type F = typeof mk;\nfunction pair<T>(t: T, u: T) { return [t, u]; }\nconst x: { a: () => V; b: (t: F, u: F) => object[] } = { a: mk, b: pair };",
            "a",
        ),
    ] {
        rejected(&program(code), "TS2322", span, WRITABLE_MEMBER_INVARIANCE);
    }
    // Each of the two is refused, one a literal's.
    for code in [
        "function f(g: G): (() => () => V)[] { return [() => mk, () => g]; }",
        "function f(o: { h: G }): { h: () => V }[] { return [{ h: () => ({ v: \"a\" }) }, { ...o }]; }",
    ] {
        let ours = ours(&program(code));
        assert_eq!(ours.len(), 2, "{code}: {ours:#?}");
        assert!(
            ours.iter()
                .all(|diagnostic| diagnostic.rule == Some(WRITABLE_MEMBER_INVARIANCE)),
            "{code}: {ours:#?}"
        );
    }
}

/// A name, a member or a returned argument whose type names another function
/// than its value is of that type alone.
#[test]
fn a_value_seen_at_another_function_s_type_is_not_that_function() {
    let program = |code: &str| {
        made(&format!(
            "const held: O = {{ o: {{ v: \"k\" }} }};\nconst strict: {{ o: {{ v: string }} }} = {{ o: {{ v: \"k\" }} }};\nconst mk = () => ({{ o: {{ v: \"a\" }} }});\ntype F = typeof mk;\nfunction isF(f: unknown): f is F {{ return typeof f === \"function\"; }}\nfunction asF(f: unknown): asserts f is F {{ if (!isF(f)) {{ throw new Error(\"f\"); }} }}\nfunction isH(f: unknown): f is {{ h: F }} {{ return f !== null; }}\nfunction id<T>(t: T): T {{ return t; }}\nfunction first<T>(t: T, u: T): T {{ return t; }}\nfunction either<T>(t: T, u: T, w: T): T {{ return flag ? t : u; }}\nclass U {{ first<T>(t: T, u: T): T {{ return t; }} }}\nconst h = () => strict as unknown;\nconst api = {{ h, mk }};\ntype G = () => {{ o: {{ v: string }} }};\n{code}\nheld;"
        ))
    };
    for value in [
        "id<F>(g)",
        "first(g, mk)",
        "new U().first(g, mk)",
        "either(g, g, mk)",
    ] {
        let ours = ours(&program(&format!(
            "export function f(g: G): {{ a: () => O; b: () => O }} {{ return {{ a: mk, b: {value} }}; }}"
        )));
        assert!(
            ours.iter()
                .any(|diagnostic| diagnostic.rule == Some(WRITABLE_MEMBER_INVARIANCE)),
            "{value}: {ours:#?}"
        );
    }
    for body in [
        "if (isF(h)) { return { a: mk, b: h }; } return null;",
        "if (isF(h)) { const k = h; return { a: mk, b: k }; } return null;",
        "asF(h); return { a: mk, b: h };",
        "return isF(h) ? { a: mk, b: h } : null;",
        "if (isH(api)) { return { a: mk, b: api.h }; } return null;",
    ] {
        let ours = ours(&program(&format!(
            "export function f(): {{ a: () => O; b: () => O }} | null {{ {body} }}"
        )));
        assert!(
            ours.iter()
                .any(|diagnostic| diagnostic.rule == Some(WRITABLE_MEMBER_INVARIANCE)),
            "{body}: {ours:#?}"
        );
    }
    // Each at its own type.
    for value in [
        "id(mk)",
        "id(() => ({ o: { v: \"b\" } }))",
        "first(mk, mk)",
        "either(mk, () => ({ o: { v: \"c\" } }), mk)",
        "api.mk",
    ] {
        accepted(&program(&format!(
            "const x: {{ b: () => O }} = {{ b: {value} }};\nx;"
        )));
    }
}

/// A walk back from a join takes no type that an unfinished analysis of a loop
/// gave a point for one the value was held at.
#[test]
fn a_join_after_an_assignment_in_a_loop_notes_what_it_drops() {
    let program = |code: &str| {
        format!(
            "interface K {{ id: number; v: string | null }}\ninterface M {{ id: number; v: string }}\ninterface W {{ id: number; w: number }}\nfunction isK(x: {{ id: number }}): x is K {{ return x.id === 2; }}\nfunction isM(x: {{ id: number }}): x is M {{ return x.id < 3; }}\nfunction isW(x: {{ id: number }}): x is W {{ return x.id === 1; }}\nlet turns = 0;\nfunction more(): boolean {{ turns = turns + 1; return turns < 3; }}\nconst none: number[] = [];\n{code}\n"
        )
    };
    let in_loop = |read: &str| {
        program(&format!(
            "export function f(q: K | W, r: K | W): K | null {{ let c: K | W = q; if (!isK(c)) {{ return null; }} while (more()) {{ if (isW(c)) {{ if (!isM(c)) {{ return null; }} }} if (turns === 2) {{ {read} }} if (none.length === 0) {{ c = r; }} }} return null; }}"
        ))
    };
    for code in [
        in_loop("return c;"),
        in_loop("const k: K = c; return k;"),
        program(
            "export function f(q: K | W, r: K | W) { let c: K | W = q; if (none.length > 0) { return null; } if (!isK(c)) { return null; } while (more()) { if (isW(c)) { } else { c = r; } } if (isW(c)) { if (!isM(c)) { return null; } } return c; }",
        ),
    ] {
        rejected(&code, "TS2322", "c", WRITABLE_MEMBER_INVARIANCE);
    }
    // A loop that assigns nothing gives each turn the value it was entered
    // with.
    accepted(&program(
        "export function f(q: K | W): K | null { const c: K | W = q; for (const n of none) { if (!isK(c)) { return null; } if (isM(c)) { console.log(1); } if (isM(c)) { console.log(2); } if (n > 1) { return c; } } return null; }",
    ));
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
        "let s: { a: 1 } = { a: 1 };\nconst t: { a: number } = s;\n",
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
            "interface Kennel {\n  pet: Animal;\n}\nlet dogs: { pet: Dog } = { pet: new Dog() };\nconst k: Kennel = dogs;\n",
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
function m(x: U): void { if (typeof x !== \"string\") { x.a.b = 1; } }
type Opt = { retry?: { max?: number; on?: (string | number)[] }; tags?: Record<string, string | number> };
function c(x: number | Opt): void {}
function xs(x: string | { xs: { v: string | number }[] }): void {}
";
    const INNER: &str = "const inner = { b: \"x\" };\nconst outer = { a: { b: \"x\" } };\nfunction mk(): { b: string } { return inner; }\nouter;\n";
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
    const RUN: &str = "function run(h: () => { v: string | null }): void { h().v = null; }
function all(h: () => (string | null)[]): void { h().push(null); }
function parts(h: () => { a?: number; b?: number }): void { h().a = 1; }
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

/// Views and values of the tests of what a call makes (I-878): `kept` and
/// `ks` are held elsewhere (a name read twice is, D-1234).
const MADE: &str = "type V = { v: string | null };
type O = { o: V };
const kept = { v: \"a\" };
const ks = [\"a\"];
const flag = ks.length > 0;
function run(h: () => V): void { h().v = null; }
function deep(h: () => O): void { h().o.v = null; }
kept;
";

fn made(rest: &str) -> String {
    format!("{MADE}{rest}\n")
}

#[test]
fn a_literal_nested_in_a_returned_literal_is_held_by_no_other() {
    // I-878: at any depth, of an object and an array, on each way out.
    for held in [
        "deep(() => ({ o: { v: \"a\" } }));",
        "deep(() => { return { o: { v: \"a\" } }; });",
        "const h: () => O = () => ({ o: { v: \"a\" } });",
        "const h: () => { l: V[] } = () => ({ l: [{ v: \"a\" }] });",
        "const h: () => (string | null)[][] = () => [[\"a\"]];",
        "const h: () => [V, number] = () => [{ v: \"a\" }, 1];",
        "const h: () => Record<string, V> = () => ({ a: { v: \"a\" }, c: { v: null } });",
        "const h: () => V | null = () => (flag ? { v: \"a\" } : null);",
        "const h: () => V | undefined = () => { if (flag) { return { v: \"a\" }; } return; };",
        "const h: () => V = () => (ks.push(\"b\"), { v: \"a\" });",
        "function mk() { return { o: { v: \"a\" } }; }\nconst h: () => O = mk;",
        "const mk = () => ({ o: { v: \"a\" } });\nconst h: () => O = mk;",
    ] {
        accepted(&made(held));
    }
    // A part something else holds, beside one that is made there.
    for (shared, at, row) in [
        (
            "deep(() => ({ o: kept }));",
            "o",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "const h: () => { o: V; p: V } = () => ({ o: { v: \"a\" }, p: kept });",
            "p",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "const h: () => { l: (string | null)[] } = () => ({ l: ks });",
            "l",
            ARRAY_INVARIANCE,
        ),
        (
            "const h: () => (string | null)[][] = () => [[\"a\"], ks];",
            "ks",
            ARRAY_INVARIANCE,
        ),
    ] {
        rejected(&made(shared), "TS2322", at, row);
    }
}

/// A function written at a site beside a long table that a name holds.
static TABLE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let mut table = String::from("const table = {");
    for at in 0..5000 {
        let _ = write!(table, " k{at}: \"a\",");
    }
    table.push_str(" };\nconst x: { t: { k0: string }; h: () => V } = { t: table, h: () => ({ v: \"a\" }) };\nx;");
    table
});

#[test]
fn a_call_s_result_is_held_by_its_site_where_the_function_makes_it() {
    // I-878: the library's array of what a callback makes, and a function
    // the callee surely is.
    for held in [
        "function f(bs: boolean[]): V[] { return bs.map((b) => ({ v: \"a\" })); }",
        "function f(bs: boolean[]): V[] { return bs.map((b) => (b ? { v: \"a\" } : { v: null })); }",
        "function f(bs: boolean[]): (V | null)[] { return bs.map((b) => { if (b) { return { v: \"a\" }; } return null; }); }",
        "function f(bs: boolean[]): O[] { return bs.map((b) => ({ o: { v: \"a\" } })); }",
        "function f(bs: boolean[]): (string | null)[] { return bs.map((b) => \"a\"); }",
        "function f(bs: boolean[]): V[] { return bs.flatMap((b) => (b ? [{ v: \"a\" }] : [])); }",
        // One value, or a list of them (INT-545).
        "function f(bs: boolean[]): V[] { return bs.flatMap((b) => ({ v: \"a\" })); }",
        "function f(bs: boolean[]): V[] { return bs.flatMap((b) => (b ? [{ v: \"a\" }, { v: \"b\" }] : { v: \"c\" })); }",
        "function f(bs: boolean[]): (string | null)[] { return bs.flatMap((b) => \"a\"); }",
        "function f(bs: boolean[], r: readonly string[]): (string | null)[] { return bs.flatMap(() => r); }",
        // The pairs of `Object.entries` (INT-545, D-2031).
        "function f(r: Record<string, string>): [string, unknown][] { return Object.entries(r); }",
        "const x: [string, string | null][] = Object.entries({ a: \"b\", c: \"d\" });",
        "const x: { l: [string, string | number][] } = { l: [...Object.entries({ a: \"b\" }), [\"c\", 1]] };",
        "function f(r: Record<string, string>): (string | null)[] { return Object.values(r); }",
        "function f(r: Record<string, string>): [string, unknown][] { return Object.entries(r).filter(([k, v]) => k !== v); }",
        "function f(r: Record<string, string>): [string, unknown][] { return Object.entries(r).filter((p, i) => p[0] !== \"x\" && i > 0); }",
        "function f(r: Record<string, string>): [string, unknown][] { return Object.entries(r).toSorted(([a], [b]) => a.length - b.length); }",
        // Each element is one that a single place takes: an argument by a spread,
        // a loop's variable, a callback's parameter, what `find` gives.
        "function f(r: Record<string, string>): unknown { const all: [string, unknown][] = []; all.push(...Object.entries(r)); all.unshift([\"a\", 1], ...Object.entries(r)); return all; }",
        "function f(r: Record<string, string>): unknown { const all: [string, unknown][] = []; for (const e of Object.entries(r)) { all.push(e); } return all; }",
        "function f(r: Record<string, string>): unknown { const all: [string, unknown][] = []; Object.entries(r).forEach((e) => { all.push(e); }); Object.entries(r).forEach((e, i) => all.push(e)); return all; }",
        "function f(r: Record<string, string>): [string, unknown] | undefined { return Object.entries(r).find(([k]) => k === \"a\"); }",
        "function f(r: Record<string, string>): [string, unknown] | undefined { for (const e of Object.entries(r)) { return e; } return undefined; }",
        "function f(r: Record<string, string>): string { return JSON.stringify([[\"h\", 1], ...Object.entries(r)]); }",
        "const all: V[] = [];\nall.push(...ks.map((k) => ({ v: k })));\nfor (const e of ks.map((k) => ({ v: k }))) { all.push(e); }\nconst last: V | undefined = ks.map((k) => ({ v: k })).pop();",
        "const all: V[] = [];\nconst made = ks.map((k) => ({ v: k }));\nmade.forEach((e) => { all.push(e); });",
        "function f(m: Map<string, string>): unknown { const all: [string, unknown][] = []; for (const e of m) { all.push(e); } all.push(...m); return all; }",
        "function f(bs: boolean[]): V[] { return bs.map((b) => ({ v: \"a\" })).filter(({ v }) => v !== \"b\"); }",
        "function f(bs: boolean[]): [V, string][] { return bs.map((b): [{ v: string }, string] => [{ v: \"a\" }, \"b\"]).filter(([{ v }, , ]) => v !== \"b\"); }",
        "const x: V[] = Array.from({ length: 2 }, () => ({ v: \"a\" }));",
        "function f(bs: boolean[]): O[] { return bs.filter((b) => b).map((b) => ({ o: { v: \"a\" } })).slice(0, 2); }",
        "function f(bs: boolean[]): V[] { return bs.map((b) => ({ v: \"a\" })).filter((x) => x.v !== \"b\"); }",
        "const x: { l: V[] } = { l: ks.map((k) => ({ v: k })) };",
        "const x: V[] = [...ks.map((k) => ({ v: k })), { v: null }];",
        "const x: (string | null)[] = \"a,b\".split(\",\");",
        "const mk = (k: string) => ({ v: k });\nconst x: V[] = ks.map(mk);",
        "function mk() { return { o: { v: \"a\" } }; }\nconst x: O = mk();",
        "const x: V = (() => ({ v: \"a\" }))();",
        "const api = { mk() { return { v: \"a\" }; } };\nconst x: V = api.mk();",
        "const api = { ...{ q: 1 }, mk() { return { v: \"a\" }; } };\nconst x: V = api.mk();",
        "let mk = () => ({ v: \"a\" });\nconst x: V = mk();\nrun(mk);",
        "class C { mk() { return { v: \"a\" }; } }\nclass D extends C { override mk() { return super.mk(); } go(): V { return super.mk(); } }",
        "const t: [string, string] = [\"a\", \"b\"];\nconst x: V[] = t.map((k) => ({ v: k }));",
        "function f<T extends string[]>(t: T, r: readonly string[]): V[] { return flag ? t.map((k) => ({ v: k })) : r.map((k) => ({ v: k })); }",
        "function f<T extends string>(t: T): (string | null)[] { return t.split(\",\"); }",
        // (However long a table of data beside it is.)
        TABLE.as_str(),
        "class C { m() { return { v: \"a\" }; } }\nconst x: V = new C().m();",
        "function mk<T>(t: T) { return { v: t }; }\nconst x: V = mk(\"a\".trim());",
    ] {
        accepted(&made(held));
    }
    // (The array is the site's own, its elements are not.)
    for (shared, at, row) in [
        (
            "const x: V[] = ks.map((k) => kept);",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "const x: V[] = ks.map((k) => (flag ? kept : { v: \"a\" }));",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "const all: { v: string }[] = [];\nconst x: V[] = ks.map((k) => { const m = { v: k }; all.push(m); return m; });",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "let last = kept;\nconst x: V[] = ks.map((k) => (last = { v: k }));",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "const all: { v: string }[] = [];\nconst x: V[] = ks.map((k) => ({ v: k })).filter((m) => all.push(m) > 0);",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "const all: { v: string }[] = [];\nconst x: O[] = ks.map((k) => ({ o: { v: k } })).filter((m) => all.push(m.o) > 0);",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "const x: V[] = [kept].slice();",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            "function mk() { return { o: kept }; }\nconst x: O = mk();",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        ),
    ] {
        rejected(&made(shared), "TS2322", at, row);
    }
}

#[test]
fn a_function_s_type_tells_its_returns_only_where_no_other_stands_for_it() {
    // The type is the one of the function written there, the value another
    // function, which returns what something else holds.
    const OTHER: &str = "const other = () => kept;\n";
    for (another, at) in [
        (
            "let mk = () => ({ v: \"a\" });\nmk = other;\nrun(mk);",
            "mk",
        ),
        (
            "const api = { mk: () => ({ v: \"a\" }) };\napi.mk = other;\nrun(api.mk);",
            "api.mk",
        ),
        (
            "const api = { mk: () => ({ v: \"a\" }) };\napi[\"mk\"] = other;\nrun(api.mk);",
            "api.mk",
        ),
        (
            "class C { mk = () => ({ v: \"a\" }); }\nconst c = new C();\nc.mk = other;\nrun(c.mk);",
            "c.mk",
        ),
        (
            "const all = [() => ({ v: \"a\" })];\nall[0] = other;\nconst h = all[0];\nif (h) { run(h); }",
            "h",
        ),
        (
            "const mk = () => ({ v: \"a\" });\nlet h = mk;\nh = other;\nrun(h);",
            "h",
        ),
        (
            "const mk = () => ({ v: \"a\" });\nfunction go(h: typeof mk): void { run(h); }\ngo(other);",
            "h",
        ),
        (
            "function go(h = () => ({ v: \"a\" })): void { run(h); }\ngo(other);",
            "h",
        ),
    ] {
        rejected(
            &made(&format!("{OTHER}{another}")),
            "TS2345",
            at,
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
    let method = "class C { m() { return { v: \"a\" }; } }\nclass D extends C { m() { return kept; } }\nconst c: C = new D();\nconst x: V = c.m();";
    rejected(&made(method), "TS2322", "x", WRITABLE_MEMBER_INVARIANCE);
    // Never written, or read for a part of its type.
    for held in [
        "const api = { mk: () => ({ v: \"a\" }) };\nrun(api.mk);",
        "class C { mk = () => ({ v: \"a\" }); }\nrun(new C().mk);",
        "const mk = () => ({ v: \"a\" });\ntype R = ReturnType<typeof mk>;\nconst r: R = { v: \"b\" };\nrun(mk);",
        "let h: () => V = () => ({ v: \"a\" });\nh = () => ({ v: null });\nrun(h);",
    ] {
        accepted(&made(held));
    }
}

/// `rest` after another function of the type of those that make a value, and
/// a class of such a member and method.
fn beside_another(rest: &str) -> String {
    const OTHER: &str = "const other = () => kept;\nclass A { z = 1; mk = () => ({ v: \"a\" }); m() { return { v: \"a\" }; } }\n";
    made(&format!("{OTHER}{rest}"))
}

/// A call is followed where its callee surely is the function: not where a
/// receiver's type alone tells the method, which another value may have.
#[test]
fn a_call_s_result_is_another_s_where_the_callee_may_be_another_function() {
    for (another, at) in [
        // A union's member, and views of the class by its members.
        (
            "class B { m() { return kept; } }\nfunction f(x: A | B): V { return x.m(); }",
            "return",
        ),
        (
            "class B { m() { return kept; } }\nfunction f<T extends A | B>(x: T): V { return x.m(); }",
            "return",
        ),
        (
            "function f(x: A | { q: 1; m(): { v: string } }): V { return x.m(); }",
            "return",
        ),
        (
            "const i: Pick<A, \"m\"> = { m: () => kept };\nconst x: V = i.m();",
            "x",
        ),
        (
            "interface I extends A { q: number }\nfunction f(i: I): V { return i.m(); }",
            "return",
        ),
        ("function f(a: A): V { return a.m(); }", "return"),
        (
            "function f(a: Pick<A, \"mk\">): V[] { return ks.map(a.mk); }",
            "return",
        ),
        // A subclass that writes the member by another form.
        (
            "class D extends A { override [\"m\"]() { return kept; } }\nclass E extends A { k(): V { return this.m(); } }",
            "return",
        ),
        (
            "class D extends A { constructor(public override mk: () => { v: string }) { super(); } }\nclass E extends A { k(): V { return this.mk(); } }",
            "return",
        ),
        // A write by a key, and of a whole object.
        (
            "const api = { mk: () => ({ v: \"a\" }) };\nconst k: \"mk\" = \"mk\";\napi[k] = other;\nconst x: V = api.mk();",
            "x",
        ),
        (
            "const api = { mk: () => ({ v: \"a\" }) };\nfunction set<T, K extends keyof T>(o: T, k: K, v: T[K]): void { o[k] = v; }\nset(api, \"mk\", other);\nconst x: V = api.mk();",
            "x",
        ),
        (
            "const api = { mk: () => ({ v: \"a\" }) };\nObject.assign(api, { mk: other });\nconst x: V = api.mk();",
            "x",
        ),
        (
            "const api = { mk: () => ({ v: \"a\" }) };\nconst o = { mk: other };\nObject.assign(api, o);\nconst x: V = api.mk();",
            "x",
        ),
        // A value the literal itself gives after the function's.
        (
            "const k: string = \"mk\";\nconst api = { mk: () => ({ v: \"a\" }), [k]: other };\nconst x: V = api.mk();",
            "x",
        ),
        (
            "const rest: { [n: string]: () => { v: string } } = { mk: other };\nconst api = { mk: () => ({ v: \"a\" }), ...rest };\nconst x: V = api.mk();",
            "x",
        ),
        // A name that is no `const` of the function, or has its own type.
        (
            "const mk: () => { v: string } = () => ({ v: \"a\" });\nconst x: V = mk();",
            "x",
        ),
        (
            "let mk = () => ({ v: \"a\" });\nmk = other;\nconst x: V = mk();",
            "x",
        ),
    ] {
        rejected(
            &beside_another(another),
            "TS2322",
            at,
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
    // Another member of the class, of a name that is computed.
    rejected_with(
        &beside_another(
            "const k: string = \"mk\";\nclass C { mk() { return { v: \"a\" }; } [k]() { return kept; } }\nconst x: V = new C().mk();",
        ),
        &[
            error("TS2322", "x", WRITABLE_MEMBER_INVARIANCE),
            error("STC0025", "[k]", "not-lowered"),
        ],
    );
}

/// The same where the lowering or the syntax gate refuses the program too,
/// and beside more functions than a question follows.
#[test]
fn a_callee_that_another_construct_gives_is_not_followed() {
    // A `let` that is assigned through its namespace.
    rejected_with(
        &beside_another(
            "namespace N { export let mk = () => ({ v: \"a\" }); export function go(): void { const x: V = mk(); x; } }\nN.mk = other;",
        ),
        &[
            error("TS2322", "x", WRITABLE_MEMBER_INVARIANCE),
            error("STC0006", "namespace N", "feature:namespaces"),
        ],
    );
    // A subclass of another class than its base's name tells.
    for another in [
        "class C { mk() { return { v: \"a\" }; } }\nclass D extends C { override mk() { return kept; } }\nconst B: typeof C = D;\nclass E extends B { }\nconst x: V = new E().mk();",
        "class C { mk() { return { v: \"a\" }; } }\nclass D extends C { override mk() { return kept; } }\nconst B: typeof C = D;\nclass E extends B { go(): void { const x: V = super.mk(); x; } }",
    ] {
        rejected_with(
            &beside_another(another),
            &[
                error("TS2322", "x", WRITABLE_MEMBER_INVARIANCE),
                error("STC0058", "typeof C", "feature:class-values"),
                error("STC0058", "D", "feature:class-values"),
            ],
        );
    }
    // Another instance than the class's own, which its constructor gives.
    rejected_with(
        &beside_another(
            "class C { constructor(o?: C) { if (o) { return o; } } mk() { return { v: \"a\" }; } }\nclass D extends C { override mk() { return kept; } }\nconst d: C = new D();\nconst x: V = new C(d).mk();",
        ),
        &[
            error("TS2322", "x", WRITABLE_MEMBER_INVARIANCE),
            error("STC0025", "return o;", "not-lowered"),
        ],
    );
    // A table of more functions than a site's question follows: the arrow
    // beside it is not told from the table's (I-878).
    let mut table = String::from("const table = {");
    for at in 0..5000 {
        let _ = write!(table, " k{at}: () => 1,");
    }
    table.push_str(" };\nconst x: { t: { k0: () => number }; h: () => V } = { t: table, h: () => ({ v: \"a\" }) };\nx;");
    rejected(&made(&table), "TS2322", "h", WRITABLE_MEMBER_INVARIANCE);
}

/// A call that gives back its argument, at the type parameter of its
/// result, makes no value: the argument is followed. Not one that may give
/// another value of that type, or write a member of it.
#[test]
fn a_call_that_gives_back_its_argument_is_followed_to_it() {
    const PASSES: &str = "const other = () => kept;\nfunction id<T>(t: T): T { return t; }\nfunction two<T>(t: T, u: T): T { return flag ? t : u; }\nfunction fail(): never { throw new Error(\"x\"); }\nfunction later<T>(t: T, n = 1): T { n; return t; }\nfunction opt<T>(t: T, u?: T): T { return u ?? t; }\n";
    for held in [
        "const h: () => V = id(() => ({ v: \"a\" }));",
        "const f = () => ({ v: \"a\" });\nconst h: () => V = id(f);",
        "const h: () => V = two(() => ({ v: \"a\" }), () => ({ v: \"b\" }));",
        "const h: () => V = opt(() => ({ v: \"a\" }));",
        "function log<T>(n: string, t: T): T { n; return t; }\nconst h: () => V = log(\"n\", () => ({ v: \"a\" }));",
        "const h = flag ? () => ({ a: () => \"x\" }) : id(() => ({ a: () => \"y\" }));",
        "const h = [() => ({ a: () => \"x\" }), id(() => ({ a: () => \"y\" }))];",
        // A parameter with a default beside it, a name of the parameter, and
        // a call within another.
        "const h: () => V = later(() => ({ v: \"a\" }));",
        "function named<T>(t: T): T { const u = t; return u; }\nconst h: () => V = named(() => ({ v: \"a\" }));",
        "const h: () => V = id(id(() => ({ v: \"a\" })));",
        // No value is of `never`.
        "const h: () => V = flag ? () => ({ v: \"a\" }) : () => null!;",
        "const h: () => V = flag ? fail : () => ({ v: \"a\" });",
    ] {
        accepted(&made(&format!("{PASSES}{held}")));
    }
    for (kept, at) in [
        ("const h: () => V = id(other);", "h"),
        ("const h: () => V = two(() => ({ v: \"a\" }), other);", "h"),
        ("const h: () => V = opt(() => ({ v: \"a\" }), other);", "h"),
        // One that it assigns, takes from a call, asserts, or defaults.
        (
            "function set<T>(t: T, u: T): T { t = u; return t; }\nconst h: () => V = set(() => ({ v: \"a\" }), other);",
            "h",
        ),
        (
            "function run2<T>(t: T, u: () => T): T { return flag ? t : u(); }\nconst h: () => V = run2(() => ({ v: \"a\" }), () => other);",
            "h",
        ),
        (
            "const last: unknown = other;\nfunction as<T>(t: T): T { t; return last as T; }\nconst h: () => V = as(() => ({ v: \"a\" }));",
            "h",
        ),
        // A default that assigns the parameter, or stands for it.
        (
            "function late<T>(t: T, n = (t = other as unknown as T, 1)): T { n; return t; }\nconst h: () => V = late(() => ({ v: \"a\" }));",
            "h",
        ),
        (
            "function some<T>(t: T = other as unknown as T): T { return t; }\nconst h: () => V = some<() => { v: string }>();",
            "h",
        ),
        ("const h: () => V = id(id(other));", "h"),
        // A member that its body writes.
        (
            "function put<T extends { f: () => { v: string } }>(t: T): T { t.f = other; return t; }\nconst h: () => V = put({ f: () => ({ v: \"a\" }) }).f;",
            "h",
        ),
    ] {
        rejected(
            &made(&format!("{PASSES}{kept}")),
            "TS2322",
            at,
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
}

/// What stands beside a function is asked for the functions it may be, by
/// its distinct types and whatever number of members of primitives it has.
#[test]
fn a_value_of_many_members_beside_a_function_is_asked_for_its_functions() {
    let members = |count: usize, value: &dyn Fn(usize) -> String| {
        let mut members = String::new();
        for at in 0..count {
            let _ = write!(members, "p{at}: {}, ", value(at));
        }
        members
    };
    let numbers = members(200, &|at| at.to_string());
    let objects = members(200, &|at| format!("{{ q{at}: {at} }}"));
    for of in [&numbers, &objects] {
        accepted(&made(&format!(
            "const context = {{ {of} }};\nconst x: {{ c: {{ readonly p0: unknown }}; h: () => V }} = {{ c: context, h: () => ({{ v: \"a\" }}) }};"
        )));
        accepted(&made(&format!(
            "const defaults = {{ v: \"d\", {of} }};\nconst h: () => V = () => ({{ ...defaults, v: \"a\" }});"
        )));
        // One of them is the function that returns what is held.
        rejected(
            &made(&format!(
                "const context = {{ {of} h: () => kept }};\nconst x: {{ c: {{ h: () => V }} }} = {{ c: context }};"
            )),
            "TS2322",
            "c",
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
}

/// A generic type is asked as it is declared, with its type arguments: no
/// instance is made of it, as each may name a further one.
#[test]
fn an_endless_generic_type_beside_a_function_is_asked_once() {
    let beside = |types: &str, of: &str| {
        made(&format!(
            "{types}\nexport function f(c: {of}): void {{ const x: {{ c: {of}; h: () => V }} = {{ c, h: () => ({{ v: \"a\" }}) }}; x; }}"
        ))
    };
    for (types, of) in [
        (
            "interface L<T> { next: L<T[]>; other: L<{ o: T }> }",
            "L<number>",
        ),
        (
            "interface Stream<T> { batches(): Stream<T[]>; pairs(): Stream<[T, T]>; map<U>(f: (t: T) => U): Stream<U> }",
            "Stream<number>",
        ),
        ("type R<T> = { t: T; next: R<T[]> | null };", "R<number>"),
        ("type R<T> = [T, R<T[]>] | null;", "R<number>"),
        (
            "class Link<T> { constructor(public t: T, public next: Link<T[]> | null) {} wrap(): Link<T[]> | null { return this.next; } }",
            "Link<number>",
        ),
        (
            "type D<T> = { readonly [K in keyof T]: D<T[K]> };\ninterface Cfg { a: { b: number }; own: Cfg }",
            "D<Cfg>",
        ),
        (
            "interface L<T extends string> { next: L<`${T}${T}`> }",
            "L<\"ab\">",
        ),
    ] {
        accepted(&beside(types, of));
    }
    // (The runtime has no such tuples and intersections yet: these are
    // refused for that alone.)
    for (types, of) in [
        (
            "interface L<T extends readonly unknown[]> { readonly next: L<readonly [...T, ...T]> }",
            "L<readonly [1, 2]>",
        ),
        (
            "interface A<T extends readonly unknown[]> { readonly next: A<readonly [...T, 1]>; readonly o: A<readonly [...T, 1?]> }",
            "A<readonly []>",
        ),
        (
            "interface Builder<T extends readonly unknown[]> { add<U>(u: U): Builder<readonly [...T, U]>; build(): T }",
            "Builder<readonly []>",
        ),
        (
            "interface L<T> { next: L<T & { x: T }> }",
            "L<{ y: number }>",
        ),
    ] {
        timed(&beside(types, of), |ours| {
            assert!(
                ours.iter().all(|diagnostic| matches!(
                    diagnostic.code.to_string().as_str(),
                    "STC0025" | "STC0006"
                )),
                "{types}: {ours:#?}"
            );
        });
    }
}

/// The walk back from a join asks each flow node once, and the points the
/// flow walk kept once a join.
#[test]
fn many_joins_that_drop_a_member_take_the_flow_walk_s_time() {
    let program = |count: usize| {
        let mut source = String::from(
            "class Base { k = 0; }\nclass S extends Base { s = 1; }\nclass C extends S { c = 1; }\nexport function f(x: Base | null, q: number): void {\n  if (x === null) { return; }\n",
        );
        for _ in 0..count {
            source.push_str("  if (q > 0) { if (q > 1) { if (!(x instanceof S)) { throw new Error(); } } else { if (!(x instanceof C)) { throw new Error(); } } }\n");
        }
        source.push_str("  x.k;\n}\n");
        source
    };
    let time = |count: usize| {
        timed(&program(count), |ours| {
            assert_eq!(ours.len(), 0, "{ours:#?}");
        })
    };
    let small = time(50);
    let large = time(300);
    // (The flow walk's own look-ups grow with the square.)
    assert!(
        large < small * 72 + Duration::from_millis(300),
        "{small:?} {large:?}"
    );
}

/// The functions that a generic type's members and its arguments name are
/// those of its value, whatever form it has.
#[test]
fn a_function_that_a_generic_type_holds_is_known_by_its_type_alone() {
    const TYPES: &str =
        "const other = () => kept;\nconst mk = () => ({ v: \"a\" });\ntype F = typeof mk;\n";
    for held in [
        "interface Box<T> { t: T }\nconst p: Box<F> = { t: other };",
        "interface Box { t: F }\ninterface Sub<T> extends Box { u: T }\nconst p: Sub<number> = { t: other, u: 1 };",
        "type Box<T> = { t: { u: T } };\nconst p: Box<F> = { t: { u: other } };",
        "type Box<T> = { [K in \"a\" | \"b\"]: T };\nconst p: Box<F> = { a: other, b: other };",
        "type Box<T> = { [K in keyof T]: T[K][] };\nconst p: Box<{ f: F }> = { f: [other] };",
        "class Box<T> { constructor(private t: T) {} get(): T { return this.t; } }\nconst p = new Box<F>(other);",
        "function box<T>(t: T) { return { t, q: [t] }; }\nconst p = box<F>(other);",
        "interface Box<T, K extends keyof T> { t: T[K] }\nconst p: Box<{ f: F }, \"f\"> = { t: other };",
        "type R<T> = [T, R<T> | null];\nconst p: R<F> = [other, null];",
        "const p: Partial<{ h: F }> = { h: other };",
        "const p: Record<string, F> = { h: other };",
        "const p: Pick<{ h: F }, \"h\"> = { h: other };",
        "const p: Map<string, F> = new Map([[\"h\", other]]);",
    ] {
        rejected(
            &made(&format!(
                "{TYPES}{held}\nconst x: {{ a: () => V; b: object }} = {{ a: mk, b: p }};\nx;"
            )),
            "TS2322",
            "a",
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
    accepted(&made(&format!(
        "{TYPES}interface Box<T> {{ u: string; t?: T }}\nconst p: Box<number> = {{ u: \"a\" }};\nconst x: {{ a: () => V; b: object }} = {{ a: mk, b: p }};\nx;"
    )));
    // A value of a type parameter that a key writes may be any function.
    for write in [
        "function set<T, K extends keyof T>(o: T, k: K, v: T[K]): void { o[k] = v; }\nset(api, \"mk\", other);",
        "function set<K extends string, F>(o: Record<K, F>, k: K, v: F): void { o[k] = v; }\nset<\"mk\", F>(api, \"mk\", other);",
    ] {
        rejected(
            &made(&format!(
                "{TYPES}const api = {{ mk: () => ({{ v: \"a\" }}) }};\n{write}\nconst x: V = api.mk();"
            )),
            "TS2322",
            "x",
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
}

/// A generic function that puts its argument in the literal it returns, a
/// class whose method does, and the functions the sites below give them.
const GENERIC_BOX: &str = "function box<T>(t: T) { return { t }; }";
const GENERIC_CLASS: &str =
    "class Held<T> { constructor(readonly t: T) {} get() { return { t: this.t }; } }";
const TWO_FUNCTIONS: &str =
    "const other = () => kept;\nconst mk = () => ({ v: \"a\" });\ntype F = typeof mk;\n";

/// A generic function whose result has one of its arguments beside another
/// value; its call, `_` being the argument; a function, and what is none.
const BESIDE: [(&str, &str, &str, &str); 6] = [
    (
        "function wrap<T>(t: T) { return flag ? { t } : { t, n: 1 }; }",
        "wrap(_)",
        "g",
        "1",
    ),
    (
        "function list<T>(t: T, u: T) { return [t, u]; }",
        "list(_, _)",
        "g",
        "1",
    ),
    (
        "function first<T>(t: T[], d: T) { return { t: t[0] ?? d }; }",
        "first([_], _)",
        "g",
        "1",
    ),
    (
        "function merge<T extends { n: number }, U extends { m: number } | { readonly g: object }>(t: T, u: U) { return { ...t, ...u }; }",
        "merge({ n: 1 }, _)",
        "{ g }",
        "{ m: 2 }",
    ),
    (
        "class Reg<T> { constructor(readonly t: T, readonly u: T) {} get() { return [this.t, this.u]; } }",
        "new Reg(_, _).get()",
        "g",
        "1",
    ),
    (
        "function box<T>(t: T) { return { t }; }",
        "flag ? box(_) : [0]",
        "g",
        "1",
    ),
];

/// A site that holds `mk` beside `value`, with `held` declared.
fn beside_a_function(held: &str, value: &str) -> String {
    made(&format!(
        "{TWO_FUNCTIONS}{held}\nfunction f(g: F): void {{\n  const x: {{ a: () => V; b: object }} = {{ a: mk, b: {value} }};\n  x;\n}}\nf(other);"
    ))
}

/// What a generic function puts in the literal it returns may be the function
/// that its call gives it, or its callers do.
#[test]
fn a_generic_function_s_literal_holds_what_its_call_gives() {
    for (held, value) in [
        (GENERIC_BOX, "box(g)"),
        (GENERIC_BOX, "box(box(g))"),
        (GENERIC_BOX, "[box(1), box(g)]"),
        ("const box = <T,>(t: T) => ({ t });", "box(g)"),
        (
            "function box<T>(t: T) { const q = t; return { t: q }; }",
            "box(g)",
        ),
        ("function box<T>(t: T) { return { t: [t] }; }", "box(g)"),
        (
            "function box<T>(t: () => T) { return { t: t() }; }",
            "box(() => g)",
        ),
        (
            "function box<T, K extends keyof T>(o: T, k: K) { return { t: o[k] }; }",
            "box({ t: g }, \"t\")",
        ),
        (
            "class Reg { box<T>(t: T) { return { t }; } }\nconst r = new Reg();",
            "r.box(g)",
        ),
        // Through another generic function, and one that calls itself.
        (
            "function box<T>(t: T) { return { t }; }\nfunction twice<U>(u: U) { return { t: box(u) }; }",
            "twice(g)",
        ),
        (
            "function box<T>(t: T, n: number): { t: T } { return n > 0 ? box(t, n - 1) : { t }; }",
            "box(g, 1)",
        ),
        // A function that the generic one returns.
        ("function out<T>(t: T) { return () => ({ t }); }", "out(g)"),
        // A type parameter of the class, by each receiver.
        (GENERIC_CLASS, "new Held(g).get()"),
        (
            &format!("{GENERIC_CLASS}\nconst h = new Held(other as F);\nconst n = new Held(1);"),
            "[n.get(), h.get()]",
        ),
    ] {
        rejected(
            &beside_a_function(held, value),
            "TS2322",
            "a",
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
}

/// And one that its call gives none holds none, nor one whose type parameter is
/// the place's too.
#[test]
fn a_generic_function_s_literal_beside_a_function_is_accepted() {
    for (held, value) in [
        (GENERIC_BOX, "box(1)"),
        (GENERIC_BOX, "box(box(\"a\"))"),
        (GENERIC_BOX, "box(() => 1)"),
        (GENERIC_CLASS, "new Held(1).get()"),
        (
            "function box<T>(t: T) { return { t }; }\nfunction twice<U>(u: U) { return { t: box(u) }; }",
            "twice(1)",
        ),
    ] {
        accepted(&beside_a_function(held, value));
    }
    // A value of a type parameter beside another, at one place.
    for (held, value, function, data) in BESIDE {
        accepted(&beside_a_function(held, &value.replace('_', data)));
        rejected(
            &beside_a_function(held, &value.replace('_', function)),
            "TS2322",
            "a",
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
    for around in [
        "function f<T>(t: T, u: T): { a: () => V; b: T } { return { a: () => ({ v: \"a\" }), b: flag ? t : u }; }\nf(1, 2);",
        "function f<T>(t: T, u: T): { a: () => V; b: T[] } { return { a: () => ({ v: \"a\" }), b: [t, u] }; }\nf(1, 2);",
        "function f<T extends object>(t: T, u?: T): { a: () => V; b: T } { return { a: () => ({ v: \"a\" }), b: u ?? t }; }\nf({});",
        "function f<T extends Record<string, unknown>>(t: T): { a: () => V } { return { ...t, a: () => ({ v: \"a\" }) }; }\nf({});",
    ] {
        accepted(&made(around));
    }
    // What is spread after a member may give it another value.
    rejected(
        &made(&format!(
            "{TWO_FUNCTIONS}function f<T extends Record<string, unknown>>(t: T): {{ a: () => V }} {{ const x: {{ a: () => V }} = {{ a: mk, ...t }}; return x; }}\nf({{ a: other }});"
        )),
        "TS2322",
        "a",
        WRITABLE_MEMBER_INVARIANCE,
    );
    // A type parameter around the site has the same type at the place.
    accepted(&made(&format!(
        "{TWO_FUNCTIONS}function f<T>(t: T): {{ a: () => V; b: {{ t: T }} }} {{ const g = () => ({{ t }}); return {{ a: mk, b: g() }}; }}\nf(1);"
    )));
    // A function that is itself the value is given what the place's type says.
    let uncalled = |place: &str| {
        made(&format!(
            "{TWO_FUNCTIONS}{GENERIC_BOX}\nconst x: {{ a: () => V; b: {place} }} = {{ a: mk, b: box }};\nx;"
        ))
    };
    rejected(
        &uncalled("(t: F) => object"),
        "TS2322",
        "a",
        WRITABLE_MEMBER_INVARIANCE,
    );
    accepted(&uncalled("(t: number) => object"));
    accepted(&made(&format!(
        "{TWO_FUNCTIONS}const p: object = {{ t: other }};\nconst x: {{ a: () => V; b: object }} = {{ a: mk, b: p }};\nx;"
    )));
    accepted(&uncalled("(t: () => number) => object"));
}

/// The type of a method of the library's names no array: another function
/// may be typed by it.
#[test]
fn a_function_typed_by_a_librarys_method_makes_no_array() {
    for (another, at) in [
        (
            "const keep: string[] = [\"k\"];\nconst src: { slice: string[][\"slice\"] } = { slice: () => keep };\nconst x: (string | null)[] = src.slice();",
            "x",
        ),
        (
            "const keep: string[] = [\"k\"];\nconst src: Pick<string[], \"slice\"> = { slice: () => keep };\nconst x: (string | null)[] = src.slice();",
            "x",
        ),
        (
            "class L { items: string[] = [\"k\"]; slice: string[][\"slice\"] = () => this.items; }\nconst x: (string | null)[] = new L().slice(0);",
            "x",
        ),
        (
            "const keep: string[] = [\"k\"];\ninterface Src { split: string[\"split\"] }\nfunction f(s: Src): void { const x: (string | null)[] = s.split(\",\"); x; }\nf({ split: () => keep });",
            "x",
        ),
    ] {
        rejected(&made(another), "TS2322", at, ARRAY_INVARIANCE);
    }
}

/// A callback that reads a primitive of its element follows no value for it: each
/// array of a large table, and each link of a long chain, takes the steps that it took.
#[test]
fn a_primitive_read_of_an_element_takes_no_step_of_what_gives_it() {
    let entry = "ks.map((k) => ({ v: k })).map((q) => ({ v: q.v }))";
    let table = format!("{entry},\n").repeat(1_000);
    accepted(&beside_another(&format!("const x: V[][] = [\n{table}];")));
    let table = format!("...{entry},\n").repeat(1_000);
    accepted(&beside_another(&format!("const x: V[] = [\n{table}];")));
    let chain = "\n.map((q) => ({ v: q.v }))".repeat(800);
    accepted(&beside_another(&format!(
        "const x: V[] = ks.map((k) => ({{ v: k }})){chain};"
    )));
    let chain = "\n.filter((q) => q.v !== \"\").map((q) => ({ v: q.v }))".repeat(480);
    accepted(&beside_another(&format!(
        "const x: V[] = ks.map((k) => ({{ v: k }})){chain};"
    )));
}

/// An element that each step gives is the one place's that takes it, where that is
/// all that has it (INT-545, D-2031): not where two places take it, where a function
/// within runs later, or where the array is not made there.
#[test]
fn an_element_that_another_place_has_is_not_the_place_s_that_takes_it() {
    for (another, at) in [
        (
            "const all: V[] = [];\nconst mine: { v: string }[] = [];\nfor (const e of ks.map((k) => ({ v: k }))) { mine.push(e); all.push(e); }",
            "e",
        ),
        (
            "const all: V[] = [];\nfor (const e of ks.map((k) => kept)) { all.push(e); }",
            "e",
        ),
        (
            "const all: V[] = [];\nconst made = ks.map((k) => ({ v: k }));\nfor (const e of made) { all.push(e); }\nmade;",
            "e",
        ),
        (
            "const all: V[] = [];\nks.map((k) => ({ v: k })).forEach((e) => { const g = () => { all.push(e); }; g(); });",
            "e",
        ),
        (
            "const all: V[] = [];\nlet mine: { v: string }[] = [];\nks.map((k) => ({ v: k })).forEach((e, i, a) => { mine = a; all.push(e); });",
            "e",
        ),
        (
            "const all: V[] = [];\nconst mine: { v: string }[] = [];\nmine.forEach((e) => { all.push(e); });",
            "e",
        ),
        (
            "const all: V[] = [];\nconst mine: { v: string }[] = [];\nall.push(...mine);",
            "...mine",
        ),
        (
            "const all: V[] = [];\nall.push(...ks.map((k) => kept));",
            "...ks.map((k) => kept)",
        ),
        (
            "const all: V[] = [];\nconst made = ks.map((k) => ({ v: k }));\nall.push(...made);\nmade;",
            "...made",
        ),
        (
            "const mine: { v: string }[] = [];\nconst x: V | undefined = mine.find((e) => e.v === \"a\");",
            "x",
        ),
        (
            "const mine: { v: string }[] = [];\nconst x: V | undefined = ks.map((k) => ({ v: k })).find((e) => mine.push(e) > 0);",
            "x",
        ),
        (
            "const made = ks.map((k) => ({ v: k }));\nconst x: V | undefined = made.at(0);\nmade;",
            "x",
        ),
        (
            "const r: Record<string, { v: string }> = { a: kept };\nconst all: [string, V][] = [];\nall.push(...Object.entries(r));",
            "...Object.entries(r)",
        ),
    ] {
        // (An argument's error has a code of its own.)
        let code = if at == "x" { "TS2322" } else { "TS2345" };
        rejected(
            &beside_another(another),
            code,
            at,
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
}

/// What a call makes is another's where the function or a callback keeps it;
/// and it is the site's where nothing does.
#[test]
fn a_call_s_result_is_another_s_where_what_makes_it_keeps_it() {
    for (another, at) in [
        // The value of an operator that another place may hold.
        (
            "function mk(b: { v: string } | undefined) { return b ?? { v: \"a\" }; }\nconst x: V = mk(kept);",
            "x",
        ),
        (
            "function mk(b: { v: string } | null) { return b || { v: \"a\" }; }\nconst x: V = mk(kept);",
            "x",
        ),
        // A callback that keeps an element.
        (
            "const all: { v: string }[] = [];\nconst x: V[] = ks.map((k) => ({ v: k })).filter((m) => { const o = { g() { return m; } }; all.push(o.g()); return true; });",
            "x",
        ),
        (
            "const all: { v: string }[] = [];\nconst x: V[] = ks.map((k) => ({ v: k })).filter((m, i, a, z = all.push(m)) => true);",
            "x",
        ),
        (
            "let all: { v: string }[] = [];\nconst x: V[] = ks.map((k) => ({ v: k })).filter((m, i, a) => { all = a; return true; });",
            "x",
        ),
        (
            "const l = ks.map((k) => ({ v: k }));\nconst x: V[] = l.reverse();\nl;",
            "x",
        ),
        ("const x: V[] = ks.flatMap((k) => [kept]);", "x"),
        ("const x: V[] = ks.flatMap((k) => kept);", "x"),
        (
            "const x: V[] = ks.flatMap((k) => (k === \"a\" ? [{ v: k }] : kept));",
            "x",
        ),
        // An array of a type of its own is flattened, and its elements are kept.
        (
            "interface Sub extends Array<{ v: string }> {}\nfunction mk(l: { v: string }[]): Sub { return l; }\nconst sub = mk([kept]);\nconst x: (V | Sub)[] = ks.flatMap((k) => (k === \"a\" ? [{ v: k }] : sub));",
            "x",
        ),
        (
            "function f<T extends { v: string }[]>(t: T): void { const x: (V | T)[] = ks.flatMap((k) => (k === \"a\" ? [{ v: k }] : t)); }",
            "x",
        ),
        // The values of a record are its own.
        (
            "const r: Record<string, { v: string }> = { a: kept };\nconst x: V[] = Object.values(r);",
            "x",
        ),
        (
            "const r: Record<string, { v: string }> = { a: kept };\nconst x: [string, V][] = Object.entries(r);",
            "x",
        ),
        // A callback whose pattern takes an element, by a name, a rest, a
        // default or a computed key that runs.
        (
            "const all: { v: string }[] = [];\nconst x: [V, string][] = ks.map((k): [{ v: string }, string] => [{ v: k }, k]).filter(([o]) => all.push(o) > 0);",
            "x",
        ),
        (
            "const all: { v: string }[] = [];\nconst x: [V, string][] = ks.map((k): [{ v: string }, string] => [{ v: k }, k]).filter((p) => all.push(p[0]) > 0);",
            "x",
        ),
        (
            "const all: { v: string }[] = [];\nconst x: V[] = ks.map((k) => ({ v: k })).filter((m, i, [n] = [m]) => all.push(n!) > 0);",
            "x",
        ),
        (
            "const all: { v: string }[] = [];\nconst x: V[] = ks.map((k) => ({ v: k })).filter((m, i, { [all.push(m)]: n }) => true);",
            "x",
        ),
        // A computed key's value that an assignment holds too.
        (
            "let last = kept;\nfunction mk(k: string) { return { [k]: (last = { v: \"a\" }) }; }\nconst x: Record<string, V> = mk(\"a\");",
            "x",
        ),
    ] {
        rejected(
            &beside_another(another),
            "TS2322",
            at,
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
    for held in [
        "const a = new A();\nconst x: V = a.m();",
        "const x: V = new A().mk();",
        "class E extends A { k(): V { return this.m(); } }",
        "class E extends A { k(): O { const x: O = { o: super.m() }; return x; } }",
        "class S { static mk() { return { v: \"a\" }; } }\nconst x: V = S.mk();",
        // A write by a key of an array, or of a value that is no function.
        "const n: Record<string, number> = {};\nfor (const k of ks) { n[k] = 1; }\nconst api = { mk: () => ({ v: \"a\" }) };\nconst x: V = api.mk();",
        "const fs = [other];\nfor (let i = 0; i < 1; i++) { fs[i] = other; }\nconst api = { mk: () => ({ v: \"a\" }) };\nconst x: V = api.mk();",
        "const o = Object.assign({}, { mk: other });\nconst api = { mk: () => ({ v: \"a\" }) };\nconst x: V = api.mk();\no;",
        // The same name, written elsewhere: the callee is the `const`.
        "function g(): void { let mk = other; mk = other; mk; }\nconst mk = () => ({ v: \"a\" });\nconst x: V = mk();",
        "const mk = function () { return { v: \"a\" }; };\nconst x: V = mk();",
        "const x: V = (() => ({ v: \"a\" }) satisfies { v: string })();",
        "function n(): { v: string } | null { return null; }\nfunction mk() { return n() === null ? { v: \"a\" } : { v: \"b\" }; }\nconst x: V = mk();",
        "function mk() { if (flag) { return { v: \"a\" }; } return; }\nconst x: V | undefined = mk();",
        "const x: V[] = ks.map((k) => ({ v: k })).reverse();",
        "const x: V[] = ks.map((k) => ({ v: k })).filter(Boolean);",
        "const n = 2;\nconst x: V[] = ks.map((k) => ({ v: k })).slice(0, n).slice(-1).slice();",
        "const x: Record<string, V> = ((k: string) => ({ [k]: { v: \"a\" } }))(\"b\");",
        "const l = ks.map((k) => ({ v: k }));\nconst x: V[] = l.reverse();",
        "function mk(): { v: string } { return { v: \"a\" }; }\nconst x: V = mk();",
    ] {
        accepted(&beside_another(held));
    }
}

#[test]
fn a_function_s_value_is_followed_through_the_names_that_hold_it() {
    const OTHER: &str = "const other = () => kept;\nclass C { n = 1; }\n";
    for (another, at) in [
        (
            "const mk = () => ({ v: \"a\" });\nconst mk2 = mk;\nlet h = mk2;\nh = other;\nrun(h);",
            "h",
        ),
        (
            "const api = { mk: () => ({ v: \"a\" }) };\nlet h = api.mk;\nh = other;\nrun(h);",
            "h",
        ),
        (
            "const api = { m() { return { v: \"a\" }; } };\nlet h = api[\"m\"];\nh = other;\nrun(h);",
            "h",
        ),
        (
            "const api = { mk: () => ({ v: \"a\" }) };\nconst { mk: q } = api;\nlet h = q;\nh = other;\nrun(h);",
            "h",
        ),
        (
            "const api = { mk: () => ({ v: \"a\" }) };\nfunction go(h: typeof api.mk): void { run(h); }\ngo(other);",
            "h",
        ),
        (
            "class K { mk = () => ({ v: \"a\" }); }\nfunction go(h: K[\"mk\"]): void { run(h); }\ngo(other);",
            "h",
        ),
        (
            "const make = () => ({ mk: () => ({ v: \"a\" }) });\nconst b = make();\nb.mk = other;\nrun(b.mk);",
            "b.mk",
        ),
        (
            "type ReturnType<T> = T;\nconst mk = () => ({ v: \"a\" });\nfunction go(h: ReturnType<typeof mk>): void { run(h); }\ngo(other);",
            "h",
        ),
        // Down the members of literals, one of which the program writes.
        (
            "const mk = () => ({ v: \"a\" });\nconst api = { q: { mk } };\napi.q.mk = other;\nrun(api.q.mk);",
            "api.q.mk",
        ),
        (
            "const mk = () => ({ v: \"a\" });\nconst api = { q: { mk } };\napi.q = { mk: other };\nrun(api.q.mk);",
            "api.q.mk",
        ),
        (
            "const mk = () => ({ v: \"a\" });\nconst inner = { mk };\nconst api = { q: inner };\ninner.mk = other;\nrun(api.q.mk);",
            "api.q.mk",
        ),
        // Two ways out, one of which is another function.
        (
            "run(flag ? () => ({ v: \"a\" }) : other);",
            "flag ? () => ({ v: \"a\" }) : other",
        ),
    ] {
        rejected(
            &made(&format!("{OTHER}{another}")),
            "TS2345",
            at,
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
    for held in [
        // Written at the site, or named there, whatever the program writes
        // of the name.
        "const api = { mk: () => ({ v: \"a\" }) };\napi.mk = other;\nconst b: { mk: () => V } = { mk: () => ({ v: \"a\" }) };\nb;",
        "function g(): void { let mk = other; mk = other; mk; }\nconst mk = () => ({ v: \"a\" });\nrun(mk);",
        "run(flag ? () => ({ v: \"a\" }) : () => ({ v: \"b\" }));",
        "const hs: (() => V)[] = [() => ({ v: \"a\" }), () => ({ v: \"b\" })];",
        // By a member of a literal, there or that a `const` holds.
        "const mk = () => ({ v: \"a\" });\nconst o: { mk: () => V } = { mk };\nconst api = { mk, q: mk };\nrun(api.mk);\nrun(api.q);\nrun(({ mk }).mk);",
        "const mk = () => ({ v: \"a\" });\nconst inner = { mk };\nconst api = { q: { mk, r: inner } };\nrun(api.q.mk);\nrun(api.q.r.mk);\nrun(({ q: { mk() { return { v: \"a\" }; } } }).q.mk);",
        // Each returns a literal, of values held elsewhere.
        "const a = new C();\nconst h: () => (C | null)[] = flag ? () => [a, a] : () => [a];",
        "const a = new C();\nconst h: () => () => (C | null)[] = flag ? () => () => [a] : () => () => [a, a];",
        "const a: V = { v: \"a\" };\nconst h: () => (V | null)[] = flag ? (): V[] => [a] : (): V[] => [];",
        "const h: () => () => V = () => () => ({ v: \"a\" });",
    ] {
        accepted(&made(&format!("{OTHER}{held}")));
    }
}

#[test]
fn a_heritage_clause_s_name_is_no_value() {
    // The site of an interface's heritage is its name, which is asked no
    // type as an expression: TS2693 would be the pin's error of that.
    rejected(
        &made(
            "const mk = () => kept;\ninterface A { mk: () => V; }\ninterface B extends A { mk: typeof mk; }",
        ),
        "TS2430",
        "B",
        WRITABLE_MEMBER_INVARIANCE,
    );
    rejected(
        &made(
            "class Z { m() { return { v: \"a\" }; } }\ninterface Y { m: () => V; }\ninterface X extends Y { m: Z[\"m\"]; }",
        ),
        "TS2430",
        "X",
        WRITABLE_MEMBER_INVARIANCE,
    );
}

/// One long function that many sites call, and many that hold it beside
/// another.
fn a_long_function(count: usize) -> String {
    let mut source = made("function log(n: number): void { n; }\nfunction big() {");
    for at in 0..count * 4 {
        let _ = writeln!(source, "  log({at});");
    }
    source.push_str("  return { v: \"a\" };\n}\nfunction pass<T>(t: T): T {\n");
    for at in 0..count * 4 {
        let _ = writeln!(source, "  log({at});");
    }
    source.push_str("  return t;\n}\n");
    for at in 0..count {
        let _ = writeln!(
            source,
            "const x{at}: V = big();\nconst h{at}: {{ a: () => V; b: () => V }} = {{ a: big, b: () => ({{ v: \"b\" }}) }};\nconst p{at}: () => V = pass(() => ({{ v: \"a\" }}));"
        );
    }
    source
}

#[test]
fn what_calls_make_is_found_in_linear_time() {
    // The names that hold a function, each read at the next one's place;
    // one site's literal of many functions; many writes by a key; and calls
    // of functions that call one another.
    let chain = |count: usize| {
        let mut source = made("const mk0 = () => ({ o: { v: \"a\" } });");
        for at in 1..count {
            let below = at - 1;
            let _ = writeln!(
                source,
                "const mk{at} = mk{below};\ndeep(mk{at});\nconst x{at}: O = mk{at}();"
            );
        }
        source
    };
    let literal = |count: usize| {
        let mut members = String::new();
        for at in 0..count {
            let _ = writeln!(members, "  m{at}: () => ({{ o: {{ v: \"a\" }} }}),");
        }
        made(&format!(
            "const all: Record<string, () => O> = {{\n{members}}};"
        ))
    };
    let keyed = |count: usize| {
        let mut source = made("const n: Record<string, { x: number }> = {};");
        for at in 0..count {
            let _ = writeln!(
                source,
                "for (const k of ks) {{ n[k] = {{ x: {at} }}; }}\nconst api{at} = {{ mk: () => ({{ o: {{ v: \"a\" }} }}) }};\nconst x{at}: O = api{at}.mk();"
            );
        }
        source
    };
    let calls = |count: usize| {
        let mut source = made("function f0() { return { v: \"a\" }; }\ntype T0 = V;");
        for at in 1..7 {
            let below = at - 1;
            let _ = writeln!(
                source,
                "function f{at}() {{ return {{ a: f{below}(), b: f{below}() }}; }}\ntype T{at} = {{ a: T{below}; b: T{below} }};"
            );
        }
        for at in 0..count {
            let _ = writeln!(source, "const x{at}: T6 = f6();");
        }
        source
    };
    // (One value of many ways out, each checked once.)
    let ways = |count: usize| {
        made(&format!(
            "function mk() {{ return {{ v: \"a\" }}; }}\nconst x: V = {}mk();",
            "flag ? mk() : ".repeat(count)
        ))
    };
    // (Many sites of one instance of a generic function, whose result many
    // instances are part of.)
    let instances = |count: usize| {
        let mut source = made("function g0<T>(t: T) { return { v: \"a\", t }; }");
        source.push_str("type T0 = { v: string | null; t: number };\n");
        for at in 1..7 {
            let below = at - 1;
            let _ = writeln!(
                source,
                "function g{at}<T>(t: T) {{ return {{ a: g{below}(t), b: g{below}(t) }}; }}\ntype T{at} = {{ a: T{below}; b: T{below} }};"
            );
        }
        source.push_str("function each(h: (n: number) => T6): void { h(1); }\n");
        for _ in 0..count {
            source.push_str("each((n) => g6(n));\n");
        }
        source
    };
    let forms: [(&str, &dyn Fn(usize) -> String); 7] = [
        ("chain", &chain),
        ("literal", &literal),
        ("keyed", &keyed),
        ("calls", &calls),
        ("ways", &ways),
        ("instances", &instances),
        ("long", &a_long_function),
    ];
    for (form, program) in forms {
        let time = |count: usize| {
            timed(&program(count), |ours| {
                // (A call is followed through 48 names of its function.)
                let rejected = if form == "chain" { count - 48 } else { 0 };
                assert_eq!(ours.len(), rejected, "{form}");
            })
        };
        let small = time(100);
        let large = time(800);
        assert!(
            large < small * 16 + Duration::from_millis(100),
            "{form}: {small:?} {large:?}"
        );
    }
}

/// A literal nested in others is checked again once, not once for each that
/// it is a part of.
#[test]
fn nested_literals_are_checked_again_once() {
    let nested = |depth: usize| {
        let mut children = String::from("[]");
        for _ in 0..depth {
            children = format!("[{{ v: mk(), c: {children} }}, {{ v: mk(), c: [] }}]");
        }
        made(&format!(
            "interface N {{ v: V; c: N[] }}\nfunction mk() {{ return {{ v: \"a\" }}; }}\nconst x: N = {{ v: mk(), c: {children} }};"
        ))
    };
    let time = |depth: usize| {
        timed(&nested(depth), |ours| {
            assert!(ours.is_empty(), "{depth}: {ours:#?}");
        })
    };
    let small = time(12);
    let large = time(48);
    assert!(
        large < small * 16 + Duration::from_millis(100),
        "{small:?} {large:?}"
    );
}

/// Of functions that many names and literals hold, each is followed once,
/// however many ways lead to it.
#[test]
fn a_function_that_many_ways_lead_to_is_followed_once() {
    let ways = |levels: usize| {
        let mut source =
            made("const c = Math.random();\nconst f0a = () => 0;\nconst f0b = () => 1;");
        for at in 1..=levels {
            let below = at - 1;
            for name in ["a", "b"] {
                let _ = writeln!(
                    source,
                    "const f{at}{name} = () => c > 1 ? f{below}a : f{below}b;"
                );
            }
        }
        let _ = writeln!(
            source,
            "const x: {{ f: () => V; g: unknown }} = {{ f: () => ({{ v: \"a\" }}), g: f{levels}a }};"
        );
        source
    };
    let time = |levels: usize| timed(&ways(levels), |ours| assert_eq!(ours.len(), 0));
    let small = time(10);
    let large = time(40);
    assert!(
        large < small * 16 + Duration::from_millis(200),
        "{small:?} {large:?}"
    );
}

/// The set of functions a site surely holds does not depend on the order
/// its literal writes them in.
#[test]
fn a_function_a_site_holds_is_told_alike_in_any_order() {
    let mut chain = String::from(
        "const other = () => kept;\nconst g = () => ({ v: \"a\" });\nlet hh = g;\nhh = other;\nhh;\nconst f = () => ({ h: g });\nconst c30 = () => ({ n: f });\n",
    );
    for at in (0..30).rev() {
        let above = at + 1;
        let _ = writeln!(chain, "const c{at} = () => ({{ n: c{above} }});");
    }
    for literal in ["{ a: c0, b: f }", "{ b: f, a: c0 }"] {
        accepted(&made(&format!(
            "{chain}type A = typeof c0;\nconst t: {{ a: A; b: () => {{ h: () => V }} }} = {literal};\nt;"
        )));
    }
}

/// A function's type is another's of the like type: beside one in the
/// site's literal, where a union's reduction left one for both, and through
/// the types that name it.
#[test]
fn a_function_s_type_is_another_s_beside_it_and_through_the_types_that_name_it() {
    const OTHER: &str = "const other = () => kept;\nconst mk = () => ({ v: \"a\" });\n";
    for (another, at) in [
        // An object that stands for another of the like type.
        (
            "const { h } = flag ? { h: mk } : { h: other };\nrun(h);",
            "h",
        ),
        (
            "const o = flag ? { h: mk } : { h: other };\nrun(o.h);",
            "o.h",
        ),
        (
            "for (const x of [{ h: mk }, { h: other }]) { run(x.h); }",
            "x.h",
        ),
        (
            "for (const x of [1, 2].map((n) => n === 1 ? { h: mk } : { h: other })) { run(x.h); }",
            "x.h",
        ),
        (
            "const a = { h: mk };\nconst b: { h?: () => { v: string } } = { h: other };\nconst c = { ...a, ...b };\nrun(c.h);",
            "c.h",
        ),
        (
            "const r1 = { h: mk };\nconst r2 = { h: other };\nfunction pick() { if (flag) { return r1; } return r2; }\nrun(pick().h);",
            "pick().h",
        ),
        (
            "const r1 = { h: mk };\nconst m: { h: () => { v: string } } | null = flag ? { h: other } : null;\nrun((m ?? r1).h);",
            "(m ?? r1).h",
        ),
        ("for (const h of [mk, other]) { run(h); }", "h"),
        // A type that names the function's, by another function's.
        (
            "const outer = () => () => ({ v: \"a\" });\nconst h: ReturnType<typeof outer> = other;\nrun(h);",
            "h",
        ),
        (
            "const outer = () => mk;\nlet o2 = outer;\no2 = () => other;\nrun(o2());",
            "o2()",
        ),
        ("const f = [other].reduce((a, b) => b, mk);\nrun(f);", "f"),
        (
            "const s = new Map([[\"a\", { h: mk }]]);\ns.set(\"b\", { h: other });\nconst g = s.get(\"b\");\nif (g) { run(g.h); }",
            "g.h",
        ),
    ] {
        rejected(
            &made(&format!("{OTHER}{another}")),
            "TS2345",
            at,
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
    // A part of what one of two functions returns is held elsewhere.
    for another in [
        "const h: () => O = flag ? () => ({ o: { v: \"a\" } }) : () => ({ o: kept });",
        "const h: () => O = flag ? () => ({ o: kept }) : () => ({ o: { v: \"a\" } });",
        "const h: () => () => (string | null)[] = flag ? () => () => [\"a\", String(1)] : () => ks3;\nfunction ks3() { return ks; }",
        "const h: () => () => O = flag ? () => () => ({ o: { v: \"a\" } }) : () => () => ({ o: kept });",
        "const ks2 = [\"a\"];\nconst h: () => (string | null)[] = flag ? () => [\"a\"] : () => ks2;",
    ] {
        let source = made(&format!("{OTHER}{another}"));
        let (ours, pin) = both(&source);
        assert_eq!(seen(&source, &pin), [], "pin: {source}");
        assert!(!ours.is_empty(), "{source}");
    }
    // A member that a spread, a computed name or an assignment may write,
    // and a parameter's shorthand.
    for (another, at) in [
        (
            "const r: { q?: () => { v: string } } = { q: other };\nconst a = { q: mk, ...r };\nrun(a.q);",
            "a.q",
        ),
        ("const w = { z: mk };\nw.z = other;\nrun(w.z);", "w.z"),
        (
            "const c = { y: mk, [\"y\" + \"\"]: other };\nrun(c.y);",
            "c.y",
        ),
        (
            "function f(q: () => { v: string }): void { const o = { q }; run(o.q); }\nf(other);",
            "o.q",
        ),
    ] {
        rejected(
            &made(&format!("{OTHER}{another}")),
            "TS2345",
            at,
            WRITABLE_MEMBER_INVARIANCE,
        );
    }
    // Beside one that another place writes.
    let (a, b) = ("a", "b");
    for literal in ["{ a: mk, b: mk2 }", "{ b: mk2, a: mk }"] {
        let source = made(&format!(
            "{OTHER}let mk2 = mk;\nmk2 = other;\nfunction two(o: {{ a: () => V; b: () => V }}): void {{ o.b().v = null; }}\ntwo({literal});"
        ));
        let ours = both(&source).0;
        let at: Vec<String> = seen(&source, &ours)
            .into_iter()
            .map(|seen| seen.1)
            .collect();
        assert!(at.iter().any(|at| at == b), "{source}: {ours:#?}");
        assert!(at.iter().all(|at| at == a || at == b), "{source}");
    }
}

/// A computed name, or a spread, after a member may write that member.
#[test]
fn a_member_that_a_computed_name_may_write_is_not_held() {
    for (another, at) in [
        (
            "function mk(k: string) { return { o: { v: \"a\" }, [k]: kept }; }\nconst h: O = mk(\"o\");",
            "h",
        ),
        (
            "const mk = (k: string) => ({ o: { v: \"a\" }, [k]: kept });\nconst h: (k: string) => O = mk;",
            "h",
        ),
        (
            "const hs: O[] = ks.map((k) => ({ o: { v: \"a\" }, [k]: kept }));",
            "hs",
        ),
        (
            "function mk(b: { o?: { v: string } }) { return { o: { v: \"a\" }, ...b }; }\nconst h: O = mk({ o: kept });",
            "h",
        ),
    ] {
        rejected(&made(another), "TS2322", at, WRITABLE_MEMBER_INVARIANCE);
    }
    accepted(&made(
        "function mk(b: { p: number }) { return { ...b, o: { v: \"a\" } }; }\nconst h: O = mk({ p: 1 });",
    ));
}

/// The error of a value one part of which is made there and another held
/// elsewhere names each type once.
#[test]
fn a_rejected_value_s_type_is_named_once() {
    let error = rejected(
        &made("const x: V = flag ? (() => ({ v: \"a\" }))() : kept;"),
        "TS2322",
        "x",
        WRITABLE_MEMBER_INVARIANCE,
    );
    assert!(
        text(&error).contains("Type '{ v: string; }' is not assignable to type 'V'"),
        "{error:#?}"
    );
}

/// What a value is does not depend on the values asked about before it: a
/// value past the depth a walk goes is followed from there first.
#[test]
fn a_call_chain_is_followed_alike_in_any_order() {
    let mut chain = String::from("function f0() { return { v: \"a\" }; }\ntype T0 = V;\n");
    for at in 1..=60 {
        let below = at - 1;
        let _ = writeln!(
            chain,
            "function f{at}() {{ return {{ o: f{below}() }}; }}\ntype T{at} = {{ o: T{below} }};"
        );
    }
    let far = "const z: T60 = f60();";
    let near = "const y: T14 = f14();";
    for sites in [format!("{near}\n{far}"), format!("{far}\n{near}")] {
        accepted(&made(&format!("{chain}{sites}")));
    }
}

#[test]
fn a_returned_literal_a_method_of_it_reads_is_held_by_that_method() {
    // `this` in the method is the literal at its own type.
    let source = made(
        "type G = { v: string | null; get(): string };\nfunction take(h: () => G): void { h().v = null; }\nconst mk = () => ({ v: \"a\", get(): string { return this.v; } });\ntake(mk);",
    );
    // (Beside row `this-outside-class`' error, O-60.)
    let outside = error("STC0113", "this", "this-outside-class");
    rejected_with(
        &source,
        &[
            error("TS2345", "mk", WRITABLE_MEMBER_INVARIANCE),
            outside.clone(),
        ],
    );
    // Written at the target, the target types its `this`.
    rejected_with(
        &made(
            "type G = { v: string | null; get(): string | null };\nfunction take(h: () => G): void { h().v = null; }\ntake(() => ({ v: \"a\", get(): string | null { return this.v; } }));",
        ),
        &[outside],
    );
    // A function that a name gives and that declares its `this`; a method
    // of a class, and of an interface, read as a value.
    for keeps in [
        "let last: { v: string } = kept;\nfunction keep(this: { v: string }): void { last = this; }\nfunction mk() { return { v: \"a\", keep }; }\nconst x: { v: string | null; keep(): void } = mk();",
        "let last: { v: string } = kept;\nclass H { v = \"h\"; keep(): void { last = this; } }\nconst h = new H();\nconst mk = () => ({ v: \"a\", keep: h.keep });\nconst x: { v: string | null; keep(): void } = mk();",
        "interface H { v: string; keep(): void }\nfunction give(h: H): void {\n  const mk = () => ({ v: \"a\", keep: h.keep });\n  const x: { v: string | null; keep(): void } = mk();\n  x;\n}\ngive;",
    ] {
        let ours = ours(&made(keeps));
        assert!(
            ours.iter()
                .any(|diagnostic| diagnostic.rule == Some(WRITABLE_MEMBER_INVARIANCE)),
            "{ours:#?}"
        );
    }
    // Not one of the literal's own that reads no `this`, nor an arrow.
    for free in [
        "const mk = () => ({ v: \"a\", keep(): void {} });\nconst x: { v: string | null; keep(): void } = mk();",
        "const keep = (): void => {};\nconst mk = () => ({ v: \"a\", keep });\nconst x: { v: string | null; keep(): void } = mk();",
    ] {
        accepted(&made(free));
    }
}

#[test]
fn a_method_relates_as_the_pin_s() {
    // A method is no writable place: its calls dispatch.
    accepted(&animals(
        "interface Shelter {\n  adopt(): Animal;\n}\nclass Pound implements Shelter {\n  adopt(): Dog {\n    return new Dog();\n  }\n}\nconst s: Shelter = new Pound();\n",
    ));
    rejected(
        &animals(
            "interface Shelter {\n  adopt: () => Animal;\n}\nlet p: { adopt: () => Dog } = { adopt: () => new Dog() };\nconst s: Shelter = p;\n",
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
        "function rm(o: { p?: number }): boolean {\n  return delete o.p;\n}\nlet x: { p: number } = { p: 1 };\nrm(x);\n",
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
            "interface Box<T> {\n  value: T;\n}\nlet d: Box<Dog> = { value: new Dog() };\nconst a: Box<Animal> = d;\n",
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
        "let rec: Record<string, number> = {};\nconst wide: Record<string, number | string> = rec;\n",
        "TS2322",
        "wide",
        INDEX_VARIANCE,
    );
    rejected(
        "let o: { a: number } = { a: 1 };\nconst wide: { [k: string]: number | string } = o;\n",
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
        "let short: { b: number } = { b: 1 };\nconst opt: { b: number; a?: string } = short;\n",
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
        "let t: [number] = [1];\nconst opt: { 0: number; 1?: number } = t;\n",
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
        "const o = { e: [] };\nconst v: never[] & { tag?: number } = o.e;\no;\n",
        "TS2322",
        "v",
        OPTIONAL_MEMBER_WIDTH,
    );
    accepted("const v: never[] & { tag?: number } = [];\nconst n = v.length;\n");
}

#[test]
fn a_tuple_declares_every_optional_member_of_an_object_type() {
    rejected(
        "function first(x: [number, number] & { e?: number }): number {\n  return x[0];\n}\nlet p: [number, number] = [6, 7];\nfirst(p);\n",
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
                "let s{i}: {{ a: {i}; b: string[]; c: {{ d: number }} }} = {{ a: {i}, b: [], c: {{ d: 1 }} }};"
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
        "let inner: { p: number } = { p: 1 };\nconst x: number | { q: { p: unknown } } = { q: inner };\n",
        "TS2322",
        "q",
        WRITABLE_MEMBER_INVARIANCE,
    );
    // A value of the literal's type held elsewhere is no literal.
    rejected(
        "const o = { t: 1 };\nconst x: number | { t: unknown } = o;\no;\n",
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
        "interface Tagged {\n  length: number;\n}\nlet t: Tagged = { length: 1 };\nconst u: { length: number; e?: number } = t;\n",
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
        "let inner: number[] = [1];\nconst a: unknown[][] & { tag?: 1 } = [inner];\n",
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
            error(
                "STC0113",
                "this: void | { a: number }",
                "this-outside-class",
            ),
            error("STC0113", "this: unknown", "this-outside-class"),
            error("STC0064", "void", "void-position"),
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
        "let inner: number[] = [1];\nconst a: { 0: unknown[] } = [inner];\nconst k = a[0].length;\n",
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
        "interface BigInt {\n  v: number;\n}\nlet t: BigInt = { v: 1 };\nconst u: BigInt & { e?: number } = t;\nexport {};\n",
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
        "interface Box<T> {\n  value: T;\n}\nlet d: Box<number[]> = { value: [1] };\nconst a: Box<unknown[]> = d;\n",
        "TS2322",
        "a",
        WRITABLE_MEMBER_INVARIANCE,
    );
    rejected_with(
        &animals(
            "type Box<T> = { value: T };\nlet d: Box<Dog> = { value: new Dog() };\nconst a: Box<Animal> = d;\nlet n: Box<number[]> = { value: [1] };\nconst u: Box<unknown[]> = n;\n",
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
            "let d: Partial<{ a: Dog }> = {};\nconst a: Partial<{ a: Animal }> = d;\nlet p: Pick<{ a: Dog; b: number }, \"a\"> = { a: new Dog() };\nconst q: Pick<{ a: Animal; b: number }, \"a\"> = p;\n",
        ),
        &[
            error("TS2322", "a", WRITABLE_MEMBER_INVARIANCE),
            error("TS2322", "q", WRITABLE_MEMBER_INVARIANCE),
        ],
    );
    rejected(
        &animals(
            "let r: IteratorYieldResult<Dog> = { done: false, value: new Dog() };\nconst ir: IteratorYieldResult<Animal> = r;\n",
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
        "let xs: C[] = [];\nconst ys: (C | D)[] = xs;\nclass C {\n  k = 1;\n}\nclass D {\n  k = 2;\n}\n",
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
        "let t1: [number] = [1];\nconst t2: [number, string?] = t1;\n",
        "TS2322",
        "t2",
        ARRAY_INVARIANCE,
    );
    // A plain object's index signature at a wider one is index-variance's.
    rejected(
        "let a: { [k: number]: number } = { 0: 1 };\nconst b: { [k: number]: number | string } = a;\n",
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
    // `f()` gives the type of every empty array literal, of one something
    // else holds: a site that also writes `[]` exempts neither, and its
    // answer is no other site's, whatever the order.
    let first = "type T = { length: number; a?: number };\nconst o = { e: [] };\nfunction f() {\n  return o.e;\n}\nconst y: T[] = [[], f()];\nconst z: T = f();\n";
    rejected_with(
        first,
        &[
            error("TS2322", "f()", OPTIONAL_MEMBER_WIDTH),
            error("TS2322", "z", OPTIONAL_MEMBER_WIDTH),
        ],
    );
    let second = "type T = { length: number; a?: number };\nconst o = { e: [] };\nfunction f() {\n  return o.e;\n}\nconst z: T = f();\nconst y: T[] = [[], f()];\n";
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
        "type T = { length: number; a?: number };\nconst y: T[] = [[], []];\nconst w: T[] = [[], 1 > 0 ? [] : []];\nconst o = { e: [] };\nconst z: T = o.e;\no;\n",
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
    // (The type check alone: the lowering's own limits stop a nest this deep,
    // I-810.)
    let time = |resolving: bool| {
        let source = nest(resolving);
        let started = Instant::now();
        let diagnostics = common::check_alone(&source);
        let elapsed = started.elapsed();
        assert_eq!(diagnostics, []);
        elapsed
    };
    // (A first check reads the runtime's declarations.)
    let _ = common::check_alone("");
    let alike = time(false);
    let resolving = time(true);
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

// ---------------------------------------------------------------------
// setter-only-read (O-120)
// ---------------------------------------------------------------------

const SETTER_ONLY_READ: &str = "setter-only-read";

const WRITE_ONLY: &str = "class W {\n  v = 1;\n  set w(n: number) {\n    this.v = n;\n  }\n}\n";

#[test]
fn a_property_with_only_a_setter_does_not_relate_to_one_that_reads() {
    for (rest, code, at) in [
        ("const r: { w: number } = new W();\n", "TS2322", "r"),
        // A readonly view reads too; so does a member of a method's type.
        (
            "const r: { readonly w: number } = new W();\n",
            "TS2322",
            "r",
        ),
        (
            "function f(r: { w: number }): void {}\nf(new W());\n",
            "TS2345",
            "new W()",
        ),
        (
            "function f<T>(r: { w: T }): void {}\nf(new W());\n",
            "TS2345",
            "new W()",
        ),
        (
            "function f<T extends { w: number }>(r: T): void {}\nf(new W());\n",
            "TS2345",
            "new W()",
        ),
        // A mapped type's member is an ordinary property, a view.
        ("const r: Pick<W, \"w\"> = new W();\n", "TS2322", "r"),
        ("const r: Readonly<W> = new W();\n", "TS2322", "r"),
        (
            "class V {\n  set w(n: number) {}\n}\nfunction f(x: W & V): void {\n  const r: { readonly w: number } = x;\n}\n",
            "TS2322",
            "r",
        ),
        // A mapped type of another value.
        (
            "type L = { readonly [K in keyof W]: number };\nconst r: L = new W();\n",
            "TS2322",
            "r",
        ),
        (
            "const r: { a: { w: number } }[] = [{ a: new W() }];\n",
            "TS2322",
            "a",
        ),
        (
            "class D implements R {\n  set w(n: number) {}\n}\ninterface R {\n  w: number;\n}\n",
            "TS2420",
            "D",
        ),
        (
            "abstract class A {\n  abstract w: number;\n}\nclass D extends A {\n  set w(n: number) {}\n}\n",
            "TS2415",
            "D",
        ),
        (
            "interface R {\n  w: number;\n}\ninterface S extends R {\n  set w(n: number);\n}\n",
            "TS2430",
            "S",
        ),
        (
            "type S = { set w(n: number) };\nfunction f(s: S): void {\n  const r: { [k: string]: number } = s;\n}\n",
            "TS2322",
            "r",
        ),
        (
            "type S = { set w(n: number) };\nfunction f(s: S): void {\n  const r: { readonly [k: string]: number } = s;\n}\n",
            "TS2322",
            "r",
        ),
    ] {
        let source = format!("{WRITE_ONLY}{rest}");
        let mut expected = vec![error(code, at, SETTER_ONLY_READ)];
        // (An interface's setter does not lower yet.)
        let setter = "set w(n: number);";
        if rest.contains(setter) {
            expected.push(error("STC0025", setter, "not-lowered"));
        }
        expected.sort_by_key(|(_, at, _)| source.rfind(at.as_str()));
        let mut found = rejected_with(&source, &expected);
        found.retain(|diagnostic| diagnostic.rule == Some(SETTER_ONLY_READ));
        let error = found.remove(0);
        let text = text(&error);
        assert!(
            text.contains("Type 'undefined' is not assignable to type '"),
            "{text}"
        );
        assert!(
            text.contains("a property with only a setter reads as `undefined`: declare a getter of its name beside the setter"),
            "{text}"
        );
    }
}

#[test]
fn a_property_with_only_a_setter_relates_where_its_read_fits() {
    for rest in [
        // At a type that holds `undefined`, at another setter, at a type
        // without it, at its own class and its base.
        "const r: { readonly w?: number } = new W();\n",
        "const r: { readonly w: number | undefined } = new W();\n",
        "const r: { readonly w: unknown } = new W();\n",
        "const r: { v: number } = new W();\n",
        "class D extends W {}\nconst r: W = new D();\n",
        "const r: Readonly<Partial<W>> = new W();\n",
        // From a mapped type's member, which any value may give.
        "const p: Pick<W, \"w\"> = { w: 3 };\nconst r: { readonly w: number } = p;\n",
        "const p: Pick<W, \"w\"> = { w: 3 };\nconst r: Readonly<Record<string, number>> = p;\n",
        "function f(p: Pick<W, \"w\"> & Readonly<W>): { readonly w: number } {\n  return p;\n}\n",
        // A pair, and an auto-accessor.
        "class P {\n  get w(): number {\n    return 1;\n  }\n  set w(n: number) {}\n}\nconst r: { w: number } = new P();\n",
        "class P {\n  accessor w = 1;\n}\nconst r: { w: number } = new P();\n",
    ] {
        accepted(&format!("{WRITE_ONLY}{rest}"));
    }
    // (An interface's setter does not lower yet.)
    rejected_with(
        &format!("{WRITE_ONLY}interface S {{\n  set w(n: number);\n}}\nconst r: S = new W();\n"),
        &[error("STC0025", "set w(n: number);", "not-lowered")],
    );
}

#[test]
fn a_setter_that_hides_its_base_s_getter_is_the_class_rule_s_error_alone() {
    // (O-156's STC0037 at the setter: no relation of the class to its base
    // fails beside it.)
    for source in [
        "class A {\n  get w(): number {\n    return 3;\n  }\n}\nclass B extends A {\n  set w(n: number) {}\n}\nconst a: A = new B();\n",
        // An abstract auto-accessor declares a getter.
        "abstract class A {\n  abstract accessor w: number;\n}\nclass B extends A {\n  set w(n: number) {}\n}\n",
    ] {
        let found = ours(source);
        let codes: Vec<String> = seen(source, &found)
            .into_iter()
            .map(|(code, ..)| code)
            .collect();
        assert_eq!(codes, ["STC0037"], "{source}");
    }
}

#[test]
fn an_empty_object_at_a_mapped_type_of_optional_members_is_held_to_them() {
    // The pin relates an empty object type to any mapped type of optional
    // members before it reads one; `submilli` mode relates the members, as of
    // the same type written out (D-1210).
    for target in [
        "Partial<Options>",
        "{ [K in \"retries\" | \"name\"]?: number }",
        "Partial<{ a: number }>",
        "Partial<Pick<Options, \"retries\">>",
    ] {
        rejected(
            &format!(
                "interface Options {{ retries: number; name: string }}\nexport function f(e: {{}}): {target} {{\n  const o: {target} = e;\n  return o;\n}}\n"
            ),
            "TS2322",
            "o",
            "optional-member-width",
        );
    }
}

#[test]
fn an_empty_literal_at_a_mapped_type_of_optional_members_is_accepted() {
    // A literal declares what it leaves out, and a generic mapped type has no
    // member to relate.
    accepted(
        "interface Options { retries: number; name: string }\nfunction take(o: Partial<Options> = {}): number { return o.retries ?? 0; }\nexport function f<T>(): Partial<T> {\n  const o: Partial<Options> = {};\n  const p: Partial<Record<string, number>> = {};\n  take({});\n  take(o);\n  const t: Partial<T> = {};\n  return t;\n}\n",
    );
    // Nor is a value of `{}` refused a type of no member it lacks, a member
    // every object has. (One of index signatures takes none: row
    // `routed-primitive-view`, `guard_relations.rs`.)
    accepted("export function g(e: {}): Partial<{ toString(): string }> { return e; }\n");
}
