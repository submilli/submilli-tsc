//! The writes of members the layer rejects (PRF-021, D-935,
//! `member_rules`): row `union-member-write` (the operator's O-25,
//! STC0075), a write through a receiver of a union type, and row
//! `branded-primitive-object-view`'s writes (O-28, STC0076), a write
//! through a brand; and row `method-slot-write` (O-192, STC0078; PRF-024),
//! a write to a method, and `method-write-by-call` (O-595; PRF-158), one a
//! call of `Object.assign` makes. TypeScript accepts each rejected program (`tsc
//! --strict`); `pin` mode is unchanged.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::{Diagnostic, Help};

const UNION: &str = "union-member-write";
const BRANDED: &str = "branded-primitive-object-view";

const UNION_REPAIR: &str = "narrow the value to one member of the union first (a test of its `kind`, `instanceof` or `in`: `if (v.kind === \"a\") v.p = …`), then write the member; or declare the value with one object type";

const BRAND_REPAIR: &str = "a brand's object members are phantom and hold no value: keep the data in an object of its own (`{ id: UserId; label: string }`) and write that";

/// The product's structured diagnostics of `source` and the pin's, with
/// the product's time.
fn timed(source: &str) -> (Vec<Diagnostic>, Duration, Vec<Diagnostic>) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    let started = Instant::now();
    let ours = submilli_tsc::oracle::check_submilli_with(common::WITH_DELETE, source, &request)
        .unwrap()
        .expect("no syntax error");
    (ours, started.elapsed(), pin)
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

/// The `submilli` diagnostics of `source` but the lowering's, and row
/// `cast-write-target`'s beside these rows' (a write through a cast is
/// both; `cast_rules.rs` tests it), where the pin reports nothing.
fn sites(source: &str) -> Vec<Seen> {
    let (ours, _, pin) = timed(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    seen(source, &ours)
        .into_iter()
        .filter(|(_, _, rule)| !common::is_lowerings(*rule) && *rule != Some("cast-write-target"))
        .collect()
}

/// The notes of `diagnostic`'s help.
fn notes(diagnostic: &Diagnostic) -> Vec<String> {
    diagnostic
        .help
        .iter()
        .filter_map(|help| match help {
            Help::Note { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn union(at: &str) -> Seen {
    ("STC0075".to_string(), at.to_string(), Some(UNION))
}

const TYPES: &str =
    "type A = { kind: \"a\"; p: number };\ntype B = { kind: \"b\"; p: string };\ntype U = A | B;\n";

fn typed(body: &str) -> String {
    format!("{TYPES}{body}")
}

#[test]
fn every_write_through_a_union_is_rejected() {
    for (body, at) in [
        // An assignment, of a property and of an element.
        (
            "export function f(u: U): void {\n  u.kind = \"a\";\n}\n",
            "u.kind",
        ),
        (
            "export function f(u: U): void {\n  u[\"kind\"] = \"a\";\n}\n",
            "u[\"kind\"]",
        ),
        // A compound and a logical assignment, `++` and `--`.
        (
            "export function f(v: { n: number } | { n: number; m: string }): void {\n  v.n += 1;\n}\n",
            "v.n",
        ),
        (
            "export function f(v: { n?: number } | { n?: number; m: string }): void {\n  v.n ??= 1;\n}\n",
            "v.n",
        ),
        (
            "export function f(v: { n: number } | { n: number; m: string }): void {\n  v.n++;\n}\n",
            "v.n",
        ),
        (
            "export function f(v: { n: number } | { n: number; m: string }): void {\n  --v.n;\n}\n",
            "v.n",
        ),
        // A destructuring assignment's target, a default's, a rest's.
        (
            "export function f(u: U): void {\n  [u.kind] = [\"a\"];\n}\n",
            "u.kind",
        ),
        (
            "export function f(u: U): void {\n  [u.kind = \"a\"] = [\"a\" as const];\n}\n",
            "u.kind",
        ),
        (
            "export function f(u: U): void {\n  ({ k: u.kind } = { k: \"a\" as const });\n}\n",
            "u.kind",
        ),
        (
            "export function f(v: { xs: number[] } | { xs: number[]; m: string }): void {\n  [...v.xs] = [1];\n}\n",
            "v.xs",
        ),
        // A loop's target, of `for…of` and `for…in`.
        (
            "export function f(u: U): void {\n  for (u.kind of [\"a\" as const]) {}\n}\n",
            "u.kind",
        ),
        (
            "export function f(v: { k: string } | { k: string; m: number }, o: object): void {\n  for (v.k in o) {}\n}\n",
            "v.k",
        ),
        // A pattern's element after a hole, an object rest's target.
        (
            "export function f(u: U): void {\n  [, u.kind] = [\"a\", \"a\"];\n}\n",
            "u.kind",
        ),
        (
            "export function f(v: { o: {} } | { o: {}; m: number }): void {\n  ({ ...v.o } = { a: 1 });\n}\n",
            "v.o",
        ),
        // Through a cast of the target.
        (
            "export function f(u: U): void {\n  (u.kind as \"a\") = \"a\";\n}\n",
            "u.kind",
        ),
        // Through parentheses, `!` and `satisfies`.
        (
            "export function f(u: U | undefined): void {\n  u!.kind = \"a\";\n}\n",
            "u!.kind",
        ),
        (
            "export function f(u: U): void {\n  (u.kind) = \"a\";\n}\n",
            "u.kind",
        ),
        // A receiver read off another value, a type parameter's.
        (
            "export function f(o: { u: U }): void {\n  o.u.kind = \"a\";\n}\n",
            "o.u.kind",
        ),
        (
            "export function f(xs: U[]): void {\n  xs[0].kind = \"b\";\n}\n",
            "xs[0].kind",
        ),
        (
            "export function f<T extends U>(t: T): void {\n  t.kind = \"a\";\n}\n",
            "t.kind",
        ),
        // A union's element.
        (
            "export function f(xs: number[] | Uint8Array): void {\n  xs[0] = 1;\n}\n",
            "xs[0]",
        ),
        // A `delete` of an optional member every member declares.
        (
            "export function f(x: { kind: \"a\"; p?: number } | { kind: \"b\"; p?: number }): void {\n  delete x.p;\n}\n",
            "x.p",
        ),
    ] {
        let source = typed(body);
        assert_eq!(sites(&source), [union(at)], "{source}");
    }
}

#[test]
fn a_write_through_a_mapped_type_over_a_union_is_rejected() {
    // A mapped type over a type parameter of a union constraint, at its
    // type variable's constraint and at its apparent type (an array's).
    for (body, at) in [
        (
            "export function f<T extends U>(u: Partial<T>): void {\n  u.p = undefined;\n}\n",
            "u.p",
        ),
        (
            "export function f<T extends number[] | string[]>(p: Partial<T>): void {\n  p[0] = undefined;\n}\n",
            "p[0]",
        ),
    ] {
        let source = typed(body);
        assert_eq!(sites(&source), [union(at)], "{source}");
    }
}

#[test]
fn a_union_writes_error_names_the_union_and_the_repair() {
    let source = typed("export function f(u: U): void {\n  u.p = 1 as never;\n}\n");
    let (ours, _, _) = timed(&source);
    assert_eq!(ours.len(), 1, "{ours:#?}");
    assert_eq!(
        ours[0].message,
        "'u.p' writes a member of a value of the union type 'U'; a write through a union is excluded from this language profile."
    );
    assert_eq!(notes(&ours[0]), [UNION_REPAIR]);
    // A union of identical members (two members' one member type): no
    // test tells them apart, so the repair is the one type.
    let source = "type A = { kind: \"a\"; i: { p: number } };\ntype B = { kind: \"b\"; i: { p: number } };\nexport function f(u: A | B): void {\n  u.i.p = 1;\n}\n";
    let (ours, _, _) = timed(source);
    assert_eq!(ours.len(), 1, "{ours:#?}");
    assert_eq!(
        notes(&ours[0]),
        [
            "every member of the union is the type '{ p: number; }': declare the value with that one type, then write its member"
        ]
    );
    // A type parameter's (by a generic key, whose receiver the checker
    // keeps at `T`) names its union constraint.
    let source = typed(
        "export function f<T extends U, K extends \"kind\">(t: T, k: K): void {\n  t[k] = \"a\";\n}\n",
    );
    let (ours, _, _) = timed(&source);
    assert_eq!(ours.len(), 1, "{ours:#?}");
    assert_eq!(
        ours[0].message,
        "'t[k]' writes a member of a value of the type 'T', read as the union type 'U'; a write through a union is excluded from this language profile."
    );
    // Writes through one receiver type, its texts printed once: each its
    // own target, the type's text and repair alike.
    let source = typed(
        "export function f(u: U, v: U): void {\n  u.p = 1 as never;\n  v.p = 2 as never;\n}\n",
    );
    let (ours, _, _) = timed(&source);
    let messages: Vec<&str> = ours.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "'u.p' writes a member of a value of the union type 'U'; a write through a union is excluded from this language profile.",
            "'v.p' writes a member of a value of the union type 'U'; a write through a union is excluded from this language profile.",
        ]
    );
    for diagnostic in &ours {
        assert_eq!(notes(diagnostic), [UNION_REPAIR]);
    }
}

#[test]
fn a_write_through_one_object_type_is_accepted() {
    for body in [
        // Narrowed to one member.
        "export function f(u: U): void {\n  if (u.kind === \"a\") {\n    u.p = 2;\n  }\n}\n",
        // Cast to one member.
        "export function f(u: U): void {\n  (u as A).p = 4;\n}\n",
        // An object type, an array, a record, a class.
        "export function f(a: A, xs: number[], r: Record<string, number>): void {\n  a.p = 3;\n  xs[0] = 1;\n  r.k = 2;\n}\n",
        "class C {\n  n = 0;\n}\nexport function f(c: C | undefined): void {\n  if (c) {\n    c.n = 1;\n  }\n}\n",
        // A read of a union's member, a union written as a whole.
        "export function f(u: U): number | string {\n  let v: U = u;\n  v = { kind: \"a\", p: 1 };\n  return u.p;\n}\n",
        // A shorthand in a destructuring writes a variable.
        "export function f(u: U): void {\n  let kind: string;\n  ({ kind } = u);\n}\n",
        // A union in a default's value is read, not written.
        "export function f(u: U, o: { k: string }): void {\n  [o.k = u.kind] = [];\n}\n",
        // A mapped type over a type parameter of one object type.
        "export function f<T extends A>(u: Partial<T>): void {\n  u.p = undefined;\n}\n",
        // A loop's declared variable.
        "export function f(us: U[]): void {\n  for (const u of us) {\n    if (u.kind === \"a\") {\n      u.p = 1;\n    }\n  }\n}\n",
    ] {
        let source = typed(body);
        assert_eq!(sites(&source), [], "{source}");
    }
    // A union of one primitive's values (`boolean`, literals): no layout
    // to tell apart, so no write through a union; its member is a method,
    // whose write is row `method-slot-write`'s (O-192).
    let source = typed(
        "export function f(b: boolean, s: \"a\" | \"b\"): void {\n  b.toString = () => \"x\";\n  s.toString = () => \"x\";\n}\n",
    );
    assert_eq!(
        sites(&source),
        [method("b.toString"), method("s.toString")],
        "{source}"
    );
}

#[test]
fn a_write_the_pin_rejects_or_of_an_any_is_left_to_its_error() {
    // A member one member lacks (TS2339): the pin's error alone.
    let source = typed("export function f(u: U): void {\n  u.q = 1;\n}\n");
    let (ours, _, pin) = timed(&source);
    assert_eq!(
        seen(&source, &pin),
        [("TS2339".to_string(), "q".to_string(), None)]
    );
    assert!(ours.iter().all(|d| d.rule != Some(UNION)), "{ours:#?}");
    // A receiver of `any` (row `any-ban`'s), of a union with it.
    let source =
        typed("export function f(u: any, v: U | any): void {\n  u.p = 1;\n  v.p = 1;\n}\n");
    let (ours, _, _) = timed(&source);
    assert!(ours.iter().all(|d| d.rule == Some("any-ban")), "{ours:#?}");
}

const BRAND: &str = "type UserId = string & { __brand?: string };\n";

#[test]
fn a_write_through_a_brand_is_rejected() {
    for (body, at) in [
        (
            "export function f(u: UserId): void {\n  u.__brand = \"x\";\n}\n",
            "u.__brand",
        ),
        (
            "export function f(u: UserId): void {\n  delete u.__brand;\n}\n",
            "u.__brand",
        ),
        (
            "export function f<T extends UserId>(t: T): void {\n  t.__brand = \"x\";\n}\n",
            "t.__brand",
        ),
    ] {
        let source = format!("{BRAND}{body}");
        assert_eq!(
            sites(&source),
            [("STC0076".to_string(), at.to_string(), Some(BRANDED))],
            "{source}"
        );
    }
    let source =
        format!("{BRAND}export function f(u: UserId): void {{\n  u.__brand = \"x\";\n}}\n");
    let (ours, _, _) = timed(&source);
    let diagnostic = ours.iter().find(|d| d.rule == Some(BRANDED)).unwrap();
    assert_eq!(
        diagnostic.message,
        "'u.__brand' writes a member of a value of the branded type 'UserId', whose values are primitives with no such member; a write through a brand is excluded from this language profile."
    );
    assert_eq!(notes(diagnostic), [BRAND_REPAIR]);
    let source = format!(
        "{BRAND}export function f<T extends UserId>(t: T): void {{\n  t.__brand = \"x\";\n}}\n"
    );
    let (ours, _, _) = timed(&source);
    let diagnostic = ours.iter().find(|d| d.rule == Some(BRANDED)).unwrap();
    assert_eq!(
        diagnostic.message,
        "'t.__brand' writes a member of a value of the type 'T', read as the branded type 'UserId', whose values are primitives with no such member; a write through a brand is excluded from this language profile."
    );
    // An intersection of object types is no brand.
    let source = "type Both = { a: number } & { b: string };\nexport function f(x: Both): void {\n  x.a = 1;\n}\n";
    assert_eq!(sites(source), [], "{source}");
}

#[test]
fn many_writes_are_checked_in_linear_time() {
    let time = |n: usize| {
        let mut body = String::from(TYPES);
        body.push_str("export function f(u: U, a: A): void {\n");
        for _ in 0..n {
            body.push_str("  u.kind = \"a\";\n  a.p = 1;\n  [[[u.kind]]] = [[[\"a\"]]];\n");
        }
        body.push_str("}\n");
        let (ours, elapsed, _) = timed(&body);
        assert_eq!(
            ours.iter().filter(|d| d.rule == Some(UNION)).count(),
            2 * n,
            "{:#?}",
            ours.first()
        );
        elapsed
    };
    let small = time(500);
    let large = time(2_000);
    assert!(
        large < small * 8 + Duration::from_millis(500),
        "{small:?} {large:?}"
    );
    // A pattern as deep as the parser allows is walked once.
    let mut source = String::from(TYPES);
    let _ = write!(
        source,
        "export function f(u: U): void {{\n  {}u.kind{} = {}\"a\"{};\n}}\n",
        "[".repeat(400),
        "]".repeat(400),
        "[".repeat(400),
        "]".repeat(400)
    );
    let (ours, _, _) = timed(&source);
    assert_eq!(
        ours.iter().filter(|d| d.rule == Some(UNION)).count(),
        1,
        "{:#?}",
        ours.first()
    );
}

#[test]
fn writes_through_a_wide_union_print_it_once() {
    // A union of 1,000 identical members (aliases of one object type,
    // whose repair asks each member's identity), written 2,000 times: its
    // text and repair are made once, not at each write (at each, about
    // twice the time of a union of two). (Distinct members cost the
    // lowering more than the rule, at the base too: I-815.)
    let time = |width: usize| {
        let mut source = String::new();
        for i in 0..width {
            let _ = writeln!(source, "type I{i} = {{ p: number }};");
        }
        let members: Vec<String> = (0..width).map(|i| format!("I{i}")).collect();
        let _ = writeln!(
            source,
            "export function f(u: {}): void {{",
            members.join(" | ")
        );
        for _ in 0..2_000 {
            source.push_str("  u.p = 1;\n");
        }
        source.push_str("}\n");
        let (ours, elapsed, _) = timed(&source);
        assert_eq!(
            ours.iter().filter(|d| d.rule == Some(UNION)).count(),
            2_000,
            "{:#?}",
            ours.first()
        );
        elapsed
    };
    let narrow = time(2);
    let wide = time(1_000);
    assert!(
        wide < narrow * 2 + Duration::from_millis(50),
        "{narrow:?} {wide:?}"
    );
}

// ---------------------------------------------------------------------
// O-192: a write to a method (row `method-slot-write`, STC0078)
// ---------------------------------------------------------------------

const METHOD: &str = "method-slot-write";

fn method(at: &str) -> Seen {
    ("STC0078".to_string(), at.to_string(), Some(METHOD))
}

const CLASS: &str =
    "class A {\n  m(): number {\n    return 1;\n  }\n  f: () => number = () => 1;\n}\n";

#[test]
fn the_recorded_method_writes_are_rejected() {
    // I-824: a view of wider methods writes the method its source's
    // calls read (`n` would hold `"s"`).
    let source = "class A {\n  m(): number {\n    return 1;\n  }\n}\nconst a = new A();\nconst b: { m(): number | string } = a;\nb.m = () => \"s\";\nexport const n: number = a.m();\n";
    assert_eq!(sites(source), [method("b.m")], "{source}");
    // I-824 through I-805's views: a map's `entries`, then the map at a
    // readonly view of wider values, which writes a string into the held
    // tuple.
    let source = "const st: [string, number] = [\"a\", 1];\nconst m = new Map<string, number>();\nm.entries = (): Iterator<[string, number]> => ({ next: (): IteratorResult<[string, number]> => ({ done: false, value: st }) });\nconst r: ReadonlyMap<string, number | string> = m;\nconst e = r.entries().next();\nif (!e.done) {\n  e.value[1] = \"s\";\n}\nexport {};\n";
    assert_eq!(sites(source), [method("m.entries")], "{source}");
}

#[test]
fn every_write_to_a_method_is_rejected() {
    for (body, at) in [
        // An assignment, of a property and of an element by a literal.
        (
            "export function w(a: A): void {\n  a.m = () => 2;\n}\n",
            "a.m",
        ),
        (
            "export function w(a: A): void {\n  a[\"m\"] = () => 2;\n}\n",
            "a[\"m\"]",
        ),
        // A logical assignment, a destructuring's target, a loop's.
        (
            "export function w(a: A): void {\n  a.m ||= () => 2;\n}\n",
            "a.m",
        ),
        (
            "export function w(a: A): void {\n  [a.m] = [() => 2];\n}\n",
            "a.m",
        ),
        (
            "export function w(a: A): void {\n  ({ k: a.m } = { k: () => 2 });\n}\n",
            "a.m",
        ),
        (
            "export function w(a: A): void {\n  for (a.m of [() => 2]) {\n  }\n}\n",
            "a.m",
        ),
        // Through parentheses, `!` and a cast.
        (
            "export function w(a: A | undefined): void {\n  a!.m = () => 2;\n}\n",
            "a!.m",
        ),
        (
            "export function w(a: A): void {\n  (a.m as () => number) = () => 2;\n}\n",
            "a.m",
        ),
        // `this`, a static method.
        (
            "export class B {\n  m(): number {\n    return 1;\n  }\n  reset(): void {\n    this.m = () => 2;\n  }\n}\n",
            "this.m",
        ),
        (
            "export class S {\n  static make(): number {\n    return 1;\n  }\n}\nS.make = () => 2;\n",
            "S.make",
        ),
        // An interface's method, an object literal's, an optional one, a
        // generic class's instance.
        (
            "interface I {\n  m(): number;\n}\nexport function w(i: I): void {\n  i.m = () => 2;\n}\n",
            "i.m",
        ),
        (
            "export const o = {\n  m(): number {\n    return 1;\n  },\n};\no.m = () => 2;\n",
            "o.m",
        ),
        (
            "interface J {\n  m?(): number;\n}\nexport function w(j: J): void {\n  j.m = () => 2;\n}\n",
            "j.m",
        ),
        (
            "class Box<T> {\n  constructor(readonly v: T) {}\n  get(): T {\n    return this.v;\n  }\n}\nexport function w(b: Box<number>): void {\n  b.get = () => 2;\n}\n",
            "b.get",
        ),
        // Through a mapped type and an intersection.
        (
            "export function w(p: Partial<A>): void {\n  p.m = () => 2;\n}\n",
            "p.m",
        ),
        (
            "export function w(x: A & { y: number }): void {\n  x.m = () => 2;\n}\n",
            "x.m",
        ),
        (
            "export function w(x: A & { m(): number }): void {\n  x.m = () => 2;\n}\n",
            "x.m",
        ),
        // A built-in's method (the prelude's), and `toString`.
        (
            "export function w(m: Map<string, number>): void {\n  m.clear = () => {};\n}\n",
            "m.clear",
        ),
        (
            "export function w(xs: number[]): void {\n  xs.push = (...items: number[]) => items.length;\n}\n",
            "xs.push",
        ),
    ] {
        let source = format!("{CLASS}{body}");
        assert_eq!(sites(&source), [method(at)], "{source}");
    }
}

#[test]
fn every_write_by_a_key_naming_a_method_is_rejected() {
    for (body, at) in [
        // By a key of a union of literals (one names a method, another only
        // an index signature takes: rust review round 1), at a type
        // parameter's base constraint too.
        (
            "type O = { [k: string]: () => number; m(): number };\nexport function w(o: O, k: \"m\" | \"x\"): void {\n  o[k] = () => 2;\n}\n",
            "o[k]",
        ),
        (
            "class C {\n  [k: string]: () => number;\n  m(): number {\n    return 1;\n  }\n}\nexport function w(c: C, k: \"zz\" | \"m\"): void {\n  c[k] = () => 2;\n}\n",
            "c[k]",
        ),
        // A part of the key that is no literal (a `number`, a template's
        // `x${string}`, a `string & {}`), which an index signature takes,
        // left out too (behavior and rust review round 2).
        (
            "type O = { [i: number]: () => number; m(): number };\nexport function w(o: O, k: \"m\" | number): void {\n  o[k] = () => 2;\n}\n",
            "o[k]",
        ),
        (
            "type O = { [k: `x${string}`]: () => number; m(): number };\nexport function w(o: O, k: \"m\" | `x${string}`): void {\n  o[k] = () => 2;\n}\n",
            "o[k]",
        ),
        (
            "type O = { [k: string]: () => number; m(): number };\nexport function w(o: O, k: \"m\" | (string & {})): void {\n  o[k] = () => 2;\n}\n",
            "o[k]",
        ),
        (
            "export function w(a: A, k: \"m\" | \"f\"): void {\n  a[k] = () => 2;\n}\n",
            "a[k]",
        ),
        // A type parameter among a union key's parts, at its base
        // constraint (rust review round 3).
        (
            "export function w<K extends \"m\">(a: A, k: K | \"f\"): void {\n  a[k] = (() => 2) as A[K | \"f\"];\n}\n",
            "a[k]",
        ),
        (
            "export function w<K extends \"f\" | \"m\">(a: A, k: K): void {\n  a[k] = (() => 2) as A[K];\n}\n",
            "a[k]",
        ),
    ] {
        let source = format!("{CLASS}{body}");
        assert_eq!(sites(&source), [method(at)], "{source}");
    }
}

#[test]
fn a_methods_write_error_names_the_method_and_the_repair() {
    let source = format!("{CLASS}export function w(a: A): void {{\n  a.m = () => 2;\n}}\n");
    let (ours, _, _) = timed(&source);
    assert_eq!(ours.len(), 1, "{ours:#?}");
    assert_eq!(
        ours[0].message,
        "'a.m' writes the method 'm'; a write to a method is excluded from this language profile."
    );
    assert_eq!(
        notes(&ours[0]),
        [
            "declare it as a field of a function type where it must be replaceable (`m: () => number`, with an initializer in a class), and write the field; a method is not replaced"
        ]
    );
    // The field of the method's own type (a generic class's, an optional
    // method's, out of the `undefined` its optionality adds): behavior
    // review round 1.
    for (source, field) in [
        (
            "class Box<T> {\n  constructor(private v: T) {}\n  get(): T {\n    return this.v;\n  }\n  swap(g: () => T): void {\n    this.get = g;\n  }\n}\n",
            "`get: () => T`",
        ),
        (
            "class O {\n  m?(x: string): number {\n    return x.length;\n  }\n}\nexport function w(o: O): void {\n  o.m = undefined;\n}\n",
            "`m?: (x: string) => number`",
        ),
    ] {
        let (ours, _, _) = timed(source);
        let diagnostic = ours.iter().find(|d| d.rule == Some(METHOD)).unwrap();
        assert!(
            notes(diagnostic)[0].contains(field),
            "{source}\n{diagnostic:#?}"
        );
    }
    // A method no caller's source declares (the prelude's) has no field
    // to declare.
    let source = "export function w(m: Map<string, number>): void {\n  m.clear = () => {};\n}\n";
    let (ours, _, _) = timed(source);
    assert_eq!(ours.len(), 1, "{ours:#?}");
    assert_eq!(
        notes(&ours[0]),
        [
            "the method is declared outside this program and is not replaced: keep the function in a variable or in a field of a function type of your own, and call that"
        ]
    );
    // A method of a computed name: the repair's example name.
    let source = "const key = \"k-1\";\nclass C {\n  [key](): number {\n    return 1;\n  }\n}\nexport function w(c: C): void {\n  c[key] = () => 2;\n}\n";
    let (ours, _, _) = timed(source);
    let diagnostic = ours.iter().find(|d| d.rule == Some(METHOD)).unwrap();
    assert!(
        notes(diagnostic)[0].contains("(`m: () => number`,"),
        "{diagnostic:#?}"
    );
    // A name of leading underscores is an identifier, its own.
    let source = "class D {\n  __x(): number {\n    return 1;\n  }\n}\nexport function w(d: D): void {\n  d.__x = () => 2;\n}\n";
    let (ours, _, _) = timed(source);
    assert_eq!(ours.len(), 1, "{ours:#?}");
    assert_eq!(
        ours[0].message,
        "'d.__x' writes the method '__x'; a write to a method is excluded from this language profile."
    );
    assert!(
        notes(&ours[0])[0].contains("(`__x: () => number`,"),
        "{:#?}",
        ours[0]
    );
    // A write through a union of methods: both rows' errors, the union's
    // first (narrowing the receiver leaves the method's).
    let source = format!(
        "{CLASS}class B {{\n  m(): number {{\n    return 2;\n  }}\n}}\nexport function w(u: A | B): void {{\n  u.m = () => 3;\n}}\n"
    );
    assert_eq!(sites(&source), [union("u.m"), method("u.m")], "{source}");
    // A built-in namespace's method: both rows' errors (D-949), the
    // namespace's first; a namespace's function, no method, its alone.
    let source = "export function w(): void {\n  console.log = (...data: unknown[]) => {};\n}\n";
    let found: Vec<(String, String)> = seen(source, &timed(source).0)
        .into_iter()
        .map(|(code, at, _)| (code, at))
        .collect();
    assert_eq!(
        found,
        [
            ("STC0038".to_string(), "console.log".to_string()),
            ("STC0078".to_string(), "console.log".to_string())
        ],
        "{source}"
    );
    let source = "export function w(): void {\n  Math.floor = (x: number) => x;\n}\n";
    let codes: Vec<String> = seen(source, &timed(source).0)
        .into_iter()
        .map(|(code, _, _)| code)
        .collect();
    assert_eq!(codes, ["STC0038"], "{source}");
}

#[test]
fn a_write_to_a_field_of_a_function_type_is_accepted() {
    for body in [
        // A class's field, a type's, an interface's, an index signature's.
        "export function w(a: A): void {\n  a.f = () => 2;\n}\n",
        "export function w(t: { f: () => number }): void {\n  t.f = () => 2;\n}\n",
        "interface I {\n  f: () => number;\n}\nexport function w(i: I): void {\n  i.f = () => 2;\n}\n",
        "export function w(r: Record<string, () => number>): void {\n  r.k = () => 2;\n  r[\"j\"] = () => 3;\n}\n",
        // A method read, called, or its result's member written.
        "class C {\n  p = { n: 0 };\n  m(): { n: number } {\n    return this.p;\n  }\n}\nexport function w(a: A, c: C): number {\n  const g = a.m;\n  c.m().n = 1;\n  return g() + a.m();\n}\n",
        // A variable that holds a method, written.
        "export function w(a: A): number {\n  let g = a.m;\n  g = () => 2;\n  return g();\n}\n",
        // A shorthand in a destructuring writes a variable.
        "export function w(a: A): void {\n  let m: () => number;\n  ({ m } = a);\n  void m;\n}\n",
        // A method in a default's value is read.
        "export function w(a: A, o: { g: () => number }): void {\n  [o.g = a.m] = [];\n}\n",
        // A key of no literal type, through an index signature.
        "export function w(r: Record<string, () => number>, s: string): void {\n  r[s] = () => 2;\n}\n",
        // A key of a union naming fields and an index signature's names only.
        "type R = { [k: string]: () => number; f: () => number };\nexport function w(r: R, k: \"f\" | \"x\"): void {\n  r[k] = () => 2;\n}\n",
        "type R = { [i: number]: () => number; f: () => number };\nexport function w(r: R, k: \"f\" | number): void {\n  r[k] = () => 2;\n}\n",
        "class F2 {\n  f: () => number = () => 1;\n  g: () => number = () => 2;\n}\nexport function w<K extends \"g\" | \"f\">(x: F2, k: K | \"f\"): void {\n  x[k] = () => 3;\n}\n",
        // A key of a union naming fields only.
        "class F {\n  f: () => number = () => 1;\n  g: () => number = () => 2;\n}\nexport function w(x: F, k: \"f\" | \"g\"): void {\n  x[k] = () => 3;\n}\n",
    ] {
        let source = format!("{CLASS}{body}");
        assert_eq!(sites(&source), [], "{source}");
    }
}

#[test]
fn a_delete_or_a_write_the_pin_rejects_is_no_methods_write() {
    // A `delete` of an optional method removes it: no value of another
    // type is left in its slot (row `delete`'s to judge).
    let source =
        "interface J {\n  m?(): number;\n}\nexport function w(j: J): void {\n  delete j.m;\n}\n";
    let (ours, _, pin) = timed(source);
    assert_eq!(seen(source, &pin), [], "{source}");
    assert!(ours.iter().all(|d| d.rule != Some(METHOD)), "{ours:#?}");
    // A readonly method (TS2540, at the member): the pin's error alone.
    let source =
        format!("{CLASS}export function w(a: Readonly<A>): void {{\n  a.m = () => 2;\n}}\n");
    let (ours, _, pin) = timed(&source);
    assert_eq!(
        seen(&source, &pin),
        [("TS2540".to_string(), "m".to_string(), None)],
        "{source}"
    );
    assert!(ours.iter().all(|d| d.rule != Some(METHOD)), "{ours:#?}");
    // A value of another type, which the pin elaborates at the arrow's
    // result, outside the target: both errors, as of a union's write.
    let source = format!("{CLASS}export function w(a: A): void {{\n  a.m = () => \"s\";\n}}\n");
    let (ours, _, _) = timed(&source);
    let ours: Vec<Seen> = seen(&source, &ours)
        .into_iter()
        .filter(|(code, ..)| code != "TS2318")
        .collect();
    assert_eq!(
        ours,
        [
            ("TS2322".to_string(), "\"s\"".to_string(), None),
            method("a.m")
        ],
        "{source}"
    );
}

#[test]
fn many_method_writes_are_checked_in_linear_time() {
    // Writes by a key of a wide union of literals naming one method each:
    // the method is found once per receiver and key type, not per write.
    let time = |n: usize| {
        let mut source = String::from("export class W {\n");
        for i in 0..500 {
            let _ = writeln!(source, "  m{i}(): number {{\n    return {i};\n  }}");
        }
        source.push_str("}\ntype K = ");
        let keys: Vec<String> = (0..500).map(|i| format!("\"m{i}\"")).collect();
        source.push_str(&keys.join(" | "));
        source.push_str(";\nexport function w(x: W, k: K): void {\n");
        for _ in 0..n {
            source.push_str("  x[k] = () => 1;\n  x.m0 = () => 2;\n");
        }
        source.push_str("}\n");
        let (ours, elapsed, _) = timed(&source);
        assert_eq!(
            ours.iter().filter(|d| d.rule == Some(METHOD)).count(),
            2 * n,
            "{:#?}",
            ours.first()
        );
        elapsed
    };
    let small = time(250);
    let large = time(1_000);
    assert!(
        large < small * 8 + Duration::from_millis(500),
        "{small:?} {large:?}"
    );
}

// ---------------------------------------------------------------------
// O-595: a method an `Object.assign` writes (row `method-write-by-call`)
// ---------------------------------------------------------------------

const BY_CALL: &str = "method-write-by-call";

fn by_call(at: &str) -> Seen {
    ("STC0078".to_string(), at.to_string(), Some(BY_CALL))
}

#[test]
fn an_object_assign_that_writes_a_method_is_rejected_at_the_source() {
    // The row's program: `n` would hold `"s"`.
    let source = "class A {\n  m(): number {\n    return 1;\n  }\n}\nconst a = new A();\nconst b: { m(): number | string } = a;\nObject.assign(b, { m: () => \"s\" });\nexport const n: number = a.m();\n";
    assert_eq!(sites(source), [by_call("{ m: () => \"s\" }")], "{source}");
    for (body, at) in [
        // A source of a variable, the second of two, one that may have it, a
        // union's and a type parameter's.
        (
            "function g(a: A, s: { m: () => number }): void { Object.assign(a, s); }",
            "s",
        ),
        (
            "function g(a: A): void { Object.assign(a, {}, { m: () => 5 }); }",
            "{ m: () => 5 }",
        ),
        (
            "function g(a: A, s: { m?: () => number }): void { Object.assign(a, s); }",
            "s",
        ),
        (
            "function g(a: A, s: { m: () => number } | { q: number }): void { Object.assign(a, s); }",
            "s",
        ),
        (
            "function g<S extends { m: () => number }>(a: A, s: S): void { Object.assign(a, s); }",
            "s",
        ),
        // A target of an interface, a union's member, a type parameter's and
        // `this`; a mapped type's member.
        (
            "interface I { m(): number }\nfunction g(i: I): void { Object.assign(i, { m: () => 5 }); }",
            "{ m: () => 5 }",
        ),
        (
            "function g(u: A | { y: number }): void { Object.assign(u, { m: () => 5 }); }",
            "{ m: () => 5 }",
        ),
        (
            "function g<T extends A>(t: T): void { Object.assign(t, { m: () => 5 }); }",
            "{ m: () => 5 }",
        ),
        (
            "class B { m(): number { return 1; } k(): void { Object.assign(this, { m: () => 2 }); } }",
            "{ m: () => 2 }",
        ),
        (
            "function g(p: Partial<A>): void { Object.assign(p, { m: () => 5 }); }",
            "{ m: () => 5 }",
        ),
        // A constructor's initial values, of which a method may be one.
        (
            "class B { v = 1; m(): number { return 1; } constructor(init: Partial<B>) { Object.assign(this, init); } }",
            "init",
        ),
        // A target a variable is given in the call is one it holds.
        (
            "function g(a: A): A { let b: A; Object.assign((b = a), { m: () => 5 }); return b; }",
            "{ m: () => 5 }",
        ),
    ] {
        let source = format!("{CLASS}{body}\nexport {{}};\n");
        assert_eq!(sites(&source), [by_call(at)], "{source}");
    }
    // Each source has its error.
    let source = format!(
        "{CLASS}function g(a: A, s: {{ m: () => number }}, t: {{ m: () => number }}): void {{ Object.assign(a, s, t); }}\nexport {{}};\n"
    );
    assert_eq!(sites(&source), [by_call("s"), by_call("t")]);
}

#[test]
fn an_object_assign_that_writes_no_method_is_accepted() {
    for body in [
        // The first repair, of a constructor's initial values.
        "class B { v = 1; m(): number { return 1; } constructor(init: Partial<Omit<B, \"m\">>) { Object.assign(this, init); } }",
        // Fields, those of function types too.
        "function g(a: A): void { Object.assign(a, { f: () => 2 }); }",
        "const o = { x: 1, m: () => 1 };\nObject.assign(o, { m: () => 5 });",
        // A class's own methods are on its prototype: a source of it has none.
        "function g(a: A): void { Object.assign(a, new A()); }",
        // A new object, which nothing else holds, whatever its type.
        "const o = Object.assign({}, { m: () => 5 });\nconsole.log(o.m());",
        "const o = Object.assign({} as Partial<A>, { m: () => 5 });\nconsole.log(typeof o.m);",
        // An index signature names no member, and TypeScript's behavior is
        // kept of a generic setter's key.
        "function g(a: A, s: Record<string, () => number>): void { Object.assign(a, s); }",
        "function set<T, K extends keyof T>(o: T, k: K, v: T[K]): void { o[k] = v; }\nfunction g(a: A): void { set(a, \"m\", () => 5); }",
        // Another function of the name.
        "const Other = { assign(a: A, s: { m: () => number }): void { console.log(a, s); } };\nfunction g(a: A): void { Other.assign(a, { m: () => 5 }); }",
    ] {
        let source = format!("{CLASS}{body}\nexport {{}};\n");
        let (ours, _, pin) = timed(&source);
        assert_eq!(seen(&source, &pin), [], "pin: {source}");
        assert!(
            seen(&source, &ours)
                .iter()
                .all(|(code, _, _)| code != "STC0078"),
            "{source}: {ours:#?}"
        );
    }
    // A class's `prototype` is read at the target, its own error.
    let source = format!("{CLASS}Object.assign(A.prototype, {{ m: () => 5 }});\nexport {{}};\n");
    let (ours, _, _) = timed(&source);
    assert!(
        ours.iter().all(|found| found.rule != Some(BY_CALL)),
        "{ours:#?}"
    );
}

#[test]
fn an_object_assigns_method_error_names_the_method_and_the_repair() {
    let source = "class A {\n  m(): number {\n    return 1;\n  }\n}\nfunction g(a: A): void {\n  Object.assign(a, { m: () => 5 });\n}\nexport {};\n";
    let (ours, _, _) = timed(source);
    assert_eq!(ours.len(), 1, "{ours:#?}");
    assert_eq!(
        ours[0].message,
        "`Object.assign` writes the method 'm' of 'a' with a property of '{ m: () => 5 }'; a write to a method is excluded from this language profile."
    );
    // The source without it, or the repair of a write that names the method.
    let written = source.replace("Object.assign(a, { m: () => 5 })", "a.m = () => 5");
    let (of_write, _, _) = timed(&written);
    assert_eq!(
        notes(&ours[0]),
        [format!(
            "leave 'm' out of the source (out of a type: `Omit<T, \"m\">`), or {}",
            notes(&of_write[0])[0]
        )]
    );
    // Of a method declared elsewhere the repair is a sentence of its own.
    let elsewhere = "function g(o: { a: number }): void {\n  Object.assign(o, { toString: () => \"x\" });\n}\nexport {};\n";
    let (of_elsewhere, _, _) = timed(elsewhere);
    assert!(
        notes(&of_elsewhere[0])[0].starts_with(
            "leave 'toString' out of the source (out of a type: `Omit<T, \"toString\">`); the method is declared outside this program"
        ),
        "{of_elsewhere:#?}"
    );
    // No rewrite: the call names no method to declare otherwise.
    assert!(
        ours[0]
            .help
            .iter()
            .all(|help| matches!(help, Help::Note { .. })),
        "{ours:#?}"
    );
}

#[test]
fn many_object_assigns_of_wide_types_are_checked_within_a_time_bound() {
    // 1,000 calls of a source of 500 properties onto a target of a union of
    // 20 classes of 500 methods: each pair of types is asked once.
    let mut source = String::new();
    for class in 0..20 {
        let _ = writeln!(source, "export class W{class} {{");
        for i in 0..500 {
            let _ = writeln!(source, "  m{i}(): number {{ return {class}; }}");
        }
        source.push_str("}\n");
    }
    source.push_str("interface S {\n");
    for i in 0..500 {
        let _ = writeln!(source, "  p{i}: number;");
    }
    source.push_str("}\nexport function g(s: S, w: ");
    let classes: Vec<String> = (0..20).map(|class| format!("W{class}")).collect();
    source.push_str(&classes.join(" | "));
    source.push_str("): void {\n");
    for _ in 0..1_000 {
        source.push_str("  Object.assign(w, s);\n");
    }
    source.push_str("}\n");
    let (ours, elapsed, _) = timed(&source);
    assert_eq!(seen(&source, &ours), []);
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}
