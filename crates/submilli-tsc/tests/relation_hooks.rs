//! The strict check of the relation hooks (PRF-004, D-906, D-907): in
//! `submilli` mode, where the pin reports a relation it holds (an
//! assignment, an argument of the signature it chose, a cast it accepts),
//! a second relation of the pin's kind runs whose hooks may turn it false;
//! its error is the pin's TS code and chain, naming the row of the hook
//! that fired. The pin's types, its choice of overload and `pin` mode are
//! unchanged. The rows built here: `nominal-enums` (O-31),
//! `empty-object-type` (O-26), `relation-depth` (O-121) and
//! `cast-call-missing-argument` (O-172); and PRF-021's
//! `cast-call-absent-argument` (O-189, D-935).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{PackageDeclaration, ScriptRequest, Type, ValueKind};
use submilli_tsc::diagnostic::Diagnostic;

const NOMINAL_ENUMS: &str = "nominal-enums";
const EMPTY_OBJECT_TYPE: &str = "empty-object-type";
const RELATION_DEPTH: &str = "relation-depth";
const CAST_CALL_MISSING_ARGUMENT: &str = "cast-call-missing-argument";
const CAST_CALL_ABSENT_ARGUMENT: &str = "cast-call-absent-argument";

/// The product's structured diagnostics of `source` and the pin's of the
/// same program (`submilli_tsc::oracle`).
fn both(source: &str) -> (Vec<Diagnostic>, Vec<Diagnostic>) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let ours = submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error");
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    (ours, pin)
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

/// Asserts that `source` has exactly the error `code` at `at` naming `row`
/// in `submilli` mode, and no diagnostic in `pin` mode; gives the error.
fn rejected(source: &str, code: &str, at: &str, row: &'static str) -> Diagnostic {
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    assert_eq!(
        seen(source, &ours),
        [(code.to_string(), at.to_string(), Some(row))],
        "{source}"
    );
    ours.into_iter().next().unwrap()
}

/// Asserts that `source` has no diagnostic in either mode.
fn accepted(source: &str) {
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    assert_eq!(seen(source, &ours), [], "{source}");
}

/// Asserts that `source` has no diagnostic in `pin` mode, and none but
/// the lowering's planned refusals in `submilli` mode (a cast's value of
/// another arity is not lowered yet, STC0025).
fn checks(source: &str) {
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    let ours: Vec<Seen> = seen(source, &ours)
        .into_iter()
        .filter(|(_, _, rule)| !common::is_lowerings(*rule))
        .collect();
    assert_eq!(ours, [], "{source}");
}

/// The messages of `diagnostic`'s chain, the head's first.
fn chain(diagnostic: &Diagnostic) -> Vec<String> {
    std::iter::once(diagnostic.message.clone())
        .chain(diagnostic.chain.iter().map(|link| link.message.clone()))
        .collect()
}

const ENUM: &str = "enum E {\n  A = 1,\n  B,\n}\n";

// ---------------------------------------------------------------------
// nominal-enums (O-31)
// ---------------------------------------------------------------------

#[test]
fn a_number_of_no_enum_at_a_numeric_enum_is_rejected() {
    for (body, code, at) in [
        // A `number`, held by a declaration, an assignment, a return.
        (
            "const zero: number = 0;\nconst z: E = zero;\n",
            "TS2322",
            "z",
        ),
        (
            "let z: E = E.A;\nconst n: number = 0;\nz = n;\n",
            "TS2322",
            "z",
        ),
        (
            "function g(n: number): E {\n  return n;\n}\n",
            "TS2322",
            "return",
        ),
        // A number literal, though a member has its value.
        ("const z: E = 1;\n", "TS2322", "z"),
        ("const z: E.A = 1;\n", "TS2322", "z"),
        // An argument of the signature the call resolved to.
        (
            "function h(e: E): E {\n  return e;\n}\nconst n: number = 2;\nh(n);\n",
            "TS2345",
            "n",
        ),
        (
            "function h(e: E): E {\n  return e;\n}\nh(2);\n",
            "TS2345",
            "2",
        ),
        // A type parameter of a `number` constraint, by its constraint.
        (
            "function g<T extends number>(t: T): E {\n  return t;\n}\n",
            "TS2322",
            "return",
        ),
        // A function returning a `number` held at one returning the enum.
        (
            "function idn(x: number): number {\n  return x;\n}\nconst g: (x: number) => E = idn;\n",
            "TS2322",
            "g",
        ),
        // `%=` holds the `number` `e % 2` at the enum's type, and `|=`
        // the `number` of a bit-flag's `|`.
        ("let e: E = E.B;\ne %= 2;\n", "TS2322", "e"),
        ("let f: E = E.A;\nf |= E.B;\n", "TS2322", "f"),
        // A member of a union target of the enum's.
        (
            "const n: number = 1;\nconst u: E | string = n;\n",
            "TS2322",
            "u",
        ),
    ] {
        let source = format!("{ENUM}{body}");
        let error = rejected(&source, code, at, NOMINAL_ENUMS);
        assert!(
            chain(&error)
                .iter()
                .any(|message| message.contains("E'") || message.contains("E.A'")),
            "{source}\n{error:#?}"
        );
    }
}

#[test]
fn an_enum_member_and_an_enum_at_a_number_are_accepted() {
    for body in [
        "const a: E = E.A;\n",
        "const a: E.B = E.B;\n",
        "function h(e: E): E {\n  return e;\n}\nh(E.B);\n",
        "const n: number = E.A;\n",
        "function k(n: number): number {\n  return n;\n}\nk(E.A);\n",
        "let e: E = E.A;\ne = E.B;\n",
        "const u: E | number = 5;\n",
        "function g<T extends E>(t: T): E {\n  return t;\n}\n",
        // A cast is the repair: the comparable relation takes a `number`
        // to the enum.
        "const n: number = 2;\nconst z = n as E;\n",
        "let f: E = E.A;\nf = (f | E.B) as E;\n",
    ] {
        accepted(&format!("{ENUM}{body}"));
    }
}

#[test]
fn the_pins_choice_of_overload_and_its_inference_stand() {
    // The pin chooses the first overload by its assignability (`1` is
    // assignable to `E` in TypeScript; its pass of the subtype relation
    // took neither): the strict check reports the argument against it,
    // and the call keeps its type (`string`, no second error at `s`).
    let source = format!(
        "{ENUM}function o(x: E, y: string): string;\nfunction o(x: number, y: number): number;\nfunction o(x: number, y: string | number): string | number {{\n  return x;\n}}\nconst s: string = o(1, \"a\");\n"
    );
    let (ours, pin) = both(&source);
    assert_eq!(seen(&source, &pin), [], "pin: {source}");
    // (Overloads are a feature of their own, STC0018, D-862.)
    let ours: Vec<Seen> = seen(&source, &ours)
        .into_iter()
        .filter(|(_, _, rule)| *rule != Some("feature:overloads"))
        .collect();
    assert_eq!(
        ours,
        [("TS2345".to_string(), "1".to_string(), Some(NOMINAL_ENUMS))]
    );
    // Inference takes `T` from the argument as the pin does; the generic
    // call's argument is then checked against `E`.
    let source = format!(
        "{ENUM}function id<T>(x: T, y: T): T {{\n  return x;\n}}\nconst n: number = 3;\nconst r = id(E.A, n);\nconst m: number = r;\n"
    );
    accepted(&source);
}

#[test]
fn a_conditional_type_and_a_narrowing_keep_the_pins_relation() {
    // `number extends E` is the pin's assignability, which computes a
    // type: the strict check never runs there.
    let source = format!(
        "{ENUM}type Is<T> = T extends E ? \"yes\" : \"no\";\nconst y: Is<number> = \"yes\";\n"
    );
    accepted(&source);
}

// ---------------------------------------------------------------------
// empty-object-type (O-26)
// ---------------------------------------------------------------------

#[test]
fn an_empty_object_type_at_object_is_rejected() {
    for (body, code, at) in [
        ("const e: {} = 5;\nconst o: object = e;\n", "TS2322", "o"),
        (
            "interface I {}\nconst i: I = \"s\";\nconst o: object = i;\n",
            "TS2322",
            "o",
        ),
        // (A class of no member holds no primitive since PRF-019: `3` at
        // it is row `nominal-classes`' error, and its instance relates to
        // `object`, below.)
        (
            "function g<T extends {}>(t: T): object {\n  return t;\n}\n",
            "TS2322",
            "return",
        ),
        (
            "function h(o: object): void {}\nconst e: {} = true;\nh(e);\n",
            "TS2345",
            "e",
        ),
        (
            "const e: {} = 1;\nconst o: object | undefined = e;\n",
            "TS2322",
            "o",
        ),
        ("let a = {};\na = 7;\nconst o: object = a;\n", "TS2322", "o"),
        // The operand of a brand check must be an `object`.
        (
            "class A {\n  #x = 1;\n  static f(o: {}): boolean {\n    return #x in o;\n  }\n}\n",
            "TS2322",
            "o",
        ),
    ] {
        rejected(body, code, at, EMPTY_OBJECT_TYPE);
    }
}

#[test]
fn an_object_literal_and_a_type_of_members_at_object_are_accepted() {
    for body in [
        // An object literal's own type: an object's.
        "const o: object = {};\n",
        "function h(o: object): void {}\nh({});\n",
        "const k = \"a\" in {};\n",
        // A type of members, an `object`, an array.
        "const p: { a: number } = { a: 1 };\nconst o: object = p;\n",
        "function g<T extends object>(t: T): object {\n  return t;\n}\n",
        "const xs: number[] = [];\nconst o: object = xs;\n",
        // `{}` at `{}` or `unknown`.
        "const e: {} = 5;\nconst u: unknown = e;\nconst f: {} = e;\n",
        // An instance of a class of no member, which holds only instances
        // (O-30, D-924).
        "class C {}\nfunction f(c: C): object {\n  const o: object = c;\n  return o;\n}\n",
    ] {
        accepted(body);
    }
}

/// Unions that have `object`, one of each shape the pin relates its own way:
/// a nullable `object`, two and more members, an array, a function and an
/// object type beside it.
const UNIONS_WITH_OBJECT: [&str; 8] = [
    "object | null",
    "string | object",
    "number | object | null",
    "string | Uint8Array | object | null",
    "string[] | object",
    "(() => void) | object",
    "{ a: number } | object",
    "boolean | object | undefined",
];

/// The places a value goes to at the type `T`, with the value `V`.
const PLACES: [&str; 13] = [
    "const x: T = V;\n",
    "function send(b: T): void {}\nsend(V);\n",
    "function f(): void {\n  let x: T;\n  x = V;\n}\n",
    "function r(): T {\n  return V;\n}\n",
    "const r = (): T => (V);\n",
    "const x: { b: T } = { b: V };\n",
    "const x: { b: T } | string = { b: V };\n",
    "const x: { a: { b: T } | null } | string = { a: { b: V } };\n",
    "const x: (T)[] = [V];\n",
    "const x: [T, number] | string = [V, 1];\n",
    "function send(...b: (T)[]): void {}\nsend(V);\n",
    "class K {\n  f: T = V;\n}\n",
    "const x: Record<string, T> = { k: V };\n",
];

fn placed(place: &str, union: &str, value: &str) -> String {
    place.replace('T', union).replace('V', value)
}

#[test]
fn an_object_literal_at_a_union_with_object_is_accepted() {
    // The pin relates a fresh literal's regular type to a union's members
    // (`typeRelatedToSomeType`), and it is an object's as well (D-1955).
    for union in UNIONS_WITH_OBJECT {
        for place in PLACES {
            accepted(&placed(place, union, "{}"));
        }
    }
    for value in ["({})", "({} satisfies {})", "{ ...e }", "c ? {} : {}"] {
        for place in PLACES {
            let place = placed(place, "string | object", value);
            accepted(&format!(
                "const e: {{}} = 5;\nconst c: boolean = Math.random() > 2;\n{place}"
            ));
        }
    }
    // A function whose every return is one, at `object` too.
    for ret in ["object", "string | object", "string[] | object | null"] {
        for function in [
            "() => ({})",
            "() => { return {}; }",
            "function () { return {}; }",
        ] {
            accepted(&format!("const r: () => {ret} = {function};\n"));
        }
    }
}

#[test]
fn a_value_of_an_empty_object_type_at_a_union_with_object_is_rejected() {
    let reads_empty = |source: &str| {
        let (ours, pin) = both(source);
        assert_eq!(seen(source, &pin), [], "pin: {source}");
        let ours = seen(source, &ours);
        assert!(!ours.is_empty(), "{source}");
        for (_, _, row) in ours {
            assert_eq!(row, Some(EMPTY_OBJECT_TYPE), "{source}");
        }
    };
    for union in UNIONS_WITH_OBJECT {
        for place in PLACES {
            let place = placed(place, union, "e");
            reads_empty(&format!("const e: {{}} = 5;\n{place}"));
        }
    }
    // A primitive that a literal's own type would hide: a variable, a
    // parameter or an element widened from one, a branch beside one, a
    // function assigned another.
    for source in [
        "let v = {};\nv = 7;\nconst o: string | object = v;\n",
        "let v = {};\nv = 7;\nconst o: { q: string | object } | null = { q: v };\n",
        "function d(p = {}): string | object {\n  return p;\n}\nd(5);\n",
        "const e: {} = 5;\nconst c: boolean = Math.random() > 2;\nconst o: string | object = c ? {} : e;\n",
        "const e: {} = 0;\nconst o: string | object = e && {};\n",
        "const a = [];\na.push({});\nconst b: {}[] = a;\nb.push(5);\nconst o: boolean | object = a[1]!;\n",
        "const src: { a?: {} } = { a: 5 };\nconst { a = {} } = src;\nconst o: string | object = a;\n",
        "let f = () => ({});\nf = () => 5;\nconst r: () => string | object = f;\n",
        "let z = {};\nz = 5;\nconst c: boolean = Math.random() > 2;\nconst r: () => string | object = () => c ? z : {};\n",
        "const o: (boolean | object)[] = [{}, 5 as {}];\n",
    ] {
        reads_empty(source);
    }
}

/// What the programs of the next two tests hold: a number at `{}`, in a
/// variable, a member and an array.
const HELD: &str = "const e: {} = 5;\nlet w: {} = 1;\nconst h: { n?: {}; l?: {}[] } = { n: 5, l: [5] };\nconst s: { q?: {} } = { q: 5 };\nlet y: { q: {} } = { q: 1 };\nlet ys: {}[] = [];\nconst c: boolean = Math.random() > 2;\nconst k: string = \"q\";\n";

#[test]
fn a_primitive_that_a_literal_gives_its_type_is_rejected() {
    // TypeScript's union keeps one of two types of the same members, and so a
    // literal's for the `{}` beside it; a variable of no written type is read
    // with the literal's; and an assignment's target may write through the
    // literal (D-1955). In each program the read is a number.
    for source in [
        // A logical assignment's target keeps its own value.
        "const o: { q: string | object } = { q: (h.n ??= {}) };\n",
        "const o: { q: string | object } = { q: (w ||= {}) };\n",
        "const o: { q: string | object } = { q: (w = e || {}) };\n",
        "const o: (string | object)[] = [(w = h.n ?? {}), {}];\n",
        "const o: { q: string | object } = { q: c ? {} : (w ||= {}) };\n",
        // A site within the value, checked first, sees no assignment.
        "const o: (string | object)[] = [({} satisfies string | object), (w ||= {})];\n",
        // A spread gives what is there beside the literal.
        "const o: (string | object)[] = [...(h.l ?? [{}])];\n",
        "const o: (string | object)[] = [{}, ...(h.l ?? [])];\n",
        "const o: { q: string | object } | null = { q: {}, ...s };\n",
        "const o: { p: { q: string | object } } | null = { p: { q: {}, ...s } };\n",
        "const o: ({ q: string | object } | null)[] = [{ q: {}, ...s }, { q: {} }];\n",
        // What the variable holds after the call.
        "function m(): boolean | object {\n  let x;\n  const g = (): boolean => {\n    x = 5;\n    return true;\n  };\n  const o: boolean | object = (x = {}) && g() && x;\n  return o;\n}\n",
        // The other holder writes a number: `y.q = 5`, `ys[0] = 5`.
        "const o: { readonly q: string | object } | null = c ? (y = { q: {} }) : null;\n",
        "const o: { p: { readonly q: string | object } } = { p: (y = { q: {} }) };\n",
        "const o: { p: readonly (string | object)[] } = { p: (ys = [{}]) };\n",
    ] {
        let source = format!("{HELD}{source}");
        let (ours, pin) = both(&source);
        assert_eq!(seen(&source, &pin), [], "pin: {source}");
        let rows: Vec<_> = seen(&source, &ours)
            .into_iter()
            .map(|seen| seen.2)
            .collect();
        assert_eq!(rows, [Some(EMPTY_OBJECT_TYPE)], "{source}");
    }
}

#[test]
fn a_literal_beside_an_assignment_or_a_spread_is_accepted() {
    // The neighbours: what the assignment or the spread gives is no part of
    // what the literal is one of.
    for source in [
        "const o: { q: string | object } | null = { ...s, q: {} };\n",
        "const o: ({ q: string | object } | null)[] = [{ ...s, q: {} }, { ...s, q: {} }];\n",
        "const o: { p: {}; q: string | object } | null = { p: (w = 5), q: {} };\n",
        "const o: { p: {}[]; q: (string | object)[] } | null = { p: [...ys], q: [{}] };\n",
        "const o: { q: string | object } | null = { q: c ? {} : { a: 1 } };\n",
        "let o: { q: string | object } | null = null;\no = { q: {} };\n",
        "let o: string | object = 1 > 2 ? \"\" : \"a\";\no = {};\n",
    ] {
        accepted(&format!("{HELD}{source}"));
    }
}

#[test]
fn many_literals_at_unions_with_object_are_told_in_linear_time() {
    // Each literal asks what is above it: a spread below each of many
    // nested unions, and many properties before a spread's last.
    let nested = |levels: usize| {
        let mut value = String::from("[...ys]");
        let mut ty = String::from("(string | object)[]");
        for _ in 0..levels {
            value = format!("[{{}}, {value}]");
            ty = format!("(object | {ty})[]");
        }
        format!("const ys: object[] = [];\nconst o: {ty} = {value};\n")
    };
    let wide = |count: usize| {
        let mut source = String::from(
            "const s: { z?: number } = {};\nconst o: Record<string, unknown> & { q: string | object } = { ...s, q: {}",
        );
        for index in 0..count {
            write!(source, ", p{index}: {{}}").unwrap();
        }
        source.push_str(" };\n");
        source
    };
    for (source, is_refused) in [(nested(100), true), (wide(4_000), false)] {
        let started = Instant::now();
        let (ours, _) = both(&source);
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        // (The arrays above a spread are refused, D-1955.)
        for (_, _, row) in seen(&source, &ours) {
            assert_eq!((row, is_refused), (Some(EMPTY_OBJECT_TYPE), true));
        }
    }
}

/// A function of the statements `body` below [`HELD`].
fn in_a_function(body: &str) -> String {
    format!("{HELD}function m(): void {{\n  {body}\n}}\nm();\n")
}

/// Asserts that each of `bodies` has the one error of row `empty-object-type` in
/// `submilli` mode, and no diagnostic in `pin` mode.
fn numbers_at_object(bodies: &[&str]) {
    for body in bodies {
        let source = in_a_function(body);
        let (ours, pin) = both(&source);
        assert_eq!(seen(&source, &pin), [], "pin: {source}");
        let rows: Vec<_> = seen(&source, &ours)
            .into_iter()
            .map(|seen| seen.2)
            .collect();
        assert_eq!(rows, [Some(EMPTY_OBJECT_TYPE)], "{source}");
    }
}

fn objects_at_object(bodies: &[&str]) {
    for body in bodies {
        accepted(&in_a_function(body));
    }
}

#[test]
fn a_number_beside_a_literal_at_object_is_rejected() {
    // I-3628: TypeScript's union keeps the literal's fresh type for the `{}` beside
    // it. In each program a number is at `object`.
    numbers_at_object(&[
        "const o: { q: object } = { q: (h.n ??= {}) };",
        "const o: { q: object } = { q: h.n ??= {} };",
        "const o: { q: object } = { q: {}, ...s };",
        "const o: { q: object } = { q: (w ||= {}) };",
        "const o: { p: { q: object } } = { p: { q: {}, ...s } };",
        "const o: { q: object } = { q: {}, ...(c ? s : { a: 1 }) };",
        "const o: { q: object } = { q: {}, ...(c && y) };",
        "const o: object[] = [{}, ...(h.l ?? [])];",
        "const o: object[] = [...(h.l ?? [{}])];",
        "const o: object[] = [(w ||= {}), {}];",
        "const o: [object] = [(h.n ??= {})];",
        "const o: Record<string, object> = { a: {}, b: (h.n ??= {}) };",
        "const o: Record<string, object> = { [k]: (h.n ??= {}) };",
        "const o: { q: object } = c ? { q: {} } : { q: (h.n ??= {}) };",
        "const o: { q: object } = { q: ({ q: (h.n ??= {}) }).q };",
        "const o: { q: string | object } = { q: (h.n ??= {}) };",
        "const o: { q?: object } = { q: (h.n ??= {}) };",
        "let o: { q: object };\n  o = { q: (h.n ??= {}) };",
        "let o: object;\n  ({ q: o } = { q: (h.n ??= {}) });",
        "let o: object;\n  [o] = [(h.n ??= {})];",
        "for (const o of [(h.n ??= {}), {}]) {\n    const p: object = o;\n  }",
        "((p: { q: object }): void => {})({ q: (h.n ??= {}) });",
        "((...p: object[]): void => {})({}, (h.n ??= {}));",
        // An argument that a spread gives.
        "((...p: object[]): void => {})(...(h.l ?? [{}]));",
        "((...p: object[]): void => {})({}, ...(h.l ?? [{}]));",
        "((p: { q: object }): void => {})(...[{ q: {}, ...s }]);",
        "((p: object): void => {})(...([h.n ?? {}] as const));",
        "((n: number, p: {}, q: object): void => {})(1, ...([{}, h.n ?? {}] as const));",
        "const a: object[] = [];\n  a.push(...(h.l ?? [{}]));",
        "let r;\n  r = [{}];\n  r[0] = 5;\n  ((...p: object[]): void => {})({}, ...r);",
        "const f = (): { q: object } => ({ q: (h.n ??= {}) });",
        "const o = { q: (h.n ??= {}) } satisfies { q: object };",
        "const o: { readonly q: object } = { q: (h.n ??= {}) } as const;",
        "const o: { readonly q: object } = { q: h.n ?? {} } as const;",
    ]);
}

#[test]
fn a_literal_that_another_holder_writes_is_no_object_of_its_own() {
    // `y.q = 5`, `ys[0] = 5` and `w = 5` are each right at the holder's type.
    numbers_at_object(&[
        "const o: { q: readonly object[] } = { q: (ys = [{}]) };\n  ys[0] = 5;",
        "const o: readonly object[] = (ys = [{}]);\n  ys[0] = 5;",
        "const o: { readonly q: object } = (y = { q: {} });\n  y.q = 5;",
        "const o: { p: { readonly q: object } } = { p: (y = { q: {} }) };\n  y.q = 5;",
        "let r;\n  r = { q: {} };\n  y = r;\n  y.q = 5;\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const z = r;\n  z.q = 5;\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const o: { readonly q: object } = r;\n  r.q = 5;",
        "let r;\n  r = [{}];\n  r.push(5);\n  const o: object = r[1]!;",
        "let r;\n  r = [{}];\n  const o: readonly object[] = r;\n  r[0] = 5;",
        "let zs: readonly {}[] = [];\n  let a;\n  const o: object[] = (zs = (a = [{}]));\n  a[0] = 5;",
    ]);
    // What is assigned is the value itself: a write of the variable is of another.
    objects_at_object(&[
        "const o: { q: object } = { q: (w = {}) };\n  w = 5;",
        "const o: { q: object } = { q: (y.q = {}) };\n  y.q = 5;",
    ]);
}

#[test]
fn a_variable_of_no_written_type_is_an_object_where_each_assignment_is() {
    numbers_at_object(&[
        // A closure that a call may have run.
        "let x;\n  const g = () => {\n    x = 5;\n  };\n  x = {};\n  g();\n  const o: object = x;",
        "let x;\n  const g = () => {\n    x = e;\n  };\n  x = {};\n  g();\n  const o: { q: object } = { q: x };",
        // One assignment of several, beside the literal's.
        "let x;\n  x = h.n ?? {};\n  const o: object = x;",
        "let x;\n  x = (w ||= {});\n  const o: object = x;",
        "let x;\n  if (c) {\n    x = e;\n  } else {\n    x = {};\n  }\n  const o: object = x;",
        "let x;\n  x = {};\n  for (const _ of [1, 2]) {\n    const o: object = x;\n    x = e;\n  }",
        "let x;\n  x = {};\n  let z;\n  z = c ? x : e;\n  const o: object = z;",
        "let q;\n  q = h.n ?? {};\n  const o: { q: object } = { q };",
        "let x;\n  for (x of [e, {}]) {\n    const o: object = x;\n  }",
        "let x;\n  [x] = [h.n ?? {}];\n  const o: object = x;",
        "let r;\n  r = { q: {}, ...s };\n  const o: object = r.q;",
        "let r;\n  r = { q: h.n ?? {} };\n  const o: { q: object } = { ...r };",
        // A closure called twice: its write is before its second read.
        "let r;\n  r = { q: {} };\n  const f = (): object => {\n    const o: object = r.q;\n    r.q = 5;\n    return o;\n  };\n  f();\n  f();",
    ]);
    objects_at_object(&[
        "let x;\n  x = {};\n  const o: object = x;",
        "let x;\n  x = e;\n  x = {};\n  const o: object = x;",
        "let x;\n  x = {};\n  const o: object = x;\n  x = 5;",
        "let x;\n  if (c) {\n    x = {};\n  } else {\n    x = {};\n  }\n  const o: { q: object } = { q: x };",
        "let x;\n  const g = () => {\n    x = {};\n  };\n  x = {};\n  g();\n  const o: object = x;",
        "let x;\n  x = h.n ?? {};\n  if (typeof x === \"object\") {\n    const o: object = x;\n  }",
        "let x;\n  x = {};\n  for (const _ of [1, 2]) {\n    x = {};\n  }\n  const o: object = x;",
        "let q;\n  q = {};\n  const o: { q: object } = { q };",
        "let q;\n  q = e;\n  q = {};\n  const f = (): { q: object } => ({ q });",
        "let x;\n  x = {};\n  const g = (y: typeof x): typeof x => y;\n  const o: object = x;",
        // A parameter of the variable's name is no use of it.
        "let q;\n  const g = ({ q }: { q: {} }) => ({ q });\n  g({ q: e });\n  q = {};\n  const o: object = q;",
        "let r;\n  r = { q: {} };\n  const o: { q: object } = r;",
        "let r;\n  r = { q: {} };\n  const o: object = r.q;\n  r.q = 5;",
        "let r;\n  r = { a: { q: {} } };\n  const o: { a: { q: object } } = { ...r };",
        "let r;\n  r = [{}];\n  const o: object[] = [...r];",
    ]);
}

#[test]
fn a_use_of_a_variable_writes_the_part_it_names() {
    // Another member is written or read, or an object is written: `r.q` stays one.
    objects_at_object(&[
        "let r;\n  r = { q: {}, n: 0 };\n  r.n += 1;\n  const o: object = r.q;",
        "let r;\n  r = { q: {}, n: 0 };\n  r.n = 1;\n  const o: { q: object; n: number } = r;",
        "let r;\n  r = { q: {}, l: [1] };\n  const a = r.l.length;\n  r.l.push(2);\n  const o: object = r.q;",
        "let r;\n  r = { q: { q: {} } };\n  const o: object = r.q.q;",
        "let r;\n  r = [{ q: {} }];\n  const o: object = r[0]!.q;",
        "let r;\n  r = [{ q: {}, n: 1 }];\n  const t = r.map((v) => v.n);\n  r.sort((a, b) => a.n - b.n);\n  r.forEach((v) => {\n    v.n += 1;\n  });\n  const o: object = r[0]!.q;",
        "let r;\n  r = [{ q: {}, n: 1 }];\n  const t = r.reduce((sum, v) => {\n    sum.n += v.n;\n    return sum;\n  }, { n: 0 });\n  const o: object = r[0]!.q;",
        "let r;\n  r = [{ q: {}, n: 1 }];\n  const t = r.map((v) => ({ v, n: 1 }));\n  t[0]!.n = 5;\n  const o: object = r[0]!.q;",
        "let r;\n  r = { q: {} };\n  const z = r;\n  z.q = c ? {} : {};\n  const o: { q: object } = r;",
        "let r;\n  r = { a: { q: {} }, b: { q: {} } };\n  r.b.q = 5;\n  const o: object = r.a.q;",
        "let r;\n  r = { q: {} };\n  const z = { ...r };\n  z.q = 5;\n  const o: { q: object } = r;",
        "let r;\n  r = [{}];\n  r.push({}, ...[{}]);\n  const o: object = r[0]!;",
        "let r;\n  r = { q: {} };\n  const t = [r].map((z) => z);\n  t[0]!.q = {};\n  const o: { q: object } = r;",
        "let r;\n  r = { q: {} };\n  ((p: { q: object }): void => {})(...[r]);",
        "let best = null;\n  for (const v of [1, 2]) {\n    if (best === null) {\n      best = { n: v, m: {} };\n    } else {\n      best.n += v;\n    }\n  }\n  const o: { n: number; m: object } | null = best;",
        // One that has itself within, at every depth.
        "let r;\n  r = { q: {} };\n  if (c) {\n    r = { q: r };\n  }\n  const o: object = r.q;",
        // A pattern with a hole, and one within another.
        "let r;\n  r = [{}, {}];\n  const [, b] = r;\n  const o: object[] = r;",
        "let r;\n  r = [{}, {}];\n  const [a, , b] = [r, r, r];\n  const o: object[] = r;",
        "let r;\n  r = [{}, {}];\n  for (const [, b] of [r]) {\n  }\n  const o: object[] = r;",
        "let r;\n  r = [[{}, {}]];\n  r.forEach(([, b]) => {\n  });\n  const o: object[][] = r;",
        "let r;\n  r = { q: {} };\n  const [{ q }] = [r];\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const { a: { q } } = { a: r };\n  const o: object = r.q;",
        // A default, of a pattern or of a parameter.
        "let r;\n  r = { q: {} };\n  const [{ z } = { z: r }] = [{ z: r }];\n  const o: object = r.q;",
        "let r;\n  r = { q: {}, n: 1 };\n  const [{ n } = r] = [r];\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const a = [r];\n  const [z = r] = a;\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const f = (z = { a: [r] }) => z.a.length;\n  f();\n  const o: object = r.q;",
        // A function of the library that reads it, or gives a copy.
        "let r;\n  r = { q: {}, n: 1 };\n  const t = Object.assign({}, r, { z: 1 });\n  t.q = 5;\n  const o: object = r.q;",
        "let r;\n  r = { q: {}, n: 1 };\n  Object.assign(r, { n: 2 });\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const l = [{ q: {} }];\n  l.includes(r);\n  const o: object = r.q;",
        "let r;\n  r = [{}];\n  const t = Array.from(r);\n  t[0] = 5;\n  const o: object = r[0]!;",
        // A member that is tested, and one that is assigned before the read.
        "let r;\n  r = { a: { q: h.n ?? {} } };\n  if (typeof r.a.q !== \"object\") {\n    r.a.q = {};\n  }\n  const o: object = r.a.q;",
        "let r;\n  r = [{ q: h.n ?? {} }];\n  r[0]!.q = {};\n  const o: object = r[0]!.q;",
        "let r;\n  r = { q: h.n ?? {} };\n  if (typeof r.q === \"object\") {\n    const o: object = r.q;\n  }",
        "let r;\n  r = { q: h.n ?? {} };\n  r.q = {};\n  const o: object = r.q;",
    ]);
    numbers_at_object(&[
        // The part itself, by what else has it.
        "let r;\n  r = { a: { q: {} }, b: { q: {} } };\n  r.b.q = 5;\n  const o: object = r.b.q;",
        "let r;\n  r = { a: { q: {} } };\n  const z = { ...r };\n  z.a.q = 5;\n  const o: object = r.a.q;",
        "let r;\n  r = { q: {} };\n  r.q = e;\n  const o: object = r.q;",
        "let r;\n  r = { a: { q: {} } };\n  r.a = y;\n  const o: object = r.a.q;",
        "let r;\n  r = { a: { q: {} } };\n  r.a = { q: 5 };\n  const o: object = r.a.q;",
        "let r;\n  let z;\n  z = r = { q: {} };\n  z.q = 5;\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  let t;\n  t = [r];\n  t[0]!.q = 5;\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  let t;\n  t = { a: r };\n  t.a.q = 5;\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  let t;\n  [t] = [r];\n  t.q = 5;\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const [, [t]] = [0, [r]];\n  t.q = 5;\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const [z = r] = [];\n  z.q = 5;\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const f = ({ z } = { z: r }) => {\n    z.q = 5;\n  };\n  f();\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const f = (z: { q: {} } = r) => {\n    z.q = 5;\n  };\n  f();\n  const o: object = r.q;",
        "let r;\n  r = [{}];\n  r.forEach((v, i, all) => {\n    all[0] = 5;\n  });\n  const o: object = r[0]!;",
        "let r;\n  r = [{ q: {} }];\n  r.forEach((v) => {\n    v.q = 5;\n  });\n  const o: object = r[0]!.q;",
        "let r;\n  r = [{ q: {} }];\n  const t = r.map((v) => v);\n  t[0]!.q = 5;\n  const o: object = r[0]!.q;",
        "let r;\n  r = [{ q: {} }];\n  for (const v of r) {\n    v.q = 5;\n  }\n  const o: object = r[0]!.q;",
        "let r;\n  r = { q: { v: {} } };\n  const t = Object.assign({}, r);\n  t.q.v = 5;\n  const o: object = r.q.v;",
        "let r;\n  r = { q: {} };\n  Object.assign(r, { q: 5 });\n  const o: object = r.q;",
        "let r;\n  r = [{ q: {} }];\n  const t = Array.from(r);\n  t[0]!.q = 5;\n  const o: object = r[0]!.q;",
        // A member that is assigned an object, and then written by another name.
        "let r;\n  r = { a: { q: {} } };\n  r.a.q = {};\n  const z = r.a;\n  z.q = 5;\n  const o: object = r.a.q;",
        "let r;\n  r = [{}, {}];\n  r[0] = {};\n  const i: number = 0;\n  r[i] = 5;\n  const o: object = r[0]!;",
        // A function that the read's own runs, its result used.
        "let r;\n  r = { q: {} };\n  const g = (): number => {\n    r = { q: 5 };\n    return 1;\n  };\n  const t = g();\n  const o: object = r.q;",
        "let x;\n  const g = (): boolean => {\n    x = 5;\n    return true;\n  };\n  x = {};\n  if (g()) {\n    const o: object = x;\n  }",
        // Its variable is assigned again after the member was.
        "let r;\n  const g = (): void => {\n    r = { q: 5 };\n  };\n  r = { q: {} };\n  r.q = {};\n  g();\n  const o: object = r.q;",
    ]);
    // Deeper than a use is followed: a number may be there where one that has the value
    // writes one (D-1979).
    let deep = |write: &str| {
        let mut body = String::from("let r0;\n  r0 = { q: {} };\n");
        for index in 1..=12 {
            let within = index - 1;
            writeln!(body, "  let r{index};\n  r{index} = {{ z: r{within} }};").unwrap();
        }
        let path = ".z".repeat(12);
        write!(
            body,
            "  const z = r12{path};\n  {write}\n  const o: object = r0.q;"
        )
        .unwrap();
        body
    };
    objects_at_object(&[&deep("z.q = {};")]);
    numbers_at_object(&[&deep("z.q = 5;")]);
}

#[test]
fn a_number_that_a_union_with_object_hides_is_rejected() {
    // I-3687: TypeScript joins `{}` and `object` into `object`, and no trace of the `{}` is
    // left where a variable of no written type, or a member of one, holds it.
    numbers_at_object(&[
        "const oo: object = [1];\n  let x;\n  let a;\n  a = [{}];\n  a[0] = 5;\n  if (c) { x = a[0]!; } else { x = oo; }\n  const o: object = x;",
        "const oo: object = [1];\n  let x;\n  let a;\n  a = [{}];\n  a[0] = 5;\n  x = c ? a[0]! : oo;\n  const o: object = x;",
        "const oo: object = [1];\n  let a;\n  a = [{}];\n  a[0] = 5;\n  const o: object = c ? a[0]! : oo;",
        "const oo: object = [1];\n  let x;\n  if (c) { x = e; } else { x = oo; }\n  const o: object = x;",
        "const oo: object = [1];\n  const x = c ? (h.n ??= {}) : oo;\n  const o: object = x;",
        "const oo: object = [1];\n  let x = c ? (h.n ??= {}) : oo;\n  const f = (): object => x;",
        "const oo: object = [1];\n  const { x } = { x: c ? (h.n ??= {}) : oo };\n  const o: object = x;",
        "const oo: object = [1];\n  let a;\n  a = [oo, h.n ?? {}];\n  const o: object = a[1]!;",
        "const oo: object = [1];\n  for (const x of [c ? (h.n ??= {}) : oo]) { const o: object = x; }",
        "const oo: object = [1];\n  const [x] = [c ? (h.n ??= {}) : oo];\n  const o: object = x;",
        "const oo: object = [1];\n  const r = { q: c ? (h.n ??= {}) : oo };\n  const o: object = r.q;",
        "const oo: object = [1];\n  const r = { q: c ? (h.n ??= {}) : oo, p: {} };\n  const o: object = r.q;",
        // Its neighbours: by a test on one way, and through a member.
        "const oo: object = [1];\n  let x;\n  let a;\n  a = [{}];\n  a[0] = 5;\n  if (!c) { x = h.n ?? {}; if (typeof x !== \"object\") { return; } } else { x = a[0]!; }\n  const o: object = x;",
        "const oo: object = [1];\n  let r;\n  let a;\n  a = [{}];\n  a[0] = 5;\n  if (c) { r = { q: a[0]! }; } else { r = { q: oo }; }\n  const o: object = r.q;",
        "const oo: object = [1];\n  let r;\n  let a;\n  a = [{}];\n  a[0] = 5;\n  if (c) { r = { q: a[0]! }; } else { r = { q: oo }; }\n  const o: { q: object } = r;",
        "const oo: object = [1];\n  let r;\n  let a;\n  a = [{}];\n  a[0] = 5;\n  const t: { q: object } = { q: oo };\n  if (c) { r = { q: a[0]! }; } else { r = t; }\n  const o: { readonly q: object } = r;",
        "const oo: object = [1];\n  let x;\n  let a;\n  a = [{}];\n  a[0] = 5;\n  if (c) { x = a[0]!; } else { x = oo; }\n  const o: { q: object } = { q: x };",
        "const oo: object = [1];\n  let x;\n  let a;\n  a = [{}];\n  a[0] = 5;\n  if (c) { x = a[0]!; } else { x = oo; }\n  ((p: object): void => {})(x);",
    ]);
    objects_at_object(&[
        "const oo: object = [1];\n  let x;\n  if (c) { x = {}; } else { x = oo; }\n  const o: object = x;",
        "const oo: object = [1];\n  let x;\n  let a;\n  a = [{}];\n  if (c) { x = a[0]!; } else { x = oo; }\n  const o: object = x;",
        "const oo: object = [1];\n  let x;\n  x = h.n ?? {};\n  if (typeof x !== \"object\") { x = oo; }\n  const o: object = x;",
        "const oo: object = [1];\n  let r;\n  if (c) { r = { q: {} }; } else { r = { q: oo }; }\n  const o: { q: object } = r;",
        "const oo: object = [1];\n  let x = null;\n  for (const v of [oo, {}]) { x = v; }\n  const o: object | null = x;",
        "const oo: object = [1];\n  let a;\n  a = [h.n ?? {}];\n  a[0] = oo;\n  const o: object = a[0]!;",
        "const oo: object = [1];\n  const x = c ? {} : oo;\n  const o: object = x;",
        "const oo: object = [1];\n  const x = c ? (w = {}) : oo;\n  w = 5;\n  const o: object = x;",
        "const oo: object = [1];\n  const { x } = { x: c ? {} : oo };\n  const o: object = x;",
    ]);
}

#[test]
fn an_element_that_a_method_moves_is_written_at_another_place() {
    // I-3688: `t.reverse()` puts the `r` of `t[0]` at `t[1]`.
    numbers_at_object(&[
        "let t;\n  let r;\n  r = { q: {} };\n  t = [r, { q: {} }];\n  t.reverse();\n  t[1]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = [{ q: {} }, r];\n  t.shift();\n  t[0]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = [r];\n  t.unshift({ q: {} });\n  t[1]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = [{ q: {} }, r];\n  t.splice(0, 1);\n  t[0]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = [{ q: {} }, r];\n  t.copyWithin(0, 1);\n  t[0]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {}, n: 2 };\n  t = [r, { q: {}, n: 1 }];\n  t.sort((a, b) => a.n - b.n);\n  t[1]!.q = 5;\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const t = [{ q: {} }, r].reverse();\n  t[0]!.q = 5;\n  const o: object = r.q;",
        // By another name of the array, or a member that has it.
        "let t;\n  let r;\n  r = { q: {} };\n  t = [r, { q: {} }];\n  const z = t;\n  z.reverse();\n  t[1]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  let z;\n  z = (t = [r, { q: {} }]);\n  t.reverse();\n  z[1]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = { l: [r, { q: {} }] };\n  t.l.reverse();\n  t.l[1]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = [r, { q: {} }];\n  const f = <T>(a: T[]): void => { a.reverse(); };\n  f(t);\n  t[1]!.q = 5;\n  const o: object = r.q;",
        // An element that was assigned an object is another one after the move.
        "let a;\n  a = [{}, {}];\n  a[0] = {};\n  a[1] = 5;\n  a.reverse();\n  const o: object = a[0]!;",
        "let a;\n  a = [{}, h.n ?? {}];\n  a[0] = {};\n  a.shift();\n  const o: object = a[0]!;",
        "let a;\n  a = [h.n ?? {}, h.n ?? {}];\n  a[0] = {};\n  const z = a;\n  z.reverse();\n  const o: object = a[0]!;",
    ]);
    objects_at_object(&[
        "let t;\n  let r;\n  r = { q: {} };\n  t = [r, { q: {} }];\n  t.reverse();\n  t[1]!.q = {};\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = [r, { q: {} }];\n  t[1]!.q = 5;\n  const o: object = r.q;",
        "let a;\n  a = [h.n ?? {}, h.n ?? {}];\n  a.reverse();\n  a[0] = {};\n  const o: object = a[0]!;",
        "let a;\n  a = [h.n ?? {}, {}];\n  a[0] = {};\n  a[1] = 5;\n  const o: object = a[0]!;",
        "let r;\n  r = { q: h.n ?? {}, l: [3, 1] };\n  r.q = {};\n  r.l.sort();\n  const o: object = r.q;",
        "let r;\n  r = { q: {}, l: [{ v: 1 }, { v: 0 }] };\n  r.l.sort((a, b) => a.v - b.v);\n  r.l[0]!.v = 3;\n  const o: object = r.q;",
    ]);
}

#[test]
fn a_member_of_an_object_that_its_holder_is_assigned_again_is_the_new_ones() {
    // TypeScript's comparison of `t[0]!.q` with the `t` of `t = …` stops at the `!`, so that
    // what `t[0]!.q = {}` gave would be there still.
    numbers_at_object(&[
        "let t;\n  t = [{ q: {} }];\n  t[0]!.q = {};\n  t = [{ q: h.n ?? {} }];\n  const o: object = t[0]!.q;",
        "let t;\n  t = [{ q: {} }];\n  t[0]!.q = {};\n  if (c) { t = [{ q: {}, ...s }]; }\n  const o: object = t[0]!.q;",
        "let t;\n  t = [{ q: {} }];\n  if (typeof t[0]!.q === \"object\") { t = [{ q: h.n ?? {} }]; const o: object = t[0]!.q; }",
        "let t;\n  t = [[{ q: {} }]];\n  t[0]![0]!.q = {};\n  t[0] = [{ q: h.n ?? {} }];\n  const o: object = t[0]![0]!.q;",
    ]);
    objects_at_object(&[
        "let t;\n  t = [{ q: {} }];\n  t[0]!.q = {};\n  t = [{ q: {} }];\n  const o: object = t[0]!.q;",
        "let t;\n  t = [{ q: {} }];\n  t = [{ q: h.n ?? {} }];\n  t[0]!.q = {};\n  const o: object = t[0]!.q;",
        "let t;\n  t = [{ q: h.n ?? {} }];\n  if (typeof t[0]!.q === \"object\") { const o: object = t[0]!.q; }",
    ]);
}

#[test]
fn a_pattern_within_one_of_an_assignment_gives_its_targets() {
    // I-3688.
    numbers_at_object(&[
        "let r;\n  let t;\n  r = { q: {} };\n  [[t]] = [[r]];\n  t.q = 5;\n  const o: object = r.q;",
        "let r;\n  let t;\n  r = { q: {} };\n  ({ a: { b: t } } = { a: { b: r } });\n  t.q = 5;\n  const o: object = r.q;",
        "let r;\n  let t;\n  r = { q: {} };\n  [{ b: [t] }] = [{ b: [r] }];\n  t.q = 5;\n  const o: object = r.q;",
    ]);
    objects_at_object(&[
        "let r;\n  let t;\n  r = { q: {} };\n  [[t]] = [[r]];\n  t.q = {};\n  const o: object = r.q;",
        "let r;\n  let t;\n  r = { q: {}, n: 1 };\n  [[t]] = [[r]];\n  t.n = 5;\n  const o: object = r.q;",
    ]);
}

#[test]
fn a_use_or_a_call_within_an_operand_is_one() {
    // I-3688: TypeScript keeps no flow of an operand that changes none.
    numbers_at_object(&[
        "let r;\n  r = { q: {} };\n  const z = c ? r : r;\n  z.q = 5;\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const z = c && r;\n  if (z) { z.q = 5; }\n  const o: object = r.q;",
        "let r;\n  r = { q: {} };\n  const n: { q: {} } | null = null;\n  const z = (c ? n : null) ?? r;\n  z.q = 5;\n  const o: object = r.q;",
        "let x;\n  const g = (): number => { x = 5; return 1; };\n  x = {};\n  const t = c ? g() : g();\n  const o: object = x;",
        "let x;\n  const g = (): number => { x = 5; return 1; };\n  x = {};\n  const t = c && g();\n  const o: object = x;",
        "let x;\n  const g = (): number => { x = 5; return 1; };\n  x = {};\n  const t = h?.n === g();\n  const o: object = x;",
        // A call in an operand, and a read in a later turn of the loop.
        "let x;\n  const g = (): number => { x = 5; return 1; };\n  x = {};\n  for (const i of [1, 2]) { const t = c ? (i === 1 ? g() : 1) : 0; if (i === 2) { const o: object = x; } }",
    ]);
    objects_at_object(&[
        "let r;\n  r = { q: {} };\n  const z = c ? r : r;\n  z.q = {};\n  const o: object = r.q;",
        "let x;\n  const g = (): number => { x = 5; return 1; };\n  x = {};\n  const o: object = x;\n  const t = c ? g() : g();",
        "let x;\n  const g = (): number => { x = 5; return 1; };\n  const t = c ? g() : g();\n  x = {};\n  const o: object = x;",
        // The other operand's call is none before the read.
        "let x;\n  const g = (): number => { x = 5; return 1; };\n  x = {};\n  const u = (p: object): number => 1;\n  const t = c ? u(x) : g();",
    ]);
}

#[test]
fn what_a_rest_of_an_object_pattern_has_is_told() {
    // I-3688: a declaration's, an assignment's, and a loop's.
    numbers_at_object(&[
        "const { a, ...q } = { a: 1, b: h.n ?? {} };\n  const o: { readonly b: object } = q;",
        "const { a, ...q } = { a: 1, b: h.n ?? {} };\n  const o: object = q.b;",
        "const { ...q } = { q: {}, ...s };\n  const o: { readonly q: object } = q;",
        "const { a, ...q } = { a: 1, b: {} };\n  const z: { b: {} } = q;\n  z.b = 5;\n  const o: object = q.b;",
        "const { a, ...q } = { a: 1, b: h.n ?? {} };\n  const z = q;\n  const o: object = z.b;",
        "const { p: { ...q } } = { p: { b: h.n ?? {} } };\n  const o: { readonly b: object } = q;",
        "const [{ ...q }] = [{ b: h.n ?? {} }];\n  const o: { readonly b: object } = q;",
        "for (const { a, ...q } of [{ a: 1, b: h.n ?? {} }]) { const o: { readonly b: object } = q; }",
        "let r;\n  r = { a: 1, b: {} };\n  r.b = 5;\n  const { a, ...q } = r;\n  const o: { readonly b: object } = q;",
        "const { a, ...q } = { a: 1, b: h.n ?? {} };\n  const o: { readonly b: object } = { ...q };",
        "let o: { q: object } = { q: {} };\n  ({ ...o } = { q: {}, ...s });",
        "let o: { q: object } = { q: {} };\n  let a: number;\n  ({ a, ...o } = { a: 1, q: h.n ?? {} });",
    ]);
    objects_at_object(&[
        "const { a, ...q } = { a: 1, b: {} };\n  const o: { readonly b: object } = q;",
        "const { a, ...q } = { a: 1, b: {} };\n  const o: object = q.b;",
        "const { b, ...q } = { a: {}, b: h.n ?? {} };\n  const o: { readonly a: object } = q;",
        "for (const { a, ...q } of [{ a: 1, b: {} }]) { const o: { readonly b: object } = q; }",
        "let o: { q: object } = { q: {} };\n  let p: {} = 1;\n  ({ p, ...o } = { p: h.n ?? {}, q: {} });",
        "const { a, ...q } = { a: 1, b: h.n ?? {} };\n  if (typeof q.b === \"object\") { const o: object = q.b; }",
    ]);
}

#[test]
fn a_member_that_was_assigned_is_written_by_another_way_to_its_object() {
    // I-3688: `r.q = {}` says nothing of `r.q` once `z.q = 5` was run.
    numbers_at_object(&[
        "let z;\n  z = { q: {} };\n  let r;\n  r = z;\n  r.q = {};\n  z.q = 5;\n  const o: object = r.q;",
        "let z;\n  z = { q: {} };\n  let r;\n  r = { a: z };\n  r.a.q = {};\n  z.q = 5;\n  const o: object = r.a.q;",
        "let z;\n  z = { q: {} };\n  let r;\n  r = [z];\n  r[0]!.q = {};\n  z.q = 5;\n  const o: object = r[0]!.q;",
        "let z;\n  z = { q: {} };\n  let r;\n  r = { a: z, b: z };\n  r.a.q = {};\n  y = r.b;\n  y.q = 5;\n  const o: object = r.a.q;",
        "const sh: { q: {} } = { q: 1 };\n  let r;\n  r = { a: sh };\n  r = { a: { q: {} } };\n  r.a = sh;\n  r.a.q = {};\n  sh.q = 5;\n  const o: object = r.a.q;",
        "let z;\n  z = { q: {} };\n  let r;\n  let j;\n  j = z;\n  r = j;\n  r.q = {};\n  z.q = 5;\n  const o: object = r.q;",
        "let z;\n  z = { q: {} };\n  let r;\n  const k2 = z;\n  r = z;\n  r.q = {};\n  k2.q = 5;\n  const o: object = r.q;",
        "let z;\n  z = { q: {} };\n  let r;\n  [r] = [z];\n  r.q = {};\n  z.q = 5;\n  const o: object = r.q;",
        "let z;\n  z = { q: {} };\n  let r;\n  for (r of [z]) { r.q = {}; z.q = 5; const o: object = r.q; }",
        "let z;\n  z = { q: {} };\n  let r;\n  r = z;\n  const f = (): void => { z.q = 5; };\n  r.q = {};\n  f();\n  const o: object = r.q;",
        "let z;\n  z = { q: {} };\n  let r;\n  r = z;\n  r.q = {};\n  Object.assign(z, { q: 5 });\n  const o: object = r.q;",
        "let z;\n  z = { q: {} };\n  let r;\n  r = z;\n  r.q = {};\n  const t = c ? (z.q = 5) : 0;\n  const o: object = r.q;",
    ]);
    objects_at_object(&[
        "let z;\n  z = { q: h.n ?? {} };\n  let r;\n  r = z;\n  r.q = {};\n  const o: object = r.q;",
        "let z;\n  z = { q: h.n ?? {} };\n  z.q = 5;\n  let r;\n  r = z;\n  r.q = {};\n  console.log(1);\n  const o: object = r.q;",
        "let z;\n  z = { q: h.n ?? {} };\n  let r;\n  r = z;\n  r.q = {};\n  const o: object = r.q;\n  z.q = 5;",
        "let z;\n  z = { q: {}, n: 1 };\n  let r;\n  r = { q: h.n ?? {}, z };\n  r.q = {};\n  z.n = 5;\n  const o: object = r.q;",
    ]);
}

#[test]
fn an_assign_into_an_array_or_of_any_source_writes_its_target() {
    // I-3688: `Object.assign` into an array, and of a source whose type does not say its
    // members.
    numbers_at_object(&[
        "let r;\n  r = [{}];\n  Object.assign(r, [5]);\n  const o: object[] = r;",
        "let r;\n  r = { l: [{}] };\n  Object.assign(r.l, [5]);\n  const o: object = r.l[0]!;",
        "const t: {} = { q: 5 };\n  let r;\n  r = { q: {} };\n  Object.assign(r, t);\n  const o: object = r.q;",
    ]);
    objects_at_object(&[
        "let r;\n  r = [{}];\n  Object.assign(r, [{}]);\n  const o: object[] = r;",
        "const t = {};\n  let r;\n  r = { q: {} };\n  Object.assign(r, t);\n  const o: object = r.q;",
    ]);
}

#[test]
fn a_value_put_within_an_object_is_had_by_each_name_of_it() {
    // What an alias of the object is given within is there by every other name.
    numbers_at_object(&[
        "let t;\n  let r;\n  r = { q: {} };\n  t = { b: { q: {} } };\n  const j = t;\n  [j.b] = [r];\n  t.b.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = { b: { q: {} } };\n  let j;\n  j = t;\n  j.b = r;\n  t.b.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = [r];\n  let l;\n  l = t;\n  l.push(r);\n  t[1]!.q = 5;\n  const o: object = r.q;",
        "let z;\n  let r;\n  let n;\n  n = { q: {} };\n  z = { a: { q: {} } };\n  r = z;\n  r.a = n;\n  z.a.q = 5;\n  const o: object = r.a.q;",
        "let z;\n  z = [{}];\n  let r;\n  r = z;\n  r[0] = {};\n  z.pop();\n  z.push(5);\n  const o: object = r[0]!;",
        "let z;\n  z = [{}];\n  let r;\n  r = z;\n  r[0] = {};\n  z.length = 0;\n  z.push(5);\n  const o: object = r[0]!;",
    ]);
    objects_at_object(&[
        "let t;\n  let r;\n  r = { q: {} };\n  t = { b: { q: {} } };\n  let j;\n  j = t;\n  j.b = r;\n  t.b.q = {};\n  const o: object = r.q;",
        "let z;\n  let r;\n  r = { q: {}, n: 1 };\n  z = { b: r };\n  let j;\n  j = z;\n  j.b = r;\n  z.b.n = 5;\n  const o: object = r.q;",
    ]);
}

#[test]
fn an_element_of_a_copy_is_one_of_any_position() {
    // `t.slice(1)[0]` is `t[1]`.
    numbers_at_object(&[
        "let t;\n  let r;\n  r = { q: {} };\n  t = [{ q: {} }, r];\n  const z = t.slice(1);\n  z[0]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = [{ q: {} }, r];\n  const z = t.filter((v, i) => i === 1);\n  z[0]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = [{ q: {} }, r];\n  const [, ...z] = t;\n  z[0]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  let r;\n  r = { q: {} };\n  t = [r, { q: {} }];\n  const z = t.toReversed();\n  z[1]!.q = 5;\n  const o: object = r.q;",
        "let t;\n  t = [{ q: {} }, { q: {} }];\n  const z = [{ q: {} }, ...t];\n  z[2]!.q = 5;\n  const o: object = t[1]!.q;",
    ]);
    objects_at_object(&[
        "let t;\n  let r;\n  r = { q: {} };\n  t = [{ q: {} }, r];\n  const z = t.slice(1);\n  z[0]!.q = {};\n  const o: object = r.q;",
    ]);
}

#[test]
fn a_default_of_an_assignments_pattern_is_one_of_the_two_values() {
    // `{ x = v } = …` and `[x = v] = …` give `x` the part or the default.
    numbers_at_object(&[
        "const oo: object = [1];\n  let x;\n  ({ x = h.n ?? {} } = { x: c ? undefined : oo });\n  const o: object = x;",
        "const oo: object = [1];\n  let x;\n  [{ x = h.n ?? {} }] = [{ x: c ? undefined : oo }];\n  const o: object = x;",
        "let x;\n  ({ x = {} } = { x: h.n ?? {} });\n  const o: object = x;",
        "let x;\n  [x = {}] = [h.n ?? {}];\n  const o: object = x;",
        "const oo: object = [1];\n  let x: object;\n  ({ x = h.n ?? {} } = { x: c ? undefined : oo });",
    ]);
    objects_at_object(&[
        "const oo: object = [1];\n  let x;\n  ({ x = {} } = { x: c ? undefined : oo });\n  const o: object = x;",
        "let x;\n  [x = {}] = [{}];\n  const o: object = x;",
    ]);
}

#[test]
fn a_call_after_the_read_in_a_loop_is_before_that_of_the_next_turn() {
    // Where no assignment is between the two.
    numbers_at_object(&[
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  x = oo;\n  for (const i of [1, 2]) { u(x); f(); }",
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  x = oo;\n  let i = 0;\n  do { u(x); f(); i++; } while (i < 2);",
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  let i = 0;\n  for (x = oo; i < 2; i++) { u(x); f(); }",
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  for (const i of [1, 2]) { x = oo; for (const j of [1, 2]) { u(x); f(); } }",
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  x = oo;\n  let i = 0;\n  while (true) { i += 1; if (i > 2) { break; } u(x); f(); }",
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  x = oo;\n  for (const i of [1, 2]) { u(x); x = oo; f(); }",
        "let z;\n  z = { q: {} };\n  let r;\n  r = z;\n  const g = (): void => { z.q = 5; };\n  r.q = {};\n  for (const i of [1, 2]) { const o: object = r.q; g(); }",
    ]);
    objects_at_object(&[
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  for (const i of [1, 2]) { x = oo; u(x); }\n  f();",
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  for (const i of [1, 2]) { x = oo; u(x); f(); }",
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  let i = 0;\n  while (true) { i += 1; x = oo; u(x); f(); if (i > 1) { break; } }",
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  x = oo;\n  for (const i of [1, 2]) { u(x); x = [i]; }\n  f();",
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  x = oo;\n  let i = 0;\n  do { i += 1; u(x); x = [i]; } while (i < 2);\n  f();",
        "const oo: object = [1];\n  let x;\n  const f = (): void => { x = 5; };\n  const u = (p: object): void => {};\n  x = oo;\n  for (const i of [1, 2]) { u(x); f(); x = oo; }",
        "let z;\n  z = { q: {} };\n  let r;\n  r = z;\n  const g = (): void => { z.q = 5; };\n  r.q = {};\n  for (const i of [1, 2]) { const o: object = r.q; r.q = {}; }\n  g();",
        "const u = (p: object): void => {};\n  for (const i of [1, 2]) { let z; z = { q: {} }; const f = (): void => { z!.q = i; }; let r; r = z; r.q = {}; u(r.q); f(); }",
    ]);
}

#[test]
fn what_is_written_after_a_read_runs_before_it_in_some_syntax() {
    // The body of a `for` before its incrementor, the value of a pattern before its defaults, and
    // the tests of a `switch` before its `default`.
    numbers_at_object(&[
        "const u = (p: object): number => 1;\n  let x;\n  const f = (): void => { x = 5; };\n  x = {};\n  for (let i = 0; i < 2; i += u(x)) { x = {}; f(); }",
        "const u = (p: object): number => 1;\n  let r;\n  r = { q: {} };\n  for (let i = 0; i < 2; i += u(r.q)) { r = { q: {} }; r.q = 5; }",
        "const u = (p: object): number => 1;\n  let z;\n  z = { q: {} };\n  let r;\n  r = z;\n  for (let i = 0; i < 2; i += u(r.q)) { r.q = {}; z.q = 5; }",
        "const u = (p: object): number => 1;\n  let x;\n  const g = (): { t?: number } => { x = 5; return {}; };\n  for (const i of [1, 2]) { x = {}; const { t = u(x) } = g(); }",
        "const u = (p: object): number => 1;\n  let x;\n  const g = (): { t?: number } => { x = 5; return {}; };\n  let t: number;\n  x = {};\n  ({ t = u(x) } = g());",
        "const u = (p: object): number => 1;\n  let x;\n  const g = (): number[] => { x = 5; return []; };\n  x = {};\n  const [t = u(x)] = g();",
        "const u = (p: object): number => 1;\n  let x;\n  const g = (): { t?: number } => { x = 5; return {}; };\n  x = {};\n  for (const { t = u(x) } of [g()]) { u({}); }",
        "const u = (p: object): number => 1;\n  let x;\n  const g = (): number => { x = 5; return 7; };\n  for (const i of [1, 2]) { x = {}; switch (i) { default: u(x); break; case g(): u({}); } }",
        "const oo: object = [1];\n  const u = (p: object): number => 1;\n  let x;\n  const g = (): number => { x = 5; return 7; };\n  x = oo;\n  switch (1 as number) { default: case 9: u(x); break; case g(): u({}); }",
    ]);
    objects_at_object(&[
        "const u = (p: object): number => 1;\n  let x;\n  const g = (): number => { x = 5; return 7; };\n  x = {};\n  switch (1 as number) { case 1: u(x); break; case g(): u({}); }",
        "const u = (p: object): number => 1;\n  let x;\n  const g = (): number => { x = 5; return 7; };\n  switch (1 as number) { default: x = {}; u(x); break; case g(): u({}); }",
        "const oo: object = [1];\n  const u = (p: object): number => 1;\n  let x;\n  const f = (): void => { x = 5; };\n  for (let i = 0; i < 2; i += u(x)) { f(); x = oo; }",
    ]);
}

#[test]
fn what_leaves_a_finally_came_into_it_by_its_own_ways() {
    // TypeScript follows the end of a `finally` back to the ends of the `try` that lead to it.
    numbers_at_object(&[
        "const oo: object = [1];\n  const u = (p: object): void => {};\n  let n = 0;\n  let x;\n  const g = (): void => { x = 5; };\n  x = oo;\n  try { x = oo; } finally { g(); } u(x);",
        "const oo: object = [1];\n  const u = (p: object): void => {};\n  let n = 0;\n  let x;\n  const g = (): void => { x = 5; };\n  x = oo;\n  try { x = oo; g(); } finally { n += 1; } u(x);",
        "const oo: object = [1];\n  const u = (p: object): void => {};\n  let n = 0;\n  let x;\n  const g = (): void => { x = 5; };\n  x = oo;\n  g();\n  try { n = 1; } finally { u(x); }",
        "const oo: object = [1];\n  const u = (p: object): void => {};\n  let n = 0;\n  let x;\n  const g = (): void => { x = 5; };\n  x = oo;\n  g();\n  for (const i of [1, 2]) { try { if (c) { continue; } x = oo; } finally { n += 1; } }\n  u(x);",
    ]);
    objects_at_object(&[
        "const oo: object = [1];\n  const u = (p: object): void => {};\n  let n = 0;\n  let x;\n  const g = (): void => { x = 5; };\n  x = oo;\n  g();\n  try { x = oo; } finally { n += 1; } u(x);",
        "const oo: object = [1];\n  const u = (p: object): void => {};\n  let n = 0;\n  let x;\n  const g = (): void => { x = 5; };\n  x = oo;\n  g();\n  try { try { x = oo; } finally { n += 1; } } finally { n += 1; } u(x);",
        "const oo: object = [1];\n  const u = (p: object): void => {};\n  let n = 0;\n  let x;\n  const g = (): void => { x = 5; };\n  x = oo;\n  for (const i of [1, 2]) { try { u(x); x = [i]; } finally { n += 1; } }\n  g();",
        "const u = (p: object): void => {};\n  let n = 0;\n  let z;\n  z = { q: {} };\n  let r;\n  r = z;\n  z.q = 5;\n  try { r.q = {}; } finally { n += 1; } u(r.q);",
    ]);
}

#[test]
fn a_number_has_one_error_where_a_union_dropped_it() {
    // D-924 reports the operand, and no read of what holds it is a second one.
    numbers_at_object(&[
        "const oo: object = [1];\n  let a;\n  a = [{}];\n  a[0] = 5;\n  const u = (p: readonly object[]): void => {};\n  u([oo, a[0]!]);",
        "const oo: object = [1];\n  let a;\n  a = [{}];\n  a[0] = 5;\n  const l = [oo, ...a];\n  const o: object = l[0]!;",
        "const oo: object = [1];\n  let a;\n  a = [{}];\n  a[0] = 5;\n  const l = c ? a : [oo];",
        "const oo: object = [1];\n  let a;\n  a = [{}];\n  a[0] = 5;\n  for (const v of [a[0]!, oo]) { const o: object = v; }",
        "const oo: object = [1];\n  let a;\n  a = [{}];\n  a[0] = 5;\n  for (const { v = a[0]! } of [{ v: c ? undefined : oo }]) { const o: object = v; }",
        "const oo: object = [1];\n  let x;\n  let a;\n  a = [{}];\n  a[0] = 5;\n  for ([x] of [[c ? a[0]! : oo]]) { const o: object = x; }",
        "const oo: object = [1];\n  let r;\n  let a;\n  a = [{}];\n  a[0] = 5;\n  r = { k: 1, x: c ? a[0]! : oo };\n  const { k: k2, ...q } = r;\n  const o: object = q.x;",
        "const oo: object = [1];\n  let a;\n  a = [{}];\n  a[0] = 5;\n  const { v, p } = { v: c ? a[0]! : oo, p: {} };\n  const o: object = v;",
        "const oo: object = [1];\n  const { k: k2, ...q } = { k: 1, x: c ? (h.n ??= {}) : oo };\n  const o: object = q.x;",
    ]);
}

#[test]
fn a_number_past_a_loop_that_gives_a_name_its_own_value_is_rejected() {
    // TypeScript takes the `{}` of a literal and the one of a number for one type where the
    // ways join.
    numbers_at_object(&[
        "let x;\n  x = {};\n  while (c) { x = x; }\n  if (c) { x = h.n ?? {}; }\n  const o: object = x;",
        "let z;\n  z = { q: {} };\n  while (c) { z = z; }\n  if (c) { z = { q: h.n ?? {} }; }\n  const o: object = z.q;",
        "let x;\n  let v;\n  x = {};\n  v = x;\n  while (c) { v = x; x = v; }\n  if (c) { x = h.n ?? {}; }\n  const o: object = x;",
    ]);
    objects_at_object(&[
        "let x;\n  x = {};\n  while (c) { x = x; }\n  if (c) { x = {}; }\n  const o: object = x;",
        "let z;\n  z = { q: {} };\n  while (c) { z = z; }\n  if (c) { z = { q: {} }; }\n  const o: object = z.q;",
    ]);
}

#[test]
fn a_union_with_object_resolves_no_type_before_the_files_are_checked() {
    // The type of `m` is inferred through the site `area(me)`: to ask there what the type of
    // `me` has makes a circle that is not in the program (D-907 (22)).
    for class in [
        "interface Shape {\n  area: number;\n}\nfunction area(s: Shape | null): number {\n  return s === null ? 0 : s.area;\n}\nclass Square {\n  area = 4;\n  twice = this.double();\n  self(): Square {\n    return this;\n  }\n  double() {\n    const me = this.self();\n    return area(me) * 2;\n  }\n}\nconsole.log(new Square().twice);\n",
        "function num(p: A | null): number {\n  return p === null ? 0 : 1;\n}\nfunction none(): A | null {\n  return null;\n}\nclass A {\n  m = init();\n  n: number = 1;\n}\nfunction init() {\n  const j = none();\n  return num(j);\n}\nconsole.log(new A().m);\n",
    ] {
        accepted(&format!(
            "const oo: object = [1];\nconst c: boolean = Math.random() > 2;\nconst t0 = c ? {{}} : oo;\n{class}"
        ));
    }
}

#[test]
fn an_accessor_that_a_pattern_or_a_key_runs_is_a_call() {
    // I-3688: `x` is a number after `v` was read, by whatever names it.
    let accessor = |statement: &str| {
        format!(
            "{HELD}class B {{\n  f: () => void;\n  u: number = 1;\n  constructor(f: () => void) {{\n    this.f = f;\n  }}\n  get v(): number {{\n    this.f();\n    return 1;\n  }}\n}}\nfunction m(): void {{\n  let x;\n  const b = new B(() => {{\n    x = 5;\n  }});\n  const d = {{ a: b }};\n  let v: number;\n  let u: number;\n  x = {{}};\n  {statement}\n  const o: object = x;\n}}\nm();\n"
        )
    };
    for statement in [
        "{ const { v } = b; }",
        "{ const t = b[\"v\"]; }",
        "({ v } = b);",
        "[{ v }] = [b];",
        "{ const { a: { v } } = d; }",
        "for (const { v } of [b]) {}",
        "{ const t = c ? b.v : b[\"v\"]; }",
    ] {
        let source = accessor(statement);
        let (ours, pin) = both(&source);
        assert_eq!(seen(&source, &pin), [], "pin: {source}");
        let rows: Vec<_> = seen(&source, &ours)
            .into_iter()
            .map(|seen| seen.2)
            .collect();
        assert_eq!(rows, [Some(EMPTY_OBJECT_TYPE)], "{source}");
    }
    for statement in [
        "{ const { u } = b; }",
        "{ const t = b[\"u\"]; }",
        "({ u } = b);",
    ] {
        accepted(&accessor(statement));
    }
}

#[test]
fn what_a_loop_gives_a_name_is_told_in_each_order() {
    // PRF-403's review: `y = x`, `x = t`, `t = y` in a loop, so that `t`'s number comes
    // round to each. What a name was told to be in part, while another one of the loop
    // was, says nothing where that is told.
    let looped = |first: &str, target: &str, value: &str| {
        format!(
            "let t;\n  let x;\n  let y;\n  let w;\n  let r;\n  let z;\n  y = {{}};\n  x = {{}};\n  w = {{}};\n  for (const i of [1, 2, 3, 4]) {{\n    r = {first};\n    z = {{ b: w }};\n    const o: {target} = {value};\n    t = y;\n    w = t;\n    if (i > 0) {{\n      t = h.n ?? {{}};\n    }}\n    x = t;\n    y = x;\n  }}"
        )
    };
    let both_parts = "{ a: {}; b: object }";
    numbers_at_object(&[
        &looped("{ a: x }", both_parts, "{ a: r.a, b: z.b }"),
        &looped("{ a: x }", both_parts, "{ b: z.b, a: r.a }"),
        &looped("{ a: x }", both_parts, "{ ...r, ...z }"),
        &looped("{ a: x }", both_parts, "{ ...z, ...r }"),
        &looped("{ a: x }", "{ b: object }", "{ b: z.b }"),
        &looped(
            "{ a: x && {}, b: w }",
            "{ readonly a: {}; readonly b: object }",
            "r",
        ),
    ]);
    // Many names, or many reads, in no circle are each told once.
    let mut reads = String::new();
    for index in 0..300 {
        write!(reads, "a{index}: x, ").unwrap();
    }
    objects_at_object(&[&format!(
        "let x;\n  x = {{}};\n  const o: Record<string, object> = {{ {reads}}};"
    )]);
    // So is what one function has of what many others spend.
    let mut many = String::new();
    for index in 0..1_500 {
        writeln!(
            many,
            "function f{index}(): void {{\n  let a;\n  let b;\n  a = {{}};\n  b = {{}};\n  while (c) {{\n    a = b;\n    b = a;\n    u(a);\n    u(b);\n  }}\n}}"
        )
        .unwrap();
    }
    accepted(&format!("{HELD}function u(p: object): void {{}}\n{many}"));
}

#[test]
fn a_literal_that_is_the_value_at_object_is_accepted() {
    objects_at_object(&[
        "const o: object = {};",
        "const o: { q: object } = { q: {} };",
        "((n: number, p: {}, q: object): void => {})(1, ...([h.n ?? {}, {}] as const));",
        "const o: { q: object } = { ...s, q: {} };",
        "const o: { q: object } = { q: {}, ...{ a: 1 } };",
        "const o: { q: object } = { q: c ? {} : {} };",
        "const o: { q: object } = { q: c ? {} : { a: 1 } };",
        "const o: { p: {}; q: object } = { p: (h.n ??= {}), q: {} };",
        "const o: { p: {}[]; q: object[] } = { p: [...ys], q: [{}] };",
        "const o: object[] = [...[{}]];",
        "const o: Record<string, object> = { [k]: {} };",
        "const o: { readonly q: object } = { q: {} } as const;",
        "const o: object = { ...e };",
        "const o: {} = (h.n ??= {});",
        "const o: { q: unknown } = { q: (h.n ??= {}) };",
    ]);
}

/// What `part` gives each of `count`, in order.
fn many(count: usize, part: &dyn Fn(usize) -> String) -> String {
    (0..count).map(part).collect()
}

/// Asserts that each of `bodies`, which calls `u` of an `object`, is checked in time, with
/// no error but the row's.
fn told_in_time(bodies: &[String]) {
    for body in bodies {
        let source = format!("function u(p: object): void {{}}\n{}", in_a_function(body));
        let started = Instant::now();
        let (ours, _) = both(&source);
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}: {}",
            started.elapsed(),
            &body[..80]
        );
        for (_, _, row) in seen(&source, &ours) {
            assert_eq!(row, Some(EMPTY_OBJECT_TYPE));
        }
    }
}

#[test]
fn many_places_of_object_literals_are_told_in_linear_time() {
    // Reads after many branches, chains of assignments, variables that a loop
    // assigns from each other, and a literal's many spreads.
    let programs = [
        format!(
            "let r;\n  r = {{ q: {{}} }};\n{}",
            many(200, &|_| "if (c) { r = { q: {} }; }\nu(r.q);\n".to_string())
        ),
        format!(
            "let x;\n  x = {{}};\n{}u(x);",
            many(200, &|_| "x = c ? x : (x ?? {});\n".to_string())
        ),
        format!(
            "{}while (c) {{\n{}}}",
            many(200, &|index| format!("let x{index};\nx{index} = {{}};\n")),
            many(200, &|index| format!(
                "x{index} = x{};\nu(x{index});\n",
                (index + 1) % 200
            ))
        ),
        format!(
            "const o: {{ q: object }} = {{ q: {{}}{} }};",
            ", ...s".repeat(400)
        ),
        // A variable that many others hold, and one of many members, each written.
        format!(
            "let r;\n  r = {{ q: {{}}, n: 1 }};\n{}",
            many(200, &|index| format!(
                "let t{index};\nt{index} = [r];\nt{index}[0]!.n = 2;\nu(r.q);\n"
            ))
        ),
        format!(
            "let r;\n  r = {{ q: {{}}{} }};\n{}",
            many(100, &|index| format!(", n{index}: 0")),
            many(100, &|index| format!(
                "r.n{index} += 1;\nr.q = {{}};\nu(r.q);\n"
            ))
        ),
        // One that is given to many functions, each of a type of its own.
        format!(
            "{}let r;\n  r = {{ q: {{}} }};\n{}u(r.q);",
            many(150, &|index| format!(
                "interface T{index} {{ q: {{}} }}\nconst k{index} = (p: T{index}): void => {{}};\n"
            )),
            many(150, &|index| format!(
                "if (c) {{\n r = {{ q: {{}} }};\n}}\nk{index}(r);\n"
            ))
        ),
        format!(
            "const o: {{ q: object }} = {{ q: {}(h.n ??= {{}}){} }};",
            "(w = ".repeat(60),
            ")".repeat(60)
        ),
    ];
    told_in_time(&programs);
}

#[test]
fn many_writes_of_object_literals_are_told_in_linear_time() {
    let programs = [
        // Variables that a loop gives each other, each with a member that is assigned.
        format!(
            "{}while (c) {{\n{}}}",
            many(200, &|index| format!(
                "let x{index};\nx{index} = {{ q: {{}} }};\n"
            )),
            many(200, &|index| format!(
                "x{index} = x{};\nx{index}.q = {{}};\nu(x{index}.q);\n",
                (index + 1) % 200
            ))
        ),
        // One whose value many others are given, of which each writes a number.
        format!(
            "let z;\n  z = {{ q: {{}} }};\n{}",
            many(200, &|index| format!(
                "let r{index};\nr{index} = z;\nr{index}.q = {{}};\nu(r{index}.q);\nr{index}.q = 5;\n"
            ))
        ),
        // Elements that are moved again and again.
        format!(
            "let t;\n  let r;\n  r = {{ q: {{}} }};\n  t = [r, {{ q: {{}} }}];\n{}",
            many(150, &|_| "t.reverse();\nt[0]!.q = {};\nu(t[0]!.q);\n"
                .to_string())
        ),
        // What unions with `object` hide, and declarations that each take the last one's rest.
        format!(
            "const oo: object = [1];\n  let x;\n  let a;\n  a = [{{}}];\n{}",
            many(150, &|_| {
                "if (c) { x = a[0]!; } else { x = oo; }\nu(x);\n".to_string()
            })
        ),
        format!(
            "const z0 = {{ q: {{}} }};\n{}",
            many(200, &|index| format!(
                "const {{ ...z{} }} = z{index};\nu(z{}.q);\n",
                index + 1,
                index + 1
            ))
        ),
        // Names of a large type that has itself, past the names that are followed.
        format!(
            "type Big = {{\n q: object;\n l: Big;\n{}}};\n  const big = JSON.parse(\"\") as Big;\n  let x0;\n  x0 = big;\n{}{}",
            many(300, &|index| format!(
                " a{index}: {{ k{index}: number }};\n"
            )),
            many(100, &|index| format!(
                "let x{};\nx{} = x{index};\n",
                index + 1,
                index + 1
            )),
            "u(x100);\n".repeat(100)
        ),
        // Calls of one expression, and a wide pattern whose every source is written again.
        format!(
            "let x;\n  const g = (): number => {{\n x = 5;\n return 1;\n}};\n  x = {{}};\n  const t = {};\n{}",
            ["g()"; 400].join(" + "),
            "x = {};\nu(x);\n".repeat(20)
        ),
        format!(
            "{}[{}] = [{}];\n{}",
            many(200, &|index| format!(
                "let a{index};\nlet b{index};\nb{index} = {{ q: {{}} }};\n"
            )),
            many(200, &|index| format!("a{index}, ")),
            many(200, &|index| format!("b{index}, ")),
            many(200, &|index| format!(
                "a{index}.q = {{}};\nu(a{index}.q);\nb{index}.q = 5;\n"
            ))
        ),
    ];
    told_in_time(&programs);
}

#[test]
fn names_are_followed_to_a_bound_and_refused_past_it() {
    // `x1 = x0`, `x2 = x1`, …: 64 names are followed, on the compile stack, each
    // with a value of many levels; past them a name may hold anything (D-1979).
    let chain = |names: usize, first: &str, value: &dyn Fn(usize) -> String| {
        let mut body = format!("let x0;\n  x0 = {first};\n");
        for index in 1..=names {
            writeln!(body, "  let x{index};\n  x{index} = {};", value(index - 1)).unwrap();
        }
        write!(body, "  const o: object = x{names};").unwrap();
        body
    };
    let same = |index: usize| format!("x{index}");
    let nested = |index: usize| {
        let levels = 12;
        format!(
            "{}x{index}{}",
            "({ q: ".repeat(levels),
            " }).q".repeat(levels)
        )
    };
    objects_at_object(&[&chain(60, "{}", &same)]);
    numbers_at_object(&[
        &chain(60, "h.n ?? {}", &same),
        &chain(60, "h.n ?? {}", &nested),
        &chain(100, "h.n ?? {}", &same),
        &chain(100, "{}", &same),
    ]);
    // What may write a member past the variables that are followed (D-2022): `z0.q = 5`
    // writes `z300.q`, and no write is one of a number where none writes one.
    let given = |names: usize, write: &str| {
        let mut body = String::from("let z0;\n  z0 = { q: {} };\n");
        for index in 1..=names {
            let before = index - 1;
            writeln!(body, "  let z{index};\n  z{index} = z{before};").unwrap();
        }
        write!(
            body,
            "  z{names}.q = {{}};\n  {write}\n  const o: object = z{names}.q;"
        )
        .unwrap();
        body
    };
    objects_at_object(&[&given(600, "z0.q = {};")]);
    numbers_at_object(&[&given(40, "z0.q = 5;"), &given(600, "z0.q = 5;")]);
    // A member that is assigned before each read, by no other way: a walk of a few nodes each,
    // however many there are.
    let alone = "r.q = {};\n  u(r.q);\n  ".repeat(600);
    objects_at_object(&[&format!(
        "const u = (p: object): void => {{}};\n  let r;\n  r = {{ q: h.n ?? {{}} }};\n  {alone}"
    )]);
    // Reads after many calls, each of the last assignment; and many names of one object, each
    // of which puts another within it.
    let after_calls = "x = oo;\n  u(x);\n  g();\n  ".repeat(600);
    let mut names = String::from("let b0;\n  b0 = { b: {} };\n");
    for index in 1..=200 {
        let before = index - 1;
        writeln!(names, "  let b{index};\n  b{index} = b{before};\n  let r{index};\n  r{index} = {{ q: {{}} }};\n  b{index}.b = r{index};\n  u(r{index}.q);").unwrap();
    }
    objects_at_object(&[
        &format!(
            "const oo: object = [1];\n  const u = (p: object): void => {{}};\n  let x;\n  const g = (): number => {{\n    x = 5;\n    return 1;\n  }};\n  {after_calls}"
        ),
        &format!("const u = (p: object): void => {{}};\n  {names}"),
    ]);
    // A rest that is that of another, within patterns: past the levels that are followed it
    // may hold anything too, and what is told there is not kept for a nearer name (D-2021).
    let rests = |links: usize, levels: usize, first: &str, reads: &str| {
        let mut body = format!("const {{ ...z0 }} = {{ q: {first} }};\n");
        for index in 1..=links {
            let (before, open, close) = (index - 1, "{ a: ".repeat(levels), " }".repeat(levels));
            writeln!(
                body,
                "  const {open}{{ ...z{index} }}{close} = {open}z{before}{close};"
            )
            .unwrap();
        }
        write!(body, "  const u = (p: object): void => {{}};\n  {reads}").unwrap();
        body
    };
    objects_at_object(&[&rests(10, 4, "{}", "u(z10.q);")]);
    numbers_at_object(&[
        &rests(10, 4, "h.n ?? {}", "u(z10.q);"),
        &rests(40, 4, "h.n ?? {}", "u(z40.q);"),
        &rests(40, 5, "h.n ?? {}", "u(z40.q);"),
        &rests(40, 4, "{}", "u(z40.q);\n  u(z1.q);"),
    ]);
}

#[test]
fn an_object_literal_is_a_body_of_a_union_with_object() {
    // The body `submilli:http` takes since SUB-2902, of today's
    // declarations with that type.
    let [prelude, host, mut stdlib] = common::runtime_groups();
    let http = stdlib
        .iter_mut()
        .find(|package| package.package_name == "submilli:http")
        .unwrap();
    let Some(post) = http.values.get_mut("post") else {
        panic!("`submilli:http` has a `post`");
    };
    let ValueKind::Function { params, .. } = &mut post.kind else {
        panic!("`post` is a function");
    };
    params[1].ty = Type::Union(vec![
        Type::String,
        Type::Uint8Array,
        Type::NonPrimitive,
        Type::Null,
        Type::Undefined,
    ]);
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let errors = |value: &str| {
        let source = format!(
            "import {{ post }} from \"submilli:http\";\nconst e: {{}} = 5;\npost(\"https://a.test/\", {value});\n"
        );
        let found = submilli_tsc::oracle::check_submilli(&source, &request)
            .unwrap()
            .expect("no syntax error");
        seen(&source, &found)
    };
    for value in ["{}", "{ a: 1 }", "[]", "\"a\"", "null"] {
        assert_eq!(errors(value), [], "{value}");
    }
    assert_eq!(
        errors("e"),
        [(
            "TS2345".to_string(),
            "e".to_string(),
            Some(EMPTY_OBJECT_TYPE)
        )]
    );
}

// ---------------------------------------------------------------------
// relation-depth (O-121)
// ---------------------------------------------------------------------

fn arrows(levels: usize) -> String {
    format!("{}number", "() => ".repeat(levels - 1))
}

#[test]
fn a_type_related_past_100_levels_is_rejected() {
    // TypeScript's backstop assumes the types related: `g` returns itself
    // as a function 102 levels deep ending in `number`.
    let source = format!("function g(): {} {{\n  return g;\n}}\n", arrows(102));
    let error = rejected(&source, "TS2322", "return", RELATION_DEPTH);
    let messages = chain(&error);
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(
        messages[1].starts_with("Excessive stack depth comparing types"),
        "{messages:?}"
    );
    // Two interfaces of 150 levels, structurally the same.
    let mut source = String::from("interface A0 { a: number }\ninterface B0 { a: number }\n");
    for i in 1..150 {
        let _ = writeln!(source, "interface A{i} {{ a: A{} }}", i - 1);
        let _ = writeln!(source, "interface B{i} {{ a: B{} }}", i - 1);
    }
    source.push_str("function f(x: A149): B149 {\n  return x;\n}\n");
    rejected(&source, "TS2322", "return", RELATION_DEPTH);
}

#[test]
fn a_type_within_100_levels_and_a_recursive_type_are_accepted() {
    let source = format!("function g(): {} {{\n  return g;\n}}\n", arrows(90));
    // (`g` is no `number` at 90 levels: the pin's error, of no row.)
    let (ours, pin) = both(&source);
    assert_eq!(seen(&source, &ours), seen(&source, &pin));
    assert!(ours.iter().all(|diagnostic| diagnostic.rule.is_none()));
    let mut source = String::from("interface A0 { a: number }\ninterface B0 { a: number }\n");
    for i in 1..60 {
        let _ = writeln!(source, "interface A{i} {{ a: A{} }}", i - 1);
        let _ = writeln!(source, "interface B{i} {{ a: B{} }}", i - 1);
    }
    source.push_str("function f(x: A59): B59 {\n  return x;\n}\n");
    accepted(&source);
    // A recursive type is related by its recursion's identity, never
    // 100 levels deep.
    accepted(
        "interface L {\n  next: L | undefined;\n  v: number;\n}\ninterface M {\n  next: M | undefined;\n  v: number;\n}\nfunction f(l: L): M {\n  return l;\n}\n",
    );
    accepted("type T<X> = { a: T<X[]> };\nfunction f(t: T<number>): T<number> {\n  return t;\n}\n");
}

fn partials(levels: usize) -> String {
    format!(
        "function f(x: {}{{ a: number }}{}): void {{}}\n",
        "Partial<".repeat(levels),
        ">".repeat(levels)
    )
}

#[test]
fn a_type_the_lowering_instantiates_past_the_checkers_depth_reports_its_error() {
    // TypeScript never asks for the members of `x`'s type, so it never
    // instantiates it past its depth; the lowering does, and reports the
    // checker's TS2589 at the annotation (I-108, D-907), not "the type
    // `Partial<…`" of no lowering.
    let source = partials(50);
    let annotation = &source[source.find("Partial").unwrap()..source.find("): void").unwrap()];
    let error = rejected(&source, "TS2589", annotation, RELATION_DEPTH);
    assert_eq!(
        error.message,
        "Type instantiation is excessively deep and possibly infinite."
    );
    // A type of the same use twice, and of a type that holds it: each
    // reported, once at each annotation.
    let twice = format!(
        "{}function g(y: {}{{ a: number }}{}[]): void {{}}\n",
        partials(50),
        "Partial<".repeat(50),
        ">".repeat(50)
    );
    let (ours, pin) = both(&twice);
    assert_eq!(seen(&twice, &pin), []);
    let ours = seen(&twice, &ours);
    assert_eq!(ours.len(), 2, "{ours:?}");
    assert!(
        ours.iter()
            .all(|(code, _, row)| code == "TS2589" && *row == Some(RELATION_DEPTH)),
        "{ours:?}"
    );
    // 49 levels lower.
    accepted(&partials(49));
}

#[test]
fn a_deep_relation_is_reported_in_linear_time() {
    // The strict check runs unreported first, and the depth's error is its
    // head and reason: no level of the relation writes out its types.
    let time = |depth: usize| {
        let mut source = String::from("interface A0 { a: number }\ninterface B0 { a: number }\n");
        for i in 1..depth {
            let _ = writeln!(source, "interface A{i} {{ a: A{} }}", i - 1);
            let _ = writeln!(source, "interface B{i} {{ a: B{} }}", i - 1);
        }
        let _ = writeln!(
            source,
            "function f(x: A{}): B{} {{\n  return x;\n}}",
            depth - 1,
            depth - 1
        );
        let started = Instant::now();
        let (ours, _) = both(&source);
        let elapsed = started.elapsed();
        assert_eq!(ours.len(), 1, "{ours:#?}");
        assert_eq!(ours[0].rule, Some(RELATION_DEPTH));
        elapsed
    };
    // (Below the lowering's type depth of 512 levels.)
    let small = time(150);
    let large = time(450);
    assert!(
        large < small * 6 + Duration::from_millis(500),
        "{small:?} {large:?}"
    );
}

// ---------------------------------------------------------------------
// cast-call-missing-argument (O-172)
// ---------------------------------------------------------------------

const CLASS: &str = "class C {\n  static n(x: number): number {\n    return x;\n  }\n  static u(x: number | undefined): number {\n    return x ?? 1;\n  }\n  static r(...x: number[]): number {\n    return x.length;\n  }\n  static p(x: number, y?: string): number {\n    return x;\n  }\n}\n";

#[test]
fn a_cast_that_may_leave_out_a_required_argument_is_rejected() {
    for cast in [
        // A rest position, an optional one.
        "C.n as (...x: number[]) => number",
        "C.n as (x?: number) => number",
        "C.n as (x?: number, ...y: number[]) => number",
        // A member of an object type.
        "({ m: C.n }) as { m: (...x: number[]) => number }",
        // A callback's parameter, compared the other way.
        "((f: (x?: number) => number) => 1) as (f: (x: number) => number) => number",
    ] {
        let source = format!("{CLASS}const f = {cast};\n");
        let at = cast;
        let error = rejected(&source, "TS2352", at, CAST_CALL_MISSING_ARGUMENT);
        let messages = chain(&error);
        assert!(
            messages
                .iter()
                .any(|message| message.starts_with("Target signature provides too few arguments.")),
            "{source}\n{messages:?}"
        );
    }
}

#[test]
fn a_cast_that_passes_every_required_argument_is_accepted() {
    for cast in [
        // A parameter that holds `undefined`, an optional one.
        "C.u as (...x: number[]) => number",
        "C.u as () => number",
        "C.p as (x: number) => number",
        // The same arity, a rest value at a fixed view.
        "C.n as (x: number) => number",
        "C.r as (x: number, y: number) => number",
        // A required parameter after a fixed one passed, and a rest.
        "C.n as (x: number, ...y: number[]) => number",
        // A callback's parameter the cast's view makes required.
        "((f: (x: number) => number) => 1) as (f: (x?: number) => number) => number",
        // A cast through `unknown`.
        "C.n as unknown as (...x: number[]) => number",
        // A position the cast's type does not have, of a parameter that
        // holds `undefined` or is optional (O-189 asks none).
        "C.u as () => number",
        "C.p as (x: number) => number",
        // A callback the value calls with more arguments than the view's
        // takes.
        "((f: (x: number) => number) => 1) as (f: () => number) => number",
    ] {
        checks(&format!("{CLASS}const f = {cast};\n"));
    }
}

// ---------------------------------------------------------------------
// cast-call-absent-argument (O-189)
// ---------------------------------------------------------------------

#[test]
fn a_cast_to_fewer_parameters_than_the_function_requires_is_rejected() {
    for cast in [
        // A position the cast's type does not have (D-935).
        "C.n as () => number",
        "C.p as () => number",
        // A member of an object type.
        "({ m: C.n }) as { m: () => number }",
        // A callback's parameter, compared the other way: the value calls
        // `f` with no argument, which the view's type requires.
        "((f: () => number) => 1) as (f: (x: number) => number) => number",
    ] {
        let source = format!("{CLASS}const f = {cast};\n");
        let error = rejected(&source, "TS2352", cast, CAST_CALL_ABSENT_ARGUMENT);
        let messages = chain(&error);
        assert!(
            messages
                .iter()
                .any(|message| message.starts_with("Target signature provides too few arguments.")),
            "{source}\n{messages:?}"
        );
    }
}

#[test]
fn a_position_the_cast_leaves_out_names_the_row_of_its_kind() {
    // The first position a call may leave out names the row: an optional
    // one of the cast's is O-172's, though a later one is past the cast's
    // parameters; one past them, after a position that holds `undefined`,
    // O-189's.
    let source = format!(
        "{CLASS}class D {{\n  static two(x: number, y: number): number {{\n    return x + y;\n  }}\n  static late(x: number | undefined, y: number): number {{\n    return y;\n  }}\n}}\nconst a = D.two as (x?: number) => number;\nconst b = D.late as () => number;\n"
    );
    let (ours, pin) = both(&source);
    assert_eq!(seen(&source, &pin), [], "pin: {source}");
    assert_eq!(
        seen(&source, &ours),
        [
            (
                "TS2352".to_string(),
                "D.two as (x?: number) => number".to_string(),
                Some(CAST_CALL_MISSING_ARGUMENT)
            ),
            (
                "TS2352".to_string(),
                "D.late as () => number".to_string(),
                Some(CAST_CALL_ABSENT_ARGUMENT)
            ),
        ],
        "{source}"
    );
}

#[test]
fn the_hooks_add_no_error_to_a_relation_the_pin_rejects() {
    // A relation the pin rejects is its error alone, of no row.
    for body in [
        "const z: E = \"s\";\n",
        "const o: object = 5;\n",
        "const f = C.n as (x: string) => number;\n",
    ] {
        let source = format!("{ENUM}{CLASS}{body}");
        let (ours, pin) = both(&source);
        assert_eq!(seen(&source, &ours), seen(&source, &pin), "{source}");
        assert!(ours.iter().all(|diagnostic| diagnostic.rule.is_none()));
        assert_eq!(ours.len(), 1, "{source}");
    }
}

#[test]
fn many_relations_are_checked_in_linear_time() {
    let time = |n: usize| {
        let mut source = format!("{ENUM}{CLASS}");
        for i in 0..n {
            let _ = writeln!(
                source,
                "const a{i}: E = E.A;\nconst o{i}: object = {{ k: {i} }};\nconst f{i} = C.n as (x: number) => number;\nconst n{i}: number = C.n(a{i});"
            );
        }
        let started = Instant::now();
        let (ours, _) = both(&source);
        let elapsed = started.elapsed();
        assert_eq!(ours.len(), 0, "{:#?}", ours.first());
        elapsed
    };
    let small = time(1_000);
    let large = time(4_000);
    assert!(
        large < small * 8 + Duration::from_millis(500),
        "{small:?} {large:?}"
    );
}

// ---------------------------------------------------------------------
// The strict caches and the call's check (D-907, round 1)
// ---------------------------------------------------------------------

/// The sites of `source`'s `submilli` diagnostics, each with its code and
/// row, where the pin reports nothing.
fn sites(source: &str) -> Vec<Seen> {
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    seen(source, &ours)
}

fn error(code: &str, at: &str, row: &'static str) -> Seen {
    (code.to_string(), at.to_string(), Some(row))
}

#[test]
fn a_relation_the_strict_caches_hold_failed_is_rejected_each_time() {
    // A pair a hook failed, related again (by another site, as a part of
    // another pair): each site reports, with its row.
    let source = format!(
        "{ENUM}interface S {{\n  e: number;\n}}\ninterface T {{\n  e: E;\n}}\nexport function f(s: S): T {{\n  return s;\n}}\nexport function g(s: S): T {{\n  return s;\n}}\nexport function h(s: S[]): T[] {{\n  return s;\n}}\n"
    );
    let at = error("TS2322", "return", NOMINAL_ENUMS);
    assert_eq!(sites(&source), [at.clone(), at.clone(), at]);
    // A pair failed within a relation another member relates: the next
    // site of the pair alone reports. (`S` declares `U`'s optional `b`,
    // O-33, PRF-020, D-933.)
    let source = format!(
        "{ENUM}interface S {{\n  a: number;\n  b?: string;\n}}\ninterface T {{\n  a: E;\n}}\ninterface U {{\n  a: number;\n  b?: string;\n}}\nexport function f(x: S): T | U {{\n  return x;\n}}\nexport function g(x: S): T {{\n  return x;\n}}\n"
    );
    assert_eq!(sites(&source), [error("TS2322", "return", NOMINAL_ENUMS)]);
    // The depth's, twice.
    let mut source = String::from("interface A0 { a: number }\ninterface B0 { a: number }\n");
    for i in 1..150 {
        let _ = writeln!(source, "interface A{i} {{ a: A{} }}", i - 1);
        let _ = writeln!(source, "interface B{i} {{ a: B{} }}", i - 1);
    }
    source.push_str("export function f(x: A149): B149 {\n  return x;\n}\nexport function g(x: A149): B149 {\n  return x;\n}\n");
    let at = error("TS2322", "return", RELATION_DEPTH);
    assert_eq!(sites(&source), [at.clone(), at]);
    // A cast, twice.
    let source = format!(
        "{CLASS}type F = (x?: number) => number;\nexport const a = C.n as F;\nexport const b = C.n as F;\n"
    );
    assert_eq!(
        sites(&source),
        [
            error("TS2352", "C.n as F", CAST_CALL_MISSING_ARGUMENT),
            error("TS2352", "C.n as F", CAST_CALL_MISSING_ARGUMENT)
        ]
    );
}

#[test]
fn a_cast_is_checked_by_which_side_is_its_value() {
    // `f as G` relates `G` to `F` with `f` the value, which takes every
    // argument; `g as F` relates the same pair with `g` the value, which
    // `F`'s calls may leave without its argument: the first cast's answer
    // is no answer for the second.
    let source = "type F = (x?: number) => number;\ntype G = (x: number) => number;\nconst f: F = (x?: number): number => x ?? 0;\nconst g: G = (x: number): number => x;\nexport const a = f as G;\nexport const b = g as F;\nexport const c = f as G;\n";
    assert_eq!(
        sites(source),
        [error("TS2352", "g as F", CAST_CALL_MISSING_ARGUMENT)]
    );
    // A member's function, elaborated along its path (the pin's form).
    let source = format!(
        "{CLASS}const o = {{ m: C.n }};\nexport const a = o as {{ m: (...x: number[]) => number }};\n"
    );
    let found = rejected(
        &source,
        "TS2352",
        "o as { m: (...x: number[]) => number }",
        CAST_CALL_MISSING_ARGUMENT,
    );
    let messages = chain(&found);
    assert!(
        messages.iter().any(|message| message.contains("'m'")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.starts_with("Target signature provides too few arguments.")),
        "{messages:?}"
    );
}

#[test]
fn a_cast_of_a_generic_function_is_checked_at_its_written_parameters() {
    // Comparability erases `T` to `any`, which would hold `undefined`; a
    // call may instantiate `T` with `number` (`a<number>()`).
    rejected(
        "function n<T>(x: T): T {\n  return x;\n}\nexport const a = n as <T>(...x: T[]) => T;\n",
        "TS2352",
        "n as <T>(...x: T[]) => T",
        CAST_CALL_MISSING_ARGUMENT,
    );
    for value in ["x?: T", "x: T | undefined"] {
        checks(&format!(
            "function n<T>({value}): T | undefined {{\n  return x;\n}}\nexport const a = n as <T>(...x: T[]) => T | undefined;\n"
        ));
    }
}

#[test]
fn a_parameter_of_undefined_or_unknown_may_be_left_out_through_a_cast() {
    for (parameter, rest) in [("x: undefined", "undefined"), ("x: unknown", "number")] {
        checks(&format!(
            "function n({parameter}): number {{\n  return 1;\n}}\nexport const a = n as (...x: {rest}[]) => number;\n"
        ));
    }
}

#[test]
fn a_generic_calls_type_arguments_are_related_to_their_constraints() {
    // Written: TS2344 at the type argument. Inferred: the pin's inference
    // takes the constraint where the inferred type fails it, and the
    // argument is then related to it (TS2345).
    let source = format!(
        "{ENUM}function v<T extends E>(e: T): T {{\n  return e;\n}}\nfunction k<T extends object>(t: T): T {{\n  return t;\n}}\nconst zero: number = 0;\nconst e: {{}} = 5;\nexport const a = v(zero);\nexport const b = v<1>(1);\nexport const c = k(e);\nexport const d = k<{{}}>(e);\n"
    );
    assert_eq!(
        sites(&source),
        [
            error("TS2345", "zero", NOMINAL_ENUMS),
            error("TS2344", "1", NOMINAL_ENUMS),
            error("TS2345", "e", EMPTY_OBJECT_TYPE),
            error("TS2344", "{}", EMPTY_OBJECT_TYPE),
        ]
    );
    // Type arguments that relate: none.
    accepted(&format!(
        "{ENUM}function v<T extends E>(e: T): T {{\n  return e;\n}}\nfunction k<T extends object>(t: T): T {{\n  return t;\n}}\nexport const a = v(E.A);\nexport const b = v<E.B>(E.B);\nexport const c = k({{ x: 1 }});\nexport const d = k<number[]>([1]);\n"
    ));
}

#[test]
fn a_call_reports_its_first_argument_the_strict_check_rejects() {
    // As the pin's applicability stops at its first failing argument.
    let source =
        format!("{ENUM}function h(a: E, b: E): E {{\n  return a;\n}}\nexport const r = h(1, 2);\n");
    assert_eq!(sites(&source), [error("TS2345", "1", NOMINAL_ENUMS)]);
    // A `this` argument, and a rest's arguments.
    let source = format!(
        "{ENUM}function r(...xs: E[]): number {{\n  return xs.length;\n}}\nconst n: number = 1;\nexport const a = r(E.A, n);\n"
    );
    assert_eq!(sites(&source), [error("TS2345", "n", NOMINAL_ENUMS)]);
}

#[test]
fn a_branded_number_at_a_numeric_enum_is_rejected() {
    let source = format!(
        "{ENUM}type Br = number & {{ __b: true }};\nfunction br(n: number): Br {{\n  return n as Br;\n}}\nexport const x1: E = br(0);\nexport const x2: E | boolean = br(0);\nexport const x3: E.A | E.B = br(0);\nexport function g<T>(t: T & number): E {{\n  return t;\n}}\n"
    );
    assert_eq!(
        sites(&source),
        [
            error("TS2322", "x1", NOMINAL_ENUMS),
            error("TS2322", "x2", NOMINAL_ENUMS),
            error("TS2322", "x3", NOMINAL_ENUMS),
            error("TS2322", "return", NOMINAL_ENUMS),
        ]
    );
}

#[test]
fn an_update_of_a_numeric_enum_is_rejected() {
    // `++` and `--` write a `number` (row `update-write-soundness`, by the
    // profile's assignability), `-=` is the assignment's own relation.
    let source = format!(
        "{ENUM}export function main(): E {{\n  let e: E = E.A;\n  e--;\n  e++;\n  e -= 1;\n  return e;\n}}\n"
    );
    let found = sites(&source);
    assert_eq!(
        found,
        [
            error("TS2322", "e", NOMINAL_ENUMS),
            error("STC0069", "e--", "update-write-soundness"),
            error("STC0069", "e++", "update-write-soundness"),
        ]
    );
    // An enum of a computed member is no union of literals (round 2's
    // behavior review): its update is rejected too.
    let source = "enum F {\n  A = \"abc\".length,\n}\nexport function main(): F {\n  let f: F = F.A;\n  f++;\n  return f;\n}\n";
    let found: Vec<Seen> = sites(source)
        .into_iter()
        .filter(|(_, _, rule)| !common::is_lowerings(*rule))
        .collect();
    assert_eq!(found, [error("STC0069", "f++", "update-write-soundness")]);
}

#[test]
fn nested_generic_calls_in_a_loop_cost_what_the_pins_cost() {
    // The pin resolves a call in a loop again at each walk (exponential in
    // the nesting, its own cost); the strict check relates the types the
    // pin's applicability checked, and checks no argument again.
    let time = |levels: usize, pin: bool| {
        let source = format!(
            "function id<T>(v: T): T {{\n  return v;\n}}\nexport function main(): void {{\n  let x: number | string = 0;\n  for (let i = 0; i < 3; i++) {{\n    x = {}x{};\n  }}\n}}\n",
            "id(".repeat(levels),
            ")".repeat(levels)
        );
        let [prelude, host, stdlib] = common::runtime_groups();
        let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
        let host: Vec<&PackageDeclaration> = host.iter().collect();
        let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
        let request = ScriptRequest {
            stdlib: &stdlib,
            ..ScriptRequest::new(&prelude, &host)
        };
        let started = Instant::now();
        if pin {
            submilli_tsc::oracle::check_pin_structured(&source, &request).unwrap();
        } else {
            submilli_tsc::oracle::check_submilli(&source, &request).unwrap();
        }
        started.elapsed()
    };
    let pin = time(18, true);
    let ours = time(18, false);
    assert!(
        ours < pin * 2 + Duration::from_millis(200),
        "{pin:?} {ours:?}"
    );
}

#[test]
fn a_comparison_past_100_levels_is_rejected_with_the_comparable_head() {
    // A `case` compares its value to the `switch`'s: the depth's error
    // there is the comparability's (TS2678).
    let mut source = String::from("interface A0 { a: number }\ninterface B0 { a: number }\n");
    for i in 1..150 {
        let _ = writeln!(source, "interface A{i} {{ a: A{} }}", i - 1);
        let _ = writeln!(source, "interface B{i} {{ a: B{} }}", i - 1);
    }
    source.push_str("export function f(x: { a: A149 }, y: { a: B149; extra: number }): number {\n  switch (x) {\n    case y:\n      return 1;\n  }\n  return 0;\n}\n");
    let found = rejected(&source, "TS2678", "y", RELATION_DEPTH);
    let messages = chain(&found);
    assert!(
        messages[0].contains("is not comparable to type"),
        "{messages:?}"
    );
    assert!(
        messages[1].starts_with("Excessive stack depth comparing types"),
        "{messages:?}"
    );
}

#[test]
fn many_sites_of_one_failing_relation_over_a_shared_structure_cost_linear_time() {
    // Each site's relation fails by the cache of the first's (round 2's
    // performance review): finding the hook again walks the failing path
    // only, not the structure the strict caches hold related, so `n` sites
    // over a structure of size `w` cost about what the pin's own check
    // costs, not `n * w`.
    let time = |bad: &str| {
        let (n, w) = (1600, 320);
        let mut source = String::from(ENUM);
        for family in ["A", "B"] {
            for level in 0..80 {
                writeln!(source, "interface {family}{level} {{").unwrap();
                if level > 0 {
                    writeln!(source, "  next: {family}{};", level - 1).unwrap();
                }
                for member in 0..w {
                    writeln!(source, "  m{member}: number;").unwrap();
                }
                source.push_str("}\n");
            }
        }
        write!(
            source,
            "interface S {{\n  big: A79;\n  bad: number;\n}}\ninterface T {{\n  big: B79;\n  bad: {bad};\n}}\n"
        )
        .unwrap();
        for k in 0..n {
            writeln!(source, "export function f{k}(s: S): T {{\n  return s;\n}}").unwrap();
        }
        let started = Instant::now();
        let (ours, _) = both(&source);
        (started.elapsed(), ours.len())
    };
    let (control, none) = time("number");
    assert_eq!(none, 0);
    let (fired, errors) = time("E");
    assert_eq!(errors, 1600);
    assert!(
        fired < control * 4 + Duration::from_millis(300),
        "{control:?} {fired:?}"
    );
}

#[test]
fn a_type_the_strict_check_resolves_first_keeps_the_pins_records() {
    // The strict check relates `o` to the union's second member (the
    // first's hook fired), which resolves `later`'s return type: that
    // check of `later`'s body is the pin's only one, and its records are
    // the lowering's (round 2's rust review).
    for (declaration, value) in [
        (
            "const o: {} = {};\nconst p: object | { toString: typeof later } = o;\n",
            "p",
        ),
        (
            "function take(e: E | { toFixed: typeof later }): number {\n  return 1;\n}\nconst n: number = 1;\nconst p = take(n);\n",
            "p",
        ),
    ] {
        let source = format!(
            "{ENUM}{declaration}function later() {{\n  const parts = [1, 2].map((v) => v.toString());\n  return parts.join(\",\");\n}}\nconsole.log(later(), {value});\n"
        );
        let (ours, pin) = both(&source);
        assert_eq!(seen(&source, &pin), [], "pin: {source}");
        assert_eq!(seen(&source, &ours), [], "{source}");
        let (typed_ast, diagnostics) =
            common::typecheck_to_typed_ast(&source, submilli_front_end::FileId(4));
        assert_eq!(diagnostics, [], "{source}");
        assert_eq!(common::placeholders(&typed_ast), [], "{source}");
    }
}

#[test]
fn a_class_whose_member_the_rows_reject_at_its_bases_is_rejected() {
    // The pin relates a class's instance type to its base's and to what it
    // implements unreported, and reports nothing where that holds (round
    // 2's behavior review): the strict check reports the member (TS2416)
    // as the pin's `issueMemberSpecificError` does.
    for (classes, at, row) in [
        (
            "class B0 {\n  val(): E {\n    return E.A;\n  }\n}\nclass D extends B0 {\n  override val(): number {\n    return 7;\n  }\n}\n",
            "val",
            NOMINAL_ENUMS,
        ),
        (
            "class B0 {\n  e: E = E.A;\n}\nclass D extends B0 {\n  override e: number = 5;\n}\n",
            "e",
            NOMINAL_ENUMS,
        ),
        (
            "class B0 {\n  o: object = [];\n}\nclass D extends B0 {\n  override o: {} = 5;\n}\n",
            "o",
            EMPTY_OBJECT_TYPE,
        ),
        (
            "interface I {\n  e: E;\n}\nclass D implements I {\n  e: number = 5;\n}\n",
            "e",
            NOMINAL_ENUMS,
        ),
    ] {
        let source = format!("{ENUM}{classes}");
        let error = rejected(&source, "TS2416", at, row);
        assert!(
            chain(&error)[0].starts_with(&format!("Property '{at}' in type 'D' is not assignable")),
            "{:?}",
            chain(&error)
        );
    }
    // A member the rows accept, and a class of no member of its own.
    accepted(&format!(
        "{ENUM}class B0 {{\n  val(): number {{\n    return 1;\n  }}\n}}\nclass D extends B0 {{\n  override val(): E {{\n    return E.A;\n  }}\n}}\nclass F extends B0 {{}}\n"
    ));
}

#[test]
fn a_call_the_applicability_check_resolves_first_is_checked() {
    // The applicability check of `outer(g)` resolves `g`'s return type
    // first, which resolves `h(zero)`: that call is checked (round 3's
    // rust review), as when `g` is called directly.
    for program in [
        "const g = () => h(zero);\nexport const r = outer(g);\n",
        "export const r = outer(g);\nfunction g() {\n  return h(zero);\n}\n",
    ] {
        let source = format!(
            "{ENUM}const zero: number = 0;\nfunction h(x: E): E {{\n  return x;\n}}\nfunction outer(f: () => E): number {{\n  return f();\n}}\n{program}"
        );
        assert_eq!(
            sites(&source),
            [error("TS2345", "zero", NOMINAL_ENUMS)],
            "{source}"
        );
    }
}

#[test]
fn the_row_named_is_the_one_whose_hook_fails_the_relation() {
    // `a: 1` fails `E` by its hook but holds at `Number`; the relation fails
    // at `b`, row `empty-object-type`'s (round 3's rust review). (The
    // target's members are `readonly`: a writable one is invariant, O-21,
    // PRF-020, D-933.)
    let source = format!(
        "{ENUM}const v: {{ a: number; b: {{}} }} = {{ a: 1, b: 1 }};\nexport const w: {{ readonly a: E | Number; readonly b: object }} = v;\n"
    );
    assert_eq!(sites(&source), [error("TS2322", "w", EMPTY_OBJECT_TYPE)]);
}

#[test]
fn a_this_argument_and_a_rests_arguments_are_reported_where_the_pin_reports_them() {
    let source = format!(
        "{ENUM}const zero: number = 0;\nfunction m(this: {{ e: E }}): number {{\n  return 1;\n}}\nconst o = {{ e: zero, m }};\nexport const a = o.m();\n"
    );
    // (Beside row `this-outside-class`' error at the parameter.)
    let found: Vec<Seen> = sites(&source)
        .into_iter()
        .filter(|(_, _, rule)| !common::is_class_declarations(*rule))
        .collect();
    assert_eq!(found, [error("TS2684", "o", NOMINAL_ENUMS)]);
    let source = format!(
        "{ENUM}const zero: number = 0;\nfunction g(...xs: [...E[], E]): number {{\n  return xs.length;\n}}\nexport const a = g(zero, zero);\nexport const b = g(zero);\nexport const c = g(E.A, E.A, zero);\n"
    );
    // (A rest of a tuple type is the `tuple-rest` feature's, STC0052; the
    // pin relates a rest of no array type as one, `getNonArrayRestType`.)
    let found: Vec<Seen> = sites(&source)
        .into_iter()
        .filter(|(_, _, rule)| *rule != Some("feature:tuple-rest"))
        .collect();
    assert_eq!(
        found,
        [
            error("TS2345", "zero, zero", NOMINAL_ENUMS),
            error("TS2345", "zero", NOMINAL_ENUMS),
            error("TS2345", "E.A, E.A, zero", NOMINAL_ENUMS),
        ]
    );
}

#[test]
fn a_class_of_no_rejected_member_of_its_own_is_rejected_as_a_whole() {
    // `D` declares no member the rows reject at its base's (none at all, or
    // only a static one): the broad error at the class, TS2420 (round 3's
    // rust review).
    for members in ["", "  static e: number = 5;\n"] {
        let source = format!(
            "{ENUM}class B0 {{\n  e: number = 5;\n}}\ninterface I {{\n  e: E;\n}}\nclass D extends B0 implements I {{\n{members}}}\n"
        );
        let error = rejected(&source, "TS2420", "D", NOMINAL_ENUMS);
        assert!(
            chain(&error)[0].starts_with("Class 'D' incorrectly implements interface 'I'."),
            "{:?}",
            chain(&error)
        );
    }
    accepted(&format!(
        "{ENUM}class B0 {{\n  e: E = E.A;\n}}\ninterface I {{\n  e: E;\n}}\nclass D extends B0 implements I {{}}\n"
    ));
}

#[test]
fn many_sites_over_shared_unions_cost_what_the_pins_cost() {
    // A failure the strict cache holds names its hook (round 3): a later
    // site relates nothing again, where relating each cached failure again
    // was exponential over the union's alternatives. (`S{k}` declares
    // `C{k}`'s optional `w`, O-33, PRF-020, D-933.)
    let source = |levels: usize| {
        let mut source = format!(
            "{ENUM}interface B0 {{\n  v: E;\n}}\ninterface C0 {{\n  v: E;\n  w?: string;\n}}\ninterface S0 {{\n  v: number;\n  w?: string;\n}}\n"
        );
        for k in 1..=levels {
            let below = k - 1;
            write!(
                source,
                "interface B{k} {{\n  p: B{below} | C{below};\n}}\ninterface C{k} {{\n  p: B{below} | C{below};\n  w?: string;\n}}\ninterface S{k} {{\n  p: S{below};\n  w?: string;\n}}\n"
            )
            .unwrap();
        }
        for site in 0..4 {
            writeln!(
                source,
                "export function f{site}(x: S{levels}): B{levels} {{\n  return x;\n}}"
            )
            .unwrap();
        }
        source
    };
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let source = source(20);
    let started = Instant::now();
    submilli_tsc::oracle::check_pin_structured(&source, &request).unwrap();
    let pin = started.elapsed();
    let started = Instant::now();
    let ours = submilli_tsc::oracle::check_submilli(&source, &request)
        .unwrap()
        .unwrap();
    let elapsed = started.elapsed();
    let rows: Vec<Option<&str>> = ours.iter().map(|diagnostic| diagnostic.rule).collect();
    assert_eq!(rows, [Some(NOMINAL_ENUMS); 4]);
    assert!(
        elapsed < pin * 4 + Duration::from_millis(150),
        "{pin:?} {elapsed:?}"
    );
}

// ---------------------------------------------------------------------
// Round 4 (D-907): undecided hooks, failures by depth, the guards' sides
// ---------------------------------------------------------------------

/// The sites of `source`'s `submilli` diagnostics but the syntax gate's and
/// the lowering's planned refusals (a class in a function is gated,
/// `feature:nested-classes`), where the pin reports nothing.
fn checked_sites(source: &str) -> Vec<Seen> {
    sites(source)
        .into_iter()
        .filter(|(_, _, rule)| {
            !rule.is_some_and(|rule| {
                common::is_lowerings(Some(rule))
                    || common::is_class_declarations(Some(rule))
                    || rule.starts_with("feature:")
            })
        })
        .collect()
}

#[test]
fn a_class_whose_base_expression_relates_the_class_keeps_the_pins_base() {
    // The call `mk(...)` is checked while `C`'s base is resolved: the
    // emptiness of `C` (O-26) would resolve its members, re-entering that
    // resolution; the call is checked again when the file's check ends,
    // and `C` keeps its base (no TS2310, TS2506 or TS2339).
    let source = "function mk(x: object) {\n  return class {\n    k = 1;\n  };\n}\nclass C extends mk(null as unknown as C) {}\nexport const c = new C();\nexport const kk: number = c.k;\n";
    assert_eq!(checked_sites(source), [], "{source}");
    let source = "function mk(x: object) {\n  return class {\n    k = 1;\n  };\n}\nfunction pick(): C {\n  return new C();\n}\nclass C extends mk(pick()) {}\nexport const kk: number = new C().k;\n";
    assert_eq!(checked_sites(source), [], "{source}");
    // A type of no member of the class's, at `object`, is rejected when
    // the file's check ends (a class of no member holds only its
    // instances since O-30, D-924: no `{}` of O-26).
    let source = "function mk(x: object) {\n  return class {};\n}\nclass C extends mk(null as unknown as Partial<C>) {}\nexport const c = new C();\n";
    assert_eq!(
        checked_sites(source),
        [error(
            "TS2345",
            "null as unknown as Partial<C>",
            EMPTY_OBJECT_TYPE
        )],
        "{source}"
    );
}

#[test]
fn a_variable_whose_inference_relates_an_unresolved_class_is_checked() {
    // The initializer's call relates a class whose declaration is checked
    // later (which resolves its members) while the variable's type
    // resolves: rejected by its row, or accepted, all the same.
    let source = "function f(x: object): number {\n  return 1;\n}\nconst e = null as unknown as Partial<Empty>;\nexport const n = f(e);\nclass Empty {}\n";
    assert_eq!(sites(source), [error("TS2345", "e", EMPTY_OBJECT_TYPE)]);
    let source = "function f(x: object): number {\n  return 1;\n}\nconst e = null as unknown as Full;\nexport const n = f(e);\nclass Full {\n  k = 1;\n}\n";
    accepted(source);
}

/// Interfaces `A0..A149` and `B0..B149`, each `A{i}` of a member `a` of
/// `A{i-1}`: structurally the same, 150 levels deep.
fn chains() -> String {
    let mut source = String::from("interface A0 { a: number }\ninterface B0 { a: number }\n");
    for i in 1..150 {
        let _ = writeln!(source, "interface A{i} {{ a: A{} }}", i - 1);
        let _ = writeln!(source, "interface B{i} {{ a: B{} }}", i - 1);
    }
    source
}

#[test]
fn a_relation_within_100_levels_is_accepted_after_a_deeper_one_failed() {
    // `f`'s relation fails at the backstop, 100 levels below `A149`; the
    // pairs it failed at hold only as deep as they were met: `g` meets
    // `A60` with 100 levels left, and relates.
    let deep = "export function f(x: A149): B149 {\n  return x;\n}\n";
    let shallow = "export function g(x: A60): B60 {\n  return x;\n}\n";
    let source = format!("{}{deep}{shallow}", chains());
    assert_eq!(
        sites(&source),
        [error("TS2322", "return", RELATION_DEPTH)],
        "{source}"
    );
    // The other order: `g` relates `A60` to `B60` first, which `f` finds
    // related in the cache, so `f` relates within 100 levels of its own
    // (D-907): no pair is assumed related.
    let source = format!("{}{shallow}{deep}", chains());
    assert_eq!(sites(&source), [], "{source}");
}

#[test]
fn an_inferred_type_argument_is_checked_by_every_side_of_the_pins_relation() {
    // A primitive union at its constraint (the pin's relation of
    // primitives), and an object type the pin's cache holds related: the
    // type argument is its constraint, and the argument is rejected.
    let source = format!(
        "{ENUM}const zero: number = 0;\nfunction k<T extends E | string>(t: T): T {{\n  return t;\n}}\nconst u: number | string = zero;\nexport const r = k(u);\n"
    );
    assert_eq!(
        sites(&source),
        [error("TS2345", "u", NOMINAL_ENUMS)],
        "{source}"
    );
    let source = format!(
        "{ENUM}interface S {{\n  a: number;\n}}\nfunction k<T extends {{ a: E }}>(t: T): T {{\n  return t;\n}}\nconst s: S = {{ a: 1 }};\nexport const r = k(s);\n"
    );
    assert_eq!(
        sites(&source),
        [error("TS2345", "s", NOMINAL_ENUMS)],
        "{source}"
    );
}

#[test]
fn a_type_parameter_of_no_constraint_before_one_of_a_constraint_is_skipped() {
    // Written and inferred type arguments: the second's constraint is
    // checked.
    let source = format!(
        "{ENUM}const zero: number = 0;\nfunction two<A, B extends E>(a: A, b: B): B {{\n  return b;\n}}\nexport const w = two<string, 1>(\"s\", 1);\nexport const r = two(\"s\", zero);\n"
    );
    assert_eq!(
        sites(&source),
        [
            error("TS2344", "1", NOMINAL_ENUMS),
            error("TS2345", "zero", NOMINAL_ENUMS),
        ],
        "{source}"
    );
}

// ---------------------------------------------------------------------
// Round 5 (D-907): undecided failures in the cache, every deferred site
// ---------------------------------------------------------------------

/// `levels` levels of shared unions (`U{k}` of two interfaces of
/// `U{k-1}`), and `sites` classes whose base expression relates
/// `S{levels}<C{i}>` (a tree of `C{i}`s) to `U{levels}`: while each base
/// resolves, the emptiness of its class is undecided at every leaf.
// (The alternatives' members are `readonly`: a writable one is invariant,
// O-21, PRF-020, D-933.)
fn class_bases_over_shared_unions(levels: usize, sites: usize) -> String {
    let mut source = String::from("type U0 = object;\ntype S0<T> = T;\n");
    for k in 1..=levels {
        let below = k - 1;
        writeln!(
            source,
            "interface A{k} {{ readonly a: U{below} }}\ninterface B{k} {{ readonly b: U{below} }}\ntype U{k} = A{k} | B{k};\ninterface S{k}<T> {{ a: S{below}<T>; b: S{below}<T> }}"
        )
        .unwrap();
    }
    writeln!(
        source,
        "function mk(x: U{levels}) {{\n  return class {{\n    k = 1;\n  }};\n}}"
    )
    .unwrap();
    for site in 0..sites {
        writeln!(
            source,
            "class C{site} extends mk(null as unknown as S{levels}<C{site}>) {{}}\nexport const k{site}: number = new C{site}().k;"
        )
        .unwrap();
    }
    source
}

#[test]
fn many_class_bases_over_shared_unions_cost_what_the_pins_cost() {
    // A failure the strict cache holds as undecided stands until a
    // deferred site's check decides it: relating it again at each meeting
    // was exponential over the unions' alternatives.
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let source = class_bases_over_shared_unions(20, 4);
    let started = Instant::now();
    let pin = submilli_tsc::oracle::check_pin_structured(&source, &request).unwrap();
    let pin_time = started.elapsed();
    assert_eq!(seen(&source, &pin), []);
    let started = Instant::now();
    let ours = submilli_tsc::oracle::check_submilli(&source, &request)
        .unwrap()
        .unwrap();
    let elapsed = started.elapsed();
    let ours: Vec<Seen> = seen(&source, &ours)
        .into_iter()
        .filter(|(_, _, rule)| {
            !rule.is_some_and(|rule| {
                common::is_lowerings(Some(rule)) || rule.starts_with("feature:")
            })
        })
        .collect();
    assert_eq!(ours, []);
    assert!(
        elapsed < pin_time * 4 + Duration::from_millis(150),
        "submilli {elapsed:?} against the pin's {pin_time:?}"
    );
}

#[test]
fn a_relation_a_hook_cannot_decide_in_a_base_expression_is_checked_when_the_file_ends() {
    // Site 1: a `satisfies` in a class's base expression.
    let source = "function mk(x: unknown) {\n  return class {};\n}\nclass C extends mk((null as unknown as Partial<C>) satisfies object) {}\nexport const c = new C();\n";
    assert_eq!(
        checked_sites(source),
        [error("TS1360", "satisfies", EMPTY_OBJECT_TYPE)],
        "{source}"
    );
    let source = "function mk(x: unknown) {\n  return class {\n    k = 1;\n  };\n}\nclass C extends mk((null as unknown as C) satisfies object) {}\nexport const kk: number = new C().k;\n";
    assert_eq!(checked_sites(source), [], "{source}");
    // A heritage clause: a class expression's member of the class's type.
    // (`o` is `readonly` at the base: a writable one is invariant, O-21,
    // PRF-020, D-933.)
    let source = "class B {\n  readonly o: object = { a: 1 };\n}\nfunction mk(x: unknown) {\n  return class {};\n}\nclass C extends mk(class extends B { o: Partial<C> = new C(); }) {}\nexport const c = new C();\n";
    assert_eq!(
        checked_sites(source),
        [error("TS2416", "o", EMPTY_OBJECT_TYPE)],
        "{source}"
    );
    let source = "class B {\n  readonly o: object = { a: 1 };\n}\nfunction mk(x: unknown) {\n  return class {\n    k = 1;\n  };\n}\nclass C extends mk(class extends B { o: C = new C(); }) {}\nexport const kk: number = new C().k;\n";
    assert_eq!(checked_sites(source), [], "{source}");
    // A written type argument at its constraint.
    let source = "function id<T extends object>(t: T): T {\n  return t;\n}\nfunction mk(x: unknown) {\n  return class {};\n}\nclass C extends mk(id<Partial<C>>(null as unknown as Partial<C>)) {}\nexport const c = new C();\n";
    assert_eq!(
        checked_sites(source),
        [error("TS2344", "Partial<C>", EMPTY_OBJECT_TYPE)],
        "{source}"
    );
    let source = "function id<T extends object>(t: T): T {\n  return t;\n}\nfunction mk(x: unknown) {\n  return class {\n    k = 1;\n  };\n}\nclass C extends mk(id<C>(null as unknown as C)) {}\nexport const kk: number = new C().k;\n";
    assert_eq!(checked_sites(source), [], "{source}");
}

#[test]
fn a_type_past_the_instantiation_depth_in_an_alias_is_reported_once_at_it() {
    // The alias is the type's root (I-108, D-907 (16)): its uses report
    // nothing of their own.
    let source = format!(
        "type P = {}{{ a: number }}{};\nfunction f(x: P): void {{}}\nfunction g(y: P): void {{}}\n",
        "Partial<".repeat(50),
        ">".repeat(50)
    );
    let ours = sites(&source);
    assert_eq!(ours.len(), 1, "{ours:?}");
    assert_eq!(ours[0].0, "TS2589", "{ours:?}");
    assert_eq!(ours[0].2, Some(RELATION_DEPTH), "{ours:?}");
    assert!(ours[0].1.starts_with("Partial<"), "{ours:?}");
    // 49 levels lower.
    let source = format!(
        "type P = {}{{ a: number }}{};\nfunction f(x: P): void {{}}\nfunction g(y: P): void {{}}\n",
        "Partial<".repeat(49),
        ">".repeat(49)
    );
    accepted(&source);
}

// ---------------------------------------------------------------------
// Round 6 (D-907): a deciding check's failures of no cause
// ---------------------------------------------------------------------

/// Shared unions whose alternatives `S{k}<T>` fails by a member of no
/// hook (`x`), and a class base relating `S{levels}<C>` to them or to
/// `escape`: the first check is undecided at the leaf `C`, the deciding
/// check fails each alternative again with no hook. (The alternatives'
/// `a` and `b` and `W`'s `c` are `readonly`: a writable one is invariant,
/// O-21, PRF-020, D-933.)
fn class_base_failing_alternatives(levels: usize, escape: &str) -> String {
    let mut source = String::from("type U0 = object;\ntype S0<T> = T;\n");
    for k in 1..=levels {
        let below = k - 1;
        writeln!(
            source,
            "interface A{k} {{ readonly a: U{below}; x: string }}\ninterface B{k} {{ readonly b: U{below}; x: string }}\ntype U{k} = A{k} | B{k};\ninterface S{k}<T> {{ a: S{below}<T>; b: S{below}<T>; x: number; c: T }}"
        )
        .unwrap();
    }
    writeln!(
        source,
        "{escape}function mk(x: U{levels} | W) {{\n  return class {{\n    k = 1;\n  }};\n}}\nclass C extends mk(null as unknown as S{levels}<C>) {{}}\nexport const kk: number = new C().k;"
    )
    .unwrap();
    source
}

#[test]
fn a_deciding_check_whose_alternatives_fail_costs_what_the_pins_costs() {
    // A pair a deferred site's check fails again by no hook stands as a
    // plain failure: its record as undecided is gone, where it was
    // related again at each meeting, exponential over the unions.
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let timed = |source: &str| {
        let started = Instant::now();
        let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
        let pin_time = started.elapsed();
        assert_eq!(seen(source, &pin), []);
        let started = Instant::now();
        let ours = submilli_tsc::oracle::check_submilli(source, &request)
            .unwrap()
            .unwrap();
        let elapsed = started.elapsed();
        assert!(
            elapsed < pin_time * 4 + Duration::from_millis(150),
            "submilli {elapsed:?} against the pin's {pin_time:?}"
        );
        seen(source, &ours)
            .into_iter()
            .filter(|(_, _, rule)| {
                !rule.is_some_and(|rule| {
                    common::is_lowerings(Some(rule)) || rule.starts_with("feature:")
                })
            })
            .collect::<Vec<Seen>>()
    };
    // The pin relates through `W`, and so does the strict check.
    let source = class_base_failing_alternatives(
        20,
        "interface W {\n  x: number;\n  readonly c: object;\n}\n",
    );
    assert_eq!(timed(&source), []);
    // Through `W`, which O-31 rejects: its error is reported (the budget
    // the exponential check spent lost it).
    let source = class_base_failing_alternatives(
        20,
        &format!("{ENUM}interface W {{\n  x: number;\n  readonly c: object;\n  n: E;\n}}\n"),
    )
    .replace("x: number; c: T }", "x: number; c: T; n: number }");
    assert_eq!(
        timed(&source),
        [error("TS2345", "null as unknown as S20<C>", NOMINAL_ENUMS)]
    );
}

// ---------------------------------------------------------------------
// Round 7 (D-907): the inferred type argument's deferral, one side's error
// ---------------------------------------------------------------------

#[test]
fn an_inferred_type_argument_a_hook_cannot_decide_is_checked_when_the_file_ends() {
    // `T` is inferred as `{ p: D }`, of a class declared later, while
    // `C`'s base resolves: the pin relates `D` to `object` by the simple
    // relation, which resolves nothing, so whether `D` is empty is
    // undecided; the call is checked when the file's check ends, its type
    // argument taken as its constraint and its argument rejected (with
    // `T` as `{ p: D }` the argument would relate to itself). (The
    // constraint's `p` is `readonly`: a writable one is invariant, O-21,
    // PRF-020, D-933.)
    let source = "function id<T extends { readonly p: object }>(t: T): T {\n  return t;\n}\nfunction mk(x: unknown) {\n  return class {\n    k = 1;\n  };\n}\nclass C extends mk(id(null as unknown as { p: D })) {}\nclass D0 {}\ntype D = Partial<D0>;\nexport const kk: number = new C().k;\n";
    assert_eq!(
        checked_sites(source),
        [error(
            "TS2345",
            "null as unknown as { p: D }",
            EMPTY_OBJECT_TYPE
        )],
        "{source}"
    );
    let source = "function id<T extends { readonly p: object }>(t: T): T {\n  return t;\n}\nfunction mk(x: unknown) {\n  return class {\n    k = 1;\n  };\n}\nclass C extends mk(id(null as unknown as { p: D })) {}\nclass D {\n  own = 1;\n}\nexport const kk: number = new C().k;\n";
    assert_eq!(checked_sites(source), [], "{source}");
}

#[test]
fn a_class_whose_instance_side_the_rows_reject_reports_no_static_side_error() {
    // The pin checks a class's static side only where its instance side
    // holds; where the strict check rejects the instance side, the static
    // side's strict check adds no second error (TS2417).
    let source = format!(
        "{ENUM}class B {{\n  e: E = E.A;\n}}\nconst K: {{ prototype: B }} & typeof B = B;\nexport class D extends K {{\n  e: number = 1;\n}}\n"
    );
    assert_eq!(
        checked_sites(&source),
        [error("TS2416", "e", NOMINAL_ENUMS)],
        "{source}"
    );
    // Where the instance side holds, the static side is checked.
    let source = format!(
        "{ENUM}class B {{\n  static s: E = E.A;\n}}\nexport class D extends B {{\n  static s: number = 1;\n}}\n"
    );
    assert_eq!(
        checked_sites(&source),
        [error("TS2417", "D", NOMINAL_ENUMS)],
        "{source}"
    );
}

#[test]
fn a_reported_relation_names_the_row_of_the_alternative_it_elaborates() {
    // `s` fails `X` by its enum (O-31) and `Y` past 100 levels (O-121):
    // the error elaborates `Y`, which `s` matches best, to the depth's
    // reason, and names the depth's row (round 8's rust review).
    let source = format!(
        "{}enum E {{\n  A = 1,\n}}\ntype X = {{ e: E }};\ntype Y = {{ a: B148; e: E | number }};\nconst a148 = null as unknown as A148;\nconst s = {{ e: 1 as number, a: a148 }};\nexport const w: X | Y = s;\n",
        chains()
    );
    let diagnostic = rejected(&source, "TS2322", "w", RELATION_DEPTH);
    let links = chain(&diagnostic);
    assert_eq!(
        links.first().map(String::as_str),
        Some("Type '{ e: number; a: A148; }' is not assignable to type 'X | Y'."),
        "{links:?}"
    );
    assert_eq!(
        links.get(1).map(String::as_str),
        Some("Type '{ e: number; a: A148; }' is not assignable to type 'Y'."),
        "{links:?}"
    );
    assert_eq!(
        links.last().map(String::as_str),
        Some("Excessive stack depth comparing types 'A50' and 'B50'."),
        "{links:?}"
    );
    // `s` fails `X` by its empty object type (O-26) and `Y` by its enum:
    // the error elaborates `Y`'s `e`, and names the enum's row.
    let source = "enum E {\n  A = 1,\n}\ntype X = { o: object };\ntype Y = { e: E; o: {}; k: number };\nconst empty: {} = 1;\nconst s = { o: empty, e: 1 as number, k: 1 };\nexport const w: X | Y = s;\n";
    let diagnostic = rejected(source, "TS2322", "w", NOMINAL_ENUMS);
    let links = chain(&diagnostic);
    assert!(
        links
            .iter()
            .any(|link| link == "Type 'number' is not assignable to type 'E'."),
        "{links:?}"
    );
    // `f`'s first overload fails `E` by its hook, reported (the pin
    // elaborates a source's first signature), and its second relates: no
    // cause of the failure, which is `b`'s. (Its parameters relate `S` and
    // `T` again, so `f` holds under an assumption, is not cached, and the
    // reported run relates it again.)
    // (The members are `readonly`: a writable one is invariant, O-21, and a
    // readonly one at a writable one is O-22's, PRF-020, D-933.)
    let source = "enum E {\n  A = 1,\n}\ninterface S {\n  readonly f: { (x: S): number; (x: S): E };\n  readonly b: {};\n}\ninterface T {\n  readonly f: (x: T) => E;\n  readonly b: object;\n}\nconst s = null as unknown as S;\nexport const w: T = s;\n";
    assert_eq!(
        checked_sites(source),
        [error("TS2322", "w", EMPTY_OBJECT_TYPE)],
        "{source}"
    );
    // The hook fired only in `f`'s second overload, which the pin relates
    // unreported (it elaborates a source's first signature): no hook fired
    // on the reported path, and the row is the unreported run's (its chain
    // is the first overload's, I-783).
    let source = "enum E {\n  A = 1,\n}\ninterface S {\n  f: { (x: string): E; (x: number): number };\n}\ninterface T {\n  f: (x: number) => E;\n}\nconst s = null as unknown as S;\nexport const w: T = s;\n";
    assert_eq!(
        checked_sites(source),
        [error("TS2322", "w", NOMINAL_ENUMS)],
        "{source}"
    );
    // One alternative's failure, by one row: its row.
    let source = "type X = { o: object };\nconst empty: {} = 1;\nconst s = { o: empty };\nexport const w: X | { k: string } = s;\n";
    rejected(source, "TS2322", "w", EMPTY_OBJECT_TYPE);
}

#[test]
fn a_deferred_class_base_reports_one_sides_error() {
    // `C`'s base expression relates `C` (an undecided emptiness, D-907
    // (22)): the class expression's instance side is checked when the file
    // ends, and rejected at `o`; its static side, then, is not checked by
    // the rows (no TS2417 beside it). (`o` is `readonly` at the base: a
    // writable one is invariant, O-21, PRF-020, D-933.)
    let classes = |own: &str| {
        format!(
            "enum E {{\n  A = 1,\n}}\nclass B {{\n  readonly o: object = {{ a: 1 }};\n  static s: E = E.A;\n}}\nfunction mk(x: unknown) {{\n  return class {{}};\n}}\nclass C extends mk(class extends B {{\n  o: Partial<C> = new C();\n  static s: number = 1;\n}}) {{{own}}}\nexport const c = new C();\n"
        )
    };
    let source = classes("");
    assert_eq!(
        checked_sites(&source),
        [error("TS2416", "o", EMPTY_OBJECT_TYPE)],
        "{source}"
    );
    // Where the deferred instance side holds (`C` has a member), the static
    // side is checked with it. (`own` is optional: `new C()` at
    // `Partial<C>`'s writable `own?` is invariant, O-21, PRF-020, D-933.)
    let source = classes("\n  own?: number = 1;\n");
    let static_side = checked_sites(&source);
    assert_eq!(static_side.len(), 1, "{source}");
    assert!(
        static_side
            .iter()
            .all(|(code, _, row)| code == "TS2417" && *row == Some(NOMINAL_ENUMS)),
        "{source}: {static_side:?}"
    );
}

#[test]
fn a_deferred_implements_clause_is_checked_when_the_file_ends() {
    // The class expression's `implements I` relates `C` while `C`'s base
    // is resolved (an undecided emptiness, D-907 (22)): the clause is
    // checked when the file ends, and rejected at `o`. (`I`'s `o` is
    // `readonly`: a writable one is invariant, O-21, PRF-020, D-933.)
    let source = "interface I {\n  readonly o: object;\n}\nfunction mk(x: unknown) {\n  return class {};\n}\nclass C extends mk(class implements I {\n  o: Partial<C> = new C();\n}) {}\nexport const c = new C();\n";
    assert_eq!(
        checked_sites(source),
        [error("TS2416", "o", EMPTY_OBJECT_TYPE)],
        "{source}"
    );
    // Where `C` has a member, the deferred clause holds.
    let source = "interface I {\n  readonly o: object;\n}\nfunction mk(x: unknown) {\n  return class {\n    k = 1;\n  };\n}\nclass C extends mk(class implements I {\n  o: C = new C();\n}) {}\nexport const c = new C();\nexport const kk: number = new C().k;\n";
    assert_eq!(checked_sites(source), [], "{source}");
}

#[test]
fn a_deferred_class_base_whose_static_side_the_pin_rejects_reports_the_pins_error() {
    // The class expression's instance side is deferred; its static side
    // fails the pin's relation at `t` (TS2417, of no row): the deferred
    // check does not relate the static side again, where `s` would fire
    // O-31 (a second TS2417). (`o` is `readonly` at the base: a writable
    // one is invariant, O-21, PRF-020, D-933.)
    let classes = |own: &str| {
        format!(
            "enum E {{\n  A = 1,\n}}\nclass B {{\n  readonly o: object = {{ a: 1 }};\n  static s: E = E.A;\n  static t: number = 1;\n}}\nfunction mk(x: unknown) {{\n  return class {{}};\n}}\nclass C extends mk(class extends B {{\n  o: Partial<C> = new C();\n  static s: number = 1;\n  static t: string = \"\";\n}}) {{{own}}}\nexport const c = new C();\n"
        )
    };
    // The deferred instance side holds (`C` has a member; optional:
    // `new C()` at `Partial<C>`'s writable `own?` is invariant, O-21,
    // PRF-020, D-933).
    let source = classes("\n  own?: number = 1;\n");
    let (ours, pin) = both(&source);
    let pin = seen(&source, &pin);
    assert_eq!(pin.len(), 1, "pin: {source}");
    assert!(
        pin.iter()
            .all(|(code, _, row)| code == "TS2417" && row.is_none())
    );
    let ours: Vec<Seen> = seen(&source, &ours)
        .into_iter()
        .filter(|(_, _, rule)| {
            !rule.is_some_and(|rule| {
                rule.starts_with("feature:") || common::is_lowerings(Some(rule))
            })
        })
        .collect();
    assert_eq!(ours, pin, "{source}");
    // The deferred instance side is rejected: its error beside the pin's.
    let source = classes("");
    let (ours, pin) = both(&source);
    let mut expected = seen(&source, &pin);
    expected.push(error("TS2416", "o", EMPTY_OBJECT_TYPE));
    let ours: Vec<Seen> = seen(&source, &ours)
        .into_iter()
        .filter(|(_, _, rule)| {
            !rule.is_some_and(|rule| {
                rule.starts_with("feature:") || common::is_lowerings(Some(rule))
            })
        })
        .collect();
    assert_eq!(ours, expected, "{source}");
}

/// A method `m` of `V` whose `kind` position (`o` a parameter, `this`, or
/// `cb` a callback's result) holds `{ f }` with `f`'s parameter `x`
/// optional where `optional`, and the cast of a `V` to `T`, `m`'s other
/// form.
fn method_cast(kind: &str, value_optional: bool) -> String {
    let (value, cast) = if value_optional {
        ("x?", "x")
    } else {
        ("x", "x?")
    };
    let shape = |x: &str| format!("{{ f: ({x}: number) => number }}");
    let (sig_v, sig_t, body) = match kind {
        "parameter" => (
            format!("m(o: {}): number", shape(value)),
            format!("m(o: {}): number", shape(cast)),
            "return o.f(1);",
        ),
        "this" => (
            format!("m(this: {}): number", shape(value)),
            format!("m(this: {}): number", shape(cast)),
            "return this.f(1);",
        ),
        _ => (
            format!("m(cb: () => {}): number", shape(value)),
            format!("m(cb: () => {}): number", shape(cast)),
            "return cb().f(1);",
        ),
    };
    format!(
        "interface V {{\n  {sig_v};\n}}\ninterface T {{\n  {sig_t};\n}}\nconst v: V = {{\n  {sig_v} {{\n    {body}\n  }},\n}};\nexport const a = v as T;\n"
    )
}

#[test]
fn a_cast_of_a_method_is_checked_by_which_side_is_its_value() {
    // A method's parameters relate both ways (`strict_variance` off), and
    // a callback's results backwards: each against the flow of the cast's
    // value. Where the value's `f` takes an optional `x` and the cast's a
    // required one, the value is passed through the method an `f` that
    // requires `x` (`o`, `this`, or the callback's result), which it may
    // call with none: rejected. The other way, accepted.
    for kind in ["parameter", "this", "callback"] {
        let source = method_cast(kind, true);
        assert_eq!(
            checked_sites(&source),
            [error("TS2352", "v as T", CAST_CALL_MISSING_ARGUMENT)],
            "{kind}: {source}"
        );
        let source = method_cast(kind, false);
        assert_eq!(checked_sites(&source), [], "{kind}: {source}");
    }
}

#[test]
fn a_cast_assumed_related_under_a_flipped_method_is_recorded_in_its_own_orientation() {
    // In `c1`, `(P, Q)` is met inside `m`'s parameter (the value at the
    // target), holds by the cycle through `h`, and is recorded in that
    // orientation: `c2`'s cast, the value at the source, relates it again.
    // Within `c1`, `(HP, HQ)` is met again through `h` with the value
    // flipped: an oriented key, not the cast's own assumed one, so it is
    // related and `c1` rejected (I-789).
    let source = "interface P {\n  f: (x?: number) => number;\n  h: HP;\n}\ninterface Q {\n  f: (x: number) => number;\n  h: HQ;\n}\ninterface HP {\n  m(x: P): void;\n}\ninterface HQ {\n  m(x: Q): void;\n}\nexport function mk(q: Q, hq: HQ): void {\n  const c1 = hq as HP;\n  const c2 = q as P;\n}\n";
    assert_eq!(
        checked_sites(source),
        [
            error("TS2352", "hq as HP", CAST_CALL_MISSING_ARGUMENT),
            error("TS2352", "q as P", CAST_CALL_MISSING_ARGUMENT)
        ],
        "{source}"
    );
}

#[test]
fn a_generic_cast_assumed_related_under_a_flipped_method_is_related_in_its_own_orientation() {
    // I-789's program over type parameters: the pairs' keys are generic
    // hashes, not plain ids, and are oriented as the plain ones are.
    let source = "interface P<T> {\n  f: (x?: T) => T;\n  h: HP<T>;\n}\ninterface Q<T> {\n  f: (x: T) => T;\n  h: HQ<T>;\n}\ninterface HP<T> {\n  m(x: P<T>): void;\n}\ninterface HQ<T> {\n  m(x: Q<T>): void;\n}\nexport function mk<T>(hq: HQ<T>): void {\n  const c1 = hq as HP<T>;\n}\n";
    assert_eq!(
        checked_sites(source),
        [error("TS2352", "hq as HP<T>", CAST_CALL_MISSING_ARGUMENT)],
        "{source}"
    );
}

#[test]
fn a_cast_the_pin_relates_on_its_second_try_is_checked_in_its_orientation() {
    // The pin's first try (the value at its type) fails on `extra`, and
    // its second (the type at the value) holds: site 1 checks that
    // comparison with the value as its source.
    let source = "class C {\n  static n(x: number): number {\n    return x;\n  }\n}\nexport const a = { m: C.n, extra: 1 } as { m: (...x: number[]) => number };\n";
    assert_eq!(
        checked_sites(source),
        [error(
            "TS2352",
            "{ m: C.n, extra: 1 } as { m: (...x: number[]) => number }",
            CAST_CALL_MISSING_ARGUMENT
        )],
        "{source}"
    );
    // A required parameter the cast's rest passes: accepted.
    let source = "class C {\n  static n(...x: number[]): number {\n    return x.length;\n  }\n}\nexport const a = { m: C.n, extra: 1 } as { m: (...x: number[]) => number };\n";
    assert_eq!(checked_sites(source), [], "{source}");
}

// ---------------------------------------------------------------------
// Guard sides (D-915's audit)
// ---------------------------------------------------------------------

const N: &str = "class C {\n  static n(x: number): number {\n    return x;\n  }\n}\n";

#[test]
fn an_undecided_relation_relates_no_other_alternative() {
    // `C` at `object` is undecided in `C`'s base expression: the run is
    // abandoned, so the union's other alternative does not resolve `C`'s
    // members (which would re-enter its base: TS2310, TS2506, TS2339).
    // Checked when the file ends, `C` is not empty: accepted.
    let source = "function mk(x: object | { k: number }) {\n  return class {\n    k = 1;\n  };\n}\nclass C extends mk(null as unknown as C) {}\nexport const kk: number = new C().k;\n";
    assert_eq!(checked_sites(source), [], "{source}");
    // An empty `Partial<C>` at `object`: rejected when the file ends (an
    // empty class is no `{}` since O-30, D-924).
    let source = "function mk(x: object | { k: number }) {\n  return class {};\n}\nclass C extends mk(null as unknown as Partial<C>) {}\nexport const c = new C();\n";
    assert_eq!(
        checked_sites(source),
        [error(
            "TS2345",
            "null as unknown as Partial<C>",
            EMPTY_OBJECT_TYPE
        )],
        "{source}"
    );
}

#[test]
fn a_generic_rest_at_its_constraints_array_is_checked() {
    // `T`, inferred `[E.A, ...number[], E.B]`, fails strictly and is taken
    // as its constraint `E[]`: the spread's `number`s are related to `E`.
    let call = |arr: &str, first: &str| {
        format!(
            "{ENUM}const arr: {arr}[] = [];\nconst zero: number = 0;\nfunction g<T extends E[]>(...xs: T): number {{\n  return xs.length;\n}}\nexport const c = g({first}, ...arr, E.B);\n"
        )
    };
    let source = call("number", "E.A");
    assert_eq!(
        checked_sites(&source),
        [error("TS2345", "...arr, E.B", NOMINAL_ENUMS)],
        "{source}"
    );
    let source = call("E", "E.A");
    assert_eq!(checked_sites(&source), [], "{source}");
}

#[test]
fn a_cast_whose_parameter_holds_no_undefined_in_any_member_is_rejected() {
    // A union of no member that holds `undefined` (`boolean` is
    // `true | false`).
    let source = "function n(x: number | string): number {\n  return 1;\n}\nfunction b(x: boolean): number {\n  return 1;\n}\nexport const a = n as (...x: (number | string)[]) => number;\nexport const c = b as (x?: boolean) => number;\n";
    assert_eq!(
        checked_sites(source),
        [
            error(
                "TS2352",
                "n as (...x: (number | string)[]) => number",
                CAST_CALL_MISSING_ARGUMENT
            ),
            error(
                "TS2352",
                "b as (x?: boolean) => number",
                CAST_CALL_MISSING_ARGUMENT
            )
        ],
        "{source}"
    );
}

#[test]
fn a_cast_the_pin_rejects_one_way_is_reported_by_the_hooks_reason() {
    // The pin's first try fails on `extra` and its second holds; the
    // strict check fails both ways, and its reported run's chain ends at
    // the hook's reason (its arguments' texts).
    let source = format!(
        "{N}export const a = {{ m: C.n }} as {{ m: (...x: number[]) => number; extra: number }};\n"
    );
    let found = rejected(
        &source,
        "TS2352",
        "{ m: C.n } as { m: (...x: number[]) => number; extra: number }",
        CAST_CALL_MISSING_ARGUMENT,
    );
    let links = chain(&found);
    assert!(
        links.iter().any(|link| link
            == "Target signature provides too few arguments. Expected 1 or more, but got 0."),
        "{links:?}"
    );
    // The value fails at one member of a union cast and holds at the
    // other: accepted.
    let source = format!(
        "{N}const v = {{ m: C.n }};\nexport const a = v as {{ m: (...x: number[]) => number }} | {{ k?: 1 }};\n"
    );
    assert_eq!(checked_sites(&source), [], "{source}");
    // The first hook's reason: `two` requires 2, the first overload
    // passes none.
    let source = "function two(x: number, y: number): number {\n  return x + y;\n}\nexport const a = { m: two } as { m: { (...x: number[]): number; (x: number, y?: number): number }; extra: number };\n";
    let (ours, _) = both(source);
    let found = ours
        .iter()
        .find(|diagnostic| diagnostic.rule == Some(CAST_CALL_MISSING_ARGUMENT))
        .expect("the row's error");
    let links = chain(found);
    assert!(
        links.iter().any(|link| link
            == "Target signature provides too few arguments. Expected 2 or more, but got 0."),
        "{links:?}"
    );
}

#[test]
fn a_call_and_a_type_argument_past_100_levels_are_reported_with_their_heads() {
    let source = format!(
        "{}const a = null as unknown as A149;\nfunction f(x: B149): number {{\n  return 1;\n}}\nfunction g<T extends B149>(x: T): number {{\n  return 1;\n}}\nexport const r = f(a);\nexport const s = g<A149>(a);\n",
        chains()
    );
    let (ours, pin) = both(&source);
    assert_eq!(seen(&source, &pin), []);
    assert_eq!(
        seen(&source, &ours),
        [
            error("TS2345", "a", RELATION_DEPTH),
            error("TS2344", "A149", RELATION_DEPTH)
        ],
        "{source}"
    );
    let heads: Vec<String> = ours.iter().map(|found| found.message.clone()).collect();
    assert_eq!(
        heads,
        [
            "Argument of type 'A149' is not assignable to parameter of type 'B149'.",
            "Type 'A149' does not satisfy the constraint 'B149'."
        ]
    );
    for found in &ours {
        assert_eq!(
            chain(found).last().map(String::as_str),
            Some("Excessive stack depth comparing types 'A49' and 'B49'.")
        );
    }
}

#[test]
fn a_comparison_and_an_assignment_of_functions_are_no_casts() {
    // O-172 is a cast's: a `case` comparison, an assignment and an
    // argument of a function that requires its argument are not O-172's
    // (at a rest position they are row `rest-and-overrides`' errors, a
    // function of fixed parameters there: O-35, D-918).
    let source = format!(
        "{N}type F = (x?: number) => number;\ntype G = (x: number) => number;\nconst f = null as unknown as F;\nconst g = null as unknown as G;\nexport function s(): number {{\n  switch (f) {{\n    case g:\n      return 1;\n  }}\n  return 0;\n}}\nexport const r: (...x: number[]) => number = C.n;\nfunction take(f: (...x: number[]) => number): number {{\n  return 1;\n}}\nexport const t = take(C.n);\n"
    );
    assert_eq!(
        checked_sites(&source),
        [
            error("TS2322", "r", "rest-and-overrides"),
            error("TS2345", "C.n", "rest-and-overrides"),
        ],
        "{source}"
    );
}

#[test]
fn a_calls_first_rejected_type_argument_is_its_error() {
    // Two written type arguments the row rejects: the first is reported.
    let source = format!(
        "{ENUM}function w<A extends E, B extends E>(a: A, b: B): number {{\n  return 1;\n}}\nexport const x = w<1, 2>(1, 2);\n"
    );
    let found = checked_sites(&source);
    assert_eq!(found, [error("TS2344", "1", NOMINAL_ENUMS)], "{source}");
    // A rejected type argument is the call's error: its arguments are not
    // checked (`2` at `E` would be another).
    let source = format!(
        "{ENUM}function v<T extends E>(e: T, f: E): number {{\n  return 1;\n}}\nexport const x = v<1>(1, 2);\n"
    );
    assert_eq!(
        checked_sites(&source),
        [error("TS2344", "1", NOMINAL_ENUMS)],
        "{source}"
    );
}

#[test]
fn a_this_argument_is_checked_at_the_calls_instance() {
    let source = format!(
        "{ENUM}function m<T extends E>(this: {{ e: T }}): number {{\n  return 1;\n}}\nconst zero: number = 0;\nconst o = {{ e: zero, m }};\nexport const r = o.m();\n"
    );
    assert_eq!(
        checked_sites(&source),
        [error("TS2684", "o", NOMINAL_ENUMS)],
        "{source}"
    );
}

#[test]
fn a_cached_failure_by_depth_is_related_again_met_shallower() {
    // `g` meets `(A60, B60)` deep through 94 wrappers and fails by depth;
    // `h` meets the wrappers' pair `(W5, V5)` shallower, and relates it
    // again: accepted (as `h` alone is).
    let mut wrappers = String::from("interface W0 { w: A60 }\ninterface V0 { w: B60 }\n");
    for i in 1..95 {
        let _ = writeln!(wrappers, "interface W{i} {{ w: W{} }}", i - 1);
        let _ = writeln!(wrappers, "interface V{i} {{ w: V{} }}", i - 1);
    }
    let source = format!(
        "{}{wrappers}export function f(x: A149): B149 {{\n  return x;\n}}\nexport function g(x: W94): V94 {{\n  return x;\n}}\nexport function h(x: W5): V5 {{\n  return x;\n}}\n",
        chains()
    );
    assert_eq!(
        sites(&source),
        [
            error("TS2322", "return", RELATION_DEPTH),
            error("TS2322", "return", RELATION_DEPTH)
        ],
        "{source}"
    );
}

#[test]
fn a_cached_undecided_failure_is_undecided_again() {
    // The second argument meets the first's undecided failure in the
    // cache: it is undecided too, and each is checked when the file ends.
    let source = "function mk(x: unknown, y: unknown) {\n  return class {};\n}\nfunction f(x: { p: object }): number {\n  return 1;\n}\ntype P = { p: Partial<C> };\nclass C extends mk(f(null as unknown as P), f(null as unknown as P)) {}\nexport const c = new C();\n";
    assert_eq!(
        checked_sites(source),
        [
            error("TS2345", "null as unknown as P", EMPTY_OBJECT_TYPE),
            error("TS2345", "null as unknown as P", EMPTY_OBJECT_TYPE)
        ],
        "{source}"
    );
}

#[test]
fn a_class_with_a_decided_and_an_undecided_member_reports_both_when_the_file_ends() {
    let source = format!(
        "{ENUM}class B {{\n  e: E = E.A;\n  o: object = {{ a: 1 }};\n}}\nfunction mk(x: unknown) {{\n  return class {{}};\n}}\nclass C extends mk(class extends B {{\n  e: number = 1;\n  o: Partial<C> = new C();\n}}) {{}}\nexport const c = new C();\n"
    );
    assert_eq!(
        checked_sites(&source),
        [
            error("TS2416", "e", NOMINAL_ENUMS),
            error("TS2416", "o", EMPTY_OBJECT_TYPE)
        ],
        "{source}"
    );
}

#[test]
fn a_classs_members_of_no_base_member_and_its_held_overrides_are_skipped() {
    // A constructor, an empty element, a member the base has not, computed
    // names, and an override the rows hold: only `e` is rejected.
    let source = format!(
        "{ENUM}const key = \"k\";\nclass B {{\n  ok: number = 1;\n  e: E = E.A;\n}}\nexport class D extends B {{\n  constructor() {{\n    super();\n  }}\n  ;\n  extra = 1;\n  [\"lit\"] = 2;\n  [key](): number {{\n    return 1;\n  }}\n  override ok: number = 2;\n  override e: number = 5;\n}}\n"
    );
    assert_eq!(
        checked_sites(&source),
        [error("TS2416", "e", NOMINAL_ENUMS)],
        "{source}"
    );
}

#[test]
fn a_cast_of_an_instantiated_generic_function_reads_its_instance() {
    // `n<number>`'s parameter holds no `undefined`; `n<number | undefined>`'s
    // does.
    let source = "function n<T>(x: T): T {\n  return x;\n}\nexport const a = n<number> as (...x: number[]) => number;\nexport const b = n<number | undefined> as (...x: (number | undefined)[]) => number | undefined;\n";
    assert_eq!(
        checked_sites(source),
        [error(
            "TS2352",
            "n<number> as (...x: number[]) => number",
            CAST_CALL_MISSING_ARGUMENT
        )],
        "{source}"
    );
}

/// `S{k}` at `B{k}`, whose `p` is a union of two alternatives (`C{k}` an
/// optional member more), each `levels` deep: met at many depths.
fn deep_unions(levels: usize) -> String {
    let mut source = String::from(
        "interface S0 { a: number }\ninterface B0 { a: number }\ninterface C0 { a: number; w?: string }\n",
    );
    for k in 1..=levels {
        let j = k - 1;
        let _ = writeln!(source, "interface S{k} {{ p: S{j} }}");
        let _ = writeln!(source, "interface B{k} {{ p: B{j} | C{j} }}");
        let _ = writeln!(source, "interface C{k} {{ p: B{j} | C{j}; w?: string }}");
    }
    let _ = writeln!(
        source,
        "export function f(x: S{levels}): B{levels} {{\n  return x;\n}}"
    );
    source
}

#[test]
fn a_depth_failure_met_as_deep_again_stands() {
    // Each pair below the backstop is met through both alternatives at
    // the same depth: its failure stands there (relating it again at each
    // meeting would be exponential in the levels).
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let source = deep_unions(150);
    let started = Instant::now();
    let pin = submilli_tsc::oracle::check_pin_structured(&source, &request).unwrap();
    let pin_time = started.elapsed();
    assert_eq!(seen(&source, &pin), []);
    let started = Instant::now();
    let ours = submilli_tsc::oracle::check_submilli(&source, &request)
        .unwrap()
        .unwrap();
    let elapsed = started.elapsed();
    assert_eq!(
        seen(&source, &ours),
        [error("TS2322", "return", RELATION_DEPTH)]
    );
    assert!(
        elapsed < pin_time * 4 + Duration::from_millis(150),
        "submilli {elapsed:?} against the pin's {pin_time:?}"
    );
}

#[test]
fn a_cached_undecided_failure_relates_no_other_alternative() {
    // `f1`'s argument leaves `(C, U)` failed undecided in the cache; `f2`'s
    // meets it in its first alternative, and is abandoned too, so its
    // second does not resolve `C`'s members (which would re-enter its
    // base: TS2310, TS2506, TS2339). Checked when the file ends, `C` is
    // not empty: accepted. (`f2`'s `p` is `readonly`: a writable one is
    // invariant, O-21, PRF-020, D-933.)
    let source = "type U = object | { j: number };\ntype P = { p: C };\nfunction f1(x: U): number {\n  return 1;\n}\nfunction f2(x: { readonly p: U } | { readonly p: { k: number } }): number {\n  return 1;\n}\nfunction mk(x: unknown, y: unknown) {\n  return class {\n    k = 1;\n  };\n}\nclass C extends mk(f1(null as unknown as C), f2(null as unknown as P)) {}\nexport const kk: number = new C().k;\n";
    assert_eq!(checked_sites(source), [], "{source}");
}

#[test]
fn a_cast_over_a_shared_structure_in_a_methods_parameter_costs_what_the_pins_costs() {
    // `m`'s parameters are compared with the cast's value at the target;
    // each level meets the pair below twice: a pair that holds is kept in
    // the cache of that orientation, or each meeting relates it again
    // (exponential in the levels).
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let levels = 24;
    let mut source = String::from("interface T0 { v: number }\ninterface U0 { v: number }\n");
    for k in 1..=levels {
        let j = k - 1;
        let _ = writeln!(source, "interface T{k} {{ a: T{j}; b: T{j} }}");
        let _ = writeln!(source, "interface U{k} {{ a: U{j}; b: U{j} }}");
    }
    let _ = writeln!(
        source,
        "interface HT {{\n  m(x: T{levels}): void;\n}}\ninterface HU {{\n  m(x: U{levels}): void;\n}}\nexport function f(hu: HU): HT {{\n  return hu as HT;\n}}"
    );
    let started = Instant::now();
    let pin = submilli_tsc::oracle::check_pin_structured(&source, &request).unwrap();
    let pin_time = started.elapsed();
    assert_eq!(seen(&source, &pin), []);
    let started = Instant::now();
    let ours = submilli_tsc::oracle::check_submilli(&source, &request)
        .unwrap()
        .unwrap();
    let elapsed = started.elapsed();
    assert_eq!(seen(&source, &ours), []);
    assert!(
        elapsed < pin_time * 4 + Duration::from_millis(150),
        "submilli {elapsed:?} against the pin's {pin_time:?}"
    );
}

#[test]
fn a_comparison_outside_a_cast_is_no_answer_for_a_cast() {
    // A `case` whose type has a member more than the switch's is compared
    // the other way (the pin's `checkTypeComparableTo`), so the strict
    // check relates its function pair outside a cast (O-172 does not
    // run) before each cast relates the same pair in its orientation. The
    // value at the target (site 3's first try):
    let source = "type F = (x?: number) => number;\ntype G = (x: number) => number;\nconst ex = null as unknown as { m: G };\nconst ce = null as unknown as { m: F; b: string };\nexport function s(): number {\n  switch (ex) {\n    case ce:\n      return 1;\n  }\n  return 0;\n}\nconst g = null as unknown as G;\nexport const a = g as F;\n";
    assert_eq!(
        checked_sites(source),
        [error("TS2352", "g as F", CAST_CALL_MISSING_ARGUMENT)],
        "{source}"
    );
    // The value at the source (site 1, the pin's second try):
    let source = format!(
        "{N}type R = (...x: number[]) => number;\nconst ex = null as unknown as {{ m: R }};\nconst ce = null as unknown as {{ m: typeof C.n; b: string }};\nexport function s(): number {{\n  switch (ex) {{\n    case ce:\n      return 1;\n  }}\n  return 0;\n}}\nexport const a = {{ m: C.n, extra: 1 }} as {{ m: R }};\n"
    );
    assert_eq!(
        checked_sites(&source),
        [error(
            "TS2352",
            "{ m: C.n, extra: 1 } as { m: R }",
            CAST_CALL_MISSING_ARGUMENT
        )],
        "{source}"
    );
    // Over type parameters (generic keys), the value at the target:
    let source = "type F<T> = (x?: T) => T;\ntype G<T> = (x: T) => T;\ninterface Bx<T> {\n  m: G<T>;\n}\ninterface Cx<T> {\n  m: F<T>;\n  b: string;\n}\nexport function s<T>(ex: Bx<T>, ce: Cx<T>, g: Bx<T>): number {\n  switch (ex) {\n    case ce:\n      return 1;\n  }\n  const a = g as Cx<T>;\n  return 0;\n}\n";
    assert_eq!(
        checked_sites(source),
        [error("TS2352", "g as Cx<T>", CAST_CALL_MISSING_ARGUMENT)],
        "{source}"
    );
}

/// `links` functions, each calling a function whose parameter's second
/// member reads the next one's return type: the pin relates each call's
/// `number` to the enum and stops; the strict check turns that false, so
/// its run resolves the next function's return type, whose call is a site
/// of its own (I-786).
fn chained_returns(links: usize) -> String {
    let mut source = String::from("enum E {\n  A = 1,\n}\n");
    for k in 1..links {
        let _ = writeln!(
            source,
            "function t_{k}(e: E | {{ toString: (radix?: number) => ReturnType<typeof f_{}> | string }}): boolean {{\n  return true;\n}}\nexport function f_{k}(n: number) {{\n  return t_{k}(n) ? \"a\" : \"b\";\n}}",
            k + 1
        );
    }
    let _ = writeln!(
        source,
        "export function f_{links}(n: number) {{\n  return \"a\";\n}}"
    );
    source
}

#[test]
fn a_site_a_strict_run_meets_is_checked_after_the_run_not_inside_it() {
    // Nested, 150 runs would reach the instantiation depth ("Instantiations
    // of type 'ReturnType' appear infinitely circular.", TS5114).
    accepted(&chained_returns(150));
    // A site met inside a run still reports its error, once.
    let source = "enum E {\n  A = 1,\n}\nfunction t(e: E | { toString: (radix?: number) => ReturnType<typeof g> | string }): boolean {\n  return true;\n}\nexport function f(n: number) {\n  return t(n) ? 1 : 2;\n}\nfunction u(e: E): number {\n  return e;\n}\nexport function g(m: number) {\n  return u(m) ? \"a\" : \"b\";\n}\n";
    rejected(source, "TS2345", "m", NOMINAL_ENUMS);
}
