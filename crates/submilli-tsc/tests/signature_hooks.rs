//! The signature rows of the strict check (PRF-018, D-918): in `submilli`
//! mode a method's parameters are compared contravariantly where the pin
//! compares them both ways (`method-parameter-variance`, O-23), a
//! callback's result covariantly where the pin compares it both ways
//! (`callback-return-variance`, O-24), and a function type of a rest
//! parameter is satisfied only by a function of a rest parameter of the
//! same arity (`rest-and-overrides`, O-35); an override declares every
//! parameter of the method it overrides (STC0074, the same row, a rule
//! after the check). `pin` mode is TypeScript's.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{PackageDeclaration, ScriptRequest};
use submilli_tsc::diagnostic::Diagnostic;

const METHOD_PARAMETER_VARIANCE: &str = "method-parameter-variance";
const CALLBACK_RETURN_VARIANCE: &str = "callback-return-variance";
const REST_AND_OVERRIDES: &str = "rest-and-overrides";
const CAST_CALL_MISSING_ARGUMENT: &str = "cast-call-missing-argument";
const NOMINAL_ENUMS: &str = "nominal-enums";
const ARRAY_INVARIANCE: &str = "array-invariance";

const ANIMALS: &str = "interface Animal {\n  name: string;\n}\ninterface Dog extends Animal {\n  bark(): string;\n}\n";

fn request_parts() -> [Vec<PackageDeclaration>; 3] {
    common::runtime_groups()
}

/// The product's structured diagnostics of `source` and the pin's of the
/// same program, with the time each check took.
fn timed(source: &str) -> ((Vec<Diagnostic>, Duration), (Vec<Diagnostic>, Duration)) {
    let [prelude, host, stdlib] = request_parts();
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

fn both(source: &str) -> (Vec<Diagnostic>, Vec<Diagnostic>) {
    let ((ours, _), (pin, _)) = timed(source);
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

fn error(code: &str, at: &str, row: &'static str) -> Seen {
    (code.to_string(), at.to_string(), Some(row))
}

/// The `submilli` diagnostics of `source` but the lowering's planned
/// refusals (STC0025) and the rows of [`common::is_class_declarations`],
/// where the pin reports nothing; with the
/// diagnostics themselves.
fn sites(source: &str) -> (Vec<Seen>, Vec<Diagnostic>) {
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &pin), [], "pin: {source}");
    let ours: Vec<Diagnostic> = ours
        .into_iter()
        .filter(|diagnostic| {
            !common::is_lowerings(diagnostic.rule)
                && !common::is_class_declarations(diagnostic.rule)
        })
        .collect();
    (seen(source, &ours), ours)
}

/// Asserts that `source` has no diagnostic in `pin` mode, and none but
/// the lowering's planned refusals in `submilli` mode.
fn accepted(source: &str) {
    assert_eq!(sites(source).0, [], "{source}");
}

/// The messages of `diagnostic`'s chain, the head's first.
fn chain(diagnostic: &Diagnostic) -> Vec<String> {
    std::iter::once(diagnostic.message.clone())
        .chain(diagnostic.chain.iter().map(|link| link.message.clone()))
        .collect()
}

// ---------------------------------------------------------------------
// method-parameter-variance (O-23)
// ---------------------------------------------------------------------

#[test]
fn a_method_whose_parameter_is_narrower_is_rejected() {
    // I-398: TypeScript compares a method's parameters both ways, so `i.m(5)`
    // would give `C.m` a number.
    let source = "interface I {\n  m(x: string | number): number;\n}\nclass C {\n  m(x: string): number {\n    return x.length;\n  }\n}\nexport const i: I = new C();\n";
    let (found, diagnostics) = sites(source);
    assert_eq!(found, [error("TS2322", "i", METHOD_PARAMETER_VARIANCE)]);
    assert!(
        chain(&diagnostics[0])
            .iter()
            .any(|link| link == "Types of parameters 'x' and 'x' are incompatible."),
        "{:?}",
        chain(&diagnostics[0])
    );
    // A method of an object type's, a `this` parameter, a class's
    // constructor (`typeof P`, of a `Constructor` declaration), and a
    // method of the class's base (TS2416 at the member).
    for (program, code, at) in [
        (
            "type T = {\n  m(x: string | number): void;\n};\nfunction mk(): { m(x: string): void } {\n  return { m(x: string): void {} };\n}\nexport const o: T = mk();\n",
            "TS2322",
            "o",
        ),
        (
            // (A type alias: a plain object at an interface with a method
            // is row `nominal-method-interfaces`' first, O-32.)
            "type T = {\n  m(this: { a: string | number }): void;\n};\nfunction mk(): { m(this: { a: string }): void } {\n  return { m(this: { a: string }): void {} };\n}\nexport const t: T = mk();\n",
            "TS2322",
            "t",
        ),
        (
            "class P {\n  constructor(x: string | number) {}\n}\nclass Q extends P {\n  constructor(x: string) {\n    super(x);\n  }\n}\nexport const k: typeof P = Q;\n",
            "TS2322",
            "k",
        ),
        (
            "class B {\n  m(x: string | number): number {\n    return 1;\n  }\n}\nclass D extends B {\n  override m(x: string): number {\n    return x.length;\n  }\n}\n",
            "TS2416",
            "m",
        ),
    ] {
        // (A class's value is the `class-values` feature's, STC0058.)
        let found: Vec<Seen> = sites(program)
            .0
            .into_iter()
            .filter(|(_, _, rule)| *rule != Some("feature:class-values"))
            .collect();
        assert_eq!(
            found,
            [error(code, at, METHOD_PARAMETER_VARIANCE)],
            "{program}"
        );
    }
}

#[test]
fn a_method_whose_parameter_is_as_wide_or_wider_is_accepted() {
    accepted(
        "interface I {\n  m(x: string): number;\n}\nclass C {\n  m(x: string | number): number {\n    return 1;\n  }\n}\nclass E {\n  m(x: string): number {\n    return x.length;\n  }\n}\nexport const i: I = new C();\nexport const j: I = new E();\n",
    );
}

#[test]
fn a_generic_type_the_program_declares_is_related_by_its_members() {
    // The pin relates `Box<Dog>` to `Box<Animal>` by `Box`'s variances,
    // which it measured with the method's parameter both ways: the strict
    // check relates the members, a class's, an interface's and an alias's.
    // (`Box`'s field is a read-only array: a mutable one is invariant,
    // O-20, PRF-020, D-933.)
    for (declaration, ty) in [
        (
            "class Box<T> {\n  readonly items: readonly T[] = [];\n  put(x: T): void {\n    console.log(this.items.length, x);\n  }\n}\n",
            "Box",
        ),
        ("interface Sink<T> {\n  put(x: T): void;\n}\n", "Sink"),
        ("type Put<T> = {\n  put(x: T): void;\n};\n", "Put"),
    ] {
        let source = format!(
            "{ANIMALS}{declaration}export function f(b: {ty}<Dog>): {ty}<Animal> {{\n  return b;\n}}\n"
        );
        assert_eq!(
            sites(&source).0,
            [error("TS2322", "return", METHOD_PARAMETER_VARIANCE)],
            "{source}"
        );
        // Contravariantly it holds, where the type has no field of `T`.
        if ty != "Box" {
            accepted(&format!(
                "{ANIMALS}{declaration}export function f(b: {ty}<Animal>): {ty}<Dog> {{\n  return b;\n}}\n"
            ));
        }
    }
}

#[test]
fn a_method_the_global_scope_declares_keeps_typescripts_comparison() {
    // The prelude's read-only containers keep the pin's variances and
    // their methods' parameters both ways (`ReadonlySet`'s `has(value:
    // T)`); its mutable ones relate their elements invariantly, row
    // `array-invariance` (O-20, PRF-020, D-933), not this row.
    accepted(&format!(
        "{ANIMALS}export function f(a: readonly Dog[]): readonly Animal[] {{\n  return a;\n}}\nexport function g(m: ReadonlyMap<string, Dog>): ReadonlyMap<string, Animal> {{\n  return m;\n}}\nexport function h(s: ReadonlySet<Dog>): ReadonlySet<Animal> {{\n  return s;\n}}\n"
    ));
    let program = format!(
        "{ANIMALS}export function f(a: Dog[]): Animal[] {{\n  return a;\n}}\nexport function g(m: Map<string, Dog>): Map<string, Animal> {{\n  return m;\n}}\nexport function h(s: Set<Dog>): Set<Animal> {{\n  return s;\n}}\n"
    );
    let at = error("TS2322", "return", ARRAY_INVARIANCE);
    assert_eq!(sites(&program).0, [at.clone(), at.clone(), at], "{program}");
}

// ---------------------------------------------------------------------
// callback-return-variance (O-24)
// ---------------------------------------------------------------------

#[test]
fn a_callbacks_result_is_compared_covariantly() {
    // `C.on` calls its callback for a `Dog`; at `T` it may be given one
    // that gives an `Animal`.
    let source = format!(
        "{ANIMALS}interface T {{\n  on(cb: () => Animal): void;\n}}\nclass C {{\n  on(cb: () => Dog): void {{\n    cb().bark();\n  }}\n}}\nexport const t: T = new C();\n"
    );
    assert_eq!(
        sites(&source).0,
        [error("TS2322", "t", CALLBACK_RETURN_VARIANCE)],
        "{source}"
    );
    accepted(&format!(
        "{ANIMALS}interface T {{\n  on(cb: () => Dog): void;\n}}\nclass C {{\n  on(cb: () => Animal): void {{}}\n}}\nexport const t: T = new C();\n"
    ));
}

/// `Ps` at `Pt` fails (its `extra`), `Pt` at `Ps` holds only by a method's
/// parameters compared both ways: the strict try of the pin's other
/// direction fails by a hook nested in it, the pin's holds.
const NESTED: &str = "interface Pt {\n  m(x: string | number): void;\n}\ninterface Ps {\n  m(x: string): void;\n  extra: number;\n}\n";

#[test]
fn a_method_whose_parameter_holds_only_by_a_nested_hook_is_rejected() {
    // The pin's other try (`Ps` at `Pt`) holds in the pin's relation and
    // fails in the strict one by `m`'s parameter (O-23 again) or an enum
    // (O-31): the failure is still the row's.
    for (program, code, at, row) in [
        (
            format!("{NESTED}interface Target {{\n  take(p: Pt): void;\n}}\nclass Src {{\n  take(p: Ps): void {{\n    console.log(p.extra.toFixed());\n  }}\n}}\nexport const t: Target = new Src();\n"),
            "TS2322",
            "t",
            METHOD_PARAMETER_VARIANCE,
        ),
        (
            format!("{NESTED}interface Target {{\n  take(this: Pt): void;\n}}\nclass Src {{\n  take(this: Ps): void {{\n    console.log(this.extra.toFixed());\n  }}\n}}\nexport const t: Target = new Src();\n"),
            "TS2322",
            "t",
            METHOD_PARAMETER_VARIANCE,
        ),
        (
            format!("{NESTED}class Base {{\n  take(p: Pt): void {{}}\n}}\nexport class Derived extends Base {{\n  override take(p: Ps): void {{\n    console.log(p.extra.toFixed());\n  }}\n}}\n"),
            "TS2416",
            "take",
            METHOD_PARAMETER_VARIANCE,
        ),
        (
            "enum E {\n  A = 1,\n}\ninterface Pt {\n  v: E;\n}\ninterface Ps {\n  v: number;\n  extra: number;\n}\ninterface Target {\n  take(p: Pt): void;\n}\nclass Src {\n  take(p: Ps): void {\n    console.log(p.extra.toFixed());\n  }\n}\nexport const t: Target = new Src();\n".to_string(),
            "TS2322",
            "t",
            METHOD_PARAMETER_VARIANCE,
        ),
        (
            "interface A {\n  m(x: string | number): void;\n}\ninterface B {\n  m(x: string): void;\n  extra: number;\n}\ninterface T {\n  on(cb: () => A): void;\n}\nclass C {\n  on(cb: () => B): void {\n    console.log(cb().extra.toFixed());\n  }\n}\nexport const t: T = new C();\n".to_string(),
            "TS2322",
            "t",
            CALLBACK_RETURN_VARIANCE,
        ),
    ] {
        assert_eq!(sites(&program).0, [error(code, at, row)], "{program}");
    }
    // `Ps`'s `m` of the wider parameter: `Pt` and `Ps` relate one way, and
    // the method's parameter is plainly narrower.
    let program = "interface Pt {\n  m(x: string | number): void;\n}\ninterface Ps {\n  m(x: string | number): void;\n  extra: number;\n}\ninterface Target {\n  take(p: Pt): void;\n}\nclass Src {\n  take(p: Ps): void {}\n}\nexport const t: Target = new Src();\n";
    assert_eq!(
        sites(program).0,
        [error("TS2322", "t", METHOD_PARAMETER_VARIANCE)],
        "{program}"
    );
}

// ---------------------------------------------------------------------
// rest-and-overrides (O-35): rest function types
// ---------------------------------------------------------------------

#[test]
fn a_function_of_fixed_parameters_at_a_rest_type_is_rejected() {
    for (program, reason) in [
        (
            "const a = (x: number, y?: number): number => x;\nexport const h: (x: number, ...ys: number[]) => number = a;\n",
            "Source provides no match for variadic element at position 1 in target.",
        ),
        (
            "const r = (...xs: number[]): number => xs.length;\nexport const h: (x: number, ...ys: number[]) => number = r;\n",
            "Variadic element at position 0 in source does not match element at position 1 in target.",
        ),
        (
            "function id<T>(x: T): T {\n  return x;\n}\nexport const f: (...xs: number[]) => number = id;\n",
            "Source provides no match for variadic element at position 0 in target.",
        ),
        (
            "const p = (a: number, b: string): number => a;\nexport const t: (...args: [number, string]) => number = p;\n",
            "Source provides no match for variadic element at position 0 in target.",
        ),
    ] {
        let (found, diagnostics) = sites(program);
        assert_eq!(
            found,
            [error("TS2322", found_at(program), REST_AND_OVERRIDES)],
            "{program}"
        );
        assert!(
            chain(&diagnostics[0]).iter().any(|link| link == reason),
            "{program}\n{:?}",
            chain(&diagnostics[0])
        );
    }
    // A top signature (TypeScript's type of any function), a construct
    // signature, and a callback's parameter.
    for (program, at) in [
        (
            "export const top: (...a: never[]) => unknown = (x: number): number => x;\n",
            "top",
        ),
        (
            "class K {\n  constructor(a: number) {}\n}\nexport const ctor: new (...a: number[]) => K = K;\n",
            "ctor",
        ),
        (
            "export const cb: (f: (a: number) => void) => void = (f: (...xs: number[]) => void): void => f(1, 2);\n",
            "cb",
        ),
    ] {
        // (A class's construct signature as a value is also the class-values
        // feature's.)
        let found: Vec<Seen> = sites(program)
            .0
            .into_iter()
            .filter(|(_, _, row)| *row != Some("feature:class-values"))
            .collect();
        assert_eq!(
            found,
            [error("TS2322", at, REST_AND_OVERRIDES)],
            "{program}"
        );
    }
    accepted(
        "export const top: (...a: never[]) => unknown = (...xs: number[]): number => xs.length;\n",
    );
    // The prelude's top signature, `ReturnType`'s and `Parameters`'
    // constraint, keeps TypeScript's answer.
    accepted(
        "function f(a: number, b: string): number {\n  return a;\n}\nexport const r: ReturnType<typeof f> = 1;\nexport const p: Parameters<typeof f>[0] = 2;\n",
    );
    // So does the program's own alias of it, a constraint of an alias's
    // type parameter: an alias calls nothing through it (PRF-018's review,
    // round 2). A generic function's type argument is a site: its code
    // calls through the constraint.
    accepted(
        "type Fn = (...args: never[]) => unknown;\ntype Result<T extends Fn> = T extends (...args: never[]) => infer R ? R : never;\nfunction parse(text: string): number {\n  return text.length;\n}\nexport const r: Result<typeof parse> = parse(\"abc\");\n",
    );
    let program = "type Fn = (...args: never[]) => unknown;\nfunction run<T extends Fn>(f: T): number {\n  return 0;\n}\nfunction parse(text: string): number {\n  return text.length;\n}\nexport const r = run<typeof parse>(parse);\n";
    assert_eq!(
        sites(program).0,
        [error("TS2344", "typeof parse", REST_AND_OVERRIDES)],
        "{program}"
    );
    // So is a class's or an interface's, in a type or a heritage clause.
    let program = "type Fn = (...args: never[]) => unknown;\nfunction parse(text: string): number {\n  return text.length;\n}\ninterface Box<T extends Fn> {\n  f: T;\n}\nexport class C<T extends Fn> {\n  constructor(readonly f: T) {}\n}\nexport const b: Box<typeof parse> = { f: parse };\nexport class D extends C<typeof parse> {}\n";
    assert_eq!(
        sites(program).0,
        [
            error("TS2344", "typeof parse", REST_AND_OVERRIDES),
            error("TS2344", "typeof parse", REST_AND_OVERRIDES),
        ],
        "{program}"
    );
    // A closure written for the type: its parameters are fixed.
    let program = "export const t: (...args: [number, string]) => number = (a, b) => a;\n";
    assert_eq!(
        sites(program).0,
        [error("TS2322", "t", REST_AND_OVERRIDES)],
        "{program}"
    );
    // An argument.
    let program = "function call(f: (...xs: number[]) => number): number {\n  return f(1, 2);\n}\nexport const n = call((x: number): number => x);\n";
    assert_eq!(
        sites(program).0,
        [error(
            "TS2345",
            "(x: number): number => x",
            REST_AND_OVERRIDES
        )],
        "{program}"
    );
}

/// The name the first `export const` of `program` declares.
fn found_at(program: &str) -> &str {
    let from = program.find("export const ").unwrap() + "export const ".len();
    let rest = &program[from..];
    &rest[..rest.find(':').unwrap()]
}

#[test]
fn a_function_of_a_rest_parameter_of_the_same_arity_is_accepted() {
    // As many declared parameters, the last a rest, of whatever type: an
    // array's, a tuple's, a type parameter's instance. (`B`'s constraint
    // is a read-only array: `number[]` at `unknown[]` is invariant, O-20,
    // PRF-020, D-933.)
    accepted(
        "const r = (x: number, ...xs: number[]): number => x + xs.length;\nexport const h: (x: number, ...ys: number[]) => number = r;\nconst s = (...xs: number[]): number => xs.length;\nexport const fixed: (x: number) => number = s;\nexport const plain: (x: number) => number = (x: number): number => x;\nconst q = (...args: [number, number]): number => args[0];\nexport const w: (...xs: number[]) => number = q;\nexport const t: (...args: [number, number]) => number = s;\nfunction outer<B extends readonly unknown[]>(g: (s: string, ...xs: B) => number, s: string, ...args: B): number {\n  return g(s, ...args);\n}\nexport const o = outer((s: string, ...xs: number[]): number => xs.length, \"a\", 1, 2);\nexport const n = outer<number[]>((s: string, ...xs: number[]): number => xs.length, \"a\", 1);\n",
    );
}

#[test]
fn a_rest_function_of_other_declared_parameters_is_rejected() {
    // A split function at a variadic tuple's rest of the same type
    // parameter: two declared parameters where the type declares one.
    let program = "export function outer<B extends unknown[]>(g: (s: string, ...xs: B) => number): number {\n  const k: (...a: [string, ...B]) => number = g;\n  return k(\"a\", ...([] as unknown as B));\n}\n";
    assert_eq!(
        sites(program).0,
        [error("TS2322", "k", REST_AND_OVERRIDES)],
        "{program}"
    );
    // A rest function at a type whose rest is a tuple's, after one more
    // parameter, and a fixed function at a rest of an empty tuple.
    let program = "function ap<A extends unknown[]>(f: (s: string, ...a: A) => number, ...a: A): number {\n  return f(\"t\", ...a);\n}\nexport const m = ap((...xs: (string | number)[]): number => xs.length, 1);\nexport const e = ap((s: string): number => s.length);\n";
    assert_eq!(
        sites(program).0,
        [
            error(
                "TS2345",
                "(...xs: (string | number)[]): number => xs.length",
                REST_AND_OVERRIDES
            ),
            error(
                "TS2345",
                "(s: string): number => s.length",
                REST_AND_OVERRIDES
            ),
        ],
        "{program}"
    );
}

// ---------------------------------------------------------------------
// rest-and-overrides (O-35): overrides (STC0074)
// ---------------------------------------------------------------------

fn override_error(kind: &str, member: &str, count: &str, base: &str, base_count: &str) -> String {
    format!(
        "The {kind} '{member}' declares {count} where '{base}', which it overrides, declares {base_count}; this language profile requires an override to declare every parameter of the member it overrides."
    )
}

#[test]
fn a_parameter_dropped_over_the_prelude_and_taken_back_is_typescripts() {
    // The prelude declares no class's method, so the rule does not ask an
    // instance's method that overrides it. (A class below that takes the parameter back at another type
    // is TypeScript's: row `retaken-override-parameter`, `Dropped` (D-2208).)
    for member in [
        "  toString(): string {\n    return \"plain\";\n  }\n",
        "  toString(options?: Temporal.PlainDateToStringOptions): string {\n    return super.toString(options);\n  }\n",
    ] {
        let source = format!("class Plain extends Temporal.PlainDate {{\n{member}}}\n");
        accepted(&source);
    }
    let source = "class Plain extends Temporal.PlainDate {\n  toString(): string {\n    return \"plain\";\n  }\n}\nclass Padded extends Plain {\n  toString(pad?: number): string {\n    return `${pad}`;\n  }\n}\nconst p: Plain = new Padded(2024, 1, 2);\nconst d: Temporal.PlainDate = p;\nd.toString({ calendarName: \"always\" });\n";
    accepted(source);
    // A static is compared with the signature of the constructor's member.
    let source = "class Dated extends Temporal.PlainDate {\n  static compare(): -1 | 0 | 1 {\n    return 0;\n  }\n}\n";
    assert_eq!(
        sites(source).0,
        [error("STC0074", "compare", REST_AND_OVERRIDES)],
        "{source}"
    );
    // Beside the class that declares the options, TypeScript compares them.
    let source = "class Padded extends Temporal.PlainDate {\n  toString(pad?: number): string {\n    return `${pad}`;\n  }\n}\n";
    let (ours, pin) = both(source);
    for found in [&ours, &pin] {
        let codes: Vec<String> = found.iter().map(|d| d.code.to_string()).collect();
        assert_eq!(codes, ["TS2416"], "{source}");
    }
}

#[test]
fn an_override_of_fewer_parameters_is_rejected() {
    let source = "class B {\n  m(x: number, y: number): number {\n    return x + y;\n  }\n  static k(x: number): number {\n    return x;\n  }\n}\nclass D extends B {\n  override m(x: number): number {\n    return x;\n  }\n  static override k(): number {\n    return 1;\n  }\n}\nabstract class A1 {\n  abstract q(a: number, b: number): void;\n}\nclass A2 extends A1 {\n  q(this: A2, a: number): void {}\n}\n";
    let (found, diagnostics) = sites(source);
    assert_eq!(
        found,
        [
            error("STC0074", "m", REST_AND_OVERRIDES),
            error("STC0074", "k", REST_AND_OVERRIDES),
            error("STC0074", "q", REST_AND_OVERRIDES),
        ],
        "{source}"
    );
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            override_error("method", "D.m", "1 parameter", "B.m", "2 parameters").as_str(),
            override_error("static method", "D.k", "no parameter", "B.k", "1 parameter").as_str(),
            override_error("method", "A2.q", "1 parameter", "A1.q", "2 parameters").as_str(),
        ]
    );
    // An implementation of overloads is the method; a static over a base's
    // static field of a function's type (`readonly`: a writable one is
    // invariant, O-21, PRF-020, D-933).
    let source = "class B {\n  m(x: number, y: number): number {\n    return x + y;\n  }\n  static readonly f: (x: number, y: number) => number = (x: number, y: number): number => x;\n}\nclass D extends B {\n  override m(x: number): number;\n  override m(x: number, y?: number): number;\n  override m(x: number): number {\n    return x;\n  }\n  static override f(x: number): number {\n    return x;\n  }\n}\n";
    let found: Vec<Seen> = sites(source)
        .0
        .into_iter()
        .filter(|(_, _, rule)| *rule != Some("feature:overloads"))
        .collect();
    assert_eq!(
        found,
        [
            error("STC0074", "m", REST_AND_OVERRIDES),
            error("STC0074", "f", REST_AND_OVERRIDES),
        ],
        "{source}"
    );
    // A computed name, written as an element access writes it.
    let source = "class B {\n  [\"c\"](x: number): number {\n    return x;\n  }\n}\nclass D extends B {\n  [\"c\"](): number {\n    return 1;\n  }\n}\n";
    let (found, diagnostics) = sites(source);
    assert_eq!(
        found,
        [error("STC0074", "[\"c\"]", REST_AND_OVERRIDES)],
        "{source}"
    );
    assert_eq!(
        diagnostics[0].message,
        override_error(
            "method",
            "D[\"c\"]",
            "no parameter",
            "B[\"c\"]",
            "1 parameter"
        )
    );
}

#[test]
fn an_override_that_declares_every_parameter_is_accepted() {
    // As many, more (optional ones), a rest over fixed ones, a method of
    // no base's, a private name, a member an interface merged with the
    // base declares, and an instance's method over a base's field (the
    // pin's TS2425, not this rule's).
    accepted(
        "class B {\n  m(x: number, y: number): number {\n    return x + y;\n  }\n  n(x: number): number {\n    return x;\n  }\n  p(x: number, y: number): number {\n    return x;\n  }\n  #h(x: number): number {\n    return x;\n  }\n}\ninterface B {\n  g(x: number, y: number): number;\n}\nclass D extends B {\n  override m(a: number, b: number): number {\n    return a;\n  }\n  override n(x: number, y?: number): number {\n    return x;\n  }\n  override p(...xs: number[]): number {\n    return xs.length;\n  }\n  #h(): number {\n    return 1;\n  }\n  g(): number {\n    return 1;\n  }\n  own(): number {\n    return 2;\n  }\n}\n",
    );
    // (`f` is `readonly`: a writable one is invariant, O-21, PRF-020,
    // D-933.)
    let source = "class B {\n  readonly f: (x: number) => number = (x: number): number => x;\n}\nclass D extends B {\n  f(): number {\n    return 1;\n  }\n}\n";
    let (ours, pin) = both(source);
    assert_eq!(seen(source, &ours), seen(source, &pin), "{source}");
    assert!(ours.iter().all(|d| d.rule.is_none()), "{ours:#?}");
}

#[test]
fn a_fixed_override_of_a_rest_method_is_the_relations_error() {
    // The strict check of the class at its base (TS2416), not STC0074.
    let source = "class B {\n  n(...xs: number[]): number {\n    return xs.length;\n  }\n}\nclass D extends B {\n  override n(x: number): number {\n    return x;\n  }\n}\n";
    assert_eq!(
        sites(source).0,
        [error("TS2416", "n", REST_AND_OVERRIDES)],
        "{source}"
    );
}

// ---------------------------------------------------------------------
// Picked up from PRF-004 (I-787, I-791)
// ---------------------------------------------------------------------

#[test]
fn a_property_at_an_index_signatures_type_is_checked() {
    // I-787: `checkIndexConstraintForProperty`'s relation.
    let source =
        "enum E {\n  A = 1,\n}\nexport interface I {\n  [k: string]: E;\n  x: number;\n}\n";
    let (found, diagnostics) = sites(source);
    assert_eq!(found, [error("TS2411", "x", NOMINAL_ENUMS)], "{source}");
    assert_eq!(
        diagnostics[0].message,
        "Property 'x' of type 'number' is not assignable to 'string' index type 'E'."
    );
    accepted(
        "enum E {\n  A = 1,\n}\nexport interface I {\n  [k: string]: E | number;\n  x: number;\n}\n",
    );
    // A class expression's property, checked while its variable's type is
    // resolved, of a generic whose strict variances are not measured then:
    // the hook is undecided, and the site is checked when the file ends.
    let source = format!(
        "{ANIMALS}interface G<T> {{\n  m(x: T): void;\n}}\nexport const C = class {{\n  [k: string]: G<Animal>;\n  x: G<Dog>;\n  constructor(g: G<Dog>) {{\n    this.x = g;\n  }}\n}};\n"
    );
    assert_eq!(
        sites(&source).0,
        [
            error("TS2411", "x", METHOD_PARAMETER_VARIANCE),
            error("STC0053", "class", "feature:nested-classes")
        ],
        "{source}"
    );
    // So too a property's initializer there: the run that could not
    // measure `G`'s variances held by them, and is undecided all the same.
    let source = format!(
        "{ANIMALS}interface G<T> {{\n  m(x: T): void;\n}}\nfunction dog(): G<Dog> {{\n  return {{ m(x: Dog): void {{}} }};\n}}\nexport const C = class {{\n  x: G<Animal> = dog();\n}};\n"
    );
    assert_eq!(
        sites(&source).0,
        [
            error("TS2322", "x", METHOD_PARAMETER_VARIANCE),
            error("STC0053", "class", "feature:nested-classes")
        ],
        "{source}"
    );
}

#[test]
fn an_index_signature_at_another_index_signatures_type_is_checked() {
    // `checkIndexConstraintForIndexSignature`'s relation (TS2413), at the
    // index signature it checks: a function of no rest at a rest type
    // (O-35(b)), a method of a narrower parameter (O-23), a number at an
    // enum (O-31).
    for (string_value, number_value, row) in [
        (
            "(...xs: number[]) => number",
            "(x: number) => number",
            REST_AND_OVERRIDES,
        ),
        (
            "{ m(x: string | number): string }",
            "{ m(x: string): string }",
            METHOD_PARAMETER_VARIANCE,
        ),
        ("E", "number", NOMINAL_ENUMS),
    ] {
        let source = format!(
            "enum E {{\n  A = 1,\n}}\nexport interface X {{\n  [k: string]: {string_value};\n  [k: number]: {number_value};\n}}\n"
        );
        let (found, diagnostics) = sites(&source);
        assert_eq!(
            found,
            [error(
                "TS2413",
                &format!("[k: number]: {number_value};"),
                row
            )],
            "{source}"
        );
        // (The printer ends an object type's member with `;`.)
        let printed = |written: &str| written.replace("string }", "string; }");
        assert_eq!(
            diagnostics[0].message,
            format!(
                "'number' index type '{}' is not assignable to 'string' index type '{}'.",
                printed(number_value),
                printed(string_value)
            ),
            "{source}"
        );
    }
    // Each the other way: the strict relation holds too.
    accepted(
        "export interface X {\n  [k: string]: (...xs: number[]) => number;\n  [k: number]: (...ys: number[]) => number;\n}\n",
    );
    accepted(
        "export interface X {\n  [k: string]: { m(x: string): string };\n  [k: number]: { m(x: string | number): string };\n}\n",
    );
}

#[test]
fn a_cast_of_a_rest_constrained_by_a_tuple_counts_its_elements() {
    // I-791: `h()` would leave out the tuple's two required elements.
    let source = "function h<T extends [number, string]>(...args: T): number {\n  return 1;\n}\nexport const c = h as (...x: number[]) => number;\n";
    assert_eq!(
        sites(source).0,
        [error(
            "TS2352",
            "h as (...x: number[]) => number",
            CAST_CALL_MISSING_ARGUMENT
        )],
        "{source}"
    );
    // Its optional elements may be left out, and a cast that passes the
    // required ones holds.
    accepted(
        "function h<T extends [number, string?]>(...args: T): number {\n  return 1;\n}\nexport const c = h as (x: number, ...y: string[]) => number;\n",
    );
}

// ---------------------------------------------------------------------
// Time
// ---------------------------------------------------------------------

/// `Box<Box<…<Dog>>>` at `Box<Box<…<Animal>>>`, `levels` deep, of a
/// `Box` whose `put` is `member`. (Its field is a read-only array: a
/// mutable one is invariant, O-20, PRF-020, D-933.)
fn nested_boxes(levels: usize, member: &str) -> String {
    let nest = |inner: &str| {
        let mut ty = inner.to_string();
        for _ in 0..levels {
            ty = format!("Box<{ty}>");
        }
        ty
    };
    format!(
        "{ANIMALS}class Box<T> {{\n  readonly items: readonly T[] = [];\n  {member}\n}}\nexport function f(b: {}): {} {{\n  return b;\n}}\n",
        nest("Dog"),
        nest("Animal")
    )
}

#[test]
fn nested_generic_types_the_program_declares_cost_what_the_pins_invariant_ones_cost() {
    // The strict check measures `Box` invariant (its method's parameter
    // contravariant): the reported relation elaborates each level
    // structurally, as the pin's does of a `Box` its own relation measures
    // invariant (a field of a function's type), whose cost grows with the
    // levels until the pin's limit of its complexity (TS2859).
    let levels = 14;
    let method = nested_boxes(
        levels,
        "put(x: T): void {\n    console.log(this.items.length, x);\n  }",
    );
    let ((ours, ours_time), (pin, _)) = timed(&method);
    assert_eq!(seen(&method, &pin), []);
    assert_eq!(
        seen(&method, &ours)
            .into_iter()
            .filter(|(_, _, rule)| !common::is_lowerings(*rule))
            .collect::<Vec<_>>(),
        [error("TS2322", "return", METHOD_PARAMETER_VARIANCE)]
    );
    let field = nested_boxes(
        levels,
        "put: (x: T) => void = (x: T): void => {\n    console.log(this.items.length, x);\n  };",
    );
    let (_, (pin, pin_time)) = timed(&field);
    assert_eq!(seen(&field, &pin).len(), 1, "{field}");
    assert!(
        ours_time < pin_time * 2 + Duration::from_millis(300),
        "ours {ours_time:?}, the pin's of an invariant `Box` {pin_time:?}"
    );
}

#[test]
fn many_method_relations_are_checked_in_linear_time() {
    let time = |n: usize| {
        let mut source = String::from(
            "interface I {\n  m(x: string): number;\n  n(f: () => string): void;\n}\nclass C {\n  m(x: string | number): number {\n    return 1;\n  }\n  n(f: () => string): void {}\n}\n",
        );
        for i in 0..n {
            let _ = writeln!(source, "export const i{i}: I = new C();");
        }
        let ((ours, elapsed), _) = timed(&source);
        assert_eq!(
            ours.iter()
                .filter(|d| !common::is_lowerings(d.rule))
                .count(),
            0,
            "{:#?}",
            ours.first()
        );
        elapsed
    };
    let small = time(1_000);
    let large = time(4_000);
    assert!(
        large < small * 8 + Duration::from_millis(500),
        "{small:?} {large:?}"
    );
}

#[test]
fn many_overloads_of_an_override_are_checked_in_the_pins_time() {
    // One override of `n` overloads and many subclasses overriding a method
    // of `n` overloads: each method and each slot is found once.
    let source = |n: usize| {
        let mut source = String::from("class B {\n");
        for _ in 0..n {
            source.push_str("  m(x: number, y: number): number;\n");
        }
        source.push_str("  m(x: number, y: number): number {\n    return x + y;\n  }\n}\nexport class D extends B {\n");
        for _ in 0..n {
            source.push_str("  m(): number;\n");
        }
        source.push_str("  m(): number {\n    return 1;\n  }\n}\n");
        for i in 0..n {
            let _ = writeln!(
                source,
                "export class E{i} extends B {{\n  m(x: number, y: number): number {{\n    return x;\n  }}\n}}"
            );
        }
        source
    };
    let time = |n: usize| {
        let source = source(n);
        let ((ours, ours_time), (pin, pin_time)) = timed(&source);
        assert_eq!(seen(&source, &pin), [], "pin");
        let ours: Vec<Seen> = seen(&source, &ours)
            .into_iter()
            .filter(|(_, _, row)| *row == Some(REST_AND_OVERRIDES))
            .collect();
        // (Overloads are also the `overloads` feature's, STC0018.)
        assert_eq!(ours, [error("STC0074", "m", REST_AND_OVERRIDES)]);
        (ours_time, pin_time)
    };
    let (ours, pin) = time(2_000);
    assert!(
        ours < pin * 3 + Duration::from_millis(500),
        "{ours:?} {pin:?}"
    );
}

#[test]
fn a_function_the_program_writes_at_a_method_type_the_prelude_declares_is_the_rows() {
    // (PRF-018's review, round 2.) A function the program writes is called
    // through the prelude's method type with what that type takes: its
    // parameters relate contravariantly (O-23), as at the program's own
    // method type. A callback's parameter it takes as wide is accepted.
    let program = "export const f: Map<string, number>[\"get\"] = (k: \"a\") => 1;\n";
    assert_eq!(
        sites(program).0,
        [error("TS2322", "f", METHOD_PARAMETER_VARIANCE)],
        "{program}"
    );
    accepted(
        "export const h: Map<string, number>[\"forEach\"] = (cb: (v: 1, k: string, m: Map<string, number>) => void) => {};\n",
    );
    // A method the program writes, overriding or implementing one the
    // prelude declares, is the row's too; the prelude's own methods, one
    // at another (`Map<string, Dog>` at `Map<string, Animal>`), are not
    // (that is row `array-invariance`'s, O-20, PRF-020, D-933).
    let program = format!(
        "{ANIMALS}export class M extends Map<string, Animal> {{\n  set(k: string, v: Dog): this {{\n    super.set(k, v);\n    return this;\n  }}\n}}\nexport class S extends Set<Animal> {{\n  add(v: Dog): this {{\n    super.add(v);\n    return this;\n  }}\n}}\nexport function g(m: M): Map<string, Animal> {{\n  return m;\n}}\n"
    );
    assert_eq!(
        sites(&program).0,
        [
            error("TS2416", "set", METHOD_PARAMETER_VARIANCE),
            error("TS2416", "add", METHOD_PARAMETER_VARIANCE),
            error("TS2322", "return", METHOD_PARAMETER_VARIANCE),
        ],
        "{program}"
    );
    let program = format!(
        "{ANIMALS}export class M extends Map<string, Animal> {{\n  set(k: string, v: Animal): this {{\n    super.set(k, v);\n    return this;\n  }}\n}}\nexport function g(m: M): Map<string, Animal> {{\n  return m;\n}}\nexport function h(m: Map<string, Dog>): Map<string, Animal> {{\n  return m;\n}}\n"
    );
    assert_eq!(
        sites(&program).0,
        [error("TS2322", "return", ARRAY_INVARIANCE)],
        "{program}"
    );
    let program = "interface MyMap {\n  get(k: string): number;\n}\nexport const g: MyMap[\"get\"] = (k: \"a\") => 1;\n";
    assert_eq!(
        sites(program).0,
        [error("TS2322", "g", METHOD_PARAMETER_VARIANCE)],
        "{program}"
    );
    // A rest parameter is the runtime's under the prelude's method too.
    let program =
        "export function f(xs: number[]): void {\n  xs.push = (x: number): number => x;\n}\n";
    assert_eq!(
        sites(program).0,
        [error("TS2322", "xs.push", REST_AND_OVERRIDES)],
        "{program}"
    );
    // Read-only arrays and tuples keep TypeScript's covariance; a mutable
    // tuple relates its elements invariantly (row `array-invariance`,
    // O-20, PRF-020, D-933).
    accepted(&format!(
        "{ANIMALS}export function r(v: readonly Dog[]): readonly Animal[] {{\n  return v;\n}}\nexport function t(v: readonly [Dog]): readonly [Animal] {{\n  return v;\n}}\n"
    ));
    let program = format!("{ANIMALS}export function t(v: [Dog]): [Animal] {{\n  return v;\n}}\n");
    assert_eq!(
        sites(&program).0,
        [error("TS2322", "return", ARRAY_INVARIANCE)],
        "{program}"
    );
}

#[test]
fn a_generic_whose_strict_variances_are_unreliable_or_circular_is_related_by_its_members() {
    // A recursive reference the relater meets again on its own stack
    // (`next: LNode<T>`) relates by the measure: rejected by `put`'s
    // parameter.
    let program = format!(
        "{ANIMALS}interface LNode<T> {{\n  next: LNode<T> | null;\n  put(x: T): void;\n}}\nexport function a(b: LNode<Dog>): LNode<Animal> {{\n  return b;\n}}\n"
    );
    assert_eq!(
        sites(&program).0,
        [error("TS2322", "return", METHOD_PARAMETER_VARIANCE)],
        "{program}"
    );
    // A circular measure: `next: L<T[]>` is a reference to `L` the measure
    // of `L`'s variances meets at other type arguments, so it asks `L`'s
    // variances again while they are measured (`strict_variances`' guard,
    // empty variances: related by its members), and the members reject.
    let program = format!(
        "{ANIMALS}interface L<T> {{\n  next: L<T[]> | null;\n  put(x: T): void;\n}}\nexport function a(b: L<Dog>): L<Animal> {{\n  return b;\n}}\n"
    );
    assert_eq!(
        sites(&program).0,
        [error("TS2322", "return", METHOD_PARAMETER_VARIANCE)],
        "{program}"
    );
    accepted(&format!(
        "{ANIMALS}interface L<T> {{\n  next: L<T[]> | null;\n  get(): T;\n}}\nexport function a(b: L<Dog>): L<Animal> {{\n  return b;\n}}\n"
    ));
    // A parameter no member reads is independent; a mapped alias's
    // variances are unmeasurable, so it relates by its members (`readonly`
    // ones: a writable one is invariant, O-21, PRF-020, D-933).
    accepted(&format!(
        "{ANIMALS}interface Ind<T> {{\n  x: number;\n}}\nexport function b(v: Ind<string>): Ind<number> {{\n  return v;\n}}\ntype Mp<T> = {{ readonly [K in keyof T]: T[K] }};\nexport function d(v: Mp<{{ a: Dog }}>): Mp<{{ a: Animal }}> {{\n  return v;\n}}\n"
    ));
    // A union alias holding a method.
    let program = format!(
        "{ANIMALS}type Fn<T> = {{ m(x: T): void }} | number;\nexport function e(v: Fn<Dog>): Fn<Animal> {{\n  return v;\n}}\n"
    );
    assert_eq!(
        sites(&program).0,
        [error("TS2322", "return", METHOD_PARAMETER_VARIANCE)],
        "{program}"
    );
    // A variance annotation the strict measure contradicts is the pin's
    // TS2636, naming the row.
    let program = format!("{ANIMALS}export interface Out<out T> {{\n  put(x: T): void;\n}}\n");
    assert_eq!(
        sites(&program).0,
        [error("TS2636", "out T", METHOD_PARAMETER_VARIANCE)],
        "{program}"
    );
}

#[test]
fn an_inherited_property_at_an_index_signatures_type_is_checked() {
    let program = "enum E {\n  A = 1,\n}\ninterface A {\n  x: number;\n}\nexport interface I extends A {\n  [k: string]: E;\n}\n";
    // (At the index signature, as the pin reports a property it inherits.)
    assert_eq!(
        sites(program).0,
        [error("TS2411", "[k: string]: E;", NOMINAL_ENUMS)],
        "{program}"
    );
    // An object literal's method overrides nothing.
    accepted("export const o = {\n  m(): number {\n    return 1;\n  },\n};\n");
}

#[test]
fn a_measure_of_variances_while_a_resolution_is_in_progress_waits_for_the_files_end() {
    // TypeScript's #52813: the call in `Value`'s initializer relates `this`
    // to `Bar<…>` while `Value`'s type is resolved; measuring `Bar`'s
    // variances then would resolve `Value` again (TS7022, which the pin
    // does not report). The site is checked when the file ends.
    for argument in ["unknown", "string"] {
        let source = format!(
            "export class Bar<T> {{\n  num!: number;\n  Value = callme(this).num;\n  Field: number = callme(this).num;\n}}\ndeclare function callme(x: Bar<{argument}>): Bar<{argument}>;\ndeclare function callme(x: object): string;\n"
        );
        let (ours, pin) = both(&source);
        let ours: Vec<Seen> = seen(&source, &ours)
            .into_iter()
            .filter(|(_, _, row)| row.is_none())
            .collect();
        assert_eq!(ours, seen(&source, &pin), "{source}");
    }
}

/// The messages of the package `name` of the one module `text`, checked
/// with the runtime's declarations and `dependencies`, and its declaration
/// where it compiles.
fn package(
    name: &str,
    text: &str,
    dependencies: &[&PackageDeclaration],
) -> (Vec<String>, Option<PackageDeclaration>) {
    use submilli_front_end::{
        FileId, FrontEnd, ModulePath, PackageModule, PackageRequest, PackageSurface, Sources,
    };
    let mut sources = Sources::new();
    let path = ModulePath::from("lib");
    let file: FileId = sources.add("lib", text).unwrap();
    let modules = [PackageModule { path: &path, file }];
    let [prelude, host, stdlib] = request_parts();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let front_end = submilli_tsc::FeaturedFrontEnd(submilli_tsc::Features::ALL);
    let request = PackageRequest {
        name,
        root_module: &path,
        modules: &modules,
        sources: &sources,
        prelude: &prelude,
        host: &host,
        stdlib: &stdlib,
        dependencies,
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    };
    match front_end.check_package(&request) {
        Ok(checked) => (
            checked
                .diagnostics
                .iter()
                .map(|d| d.message.clone())
                .collect(),
            Some(checked.declaration),
        ),
        Err(failure) => (
            failure
                .diagnostics
                .iter()
                .map(|d| d.message.clone())
                .collect(),
            None,
        ),
    }
}

#[test]
fn a_dependencys_declarations_are_the_programs_not_the_preludes() {
    // A package's types, read from its `PackageDeclaration` (an ambient
    // module of a library file), are hooked as the program's own: a
    // method's parameter (O-23) and a top signature of a rest parameter
    // (O-35(b)); only the prelude keeps TypeScript's answer.
    let (messages, dependency) = package(
        "@acme/p",
        "export interface Animal {\n  name: string;\n}\nexport interface Handler {\n  handle(x: Animal): void;\n}\nexport function take(h: Handler): number {\n  return 1;\n}\nexport function run<F extends (...args: never[]) => unknown>(f: F): number {\n  return 1;\n}\n",
        &[],
    );
    assert_eq!(messages, Vec::<String>::new());
    let dependency = dependency.unwrap();
    let (messages, _) = package(
        "@acme/q",
        "import { take, run, type Handler, type Animal } from \"@acme/p\";\ninterface Dog extends Animal {\n  bark(): string;\n}\nconst h: Handler = { handle(x: Dog): void {} };\nexport function main(): number {\n  return take(h) + run(() => 1);\n}\n",
        &[&dependency],
    );
    assert_eq!(
        messages,
        [
            "Type '(x: Dog) => void' is not assignable to type '(x: Animal) => void'.",
            "Argument of type '() => number' is not assignable to parameter of type '(...arg0: never[]) => unknown'."
        ]
    );
}

// ---------------------------------------------------------------------
// shared-type-parameter-assignment (O-185)
// ---------------------------------------------------------------------

const SHARED_TYPE_PARAMETER_ASSIGNMENT: &str = "shared-type-parameter-assignment";

/// `id`, a generic function whose body holds `f`, an arrow, and `g`, a
/// function declaration, both of no type parameters of their own and
/// typed with `id`'s `T`, then `body`.
fn shared(body: &str) -> String {
    format!(
        "export function id<T>(x: T): T {{\n  const f = (y: T): T => x;\n  function g(y: T): T {{\n    return x;\n  }}\n{body}  return f(g(x));\n}}\n"
    )
}

#[test]
fn a_function_holding_an_enclosing_type_parameter_at_its_generic_type_is_rejected() {
    // I-781: `b("s")` is typed `string` and returns `id`'s `x`.
    for (body, code, at) in [
        (
            "  const b: typeof id = f;\n  const s: string = b(\"s\");\n  console.log(s.length);\n",
            "TS2322",
            "b",
        ),
        ("  const c: typeof id = g;\n  c(1);\n", "TS2322", "c"),
        // A member, an argument, a return.
        (
            "  const o: { m: typeof id } = { m: f };\n  o.m(1);\n",
            "TS2322",
            "o",
        ),
        (
            "  const take = (h: typeof id): number => 1;\n  take(f);\n",
            "TS2345",
            "f",
        ),
        ("  const mk = (): typeof id => g;\n  mk();\n", "TS2322", "g"),
    ] {
        let source = shared(body);
        let (found, diagnostics) = sites(&source);
        assert_eq!(
            found,
            [error(code, at, SHARED_TYPE_PARAMETER_ASSIGNMENT)],
            "{source}"
        );
        let messages = chain(&diagnostics[0]);
        assert!(
            messages
                .iter()
                .any(|message| message.starts_with("Type 'T' is not assignable to type 'T'.")),
            "{source}\n{messages:?}"
        );
    }
    // A generic method's own type parameter, its member's type.
    let source = "export class C {\n  m<T>(x: T): T {\n    const f = (y: T): T => x;\n    const b: C[\"m\"] = f;\n    b(1);\n    return x;\n  }\n}\n";
    assert_eq!(
        sites(source).0,
        [error("TS2322", "b", SHARED_TYPE_PARAMETER_ASSIGNMENT)],
        "{source}"
    );
}

/// [`sites`] but the feature gate's errors (a class as a value is
/// `feature:class-values`', off in these tests), which relate nothing.
fn ungated(source: &str) -> Vec<Seen> {
    sites(source)
        .0
        .into_iter()
        .filter(|(_, _, row)| !row.is_some_and(|row| row.starts_with("feature:")))
        .collect()
}

#[test]
fn a_class_holding_an_enclosing_class_s_type_parameter_at_its_type_is_rejected() {
    // A class's default construct signature has no declaration; its type
    // parameters are the class's, scoping its members' values (D-935 (2)):
    // `Inner`, a `G<T>` of `G`'s own `T`, at `typeof G` makes `new k<U>()`
    // typed `G<U>` hold `G<T>`'s.
    let source = "export class G<T> {\n  v?: T;\n  m(): void {\n    class Inner extends G<T> {}\n    const k: typeof G = Inner;\n    new k<string>();\n  }\n}\n";
    assert_eq!(
        ungated(source),
        [error("TS2322", "k", SHARED_TYPE_PARAMETER_ASSIGNMENT)],
        "{source}"
    );
    for source in [
        // The class itself, a subclass of its own type parameters, one of
        // none that shares none (the pin's relation).
        "export class Box<T extends { n: number }> {\n  put(x: T): void {}\n}\nexport function f(k: typeof Box): void {}\nf(Box);\n",
        "export class Box<T extends { n: number }> {\n  put(x: T): void {}\n}\nclass Sub<T extends { n: number }> extends Box<T> {}\nexport function f(k: typeof Box): void {}\nf(Sub);\n",
        "export class Box<T extends { n: number }> {\n  put(x: T): void {}\n}\nclass NumBox extends Box<{ n: number }> {}\nexport function f(k: typeof Box): void {}\nf(NumBox);\n",
        // The corpus's `mappedTypePartialConstraints.ts`.
        "interface I {\n  something: number;\n}\nclass C<T extends I> {\n  doIt(data: Partial<T>): void {}\n}\nclass D extends C<I> {}\nfunction fn(arg: typeof C): void {}\nfn(D);\n",
    ] {
        assert_eq!(ungated(source), [], "{source}");
    }
}

/// `depth` generic functions, each returning the next, the innermost of
/// which holds at the outermost's type a function of no type parameters
/// returning a function at each level, of every level's value.
fn nested_shared(depth: usize) -> String {
    nested_shared_at(depth, "", "typeof a1")
}

/// [`nested_shared`]'s program, its functions' names prefixed by `tag`,
/// the holder typed `target` (of `a1`, the outermost function's name).
fn nested_shared_at(depth: usize, tag: &str, target: &str) -> String {
    let mut source = String::new();
    for i in 1..=depth {
        let _ = writeln!(
            source,
            "{}function {tag}a{i}<A{i}>(x{i}: A{i}) {{",
            if i == 1 { "export " } else { "return " }
        );
    }
    let target = target.replace("a1", &format!("{tag}a1"));
    let values: Vec<String> = (1..=depth).map(|i| format!("x{i}")).collect();
    let types: Vec<String> = (1..=depth).map(|i| format!("A{i}")).collect();
    let tuple = format!("[{}] as [{}]", values.join(", "), types.join(", "));
    let mut arrows = String::new();
    for i in 1..=depth {
        let _ = write!(arrows, "(p{i}: unknown) => ");
    }
    let _ = writeln!(
        source,
        "const f = {arrows}{tuple};\nconst t: {target} = f;\nreturn {tuple};"
    );
    for _ in 0..depth {
        source.push_str("};\n");
    }
    source
}

#[test]
fn a_function_holding_outer_type_parameters_at_a_nested_generic_type_is_rejected() {
    // `t(1)("s")` is typed `[number, string]` and returns `a1`'s and
    // `a2`'s values: the inner level's pair, whose fresh instance fails,
    // is related by the pin's relation alone inside the outer one's
    // (D-935 (2)).
    for depth in [1, 2, 3, 6] {
        let source = nested_shared(depth);
        assert_eq!(
            sites(&source).0,
            [error("TS2322", "t", SHARED_TYPE_PARAMETER_ASSIGNMENT)],
            "{source}"
        );
    }
}

#[test]
fn a_nested_fresh_failure_keeps_the_cause_the_outer_pin_relation_meets() {
    // `g`'s nested pair fails its fresh instance inside `t`'s, naming no
    // cause of its own (the outer pair's pin relation decides); that
    // relation, with O-185 inert, fails at `e` by O-31: its cause.
    let source = "enum E {\n  A = 1,\n}\nexport function a2<A2>(x2: A2): A2 {\n  const h = (y: A2): A2 => x2;\n  const t: typeof a1 = (p: unknown) => ({ g: h, e: 1 });\n  return x2;\n}\nexport function a1<A1>(x1: A1) {\n  return { g: a2, e: E.A };\n}\n";
    assert_eq!(
        sites(source).0,
        [error("TS2322", "t", NOMINAL_ENUMS)],
        "{source}"
    );
    // Each alone: the nested pair's own row, and O-31's.
    for (source, row) in [
        (
            source.replace("e: 1", "e: E.A"),
            SHARED_TYPE_PARAMETER_ASSIGNMENT,
        ),
        (source.replace("g: h", "g: a2"), NOMINAL_ENUMS),
    ] {
        assert_eq!(sites(&source).0, [error("TS2322", "t", row)], "{source}");
    }
}

#[test]
fn nested_generic_targets_are_checked_in_bounded_time() {
    // Each level relates its pair once by the fresh instance and once by
    // the pin's relation, with O-185 inert inside the latter: no doubling
    // per level.
    let time = |depth: usize| {
        let source = nested_shared(depth);
        let ((ours, elapsed), _) = timed(&source);
        assert_eq!(
            seen(&source, &ours),
            [error("TS2322", "t", SHARED_TYPE_PARAMETER_ASSIGNMENT)],
            "{source}"
        );
        elapsed
    };
    // (Doubling per level, round 1's, takes hours at 40; the pairs grow
    // about as the cube of the depth.)
    let small = time(20);
    let large = time(40);
    assert!(
        large < small * 16 + Duration::from_millis(300),
        "{small:?} {large:?}"
    );
}

#[test]
fn nested_generic_targets_failing_in_an_alternative_are_checked_in_bounded_time() {
    // A union's first alternative fails each level's fresh instance and
    // the second holds, so no error is elaborated: what is timed is the
    // relation. A nested pair's fresh failure asks no pin relation of its
    // own (`in_fresh_instance`), the outermost pair's decides: one pin
    // relation per site, not one per level (about 10 ms a site at this
    // depth). Against the same nest held at the second alternative alone,
    // which relates no generic type. (The type check alone: the lowering of so deep
    // a nest costs more than the check.)
    let nest = |target: &str| -> String {
        (0..40)
            .map(|site| nested_shared_at(90, &format!("s{site}_"), target))
            .collect()
    };
    let time = |source: &str| {
        let started = Instant::now();
        let diagnostics = common::check_alone(source);
        let elapsed = started.elapsed();
        assert_eq!(diagnostics, []);
        elapsed
    };
    // (A first check reads the runtime's declarations.)
    let _ = time("");
    let plain = time(&nest("((p: unknown) => unknown)"));
    let failing = time(&nest("typeof a1 | ((p: unknown) => unknown)"));
    assert!(
        failing < plain * 2 + Duration::from_millis(50),
        "{plain:?} {failing:?}"
    );
}

#[test]
fn a_function_of_its_own_or_no_shared_type_parameters_at_a_generic_type_is_accepted() {
    for body in [
        // The generic function itself, and a literal of its own type
        // parameters.
        "  const a: typeof id = id;\n  a(1);\n",
        "  const v: typeof id = <U,>(y: U): U => y;\n  v(1);\n",
        // A literal the generic type types takes its type parameters
        // (O-143's, which this one reads no value of).
        "  const w: typeof id = (y) => y;\n  w(1);\n",
        // A function of no type parameter that holds none.
        "  const u: <U>(y: U) => void = (y: unknown): void => {};\n  u(1);\n",
        // A function holding `T` at a type of no type parameters.
        "  const h: (y: T) => T = f;\n  h(x);\n",
    ] {
        accepted(&shared(body));
    }
}

#[test]
fn many_functions_at_a_generic_type_are_checked_in_linear_time() {
    let time = |n: usize| {
        let mut body = String::new();
        for i in 0..n {
            let _ = writeln!(
                body,
                "  const a{i}: typeof id = <U,>(y: U): U => y;\n  a{i}(1);"
            );
            let _ = writeln!(
                body,
                "  const b{i}: <U>(y: U) => void = (y: unknown): void => {{}};\n  b{i}(1);"
            );
            // And a rejected one, related twice (D-935).
            let _ = writeln!(body, "  const c{i}: typeof id = f;\n  c{i}(1);");
        }
        let ((ours, elapsed), _) = timed(&shared(&body));
        assert_eq!(
            ours.iter()
                .filter(|d| d.rule == Some(SHARED_TYPE_PARAMETER_ASSIGNMENT))
                .count(),
            n,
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
}

// ---------------------------------------------------------------------
// guard-false-branch (O-138) and assertion-predicates (O-139)
// ---------------------------------------------------------------------

const GUARD_FALSE_BRANCH: &str = "guard-false-branch";
const ASSERTION_PREDICATES: &str = "assertion-predicates";

/// The guards the programs hand on.
const GUARDS: &str = "type Text = (x: string | number) => x is string;\ntype Must = (x: unknown) => asserts x is string;\nfunction isA(x: string | number): x is \"a\" {\n  return x === \"a\";\n}\nfunction isText(x: string | number): x is string {\n  return typeof x === \"string\";\n}\nfunction mustText(x: unknown): asserts x is string {\n  if (typeof x !== \"string\") {\n    throw new Error(\"no\");\n  }\n}\nfunction mustA(x: unknown): asserts x is \"a\" {\n  if (x !== \"a\") {\n    throw new Error(\"no\");\n  }\n}\nfunction must(x: unknown): asserts x {\n  if (!x) {\n    throw new Error(\"no\");\n  }\n}\n";

#[test]
fn a_guard_is_taken_only_at_a_guard_of_its_type() {
    // `isA("b")` is `false`, where the wider guard's caller takes every
    // `string` out.
    for (body, code, at) in [
        ("export const g: Text = isA;\n", "TS2322", "g"),
        (
            "function run(g: Text): boolean {\n  return g(\"b\");\n}\nexport const r = run(isA);\n",
            "TS2345",
            "isA",
        ),
        ("export const o: { g: Text } = { g: isA };\n", "TS2322", "g"),
        (
            "export const o: { g?: Text } = { g: isA };\n",
            "TS2322",
            "g",
        ),
        (
            "export const gs: Text[] = [isText, isA];\n",
            "TS2322",
            "isA",
        ),
        (
            "export function give(): Text {\n  return isA;\n}\n",
            "TS2322",
            "return",
        ),
        (
            "interface I {\n  g(x: string | number): x is string;\n}\nexport class C implements I {\n  g(x: string | number): x is \"a\" {\n    return x === \"a\";\n  }\n}\n",
            "TS2416",
            "g",
        ),
        (
            "class B {\n  g(x: string | number): x is string {\n    return typeof x === \"string\";\n  }\n}\nexport class C extends B {\n  override g(x: string | number): x is \"a\" {\n    return x === \"a\";\n  }\n}\n",
            "TS2416",
            "g",
        ),
        // A guard TypeScript infers.
        (
            "export const g: Text = (x) => x === \"a\";\n",
            "TS2322",
            "g",
        ),
    ] {
        let source = format!("{GUARDS}{body}");
        let (found, diagnostics) = sites(&source);
        assert_eq!(found, [error(code, at, GUARD_FALSE_BRANCH)], "{source}");
        assert!(
            chain(&diagnostics[0])
                .iter()
                .any(|link| link
                    == "Type predicate 'x is \"a\"' is not assignable to 'x is string'."),
            "{:?}",
            chain(&diagnostics[0])
        );
    }
    for body in [
        "export const g: Text = isText;\n",
        "export const g: Text = (x) => typeof x === \"string\";\n",
        // As a function that returns a `boolean`.
        "export const g: (x: string) => boolean = isA;\n",
        // Of the prelude's callbacks.
        "export const n = [1, \"a\"].filter(isA).length;\nexport const m = [1, \"a\"].find(isText);\n",
        "export function f<T extends string>(g: (x: string | number) => x is T): number {\n  return g(\"a\") ? 1 : 0;\n}\nexport const r = f(isA);\n",
    ] {
        accepted(&format!("{GUARDS}{body}"));
    }
}

#[test]
fn an_assertions_type_is_taken_only_from_a_function_that_establishes_it() {
    // TypeScript compares none of it: the target returns `void`.
    for (body, link) in [
        (
            "export const m: Must = (x: unknown): void => {\n  console.log(x === 1);\n};\n",
            "Signature '(x: unknown): void' must be a type predicate.",
        ),
        (
            "export const m: Must = must;\n",
            "Type predicate 'asserts x' is not assignable to 'asserts x is string'.",
        ),
        (
            "export const m: (x: unknown) => asserts x is \"a\" = mustText;\n",
            "Type predicate 'asserts x is string' is not assignable to 'asserts x is \"a\"'.",
        ),
        // Of another parameter.
        (
            "export const m: (x: unknown, y: unknown) => asserts y is string = mustText;\n",
            "Type predicate 'asserts x is string' is not assignable to 'asserts y is string'.",
        ),
        // `\"\"` is a falsy string.
        (
            "export const m: (x: unknown) => asserts x = mustText;\n",
            "Type predicate 'asserts x is string' is not assignable to 'asserts x'.",
        ),
    ] {
        let source = format!("{GUARDS}{body}");
        let (found, diagnostics) = sites(&source);
        assert_eq!(
            found,
            [error("TS2322", "m", ASSERTION_PREDICATES)],
            "{source}"
        );
        assert!(
            chain(&diagnostics[0]).iter().any(|message| message == link),
            "{:?}",
            chain(&diagnostics[0])
        );
    }
    // A method an override replaces.
    let source = "class B {\n  must(x: unknown): asserts x is string {\n    if (typeof x !== \"string\") {\n      throw new Error(\"no\");\n    }\n  }\n}\nexport class C extends B {\n  override must(x: unknown): void {\n    console.log(x === 1);\n  }\n}\n";
    assert_eq!(
        sites(source).0,
        [error("TS2416", "must", ASSERTION_PREDICATES)]
    );
    for body in [
        "export const m: Must = mustText;\n",
        // One that asserts more, a type of no falsy value for `asserts x`,
        // an assertion as a function of no result.
        "export const m: Must = mustA;\n",
        "export const m: (x: unknown) => asserts x = mustA;\n",
        "export const m: (x: unknown) => void = mustText;\n",
        // An overload's compatibility with its implementation, whose body
        // the rule holds (`predicate_rules`).
        "function o(x: string | number): asserts x is string;\nfunction o(x: unknown): void {\n  if (typeof x !== \"string\") {\n    throw new Error(\"no\");\n  }\n}\nexport const m: Must = (x: unknown): asserts x is string => {\n  mustText(x);\n};\nexport const n = o;\n",
    ] {
        let source = format!("{GUARDS}{body}");
        let found: Vec<Seen> = sites(&source)
            .0
            .into_iter()
            .filter(|(_, _, rule)| *rule != Some("feature:overloads"))
            .collect();
        assert_eq!(found, [], "{source}");
    }
}

#[test]
fn the_predicate_of_a_function_whose_result_is_in_flight_is_not_asked() {
    // The pin compares no result with one that is being resolved, so the
    // hook asks for no predicate TypeScript would infer of its body: that
    // would be TS7011 or TS7023 there.
    for source in [
        "export function f(x: string | number) {\n  return ([1].map(() => take(g)), x !== \"\");\n}\nfunction g(x: string | number): boolean {\n  return typeof x === \"string\";\n}\nfunction take(cb: typeof f): boolean {\n  return true;\n}\n",
        "export function f(x: string | number) {\n  return ((nog satisfies typeof f), typeof x === \"string\");\n}\nfunction nog(x: string | number) {\n  return f(x);\n}\n",
        // Nor of a function given at an assertion's type.
        "type Must = (x: unknown) => void;\nexport function f(x: string | number) {\n  return ([1].map(() => take(f)), typeof x === \"string\");\n}\nfunction take(cb: Must | ((x: string | number) => boolean)): boolean {\n  return true;\n}\n",
    ] {
        let (ours, pin) = both(source);
        assert_eq!(seen(source, &pin), [], "pin: {source}");
        assert_eq!(seen(source, &ours), [], "{source}");
    }
}

#[test]
fn a_cast_to_a_predicates_function_type_the_value_does_not_keep_is_checked() {
    // The strict proof of a cast asks the same relation: a cast to a
    // guard's type of another guard is one the run time would test, and it
    // tests no function's type (row `cast-targets`).
    let source = format!("{GUARDS}export const g = isA as Text;\n");
    let (ours, pin) = both(&source);
    assert_eq!(seen(&source, &pin), []);
    assert_eq!(
        seen(&source, &ours),
        [error("STC0086", "isA as Text", "cast-targets")]
    );
    accepted(&format!("{GUARDS}export const g = isText as Text;\n"));
}

/// The guards and the type of a function that is no guard, of the operands
/// below.
const OPERANDS: &str = "type Rule = (v: unknown) => boolean;\ntype Text = (v: unknown) => v is string;\nconst isA = (v: unknown) => v === \"a\";\nconst isText = (v: unknown) => typeof v === \"string\";\nfunction must(v: unknown): asserts v is string {\n  if (typeof v !== \"string\") {\n    throw new Error(\"no\");\n  }\n}\nfunction note(v: unknown): void {\n  console.log(v === 1);\n}\nfunction same<T>(xs: T[]): T[] {\n  return xs;\n}\nfunction count(xs: Rule[]): number {\n  return xs.length;\n}\nclass K {\n  x = 1;\n}\n";

#[test]
fn guards_held_at_a_type_of_no_guard_are_compared_with_no_other() {
    // TypeScript gives the operands the union of their types, reduced to the
    // wider guard, which nothing reads (D-1012).
    for body in [
        "export const rules: Rule[] = [isText, isA];\n",
        "export const rules: Rule[] = [(v) => typeof v === \"string\", (v) => v === \"a\"];\n",
        "export const rules: { name: string; test: Rule }[] = [{ name: \"t\", test: isText }, { name: \"a\", test: isA }];\n",
        "export function pick(c: boolean): Rule {\n  const rule: Rule = c ? isA : isText;\n  return c ? isText : (c ? isA : rule);\n}\n",
        "export function pick(rule: Rule | null): Rule[] {\n  return [rule ?? isA, isText, isA];\n}\n",
        "export const pick = (): Rule[] => [isText, isA];\n",
        "export const n = count([isText, isA]);\n",
        "export const rules = [isText, isA] as Rule[];\n",
        "export class C {\n  rules: Rule[] = [isText, isA];\n}\n",
        "export function late(c: boolean): Rule[] {\n  let rules: Rule[];\n  rules = [isText, isA];\n  return rules;\n}\n",
        "export const all: ((v: unknown) => void)[] = [must, note];\n",
    ] {
        accepted(&format!("{OPERANDS}{body}"));
    }
}

#[test]
fn guards_held_at_the_unions_type_are_compared() {
    for (body, at) in [
        ("export const guards = [isText, isA];\n", "isA"),
        (
            "export const guards = [isText, isA] satisfies Rule[];\n",
            "isA",
        ),
        ("export const guards = same([isText, isA]);\n", "isA"),
        ("export const guards = () => [isText, isA];\n", "isA"),
        (
            "export function pick(c: boolean): Text[] {\n  return c ? [isText, isA] : [];\n}\n",
            "isA",
        ),
        (
            "export function late(rules: Rule[]): number {\n  const guards = (rules = [isText, isA]);\n  return guards.length;\n}\n",
            "isA",
        ),
    ] {
        let source = format!("{OPERANDS}{body}");
        assert!(
            sites(&source)
                .0
                .contains(&error("TS2322", at, GUARD_FALSE_BRANCH)),
            "{source}\n{:#?}",
            sites(&source).0
        );
    }
    // Another difference of the operand is an error at any place: the value
    // is made of the union's type.
    let source = format!(
        "{OPERANDS}export const rules: {{ test: Rule; k: {{ x: number }} }}[] = [{{ test: isA, k: {{ x: 3 }} }}, {{ test: isText, k: new K() }}];\n"
    );
    assert_eq!(
        sites(&source).0,
        [error(
            "TS2322",
            "{ test: isA, k: { x: 3 } }",
            "nominal-classes"
        )]
    );
}
