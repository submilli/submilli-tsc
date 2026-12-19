//! The primitive views of the strict check (PRF-021, D-935): rows
//! `branded-primitive-object-view` (the operator's O-28: a brand, an
//! intersection of a primitive and an object type, relates to an object
//! type only as its primitive does) and `primitive-weak-comparability`
//! (O-29: a primitive is not comparable to a weak object type, at each
//! equality comparison and `case` the pin accepts). TypeScript accepts
//! each rejected program (`tsc --strict`); the error is the pin's code
//! (TS2322, TS2345, TS2367, TS2678) naming the row, and `pin` mode is
//! unchanged.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::Diagnostic;

const BRANDED: &str = "branded-primitive-object-view";
const WEAK: &str = "primitive-weak-comparability";

/// The product's structured diagnostics of `source` and the pin's of the
/// same program, each with the time it took.
fn timed(source: &str) -> ((Vec<Diagnostic>, Duration), (Vec<Diagnostic>, Duration)) {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let started = Instant::now();
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    let pin_time = started.elapsed();
    let started = Instant::now();
    let ours = submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error");
    let ours_time = started.elapsed();
    ((ours, ours_time), (pin, pin_time))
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

/// The `submilli` diagnostics of `source` but the lowering's planned
/// refusals, where the pin reports nothing.
fn sites(source: &str) -> Vec<Seen> {
    let ((ours, _), (pin, _)) = timed(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    seen(source, &ours)
        .into_iter()
        .filter(|(_, _, rule)| *rule != Some("not-lowered"))
        .collect()
}

fn error(code: &str, at: &str, row: &'static str) -> Seen {
    (code.to_string(), at.to_string(), Some(row))
}

/// The messages of `diagnostic`'s chain, the head's first.
fn chain(diagnostic: &Diagnostic) -> Vec<String> {
    std::iter::once(diagnostic.message.clone())
        .chain(diagnostic.chain.iter().map(|link| link.message.clone()))
        .collect()
}

const BRANDS: &str = "type UserId = string & { __brand: \"UserId\" };\ntype Tagged = string & { __brand: \"UserId\"; extra?: number };\ntype Count = number & { __unit: \"count\" };\n";

fn branded(body: &str) -> String {
    format!("{BRANDS}{body}")
}

// ---------------------------------------------------------------------
// branded-primitive-object-view (O-28)
// ---------------------------------------------------------------------

#[test]
fn a_brand_at_an_object_type_is_rejected() {
    for (body, code, at) in [
        // At its own phantom members.
        (
            "export function f(u: UserId): void {\n  const o: { __brand: \"UserId\" } = u;\n}\n",
            "TS2322",
            "o",
        ),
        // At `object`.
        (
            "export function f(u: UserId): void {\n  const o: object = u;\n}\n",
            "TS2322",
            "o",
        ),
        // At a union of an object type.
        (
            "export function f(u: UserId): void {\n  const o: number | { __brand: \"UserId\" } = u;\n}\n",
            "TS2322",
            "o",
        ),
        // As a member.
        (
            "export function f(u: UserId): void {\n  const o: { p: { __brand: \"UserId\" } } = { p: u };\n}\n",
            "TS2322",
            "p",
        ),
        // As an argument.
        (
            "function g(x: { __brand: \"UserId\" }): void {}\nexport function f(u: UserId): void {\n  g(u);\n}\n",
            "TS2345",
            "u",
        ),
        // Through a type parameter's constraint.
        (
            "export function f<T extends UserId>(t: T): void {\n  const o: { __brand: \"UserId\" } = t;\n}\n",
            "TS2322",
            "o",
        ),
        // A number's brand, at a weak type of its members.
        (
            "export function f(c: Count): void {\n  const o: { readonly __unit?: \"count\" } = c;\n}\n",
            "TS2322",
            "o",
        ),
        // Returned.
        (
            "export function f(u: UserId): { __brand: \"UserId\" } {\n  return u;\n}\n",
            "TS2322",
            "return",
        ),
        // At an intersection of object types, no brand.
        (
            "export function f(u: UserId): void {\n  const o: { __brand: \"UserId\" } & { readonly x?: number } = u;\n}\n",
            "TS2322",
            "o",
        ),
        // A brand of a type parameter of a primitive's constraint.
        (
            "export function f<T extends string>(t: T & { readonly __b: 1 }): object {\n  return t;\n}\n",
            "TS2322",
            "return",
        ),
        (
            "type Tag<T extends string> = T & { readonly __tag: \"t\" };\nexport function f<T extends string>(x: Tag<T>): void {\n  const o: { readonly __tag: \"t\" } = x;\n}\n",
            "TS2322",
            "o",
        ),
        // A brand of a type parameter of a brand's constraint, at the
        // outer brand's object part and at the inner's.
        (
            "export function f<T extends UserId>(t: T & { __c: 1 }): void {\n  const o: { __c: 1 } = t;\n}\n",
            "TS2322",
            "o",
        ),
        (
            "export function f<T extends UserId>(t: T & { __c: 1 }): void {\n  const o: { __brand: \"UserId\" } = t;\n}\n",
            "TS2322",
            "o",
        ),
    ] {
        let source = branded(body);
        assert_eq!(sites(&source), [error(code, at, BRANDED)], "{source}");
    }
}

#[test]
fn a_brands_error_names_the_brand_and_the_object_type() {
    let source = branded(
        "export function f(u: UserId): void {\n  const o: { __brand: \"UserId\" } = u;\n}\n",
    );
    let ((ours, _), _) = timed(&source);
    let diagnostic = ours
        .iter()
        .find(|diagnostic| diagnostic.rule == Some(BRANDED))
        .unwrap();
    // The relater's head of the pair, then the reason: the primitive
    // part's failure (no line twice).
    assert_eq!(
        chain(diagnostic),
        [
            "Type 'UserId' is not assignable to type '{ __brand: \"UserId\"; }'.",
            "Type 'string' is not assignable to type '{ __brand: \"UserId\"; }'.",
        ],
        "{diagnostic:#?}"
    );
    let source = branded(
        "export function f(u: UserId): void {\n  const o: { __brand: \"UserId\" } | { k: 1 } = u;\n}\n",
    );
    let ((ours, _), _) = timed(&source);
    let diagnostic = ours
        .iter()
        .find(|diagnostic| diagnostic.rule == Some(BRANDED))
        .unwrap();
    assert_eq!(
        chain(diagnostic),
        [
            "Type 'UserId' is not assignable to type '{ __brand: \"UserId\"; } | { k: 1; }'.",
            "Type 'UserId' is not assignable to type '{ __brand: \"UserId\"; }'.",
            "Type 'string' is not assignable to type '{ __brand: \"UserId\"; }'.",
        ],
        "{diagnostic:#?}"
    );
}

#[test]
fn a_brand_relates_to_another_brand_and_to_what_its_primitive_relates_to() {
    for body in [
        // Brand to brand: the phantom members relate to phantom members.
        "export function f(u: UserId): UserId {\n  const v: UserId = u;\n  return v;\n}\n",
        "export function f(t: Tagged): UserId {\n  return t;\n}\n",
        "export function f(u: UserId): (string & { __brand: string }) {\n  return u;\n}\n",
        // To its primitive, `unknown`, `{}`.
        "export function f(u: UserId): string {\n  const a: unknown = u;\n  const b: {} = u;\n  return u;\n}\n",
        // To an object type its primitive has the members of (a string's
        // `length` is readonly, O-22).
        "export function f(u: UserId): { readonly length: number } {\n  return u;\n}\n",
        "export function f(c: Count): { toFixed(d?: number): string } {\n  return c;\n}\n",
        // To a brand of an object member its primitive has: the primitive
        // relates to it (`length`, `toUpperCase`), not the phantom part.
        "export function f(u: UserId): string & { readonly length: number } {\n  return u;\n}\n",
        "export function f(u: UserId): string & { toUpperCase(): string } {\n  return u;\n}\n",
        // A type parameter of no primitive's constraint makes no brand.
        "export function f<T extends object>(t: T & { readonly __b: 1 }): { readonly __b: 1 } {\n  return t;\n}\n",
        // Nor one of an intersection of object types, no brand.
        "export function f<T extends { a: 1 } & { b: 1 }>(t: T & { readonly __b: 1 }): { readonly __b: 1 } {\n  return t;\n}\n",
        // A brand of a type parameter to its own kind.
        "export function f<T extends string>(t: T & { readonly __b: 1 }): string {\n  return t;\n}\n",
        // To a union of its primitive.
        "export function f(u: UserId): string | { k: number } {\n  return u;\n}\n",
        // An object type of no primitive is no brand.
        "type Both = { a: number } & { b: string };\nexport function f(x: Both): { a: number } {\n  return x;\n}\n",
    ] {
        let source = branded(body);
        assert_eq!(sites(&source), [], "{source}");
    }
}

#[test]
fn a_cast_of_a_brand_to_an_object_type_keeps_the_pins_answer() {
    // The cast's proof is TypeScript's (D-919).
    let source = branded(
        "export function f(u: UserId): { __brand: \"UserId\" } {\n  return u as { __brand: \"UserId\" };\n}\n",
    );
    assert!(
        sites(&source)
            .iter()
            .all(|(_, _, rule)| *rule != Some(BRANDED)),
        "{source}"
    );
}

#[test]
fn a_brand_at_a_union_of_object_types_by_discriminants_is_rejected() {
    // `typeRelatedToDiscriminatedType` relates the brand's `k` to each
    // member's alone.
    let source = "type K = string & { k: \"a\" | \"b\" };\nexport function f(s: K): void {\n  const o: { k: \"a\" } | { k: \"b\" } = s;\n}\n";
    assert_eq!(sites(source), [error("TS2322", "o", BRANDED)], "{source}");
    // A source of no brand relates so only to the members that are no
    // brands: a `String` object of the primitive's members is not a
    // string.
    let source = "type T = (string & { k: \"a\" }) | { k: \"b\" };\nexport function f(s: String & { k: \"a\" | \"b\" }): void {\n  const o: T = s;\n}\n";
    assert_eq!(sites(source), [error("TS2322", "o", BRANDED)], "{source}");
    // An object of none of them relates to no brand by its discriminants
    // in the pin already (the brand's primitive members are missing).
    let source = "type T = (string & { k: \"a\" }) | { k: \"b\" };\nexport function f(s: { k: \"a\" | \"b\" }): T {\n  return s;\n}\n";
    let ((_, _), (pin, _)) = timed(source);
    assert_eq!(seen(source, &pin).len(), 1, "{source}");
    // Which the members of no brand relate to all the same.
    let source = "type T = (string & { k: \"c\" }) | { k: \"a\" } | { k: \"b\" };\nexport function f(s: { k: \"a\" | \"b\" }): void {\n  const o: T = s;\n}\n";
    assert_eq!(sites(source), [], "{source}");
    let source = "export function f(s: { k: \"a\" | \"b\" }): void {\n  const o: { k: \"a\" } | { k: \"b\" } = s;\n}\n";
    assert_eq!(sites(source), [], "{source}");
}

// ---------------------------------------------------------------------
// primitive-weak-comparability (O-29)
// ---------------------------------------------------------------------

const WEAKS: &str = "interface W {\n  w?: string;\n}\ninterface V {\n  b?: number;\n}\n";

fn weak(body: &str) -> String {
    format!("{WEAKS}{body}")
}

#[test]
fn a_primitive_compared_with_a_weak_object_type_is_rejected() {
    for (body, code, at) in [
        (
            "export function f(s: string, w: W): boolean {\n  return s === w;\n}\n",
            "TS2367",
            "s === w",
        ),
        (
            "export function f(s: string, w: W): boolean {\n  return w !== s;\n}\n",
            "TS2367",
            "w !== s",
        ),
        (
            "export function f(n: number, v: V): boolean {\n  return n === v;\n}\n",
            "TS2367",
            "n === v",
        ),
        // A union of primitives.
        (
            "export function f(n: number | string, v: V): boolean {\n  return n === v;\n}\n",
            "TS2367",
            "n === v",
        ),
        // A weak type that may be `undefined`.
        (
            "export function f(n: number, v: V | undefined): boolean {\n  return n === v;\n}\n",
            "TS2367",
            "n === v",
        ),
        // An intersection of weak types.
        (
            "export function f(n: number, v: V & W): boolean {\n  return n === v;\n}\n",
            "TS2367",
            "n === v",
        ),
        // A `case` of the switch's expression, either way.
        (
            "export function f(s: string, w: W): number {\n  switch (s) {\n    case w:\n      return 1;\n  }\n  return 0;\n}\n",
            "TS2678",
            "w",
        ),
        (
            "export function f(s: string, w: W): number {\n  switch (w) {\n    case s:\n      return 1;\n  }\n  return 0;\n}\n",
            "TS2678",
            "s",
        ),
    ] {
        let source = weak(body);
        assert_eq!(sites(&source), [error(code, at, WEAK)], "{source}");
    }
}

#[test]
fn a_comparisons_error_is_the_pins_message_of_no_overlap() {
    let source = weak("export function f(s: string, w: W): boolean {\n  return s === w;\n}\n");
    let ((ours, _), _) = timed(&source);
    let diagnostic = ours.iter().find(|d| d.rule == Some(WEAK)).unwrap();
    assert_eq!(
        diagnostic.message,
        "This comparison appears to be unintentional because the types 'string' and 'W' have no overlap."
    );
    let source = weak(
        "export function f(s: string, w: W): number {\n  switch (s) {\n    case w:\n      return 1;\n  }\n  return 0;\n}\n",
    );
    let ((ours, _), _) = timed(&source);
    let diagnostic = ours.iter().find(|d| d.rule == Some(WEAK)).unwrap();
    assert_eq!(
        diagnostic.message,
        "Type 'W' is not comparable to type 'string'."
    );
}

#[test]
fn a_comparison_a_value_may_satisfy_is_accepted() {
    for body in [
        // A union with an object type.
        "export function f(s: string | { b?: number }, v: V): boolean {\n  return s === v;\n}\n",
        // An object type, weak or not.
        "export function f(o: { b: number }, v: V): boolean {\n  return o === v;\n}\n",
        // `{}` and `object`, no weak types.
        "export function f(s: string, e: {}, o: object): boolean {\n  return s === e || o === e;\n}\n",
        // `null` and `undefined`.
        "export function f(v: V | null): boolean {\n  return v === null;\n}\n",
        // A type parameter.
        "export function f<T>(s: string, t: T): boolean {\n  return s === t;\n}\n",
        // Two primitives.
        "export function f(s: string, t: string): boolean {\n  return s === t;\n}\n",
        // A type of a required member is no weak type.
        "export function f(s: string, l: { length: number }): boolean {\n  return s === l;\n}\n",
        // A weak type that shares a member with the primitive's apparent
        // type holds the primitive (`const w: { length?: number } = "a"`),
        // so the comparison may be true; also of a unit source, whose
        // common-property check is the pin's.
        "export function f(s: string, w: { readonly length?: number }): boolean {\n  return s === w;\n}\n",
        "export function f(n: number, v: { toFixed?(d?: number): string; b?: number }): boolean {\n  return v !== n;\n}\n",
        "export function f(w: { toLowerCase?(): string }): boolean {\n  return w === \"A\";\n}\n",
        // An intersection is judged whole, as the pin's common-property
        // check judges it: one with a required member is no weak type,
        // and a weak one whose member is common holds the primitive
        // (`const held: Both = s`), of a unit source too and in a `case`.
        "type Sized = { tag?: number } & { readonly length: number };\nexport function f(s: string, held: Sized): boolean {\n  return s === held;\n}\n",
        "type Both = { tag?: number } & { readonly length?: number };\nexport function f(s: string, held: Both): boolean {\n  return s === held || held === \"abc\";\n}\n",
        "type Both = { tag?: number } & { readonly length?: number };\nexport function f(s: string, held: Both): number {\n  switch (s) {\n    case held:\n      return 1;\n  }\n  return 0;\n}\n",
        // A `case` of a primitive.
        "export function f(s: string): number {\n  switch (s) {\n    case \"a\":\n      return 1;\n  }\n  return 0;\n}\n",
        // Another row's failure is no error of the comparison: an enum and
        // a number (O-31 is the assignability's).
        "enum E {\n  A = 1,\n}\nexport function f(e: E, n: number): boolean {\n  return e === n;\n}\n",
    ] {
        let source = weak(body);
        assert_eq!(sites(&source), [], "{source}");
    }
}

#[test]
fn a_cast_of_a_primitive_to_a_weak_type_keeps_the_pins_answer() {
    let source = weak("export function f(s: string): W {\n  return s as W;\n}\n");
    assert!(
        sites(&source)
            .iter()
            .all(|(_, _, rule)| *rule != Some(WEAK)),
        "{source}"
    );
}

#[test]
fn a_comparison_a_strict_run_meets_is_checked_after_the_run() {
    // `t(n)` relates `number` to `E` (O-31 turns it false) and to the
    // object member, whose `ReturnType<typeof g>` resolves `g`'s return
    // type, so `g`'s comparison is checked while that run is in progress:
    // it is deferred to the file's end, and reported once.
    let source = weak(
        "enum E {\n  A = 1,\n}\nfunction t(e: E | { toString: (radix?: number) => ReturnType<typeof g> | string }): boolean {\n  return true;\n}\nexport function f(n: number) {\n  return t(n) ? 1 : 2;\n}\nexport function g(s: string, w: W) {\n  return s === w ? \"a\" : \"b\";\n}\n",
    );
    assert_eq!(
        sites(&source),
        [error("TS2367", "s === w", WEAK)],
        "{source}"
    );
}

#[test]
fn a_comparison_with_a_union_of_weak_types_declared_later_is_one_error() {
    // A union of weak types, one declared after the comparison: one
    // error; one member that shares a member with `string` holds one, and
    // none. (The hook's undecided side, a weak type of members no
    // resolution reached, is a defence no program of the profile meets:
    // a function's body is checked after the file's declarations resolve,
    // and no `declare` reaches a value of a type not yet resolved.)
    let source = weak(
        "export function f(s: string, u: W | Late): boolean {\n  return s === u;\n}\ninterface Late {\n  late?: number;\n}\n",
    );
    assert_eq!(
        sites(&source),
        [error("TS2367", "s === u", WEAK)],
        "{source}"
    );
    let source = weak(
        "export function f(s: string, u: W | Late): boolean {\n  return s === u;\n}\ninterface Late {\n  length?: number;\n}\n",
    );
    assert_eq!(sites(&source), [], "{source}");
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn many_brands_and_comparisons_are_checked_in_linear_time() {
    let time = |n: usize| {
        let mut body = String::from(BRANDS);
        body.push_str(WEAKS);
        for i in 0..n {
            let _ = writeln!(
                body,
                "type B{i} = string & {{ __b{i}: \"x\" }};\nexport function f{i}(u: B{i}, s: string, w: W): boolean {{\n  const o: {{ __b{i}: \"x\" }} = u;\n  const v: B{i} = u;\n  return s === w || v === u;\n}}"
            );
        }
        let ((ours, elapsed), _) = timed(&body);
        assert_eq!(
            ours.iter().filter(|d| d.rule == Some(BRANDED)).count(),
            n,
            "{:#?}",
            ours.first()
        );
        assert_eq!(
            ours.iter().filter(|d| d.rule == Some(WEAK)).count(),
            n,
            "{:#?}",
            ours.first()
        );
        elapsed
    };
    let small = time(300);
    let large = time(1_200);
    assert!(
        large < small * 8 + Duration::from_millis(500),
        "{small:?} {large:?}"
    );
}

#[test]
fn a_wide_brand_is_taken_apart_once() {
    // A brand of `width` phantom members, related to an object type and
    // to itself at 500 sites: taken apart once (`brand_parts`), so the
    // time grows with the width as the brand's own type does. (The type
    // check alone, as `submilli-tsc check` runs it: the lowering of so
    // wide an intersection at each use costs more than the check, at the
    // base too.)
    let dir = std::env::temp_dir().join(format!("primitive-views-wide-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let time = |width: usize| {
        let members: Vec<String> = (0..width).map(|i| format!("{{ __b{i}: 1 }}")).collect();
        let mut source = format!("type Wide = string & {};\n", members.join(" & "));
        source.push_str("export function f(u: Wide): void {\n");
        for _ in 0..500 {
            source.push_str("  {\n    const o: { __b0: 1 } = u;\n    const v: Wide = u;\n  }\n");
        }
        source.push_str("}\n");
        let path = dir.join(format!("wide{width}.ts"));
        std::fs::write(&path, source).unwrap();
        let run = || {
            let started = Instant::now();
            let output = std::process::Command::new(env!("CARGO_BIN_EXE_submilli-tsc"))
                .arg("check")
                .arg(&path)
                .output()
                .unwrap();
            (started.elapsed(), output)
        };
        // (A first run of a freshly built binary pays the system's launch
        // checks.)
        let _ = run();
        let (elapsed, output) = run();
        let text = String::from_utf8_lossy(&output.stdout);
        assert_eq!(text.matches("error[TS2322]").count(), 500, "{text}");
        elapsed
    };
    let small = time(1_000);
    let large = time(2_000);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        large < small * 4 + Duration::from_millis(100),
        "{small:?} {large:?}"
    );
}
