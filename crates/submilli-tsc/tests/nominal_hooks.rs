//! The nominal relation hooks (PRF-019, D-924): rows `nominal-classes`
//! (O-30: a class's instance type relates only from an instance of its own
//! class or a subclass, the built-in classes among them) and
//! `nominal-method-interfaces` (O-32: an interface with a method relates
//! from no plain object type, as upstream's runtime holds it; an object
//! literal is typed as the interface it is written for), as hooks of
//! PRF-004's strict check: in `submilli` mode, where the pin holds a
//! relation it reports (an assignment, an argument, a return, a heritage
//! clause), the strict relation turns it false and reports the pin's TS
//! code naming the row; `pin` mode is unchanged. And the values
//! TypeScript's subtype reduction absorbs into a class's type (an array
//! literal's element, a conditional's branch, an operand of `||` or `??`,
//! a return of a function of no written return type, a write of an array
//! whose type evolves by its writes), each a
//! site of the strict check (`absorbed.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{ExprId, FileId, PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::Diagnostic;

const NOMINAL_CLASSES: &str = "nominal-classes";
const NOMINAL_METHOD_INTERFACES: &str = "nominal-method-interfaces";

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

/// Asserts that `source` has exactly the errors `expected` in `submilli`
/// mode and no diagnostic in `pin` mode; gives the errors. (The errors of
/// guards that need not keep their predicates, which narrow the programs'
/// values, are left out: `predicate_rules.rs` tests them.)
fn rejected_with(source: &str, expected: &[Seen]) -> Vec<Diagnostic> {
    let (mut ours, pin) = both(source);
    ours.retain(|diagnostic| !common::is_unkept_predicate(&diagnostic.message));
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

const K: &str = "class K {\n  x = 1;\n}\n";

const LOGGER: &str = "interface Logger {\n  log(): number;\n}\n";

// ---------------------------------------------------------------------
// nominal-classes (O-30)
// ---------------------------------------------------------------------

#[test]
fn a_value_of_no_subclass_at_a_class_is_rejected() {
    for (body, code, at) in [
        // An object literal, though of the class's shape, by a
        // declaration, a union holding the class, an argument, a return,
        // an assignment and a property.
        ("const k: K = { x: 5 };\n", "TS2322", "k"),
        ("const k: K | null = { x: 1 };\n", "TS2322", "k"),
        (
            "function useK(k: K): number {\n  return k.x;\n}\nconst o = { x: 1 };\nuseK(o);\n",
            "TS2345",
            "o",
        ),
        (
            "function mk(): K {\n  return { x: 1 };\n}\n",
            "TS2322",
            "return",
        ),
        ("let k = new K();\nk = { x: 2 };\n", "TS2322", "k"),
        ("const h: { k: K } = { k: { x: 1 } };\n", "TS2322", "k"),
        // Another class of its shape.
        (
            "class L {\n  x = 2;\n}\nconst k: K = new L();\n",
            "TS2322",
            "k",
        ),
        // A class that implements it, extending nothing: its value, and
        // its heritage clause (the pin's TS2720 names it).
        ("class Impl implements K {\n  x = 4;\n}\n", "TS2720", "Impl"),
        // A value of an interface that extends it and adds a member.
        (
            "interface IK extends K {\n  z: number;\n}\nfunction f(ik: IK): void {\n  const k: K = ik;\n}\n",
            "TS2322",
            "k",
        ),
        // An intersection of plain types.
        (
            "function f(p: { x: number } & { y: 1 }): void {\n  const k: K = p;\n}\n",
            "TS2322",
            "k",
        ),
        // A generic class's instance from another class of its shape.
        (
            "class Box<T> {\n  v?: T;\n}\nclass Other {\n  v?: number;\n}\nconst b: Box<number> = new Other();\n",
            "TS2322",
            "b",
        ),
        // A base's instance at a subclass that adds no member, which the
        // pin relates as the base (`getNormalizedType`), by a declaration
        // and an argument.
        (
            "class C extends K {}\nconst c: C = new K();\n",
            "TS2322",
            "c",
        ),
        (
            "class C extends K {}\nfunction take(c: C): number {\n  return c.x;\n}\ntake(new K());\n",
            "TS2345",
            "new K()",
        ),
        // And at a union that names the subclass.
        (
            "class C extends K {}\nconst c: C | string = new K();\n",
            "TS2322",
            "c",
        ),
    ] {
        rejected(&format!("{K}{body}"), code, at, NOMINAL_CLASSES);
    }
    // An instance of a class whose base is a constructor of an interface
    // that extends `K`: no class's chain reaches `K` (beside the features'
    // errors of the constructor type and the nested class).
    rejected_with(
        &format!(
            "{K}interface IK extends K {{\n  z: number;\n}}\nfunction f(Base: new () => IK): void {{\n  class D extends Base {{}}\n  const k: K = new D();\n}}\n"
        ),
        &[
            error("TS2322", "k", NOMINAL_CLASSES),
            error("STC0051", "new () => IK", "feature:class-values"),
            error("STC0053", "class D", "feature:nested-classes"),
        ],
    );
    // A class of no member holds no `number` and no `{}`.
    for body in ["const e: E = 5;\n", "const e: E = {};\n"] {
        rejected(
            &format!("class E {{}}\n{body}"),
            "TS2322",
            "e",
            NOMINAL_CLASSES,
        );
    }
}

#[test]
fn a_value_of_no_subclass_at_a_nullable_place_of_a_class_is_rejected() {
    // A nullable union's other member is normalized again by the relater
    // (`isRelatedTo`): a subclass that adds no member is kept there too.
    // An optional parameter and property, and from another such subclass.
    for (body, code, at) in [
        (
            "class C extends K {}\nconst c: C | undefined = new K();\n",
            "TS2322",
            "c",
        ),
        (
            "class C extends K {}\nconst c: C | null = new K();\n",
            "TS2322",
            "c",
        ),
        (
            "class C extends K {}\nfunction take(c?: C): void {}\ntake(new K());\n",
            "TS2345",
            "new K()",
        ),
        (
            "class C extends K {}\nconst o: { c?: C } = { c: new K() };\n",
            "TS2322",
            "c",
        ),
        (
            "class C extends K {}\nclass D extends K {}\nconst d: D | undefined = new C();\n",
            "TS2322",
            "d",
        ),
        (
            "class NotFound extends Error {}\nlet e: NotFound | undefined = new Error(\"x\");\n",
            "TS2322",
            "e",
        ),
    ] {
        rejected(&format!("{K}{body}"), code, at, NOMINAL_CLASSES);
    }
}

#[test]
fn an_instance_of_the_class_or_a_subclass_is_accepted() {
    // (`e`'s refinement is a member `S` declares: an optional one it does
    // not is O-33's, PRF-020, D-933.)
    accepted(&format!(
        "{K}class S extends K {{\n  y = 3;\n}}\nclass T extends S {{}}\nclass Box<U> {{\n  v?: U;\n}}\nclass NumBox extends Box<number> {{}}\ninterface IK extends K {{\n  z: number;\n}}\ninterface Same extends K {{}}\nexport function main(c: boolean, tagged: S & {{ tag: 1 }}, same: Same): number {{\n  const a: K = new K();\n  const b: K = new S();\n  const d: K = new T();\n  const e: K & {{ y: number }} = new S();\n  const f: K = tagged;\n  const g: Box<number> = new NumBox();\n  const h: K | null = c ? new T() : null;\n  const i: K = same;\n  const ks: K[] = [new S(), new T()];\n  return a.x + b.x + d.x + e.x + f.x + (g.v ?? 0) + (h?.x ?? 0) + i.x + ks.length;\n}}\n"
    ));
    // An interface that extends the class declares a type: its heritage
    // is left alone, and so is an interface that adds nothing, which the
    // pin relates as the class (`getNormalizedType`). A subclass that
    // adds no member is its own class: its instance at it, at its base,
    // at a union or an array's element of it, and a subclass of it; an
    // interface's heritage naming it.
    accepted(&format!(
        "{K}class C extends K {{}}\nclass D extends C {{}}\ninterface A extends C {{\n  y: number;\n}}\nexport function main(a: A): number {{\n  const c: C = new C();\n  const k: K = new C();\n  const d: C = new D();\n  const u: C | string = new C();\n  const cs: (C | number)[] = [new C()];\n  cs[0] = new D();\n  const v: C | undefined = new D();\n  return c.x + k.x + d.x + a.y + (typeof u === \"string\" ? 0 : u.x) + cs.length + (v?.x ?? 0);\n}}\n"
    ));
}

#[test]
fn the_built_in_classes_hold_their_instances_alone() {
    // `Error` is a class of the prelude; `TextEncoder` a class the global
    // scope renders as an interface beside a value of its name (D-703).
    rejected(
        "const err: Error = { name: \"a\", message: \"b\" };\n",
        "TS2322",
        "err",
        NOMINAL_CLASSES,
    );
    rejected_with(
        "class MyEnc implements TextEncoder {\n  readonly encoding = \"utf-8\";\n  encode(input?: string): Uint8Array {\n    return new Uint8Array(0);\n  }\n  encodeInto(source: string, destination: Uint8Array): { read: number; written: number } {\n    return { read: 0, written: 0 };\n  }\n}\nconst e: TextEncoder = new MyEnc();\n",
        &[
            error("TS2420", "MyEnc", NOMINAL_CLASSES),
            error("TS2322", "e", NOMINAL_CLASSES),
        ],
    );
    accepted(
        "export function main(): number {\n  const err: Error = new RangeError(\"x\");\n  const e: TextEncoder = new TextEncoder();\n  const r: RegExp = /a/;\n  const m: Map<string, number> = new Map();\n  return err.message.length + e.encode(\"a\").length + (r.test(\"a\") ? 1 : 0) + m.size;\n}\n",
    );
}

// ---------------------------------------------------------------------
// nominal-method-interfaces (O-32)
// ---------------------------------------------------------------------

#[test]
fn a_plain_object_at_an_interface_with_a_method_is_rejected() {
    for (body, code, at) in [
        // An object literal's value held first, by a declaration, an
        // argument and a return.
        (
            "const lit = { log(): number { return 1; } };\nconst l: Logger = lit;\n",
            "TS2322",
            "l",
        ),
        (
            "function useL(l: Logger): number {\n  return l.log();\n}\nconst lit = { log(): number { return 1; } };\nuseL(lit);\n",
            "TS2345",
            "lit",
        ),
        (
            "const lit = { log(): number { return 1; } };\nfunction get(): Logger {\n  return lit;\n}\n",
            "TS2322",
            "return",
        ),
        // A value of an object type, of a function-typed property.
        (
            "function f(t: { log: () => number }): void {\n  const l: Logger = t;\n}\n",
            "TS2322",
            "l",
        ),
        // A function's widened result, a generic call's.
        (
            "function mk() {\n  return { log(): number { return 1; } };\n}\nconst l: Logger = mk();\n",
            "TS2322",
            "l",
        ),
        (
            "function id<T>(x: T): T {\n  return x;\n}\nconst l: Logger = id({ log(): number { return 1; } });\n",
            "TS2322",
            "l",
        ),
        // A method's widened result, and a literal an arrow holds first
        // and then returns.
        (
            "class M {\n  make() {\n    return { log(): number { return 1; } };\n  }\n}\nconst l: Logger = new M().make();\n",
            "TS2322",
            "l",
        ),
        (
            "const mk = () => {\n  const lit = { log(): number { return 1; } };\n  return lit;\n};\nconst l: Logger = mk();\n",
            "TS2322",
            "l",
        ),
        // An intersection of plain types.
        (
            "function f(p: { log(): number } & { y: 1 }): void {\n  const l: Logger = p;\n}\n",
            "TS2322",
            "l",
        ),
        // An inherited method, and an optional one.
        (
            "interface Sub extends Logger {\n  n: number;\n}\nconst v = { log(): number { return 1; }, n: 1 };\nconst s: Sub = v;\n",
            "TS2322",
            "s",
        ),
        (
            "interface Opt {\n  x: number;\n  cb?(): void;\n}\nconst ox = { x: 1 };\nconst o: Opt = ox;\n",
            "TS2322",
            "o",
        ),
    ] {
        rejected(
            &format!("{LOGGER}{body}"),
            code,
            at,
            NOMINAL_METHOD_INTERFACES,
        );
    }
}

#[test]
fn a_literal_written_for_it_a_class_an_interface_or_a_primitive_is_accepted() {
    accepted(&format!(
        "{LOGGER}interface J {{\n  j: number;\n}}\nclass ImplL implements Logger {{\n  log(): number {{\n    return 1;\n  }}\n}}\nclass DuckL {{\n  log(): number {{\n    return 2;\n  }}\n}}\ninterface Sub extends Logger {{\n  n: number;\n}}\ninterface Fixed {{\n  toFixed(d?: number): string;\n}}\ninterface Data {{\n  f: () => number;\n}}\nconst base = {{ a: 1 }};\nfunction id<T>(x: T): T {{\n  return x;\n}}\nfunction obj(o: Object): string {{\n  return typeof o;\n}}\nexport function main(c: boolean, sub: Sub): number {{\n  const a: Logger = {{ log(): number {{ return 1; }} }};\n  const b: Logger | J = {{ log(): number {{ return 2; }} }};\n  const d: {{ inner: Logger }} | J = {{ inner: {{ log(): number {{ return 3; }} }} }};\n  const e: Logger = {{ ...base, log(): number {{ return 4; }} }};\n  const f: Logger = c ? {{ log(): number {{ return 5; }} }} : {{ log(): number {{ return 6; }} }};\n  const g: Logger[] = [{{ log(): number {{ return 7; }} }}];\n  const h: Logger = new ImplL();\n  const i: Logger = new DuckL();\n  const k: Logger = sub;\n  const l: Fixed = 5;\n  const m: Iterable<string> = \"abc\";\n  const df = {{ f: (): number => 8 }};\n  const n: Data = df;\n  const o: Logger = id<Logger>({{ log(): number {{ return 9; }} }});\n  return a.log() + (\"log\" in b ? 1 : 0) + (\"j\" in d ? 0 : d.inner.log()) + e.log() + f.log() + g.length + h.log() + i.log() + k.log() + l.toFixed().length + Array.from(m).length + n.f() + o.log() + obj(df).length;\n}}\n"
    ));
    // A literal a function expression or an arrow returns is written for
    // the function's place (its contextual return type).
    accepted(&format!(
        "{LOGGER}function register(make: () => Logger): Logger {{\n  return make();\n}}\nexport function main(c: boolean): number {{\n  const a = register(() => ({{ log(): number {{ return 1; }} }}));\n  const b = register(() => {{\n    return {{ log(): number {{ return 2; }} }};\n  }});\n  const f: () => Logger = () => (c ? {{ log(): number {{ return 3; }} }} : {{ log(): number {{ return 4; }} }});\n  const g = register(function () {{\n    return {{ log(): number {{ return 5; }} }};\n  }});\n  const xs: Logger[] = [1, 2].map(() => ({{ log(): number {{ return 6; }} }}));\n  return a.log() + b.log() + f().log() + g.log() + xs.length;\n}}\n"
    ));
}

#[test]
fn a_class_s_static_side_is_no_plain_object() {
    // A class value is the feature's error (`class-values`, off), not the
    // row's: the static side is a class's.
    let (ours, _) = both(&format!(
        "{LOGGER}class Shape {{\n  static create(): Shape {{\n    return new Shape();\n  }}\n}}\ninterface ShapeFactory {{\n  create(): Shape;\n}}\nexport const factory: ShapeFactory = Shape;\n"
    ));
    let rows: Vec<Option<&str>> = ours.iter().map(|d| d.rule).collect();
    assert_eq!(rows, [Some("feature:class-values")], "{ours:#?}");
}

#[test]
fn an_array_an_intersection_with_a_class_and_a_type_alias_relate_by_their_members() {
    // A reference type (an array) and an intersection with a class's
    // instance are no plain object types; a type alias of a method is no
    // interface.
    accepted(&format!(
        "{LOGGER}class DuckL {{\n  log(): number {{\n    return 1;\n  }}\n}}\ninterface Firsts {{\n  indexOf(x: number): number;\n}}\ntype TL = {{ log(): number }};\nexport function main(di: DuckL & {{ tag: 1 }}): number {{\n  const xs: number[] = [1];\n  const f: Firsts = xs;\n  const l: Logger = di;\n  const lit = {{ log(): number {{ return 2; }} }};\n  const t: TL = lit;\n  return f.indexOf(1) + l.log() + t.log();\n}}\n"
    ));
}

#[test]
fn a_class_the_global_scope_renders_as_an_interface_is_named_by_its_file_and_path() {
    // A copy of the members of `TextEncoder` and of `Temporal.Instant`
    // (a namespace's class) is no instance of them.
    for (body, at) in [
        (
            "type Copy = { [P in keyof TextEncoder]: TextEncoder[P] };\nfunction f(c: Copy): void {\n  const e: TextEncoder = c;\n}\n",
            "e",
        ),
        (
            "type Copy = { [P in keyof Temporal.Instant]: Temporal.Instant[P] };\nfunction f(c: Copy): void {\n  const i: Temporal.Instant = c;\n}\n",
            "i",
        ),
    ] {
        rejected(body, "TS2322", at, NOMINAL_CLASSES);
    }
    // A module's own interface of the same name is no class.
    accepted(
        "interface TextEncoder {\n  encoding: string;\n}\nconst v = { encoding: \"x\" };\nexport const te: TextEncoder = v;\n",
    );
}

#[test]
fn a_cycle_of_class_bases_ends() {
    // The pin's TS2506 at the classes of the cycle; the walk of the bases
    // visits each class once, so the check ends.
    let source = format!(
        "{K}class A extends B {{}}\nclass B extends A {{}}\nfunction f(a: A): void {{\n  const k: K = a;\n}}\n"
    );
    let (ours, _) = both(&source);
    assert!(
        seen(&source, &ours)
            .iter()
            .any(|(code, _, _)| code == "TS2506"),
        "{ours:#?}"
    );
}

// ---------------------------------------------------------------------
// Casts (D-924)
// ---------------------------------------------------------------------

/// Each cast's (whether the lowering checks it) in `source`'s typed AST,
/// which must lower.
fn casts(source: &str) -> Vec<bool> {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FileId(4));
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    (0..typed_ast.exprs_len())
        .filter_map(|index| {
            let id = ExprId(u32::try_from(index).unwrap());
            match &typed_ast.try_expr(id).unwrap().kind {
                TypedExprKind::Cast { check, .. } => Some(check.is_some()),
                _ => None,
            }
        })
        .collect()
}

#[test]
fn a_cast_to_a_class_of_a_value_of_no_subclass_is_checked() {
    // The cast stays TypeScript's (its comparability keeps the pin's
    // answer); its proof runs O-30, so the cast of a plain object or of
    // another class to the class is checked at run time, which fails for
    // such a value (O-40) where JavaScript's cast is no check.
    for body in [
        "const o = { x: 1 };\n  const k = o as K;",
        "const l = new L();\n  const k = l as K;",
    ] {
        let source = format!(
            "{K}class L {{\n  x = 2;\n}}\nexport function main(): number {{\n  {body}\n  return k.x;\n}}\n"
        );
        accepted(&source);
        assert_eq!(casts(&source), [true], "{source}");
    }
    // A cast of a plain object to an interface with a method is no
    // check of O-32's: the proof runs O-30 alone.
    let source = format!(
        "{LOGGER}export function main(): number {{\n  const lit = {{ log(): number {{ return 1; }} }};\n  const l = lit as Logger;\n  return l.log();\n}}\n"
    );
    accepted(&source);
    assert_eq!(casts(&source), [false], "{source}");
}

// ---------------------------------------------------------------------
// Absorbed values (D-924)
// ---------------------------------------------------------------------

#[test]
fn a_value_a_union_absorbs_into_a_class_is_rejected() {
    for (body, at) in [
        // An array literal's element, and a spread's elements.
        ("const a = [new K(), { x: 3 }];\n", "{ x: 3 }"),
        (
            "function f(plains: { x: number }[]): void {\n  const a = [new K(), ...plains];\n}\n",
            "...plains",
        ),
        // A conditional's branch, `??`'s and `||`'s operands.
        (
            "function f(c: boolean): void {\n  const a = c ? new K() : { x: 5 };\n}\n",
            "{ x: 5 }",
        ),
        (
            "function f(k: K | undefined): void {\n  const a = k ?? { x: 6 };\n}\n",
            "{ x: 6 }",
        ),
        (
            "function f(k: K | undefined): void {\n  const a = k || { x: 7 };\n}\n",
            "{ x: 7 }",
        ),
        (
            "function f(o: { x: number } | undefined): void {\n  const a = o ?? new K();\n}\n",
            "o",
        ),
        // `||`'s left gives the whole its part that is not falsy.
        (
            "function f(o: { x: number } | 0): void {\n  const a = o || new K();\n}\n",
            "o",
        ),
        // A spread of an iterable that is no array: its iterated
        // elements.
        (
            "function f(set: Set<{ x: number }>): void {\n  const a = [new K(), ...set];\n}\n",
            "...set",
        ),
        // A return of a function, an arrow and a getter of no written
        // return type.
        (
            "function f(c: boolean) {\n  if (c) {\n    return new K();\n  }\n  return { x: 8 };\n}\n",
            "{ x: 8 }",
        ),
        (
            "const g = (c: boolean) => {\n  if (c) {\n    return new K();\n  }\n  return { x: 9 };\n};\n",
            "{ x: 9 }",
        ),
        (
            "class H {\n  c = true;\n  get v() {\n    if (this.c) {\n      return new K();\n    }\n    return { x: 10 };\n  }\n}\n",
            "{ x: 10 }",
        ),
        // A union of signatures' return types, at the call.
        (
            "type P = { x: number; y: number };\nexport function last(items: K[] | P[]): K | undefined {\n  return items.pop();\n}\n",
            "items.pop()",
        ),
        (
            "type P = { x: number; y: number };\ntype Src = { read(): K } | { read(): P };\nexport function f(u: Src): K {\n  return u.read();\n}\n",
            "u.read()",
        ),
        // A spread's optional property over another.
        (
            "type P = { x: number; y: number };\nexport function f(a: { p: K }, b: { p?: P }): K {\n  const s = { ...a, ...b };\n  return s.p;\n}\n",
            "{ ...a, ...b }",
        ),
        // A reference's types where branches of the flow join.
        (
            "type P = { x: number; y: number };\nfunction isK(o: unknown): o is K {\n  return o instanceof K;\n}\nfunction isP(o: unknown): o is P {\n  return typeof o === \"object\";\n}\nexport function f(o: unknown): number {\n  if (isK(o)) {\n  } else if (isP(o)) {\n  } else {\n    return 0;\n  }\n  const k: K = o;\n  return k.x;\n}\n",
            "o",
        ),
        // A logical assignment's operands.
        (
            "type P = { x: number; y: number };\nexport function f(k: K | undefined, p: P): K {\n  let x: K | P | undefined = k;\n  const r = (x ||= p);\n  return r;\n}\n",
            "p",
        ),
    ] {
        rejected(&format!("{K}{body}"), "TS2322", at, NOMINAL_CLASSES);
    }
}

#[test]
fn a_value_no_union_absorbs_into_a_class_is_accepted() {
    accepted(&format!(
        "{K}class L {{\n  x = 2;\n}}\nexport function main(c: boolean, k: K | undefined): number {{\n  const a = [new K(), new K()];\n  const b = c ? new K() : new L();\n  const d = k && {{ x: 1 }};\n  const t: [K, {{ x: number }}] = [new K(), {{ x: 3 }}];\n  const e = c ? {{ x: 1 }} : {{ x: 2 }};\n  const f = [{{ x: 1 }}, {{ x: 2 }}];\n  let g: K | undefined;\n  let h: {{ x: number }} | undefined;\n  [g, h] = [new K(), {{ x: 1 }}];\n  return a.length + b.x + (d?.x ?? 0) + t[1].x + e.x + f.length + (g?.x ?? 0) + (h?.x ?? 0);\n}}\nfunction r(c: boolean): K | {{ x: number }} {{\n  if (c) {{\n    return new K();\n  }}\n  return {{ x: 4 }};\n}}\nfunction s(c: boolean) {{\n  return c ? 1 : 2;\n}}\nexport const u = r(true).x + s(false);\n"
    ));
    // A left of no nullish (`??`) or falsy (`||`) part is the whole's
    // type alone: the right is in no union (`checkBinaryLikeExpression`).
    accepted(&format!(
        "{K}enum E {{\n  A = 1,\n  B,\n}}\nexport function main(k: K, e: E, n: number): number {{\n  const p = k ?? {{ x: 1 }};\n  const q = k || {{ x: 2 }};\n  const v = e ?? n;\n  const w = e || n;\n  return p.x + q.x + v + w;\n}}\n"
    ));
}

#[test]
fn a_value_an_evolving_array_absorbs_is_rejected() {
    // An array declared empty whose type evolves by its writes: its final
    // element type is their union with subtype reduction.
    let source = format!(
        "{K}{LOGGER}class DuckL {{\n  log(): number {{\n    return 1;\n  }}\n}}\nexport function main(ps: {{ x: number }}[]): number {{\n  const a = [];\n  a.push(new K());\n  a.push({{ x: 1 }});\n  const b = [];\n  b.push({{ x: 2 }});\n  b.unshift(new K());\n  const d = [];\n  d[0] = new K();\n  d[1] = {{ x: 3 }};\n  const e = [];\n  e.push(new K(), ...ps);\n  const g = [];\n  g.push(new DuckL() as Logger);\n  const lit = {{ log(): number {{ return 2; }} }};\n  g.push(lit);\n  const ra = a;\n  const rb = b;\n  const rd = d;\n  const re = e;\n  const rg = g;\n  return ra.length + rb.length + rd.length + re.length + rg.length;\n}}\n"
    );
    rejected_with(
        &source,
        &[
            error("TS2322", "{ x: 1 }", NOMINAL_CLASSES),
            error("TS2322", "{ x: 2 }", NOMINAL_CLASSES),
            error("TS2322", "{ x: 3 }", NOMINAL_CLASSES),
            error("TS2322", "...ps", NOMINAL_CLASSES),
            error("TS2322", "lit", NOMINAL_METHOD_INTERFACES),
        ],
    );
    // A write of a union's value: the final type holds its members, each
    // a write's; the absorbed literal is still checked.
    for write in ["kp", "c ? new K() : new P()"] {
        rejected(
            &format!(
                "{K}class P {{\n  y = 1;\n}}\nexport function main(c: boolean, kp: K | string): number {{\n  const xs = [];\n  xs.push({write});\n  xs.push({{ x: 1 }});\n  const r = xs;\n  return r.length;\n}}\n"
            ),
            "TS2322",
            "{ x: 1 }",
            NOMINAL_CLASSES,
        );
    }
    // A variable typed by its assignments, one of them `[]`.
    rejected(
        &format!(
            "{K}export function main(): number {{\n  let xs;\n  xs = [];\n  xs.push(new K());\n  xs.push({{ x: 1 }});\n  const r = xs;\n  return r.length;\n}}\n"
        ),
        "TS2322",
        "{ x: 1 }",
        NOMINAL_CLASSES,
    );
    // An array no read takes whole (`length`, `push` and element writes
    // keep it evolving: `getFinalArrayType` is not asked), and two
    // evolutions of one variable, each read of the writes that reach it,
    // hold nothing at the class's type.
    accepted(&format!(
        "{K}export function main(c: boolean): number {{\n  const a = [];\n  a.push(new K());\n  a.push({{ x: 1 }});\n  a[2] = {{ x: 2 }};\n  let xs;\n  xs = [];\n  xs.push(new K());\n  const one = xs;\n  xs = [];\n  xs.push({{ x: 1, y: 2 }});\n  const two = xs;\n  const ys = [];\n  if (c) {{\n    ys.push(new K());\n    const k: K = ys[0];\n    return k.x + one.length;\n  }}\n  ys.push({{ x: 1, y: 2 }});\n  const p: {{ x: number; y: number }} = ys[0];\n  return a.length + two.length + p.y;\n}}\n"
    ));
    // Writes of one class's instances, and of an array declared with a
    // type, absorb nothing.
    accepted(&format!(
        "{K}export function main(): number {{\n  const f = [];\n  f.push(new K());\n  f.push(new K());\n  const h: (K | {{ x: number }})[] = [];\n  h.push(new K());\n  h.push({{ x: 1 }});\n  return f.length + h.length;\n}}\n"
    ));
}

#[test]
fn a_failed_overload_call_s_combined_parameters_hold_no_value() {
    // The pin combines the failed overloads' parameter types by subtype
    // reduction (`createUnionOfSignaturesForOverloadFailure`): `number`
    // into the empty class `A`. No value is held there; the call's error
    // is the pin's alone (beside the feature's).
    let source = "class A {}\nfunction g(n: number, m: number): number;\nfunction g(a: A): A;\nfunction g(a: unknown, m?: number): unknown {\n  return a;\n}\nexport const r = g(1, 2, 3);\n";
    let (ours, pin) = both(source);
    let call = ("TS2554".to_string(), "3".to_string(), None);
    assert_eq!(seen(source, &pin), std::slice::from_ref(&call));
    assert_eq!(
        seen(source, &ours),
        [
            call,
            error(
                "STC0018",
                "function g(n: number, m: number): number;",
                "feature:overloads"
            )
        ]
    );
}

#[test]
fn a_union_an_inference_makes_holds_no_value() {
    // The candidates of an inference are reduced by subtype
    // (`getCovariantInference`, `getTypeFromInference`): no value is held
    // there; the arguments are related to the instantiated signature.
    for body in [
        "type Elem<T> = T extends [infer U, infer U] ? U : never;\nexport type Y = Elem<[K, { x: number }]>;\n",
        // (A read-only tuple: a mutable one relates its elements invariantly,
        // O-20, PRF-020, D-933.)
        "function mk<T>(): [T, T] {\n  throw new Error(\"none\");\n}\nexport const t: readonly [K, { x: number }] = mk();\n",
    ] {
        accepted(&format!("{K}{body}"));
    }
    // A generic call whose array literals' union (the inferred `T`) is
    // `K[]`: the second argument's own error alone, none at the call.
    rejected(
        &format!(
            "{K}function pick<T>(a: T, b: T): T {{\n  return a;\n}}\nexport const v = pick([new K()], [{{ x: 1 }}]);\n"
        ),
        "TS2322",
        "{ x: 1 }",
        NOMINAL_CLASSES,
    );
    // An overload's candidate inferred and failed (its inferred `T` would
    // absorb the literal); the call resolves to the next, of `unknown`s.
    let source = format!(
        "{K}function f<T>(a: T, b: T, c: string): T;\nfunction f(a: unknown, b: unknown, c: number): unknown;\nfunction f(a: unknown, b: unknown, c: unknown): unknown {{\n  return a;\n}}\nexport const r = f({{ k: new K() }}, {{ k: {{ x: 1 }} }}, 5);\n"
    );
    let (ours, _) = both(&source);
    assert!(
        ours.iter().all(|d| d.rule != Some(NOMINAL_CLASSES)),
        "{ours:#?}"
    );
}

#[test]
fn a_literal_checked_again_is_reported_once_at_itself() {
    // Each check of an object literal makes a new type (an argument of a
    // generic call is checked for its inference and again; an arrow's
    // body; each overload's candidate): one error, at the literal.
    for (body, at) in [
        (
            "function pick2<T>(xs: T[]): T {\n  return xs[0];\n}\nexport const v = pick2([new K(), { x: 1 }]);\n",
            "{ x: 1 }",
        ),
        (
            "function each<T>(xs: T[], f: (t: T) => void): void {}\neach([new K(), { x: 2 }], (t) => {});\n",
            "{ x: 2 }",
        ),
        (
            "export function mk(c: boolean) {\n  const h = () => (c ? new K() : { x: 3 });\n  return h;\n}\n",
            "{ x: 3 }",
        ),
    ] {
        rejected(&format!("{K}{body}"), "TS2322", at, NOMINAL_CLASSES);
    }
    let source = format!(
        "{K}function g(a: K[], b: 0): number;\nfunction g(a: K[], b: 1): number;\nfunction g(a: K[], b: string): number;\nfunction g(a: K[], b: unknown): number {{\n  return 0;\n}}\nexport const r = g([new K(), {{ x: 4 }}], \"a\");\n"
    );
    let (ours, _) = both(&source);
    let rows: Vec<Seen> = seen(&source, &ours)
        .into_iter()
        .filter(|(_, _, row)| *row == Some(NOMINAL_CLASSES))
        .collect();
    assert_eq!(rows, [error("TS2322", "{ x: 4 }", NOMINAL_CLASSES)]);
}

#[test]
fn a_union_its_cache_answers_is_noted_at_each_site() {
    // `c ? u : o` of a union `u` and a type: the pin's cache of a union
    // with another type answers the second (`getUnionTypeEx`); each site
    // is reported.
    rejected_with(
        &format!(
            "{K}type P = {{ x: number }};\nexport function h(u: K | string, c: boolean, o: P) {{\n  const a = c ? u : o;\n  return a;\n}}\nexport function h2(u: K | string, c: boolean, o: P) {{\n  const b = c ? u : o;\n  return b;\n}}\n"
        ),
        &[
            error("TS2322", "o", NOMINAL_CLASSES),
            error("TS2322", "o", NOMINAL_CLASSES),
        ],
    );
}

#[test]
fn a_union_made_where_a_held_union_resolves_a_declaration_is_noted() {
    // A property's initializer whose type is first resolved inside a
    // union that holds no value (the evolving array's final type, of the
    // classes' instances): its own union is noted at it, in either
    // declaration order.
    let run = "export function run(): number {\n  const xs = [];\n  xs.push(new A());\n  xs.push(new B());\n  const r = xs;\n  return r.length;\n}\n";
    let classes = format!(
        "function cond(): boolean {{\n  return true;\n}}\n{K}class A {{\n  p = cond() ? new K() : {{ x: 1 }};\n  a = 1;\n}}\nclass B {{\n  p = new K();\n  b = 1;\n}}\n"
    );
    for source in [format!("{run}{classes}"), format!("{classes}{run}")] {
        rejected(&source, "TS2322", "{ x: 1 }", NOMINAL_CLASSES);
    }
    // A function's return type from its body, resolved first while the
    // held union relates the two classes (a method's, a function's as a
    // property's value, an arrow property's): its union of returns is
    // noted, at the literal where its own check made it first, else where
    // it was resolved (the read, I-784).
    let g = "function g() {\n  if (cond()) {\n    return new K();\n  }\n  return { x: 1 };\n}\n";
    for (function, member) in [
        (
            "",
            "m() {\n    if (cond()) {\n      return new K();\n    }\n    return { x: 1 };\n  }",
        ),
        (g, "m = g;"),
        (
            "",
            "m = () => {\n    if (cond()) {\n      return new K();\n    }\n    return { x: 1 };\n  };",
        ),
    ] {
        let classes = format!(
            "function cond(): boolean {{\n  return true;\n}}\n{K}{function}class A {{\n  {member}\n  a = 1;\n}}\nclass B {{\n  m() {{\n    return new K();\n  }}\n  b = 1;\n}}\n"
        );
        for source in [format!("{run}{classes}"), format!("{classes}{run}")] {
            let (ours, pin) = both(&source);
            assert_eq!(seen(&source, &pin), [], "pin: {source}");
            let seen = seen(&source, &ours);
            assert!(
                matches!(
                    seen.as_slice(),
                    [(code, at, Some(NOMINAL_CLASSES))]
                        if code == "TS2322" && (at == "{ x: 1 }" || at == "xs")
                ),
                "{seen:?}: {source}"
            );
        }
    }
}

#[test]
fn an_evolving_array_s_member_is_reported_at_its_first_write() {
    // Two writes of one value: the first is the operand.
    let source = format!(
        "{K}const o = {{ x: 1, y: 2 }};\nexport function f(): number {{\n  const xs = [];\n  xs.push(o);\n  xs.push(new K());\n  xs.push(o);\n  const ys = xs;\n  return ys.length;\n}}\n"
    );
    let reported = rejected(&source, "TS2322", "o", NOMINAL_CLASSES);
    let first = source.find("xs.push(o)").unwrap() + "xs.push(".len();
    assert_eq!(
        usize::try_from(reported.span.start).unwrap(),
        first,
        "{reported:#?}"
    );
}

#[test]
fn an_evolving_array_s_member_is_reported_at_a_write_of_its_own_type_first() {
    // `P` is written whole (`p`) and in a union (`u`), in either order:
    // it is reported at `p`, `Q` at `u`. The two arrays share one evolving
    // type, so the second takes the first's plan, and places alike.
    let source = format!(
        "{K}type P = {{ x: number; a: number }};\ntype Q = {{ x: number; b: number }};\nexport function f(u: P | Q, p: P): number {{\n  const xs = [];\n  xs.push(new K());\n  xs.push(u);\n  xs.push(p);\n  const r = xs;\n  return r.length;\n}}\nexport function g(u: P | Q, p: P): number {{\n  const ys = [];\n  ys.push(new K());\n  ys.push(p);\n  ys.push(u);\n  const r = ys;\n  return r.length;\n}}\n"
    );
    let (errors, pin) = both(&source);
    assert_eq!(seen(&source, &pin), [], "pin: {source}");
    let placed: Vec<(String, bool)> = seen(&source, &errors)
        .into_iter()
        .zip(&errors)
        .map(|((_, at, _), d)| (at, d.message.starts_with("Type 'P'")))
        .collect();
    let expected: Vec<(String, bool)> = [("u", false), ("p", true), ("p", true), ("u", false)]
        .into_iter()
        .map(|(at, p)| (at.to_string(), p))
        .collect();
    assert_eq!(placed, expected, "{errors:#?}");
}

#[test]
fn a_union_typed_operand_is_reported_once() {
    // An operand of a union's type gives the absorbing union each of its
    // members: one error, at the operand.
    for site in ["[k, u, k]", "c ? u : k"] {
        let source = format!(
            "{K}type U = {{ x: number; a: number }} | {{ x: number; b: number }};\nexport function f(c: boolean, k: K, u: U) {{\n  const r = {site};\n  return r;\n}}\n"
        );
        rejected(&source, "TS2322", "u", NOMINAL_CLASSES);
    }
}

/// A program's text of a function by its name and its operands.
type Form = dyn Fn(&str, &[&str]) -> String;

#[test]
fn a_member_two_union_typed_operands_give_is_placed_alike_in_any_order() {
    const PARAMS: &str = "(c: number, k: K, u1: U1, u2: U2)";
    // `P` is a member of both `U1` and `U2`: whichever owner of the same
    // operand types comes first (its reduction's base scanned at the other), each
    // reports `P` at its `u1` and `Q` at its `u2`, as a walk of it.
    let types = "type P = { x: number; a: number };\ntype Q = { x: number; b: number };\ntype U1 = P | string;\ntype U2 = P | Q;\n";
    let array = |name: &str, operands: &[&str]| {
        format!(
            "export function {name}{PARAMS} {{\n  const r = [{}];\n  return r;\n}}\n",
            operands.join(", ")
        )
    };
    let returns = |name: &str, operands: &[&str]| {
        let mut body = String::new();
        for (at, operand) in operands.iter().enumerate() {
            let _ = writeln!(body, "  if (c === {at}) return {operand};");
        }
        format!("export function {name}{PARAMS} {{\n{body}  return k;\n}}\n")
    };
    let first: &[&str] = &["k", "u1", "u2"];
    let second: &[&str] = &["u2", "k", "u1", "u2", "k"];
    let forms: [&Form; 2] = [&array, &returns];
    for form in forms {
        for (one, other) in [(first, second), (second, first)] {
            let source = format!("{K}{types}{}{}", form("f", one), form("g", other));
            let errors = ours(&source);
            let placed: Vec<(String, bool)> = seen(&source, &errors)
                .into_iter()
                .zip(&errors)
                .map(|((_, at, _), d)| (at, d.message.starts_with("Type 'P'")))
                .collect();
            // (Each owner's first `u1` and first `u2`, in source order.)
            let expected: Vec<(String, bool)> = [one, other]
                .iter()
                .flat_map(|operands| {
                    operands
                        .iter()
                        .filter(|o| o.starts_with('u'))
                        .scan(Vec::new(), |met: &mut Vec<&str>, o| {
                            let fresh = !met.contains(o);
                            met.push(o);
                            Some(fresh.then(|| (o.to_string(), *o == "u1")))
                        })
                        .flatten()
                        .collect::<Vec<_>>()
                })
                .collect();
            assert_eq!(placed, expected, "{source}\n{errors:#?}");
        }
    }
}

#[test]
fn a_member_of_an_operand_s_own_type_is_reported_there_at_each_site_of_a_reduction() {
    // `P` is an operand's own type (`p`) and a member of `u`'s union: it
    // is reported at `p`, `Q` at `u`, at the first site and at a later
    // one of the reduction (the same union types, its operands in another
    // order and with another literal).
    let source = format!(
        "{K}type P = {{ x: number; a: number }};\ntype Q = {{ x: number; b: number }};\nexport function f(k: K, p: P, u: P | Q) {{\n  const r = [k, p, u, 1];\n  return r;\n}}\nexport function g(k: K, p: P, u: P | Q) {{\n  const r = [u, \"s\", k, p];\n  return r;\n}}\n"
    );
    let (errors, pin) = both(&source);
    assert_eq!(seen(&source, &pin), [], "pin: {source}");
    let placed: Vec<(String, bool)> = seen(&source, &errors)
        .into_iter()
        .zip(&errors)
        .map(|((_, at, _), d)| (at, d.message.starts_with("Type 'P'")))
        .collect();
    let expected: Vec<(String, bool)> = [("p", true), ("u", false), ("u", false), ("p", true)]
        .into_iter()
        .map(|(at, p)| (at.to_string(), p))
        .collect();
    assert_eq!(placed, expected, "{errors:#?}");
}

#[test]
fn a_member_is_placed_by_the_site_s_union_types_whatever_unions_other_sites_had() {
    // `h`'s `U3` has `P` and `Q` too, and its site comes first: the
    // reduction's base has three unions with `P`, more than `f` and `g`
    // have, so their sites find `P`'s first union by their own (`U1`),
    // and each reports `P` at `u1`, `Q` at `u2`, as a walk of it.
    let source = format!(
        "{K}type P = {{ x: number; a: number }};\ntype Q = {{ x: number; b: number }};\ntype U1 = P | string;\ntype U2 = P | Q;\ntype U3 = P | Q | string;\nexport function h(k: K, u3: U3) {{\n  const r = [k, u3];\n  return r;\n}}\nexport function f(k: K, u1: U1, u2: U2) {{\n  const r = [k, u1, u2];\n  return r;\n}}\nexport function g(k: K, u2: U2, u1: U1) {{\n  const r = [u2, k, u1];\n  return r;\n}}\n"
    );
    let (errors, pin) = both(&source);
    assert_eq!(seen(&source, &pin), [], "pin: {source}");
    let placed: Vec<(String, bool)> = seen(&source, &errors)
        .into_iter()
        .zip(&errors)
        .map(|((_, at, _), d)| (at, d.message.starts_with("Type 'P'")))
        .collect();
    let (first, rest) = placed.split_first().unwrap();
    assert_eq!(first.0, "u3", "{errors:#?}");
    let expected: Vec<(String, bool)> = [("u1", true), ("u2", false), ("u2", false), ("u1", true)]
        .into_iter()
        .map(|(at, p)| (at.to_string(), p))
        .collect();
    assert_eq!(rest, expected, "{errors:#?}");
}

#[test]
fn a_member_no_operand_of_a_logical_operator_gives_is_reported_at_its_left_at_each_site() {
    // `P` is no member of `v`'s union, `Q` and `R` are: `P` is reported at
    // the left `x`, `Q` or `R` at `v`, at both sites of the reduction (the
    // second takes the first's finding that `v`'s union lacks a member).
    let source = format!(
        "{K}type P = {{ x: number; a: number }};\ntype Q = {{ x: number; b: number }};\ntype R = {{ x: number; c: number }};\ntype V = Q | R;\nexport function f(x: K | P | undefined, v: V) {{\n  const a = x ?? v;\n  return a;\n}}\nexport function g(x: K | P | undefined, v: V) {{\n  const a = x ?? v;\n  return a;\n}}\n"
    );
    let (errors, pin) = both(&source);
    assert_eq!(seen(&source, &pin), [], "pin: {source}");
    let placed: Vec<(String, bool)> = seen(&source, &errors)
        .into_iter()
        .zip(&errors)
        .map(|((_, at, _), d)| (at, d.message.starts_with("Type 'P'")))
        .collect();
    let expected: Vec<(String, bool)> = [("x", true), ("v", false), ("x", true), ("v", false)]
        .into_iter()
        .map(|(at, p)| (at.to_string(), p))
        .collect();
    assert_eq!(placed, expected, "{errors:#?}");
}

#[test]
fn a_member_is_placed_by_a_walk_where_no_one_union_type_has_every_member() {
    // `f`'s two unions have one member each, neither every member of its
    // reduction: together they have them all (found by a walk of its
    // members), `P` reported at `c`, `Q` at `d`, nothing at the node.
    // `g`'s have as many members as its reduction, `Q` twice, but not `S`,
    // an operand's own type: `S` is reported at `s`, `P` at `a` (with `Q`,
    // `a`'s union's first), and no member at the node. Each as a walk of
    // it.
    let source = format!(
        "{K}type P = {{ x: number; a: number }};\ntype Q = {{ x: number; b: number }};\ntype S = {{ x: number; c: number }};\ntype C = P | string;\ntype D = Q | number;\ntype A = P | Q;\ntype B = Q | string;\nexport function f(k: K, c: C, d: D) {{\n  const r = [k, c, d];\n  return r;\n}}\nexport function g(k: K, a: A, b: B, s: S) {{\n  const r = [k, a, b, s];\n  return r;\n}}\n"
    );
    let (errors, pin) = both(&source);
    assert_eq!(seen(&source, &pin), [], "pin: {source}");
    let placed: Vec<(String, String)> = seen(&source, &errors)
        .into_iter()
        .zip(&errors)
        .map(|((_, at, _), d)| (at, d.message.chars().skip(6).take(1).collect()))
        .collect();
    let expected: Vec<(String, String)> = [("c", "P"), ("d", "Q"), ("a", "P"), ("s", "S")]
        .into_iter()
        .map(|(at, member)| (at.to_string(), member.to_string()))
        .collect();
    assert_eq!(placed, expected, "{errors:#?}");
}

#[test]
fn a_member_one_site_checks_at_its_own_operand_is_checked_at_another_s_left() {
    // `R` is `f`'s operand's own type (reported at `r`) and none of `g`'s
    // (reported at its left `x`): both sites of one reduction and one list
    // of union types (none), in either order, as a walk of each.
    let f = "export function f(x: K | undefined, r: R) {\n  return x ?? r;\n}\n";
    let g = "export function g(x: K | R | undefined, k: K) {\n  return x ?? k;\n}\n";
    for (first, second, expected) in [(f, g, ["r", "x"]), (g, f, ["x", "r"])] {
        let source = format!("{K}type R = {{ x: number; r: number }};\n{first}{second}");
        let (errors, pin) = both(&source);
        assert_eq!(seen(&source, &pin), [], "pin: {source}");
        let placed: Vec<(String, bool)> = seen(&source, &errors)
            .into_iter()
            .zip(&errors)
            .map(|((_, at, _), d)| (at, d.message.starts_with("Type 'R'")))
            .collect();
        let expected: Vec<(String, bool)> = expected
            .into_iter()
            .map(|at| (at.to_string(), true))
            .collect();
        assert_eq!(placed, expected, "{source}\n{errors:#?}");
    }
}

#[test]
fn a_member_whose_pair_a_cached_failure_left_undecided_is_reported_once_per_operand() {
    // `C`'s base expression resolves `P`'s relation to `O` (row
    // `empty-object-type`'s TS2345), so the strict caches hold
    // `Partial<C>` against `object` undecided:
    // each `X{i}` absorbed into `Y` is decided as the file's check ends,
    // once, and each site reports its first member at `g()`, one error per
    // operand and union, as a walk of it.
    let mut source = String::from(
        "function mk(x: unknown) {\n  return class {};\n}\ntype O = { p: object };\nfunction f(x: O): number {\n  return 1;\n}\ntype P = { p: Partial<C> };\nclass C extends mk(f(null as unknown as P)) {}\ntype Y = { q: O };\n",
    );
    for i in 0..3 {
        let _ = writeln!(source, "type X{i} = {{ q: P; t{i}: number }};");
    }
    source.push_str("type V = Y | X0 | X1 | X2;\ndeclare function g(): V;\ndeclare const c: boolean;\ndeclare const y: Y;\n");
    for s in 0..2 {
        let _ = writeln!(
            source,
            "export function s{s}() {{\n  return c ? g() : y;\n}}"
        );
    }
    let (errors, pin) = both(&source);
    assert_eq!(seen(&source, &pin), [], "pin: {source}");
    // (Row `empty-object-type`'s TS2345 at the base expression's argument
    // and TS2322 at each absorbed `X0`; the syntax gate's codes aside.)
    let placed: Vec<(String, String, bool)> = seen(&source, &errors)
        .into_iter()
        .zip(&errors)
        .filter(|((code, _, _), _)| code.starts_with("TS2"))
        .map(|((code, at, _), d)| (code, at, d.message.starts_with("Type 'X0'")))
        .collect();
    let expected: Vec<(String, String, bool)> = [
        ("TS2345", "null as unknown as P", false),
        ("TS2322", "g()", true),
        ("TS2322", "g()", true),
    ]
    .into_iter()
    .map(|(code, at, x0)| (code.to_string(), at.to_string(), x0))
    .collect();
    assert_eq!(placed, expected, "{errors:#?}");
}

#[test]
fn a_hole_is_no_absorbed_operand() {
    // A hole is no operand (row `array-holes`' error).
    let (ours, _) = both(&format!("{K}export const b = [new K(), , {{ x: 1 }}];\n"));
    let rows: Vec<Option<&str>> = ours.iter().map(|d| d.rule).collect();
    assert_eq!(
        rows,
        [Some(NOMINAL_CLASSES), Some("array-holes")],
        "{ours:#?}"
    );
}

#[test]
fn a_constructor_s_return_is_the_pin_s_site_alone() {
    // The pin relates a constructor's returned value to the class's
    // instance type (site 1): one error, no absorbed site beside it.
    rejected(
        "class C {\n  x = 1;\n  constructor() {\n    return { x: 2 };\n  }\n}\n",
        "TS2322",
        "return",
        NOMINAL_CLASSES,
    );
    // A bare `return` is no operand.
    accepted(&format!(
        "{K}function f(c: boolean) {{\n  if (c) {{\n    return;\n  }}\n  return new K();\n}}\nexport const v = f(true);\n"
    ));
}

#[test]
fn a_value_absorbed_into_an_interface_with_a_method_is_rejected() {
    rejected(
        &format!(
            "{LOGGER}class DuckL {{\n  log(): number {{\n    return 1;\n  }}\n}}\nconst lit = {{ log(): number {{ return 2; }} }};\nconst a = [new DuckL() as Logger, lit];\n"
        ),
        "TS2322",
        "lit",
        NOMINAL_METHOD_INTERFACES,
    );
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn many_values_at_the_classes_of_a_chain_are_checked_in_linear_time() {
    // A chain of 30 classes, each extending the one before, and many
    // values of the last held at each class of the chain and a plain
    // object at each: each pair walks the chain once, and the strict cache
    // answers a pair met again. (A long chain itself costs the lowering
    // more than linear time, I-361.)
    let time = |count: usize| {
        let mut source = String::from("class C0 {\n  x = 0;\n}\n");
        for i in 1..30 {
            let _ = writeln!(source, "class C{i} extends C{} {{}}", i - 1);
        }
        for i in 0..count {
            let _ = writeln!(source, "const a{i}: C{} = new C29();", i % 30);
            let _ = writeln!(source, "const p{i}: C{} = {{ x: {i} }};", i % 30);
        }
        timed(&source, |ours| {
            assert_eq!(ours.len(), count, "{:#?}", ours.first());
        })
    };
    let small = time(500);
    let large = time(4_000);
    assert!(
        large < small * 16 + Duration::from_millis(100),
        "{small:?} {large:?}"
    );
}

#[test]
fn many_evolving_arrays_of_many_shapes_are_checked_in_linear_time() {
    // Functions each with an array declared empty, written values of many
    // shapes and read whole: the pin's subtype reduction makes each final
    // type once, and the check reads its dropped members against the
    // writes' index, made once per file (a plain object's members absorbed
    // into another plain object: no error).
    let time = |functions: usize| {
        let mut source = String::new();
        for f in 0..functions {
            let _ = writeln!(
                source,
                "export function f{f}(): number {{\n  const xs = [];\n  xs.push({{ x: 0 }});"
            );
            for j in 0..150 {
                let _ = writeln!(source, "  xs.push({{ x: {j}, p{j}: 1 }});");
            }
            source.push_str("  const r = xs;\n  return r.length;\n}\n");
        }
        timed(&source, |ours| {
            assert!(ours.is_empty(), "{:#?}", ours.first());
        })
    };
    let small = time(4);
    let large = time(32);
    assert!(
        large < small * 16 + Duration::from_millis(100),
        "{small:?} {large:?}"
    );
}

#[test]
fn many_evolving_arrays_of_one_final_type_are_checked_in_linear_time() {
    // Functions each with an array declared empty whose final type is
    // the same `{ x: number }[]` (a parameter's value written first): each
    // read checks its own array's element type alone, noted at the read.
    let time = |functions: usize| {
        let mut source = String::new();
        for f in 0..functions {
            let _ = writeln!(
                source,
                "export function f{f}(base: {{ x: number }}): number {{\n  const xs = [];\n  xs.push(base);\n  xs.push({{ x: {f}, p: 1 }});\n  const r = xs;\n  return r.length;\n}}"
            );
        }
        timed(&source, |ours| {
            assert!(ours.is_empty(), "{:#?}", ours.first());
        })
    };
    // (Round 2's quadratic took 8.6 s at 16,000 functions: 64 times
    // 2,000's, where a linear check takes 8 times.)
    let small = time(2_000);
    let large = time(16_000);
    assert!(
        large < small * 16 + Duration::from_millis(100),
        "{small:?} {large:?}"
    );
}

#[test]
fn a_long_array_literal_is_checked_in_linear_time() {
    // An array literal of many elements: each element is one site.
    let time = |count: usize| {
        let mut source = String::from(K);
        source.push_str("const a = [new K()");
        for i in 0..count {
            let _ = write!(source, ", new K(), {{ x: {i} }}");
        }
        source.push_str("];\n");
        timed(&source, |ours| {
            assert_eq!(ours.len(), count, "{:#?}", ours.first());
        })
    };
    let small = time(500);
    let large = time(4_000);
    assert!(
        large < small * 16 + Duration::from_millis(100),
        "{small:?} {large:?}"
    );
}
