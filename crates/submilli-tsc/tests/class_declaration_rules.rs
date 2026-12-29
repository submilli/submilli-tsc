//! The rules of a class's declaration and its receiver (PRF-008,
//! `class_declaration_rules`), through the API: rows `this-outside-class`
//! (O-60, STC0113), `interface-merging` (O-73, STC0114) and
//! `static-field-init` (O-08, STC0116). TypeScript accepts each rejected
//! program but those of its own errors.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

/// Each diagnostic of `source`: the text it is at, its message and help.
fn found(source: &str) -> Vec<(String, String, Vec<String>)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (
                source[start..end].to_string(),
                diagnostic.message.clone(),
                common::rule_help(diagnostic),
            )
        })
        .collect()
}

fn accepted(source: &str) {
    assert_eq!(found(source), [], "{source}");
}

/// Asserts that `source` has exactly the errors `expected`, each the text
/// it is at, its message and its one help.
fn rejected(source: &str, expected: &[(&str, &str, &str)]) {
    let expected: Vec<(String, String, Vec<String>)> = expected
        .iter()
        .map(|(at, message, help)| {
            (
                (*at).to_string(),
                (*message).to_string(),
                vec![(*help).to_string()],
            )
        })
        .collect();
    assert_eq!(found(source), expected, "{source}");
}

const THIS: &str = "`this` is only valid inside a class method or constructor body";
const THIS_REPAIR: &str = "Submilli has `this` only in a class's members: declare a class, or pass the object as a parameter and read it instead (a `this` parameter is rejected too)";
const PARAMETER: &str = "a `this` parameter is not supported: the function runs with any `this` once it is read off its object";
const PARAMETER_REPAIR: &str = "pass the receiver as an ordinary parameter and read it instead of `this`, or declare a class; a `this: void` or an unused `this` parameter can be removed";

#[test]
fn a_this_outside_a_class_is_rejected() {
    for source in [
        // An object literal's method, an arrow function in one, its
        // property's function, the top level, and an object literal's
        // method in a class's.
        "const o = { a: 1, m(): number { return this.a; } };\n",
        "const o = { a: 1, m(): number { const g = (): number => this.a; return g(); } };\n",
        "const o: { a: number; m: () => number } = { a: 1, m: function () { return this.a; } };\n",
        "const x: unknown = this;\n",
        "class C { m(): number { const o = { a: 5, g(): number { return this.a; } }; return o.g(); } }\n",
    ] {
        rejected(source, &[("this", THIS, THIS_REPAIR)]);
    }
}

#[test]
fn typescript_s_own_error_at_a_this_gets_the_row_s_repair() {
    // (Of the pin alone at the `this`: no second error of the row there.)
    for (source, message) in [
        (
            "function f(): void { this; }\n",
            "'this' implicitly has type 'any' because it does not have a type annotation.",
        ),
        (
            "class C { m(): void { function g(): void { this; } g(); } }\n",
            "'this' implicitly has type 'any' because it does not have a type annotation.",
        ),
    ] {
        rejected(source, &[("this", message, THIS_REPAIR)]);
    }
}

#[test]
fn a_this_of_a_class_s_member_is_accepted() {
    accepted(
        "class C {\n  static n = 2;\n  static k = this.n;\n  a = 1;\n  b = this.a;\n  f = (): number => this.a;\n  constructor() { this.a = 3; }\n  get g(): number { return this.a; }\n  set g(v: number) { this.a = v; }\n  m(): number { return [1].map((x) => x + this.a)[0]; }\n  me(): this { return this; }\n  static { this.n = 5; }\n}\n",
    );
    // A type query of `this` reads no value: TypeScript's.
    accepted(
        "class C { a = 1; m(): number { const b: typeof this.a = 2; return b; } }\nconst o = { a: 1, m(): number { const b: typeof this.a = 2; return b; } };\n",
    );
}

#[test]
fn a_this_parameter_is_rejected() {
    // A function's, a method's, an interface's method's, a function type's,
    // and a `this: void`: no refusal of a type that holds one beside.
    for (source, at) in [
        (
            "function f(this: { a: number }): void {}\n",
            "this: { a: number }",
        ),
        (
            "function f(this: void, n: number): number { return n; }\nf(1);\n",
            "this: void",
        ),
        (
            "class C { a = 1; m(this: C): number { return this.a; } }\n",
            "this: C",
        ),
        ("interface I { m(this: I): number; }\n", "this: I"),
        (
            "type F = (this: { a: number }) => number;\nlet g: F | undefined = undefined;\n",
            "this: { a: number }",
        ),
        (
            "function f(this: { a: number }): void {}\nconst o = { a: 1, f };\n",
            "this: { a: number }",
        ),
        (
            "function call(f: (this: { a: number }) => number): number { return 1; }\ncall(() => 1);\n",
            "this: { a: number }",
        ),
    ] {
        rejected(source, &[(at, PARAMETER, PARAMETER_REPAIR)]);
    }
    // The `this` it types, past an arrow function too, has the parameter's
    // error as its root; one of a function inside is its own.
    rejected(
        "function f(this: { a: number }): number { const g = (): number => this.a; return this.a + g(); }\n",
        &[("this: { a: number }", PARAMETER, PARAMETER_REPAIR)],
    );
    rejected(
        "function f(this: { a: number }): number { const o = { b: 1, m(): number { return this.b; } }; return o.m(); }\n",
        &[
            ("this: { a: number }", PARAMETER, PARAMETER_REPAIR),
            ("this", THIS, THIS_REPAIR),
        ],
    );
    // TypeScript's error at one says what is wrong with its place or its
    // type; the row's stands beside it.
    for source in [
        "function f(a: number, this: number): void {}\n",
        "function f(this): void {}\n",
    ] {
        let found = found(source);
        assert_eq!(found.len(), 2, "{source}\n{found:?}");
        assert_eq!(found[0].0, found[1].0, "{source}");
        assert_eq!(found[1].1, PARAMETER, "{source}");
    }
    // Where TypeScript has no `this` parameter at all, its error alone.
    for (source, message) in [
        (
            "const f = (this: number): number => 1;\n",
            "An arrow function cannot have a 'this' parameter.",
        ),
        (
            "class C { constructor(this: C) {} }\n",
            "A constructor cannot have a 'this' parameter.",
        ),
        (
            "class C { get x(this: C): number { return 1; } }\n",
            "'get' and 'set' accessors cannot declare 'this' parameters.",
        ),
        (
            "class C { set x(this: C, v: number) {} }\n",
            "'get' and 'set' accessors cannot declare 'this' parameters.",
        ),
    ] {
        let messages: Vec<String> = found(source).into_iter().map(|(_, m, _)| m).collect();
        assert_eq!(messages, [message], "{source}");
    }
}

#[test]
fn a_type_that_holds_a_this_parameter_and_another_refusal_reports_the_other() {
    // (A refusal of the value for another cause is not the parameter's.)
    let found = found(
        "function f(this: { a: number }): void {}\nconst t: { g: typeof f } = { g: f };\nconst s: symbol = Symbol();\n",
    );
    assert!(
        found.iter().any(|(_, message, _)| message == PARAMETER),
        "{found:?}"
    );
    assert!(found.iter().any(|(at, ..)| at == "symbol"), "{found:?}");
}

const MERGED: &str = "the class `C` cannot merge with an interface of its name";
const MERGED_REPAIR: &str = "TypeScript gives the interface's members to every instance of the class, and nothing defines them: declare them in the class `C`, or give the interface another name and have the class implement it";

#[test]
fn a_class_merged_with_an_interface_is_rejected_once() {
    for source in [
        "class C { a = 1; }\ninterface C { b: number; }\n",
        "interface C { b: number; }\nclass C { a = 1; }\nconsole.log(new C().b);\n",
        "export interface C { b: number; }\nexport class C { a = 1; }\n",
        // An interface of no member; one of two parts, at the first.
        "interface C { }\nclass C { a = 1; }\n",
        "interface C { b: number; }\ninterface C { d: number; }\nclass C { a = 1; }\n",
        "abstract class C { a = 1; }\ninterface C { b: number; }\nclass D extends C { }\n",
        // Of a module, neither exported.
        "class C { a = 1; }\ninterface C { b: number; }\nexport const c = new C();\n",
    ] {
        rejected(source, &[("C", MERGED, MERGED_REPAIR)]);
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        // At the interface's first declaration, with the class beside.
        let at = source.find("interface C").unwrap() + "interface ".len();
        assert_eq!(usize::try_from(diagnostics[0].span.start).unwrap(), at);
        assert_eq!(diagnostics[0].notes.len(), 1);
        assert_eq!(diagnostics[0].notes[0].1, "the class");
        let class = source.find("class C").unwrap() + "class ".len();
        assert_eq!(
            usize::try_from(diagnostics[0].notes[0].0.start).unwrap(),
            class
        );
    }
}

#[test]
fn a_class_and_an_interface_one_of_which_alone_is_exported_merge() {
    // TypeScript's TS2395 at each asks for both exported or neither: the
    // row's error says that the two merge even then.
    for source in [
        "export class C { a = 1; }\ninterface C { b: number; }\n",
        "class C { a = 1; }\nexport interface C { b: number; }\n",
    ] {
        let messages: Vec<String> = found(source).into_iter().map(|(_, m, _)| m).collect();
        let of = |message: &str| messages.iter().filter(|found| *found == message).count();
        assert_eq!(of(MERGED), 1, "{source}\n{messages:?}");
        assert_eq!(messages.len(), 3, "{source}\n{messages:?}");
    }
}

#[test]
fn interfaces_merge_with_each_other_and_a_class_implements_one() {
    accepted(
        "interface I { a: number; }\ninterface I { b: number; }\ninterface J extends I { c: number; }\nclass C implements J { a = 1; b = 2; c = 3; }\nconst i: I = new C();\nconsole.log(i.a + i.b);\n",
    );
    // A class and an interface of one name in two scopes merge nothing.
    accepted(
        "class C { a = 1; }\nfunction f(): number { interface C { b: number; } const c: C = { b: 2 }; return c.b; }\nconsole.log(f() + new C().a);\n",
    );
}

const REASON: &str =
    "no constructor runs to assign a static field, so TypeScript cannot check its reads";

#[test]
fn a_static_field_of_no_initializer_is_rejected() {
    for (field, modifiers, name, ty) in [
        ("static x: number;", "static", "x", "number"),
        ("static #x: number;", "static", "#x", "number"),
        (
            "static x: number; static { C.x = 1; }",
            "static",
            "x",
            "number",
        ),
        ("static \"a-b\": number;", "static", "\"a-b\"", "number"),
        // The repair keeps the field's own modifiers.
        (
            "static readonly x: string;",
            "static readonly",
            "x",
            "string",
        ),
        (
            "static accessor x: number;",
            "static accessor",
            "x",
            "number",
        ),
        (
            "private /* c */ static readonly x: number;",
            "private static readonly",
            "x",
            "number",
        ),
    ] {
        let help = format!(
            "write a value, `{modifiers} {name}: {ty} = <value>;`, or declare a type that holds `undefined`, `{modifiers} {name}: {ty} | undefined = undefined;`: {REASON}"
        );
        rejected(
            &format!("class C {{ {field} }}\n"),
            &[(
                name,
                &format!("the static field `{name}` must be initialized"),
                &help,
            )],
        );
    }
    // A type that holds `undefined`, a function's in parentheses, none.
    for (field, help) in [
        (
            "static x: number | undefined;",
            format!("write a value, `static x: number | undefined = undefined;`: {REASON}"),
        ),
        (
            "static x: () => number;",
            format!(
                "write a value, `static x: () => number = <value>;`, or declare a type that holds `undefined`, `static x: (() => number) | undefined = undefined;`: {REASON}"
            ),
        ),
    ] {
        rejected(
            &format!("class C {{ {field} }}\n"),
            &[("x", "the static field `x` must be initialized", &help)],
        );
    }
}

#[test]
fn an_optional_static_field_is_rejected() {
    for field in ["static x?: number;", "static x?: number = 1;"] {
        rejected(
            &format!("class C {{ {field} }}\n"),
            &[(
                "x",
                "the static field `x` cannot be optional",
                "declare it with a type that holds `undefined` and a value, `static x: number | undefined = undefined;`",
            )],
        );
    }
}

#[test]
fn an_optional_static_field_of_a_value_and_no_type_keeps_its_value() {
    rejected(
        "class C { private static x? = 1; }\n",
        &[(
            "x",
            "the static field `x` cannot be optional",
            "remove the `?`, as the field has its value: `private static x = …;`",
        )],
    );
}

#[test]
fn the_uses_of_a_class_whose_static_has_no_value_are_the_field_s_error() {
    // A static read by a key that is no literal, which the lowering refuses
    // of a class it lowers, is not told beside the field's error, its root.
    for (field, value) in [
        (
            "static a: number;",
            "the static field `a` must be initialized",
        ),
        (
            "static accessor a: number;",
            "the static field `a` must be initialized",
        ),
        (
            "static a?: number;",
            "the static field `a` cannot be optional",
        ),
    ] {
        let source = format!(
            "class C {{\n  {field}\n  static b = 2;\n}}\nconst k = \"b\" as \"a\" | \"b\";\nconsole.log(C[k]);\n"
        );
        let found = found(&source);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].1, value);
    }
}

#[test]
fn an_initialized_static_and_an_instance_s_field_are_accepted() {
    accepted(
        "class C {\n  static x: number | undefined = undefined;\n  static y = 1;\n  static readonly z: string = \"z\";\n  static #p = 2;\n  static accessor q = 3;\n  static m(): number { return C.#p; }\n  a?: number;\n  b: number;\n  constructor() { this.b = 1; }\n}\nconsole.log(C.m());\n",
    );
}

#[test]
fn a_static_field_the_pin_reports_is_the_pin_s_error() {
    // TS1255, and TS7008 of a field of no type.
    for source in [
        "class C { static x!: number; }\n",
        "class C { static x; }\n",
    ] {
        let found = found(source);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(!found[0].1.contains("must be initialized"), "{found:?}");
    }
}

#[test]
fn many_findings_are_checked_within_a_time_bound() {
    // Every walk is linear in the source: a deep nest of functions, each
    // with a `this`; many parts of one merged interface; many fields.
    let mut nested = String::new();
    for _ in 0..150 {
        nested.push_str("function f(): void { const o = { m(): void { this; } };\n");
    }
    nested.push_str(&"}".repeat(150));
    let mut parts = String::from("class C {}\n");
    for index in 0..2_000 {
        writeln!(parts, "interface C {{ m{index}: number; }}").unwrap();
    }
    let mut fields = String::from("class C {\n");
    for index in 0..5_000 {
        writeln!(fields, "static x{index}: number;").unwrap();
    }
    fields.push('}');
    let started = Instant::now();
    for (source, errors) in [(nested, 150), (parts, 1), (fields, 5_000)] {
        assert_eq!(found(&source).len(), errors);
    }
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_parameter_property_the_pin_rejects_is_the_pin_s_error() {
    // TS2369, TS1187 and TS1090: the modifier is the fault, so no refusal
    // says that the fixed program cannot be compiled.
    for source in [
        "class C { m(public x: number): number { return x; } }\n",
        "class C { set x(public v: number) {} }\n",
        "function f(private x: number): number { return x; }\nconsole.log(f(1));\n",
        "const f = (public x: number): number => x;\nconsole.log(f(1));\n",
        "class C { constructor(private { a }: { a: number }) { console.log(a); } }\n",
        "class C { m(static a: number): number { return a; } }\n",
    ] {
        let found = found(source);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert!(!found[0].1.contains("cannot lower"), "{found:?}");
    }
    // The rest of the function is walked past it.
    let found = found(
        "class C { m(public x: number, k: string): void { class D { [k]: number = 1; } console.log(x, D); } }\n",
    );
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn a_this_parameter_of_a_constructors_type_has_typescripts_error_alone() {
    for source in [
        "class B { v = 1; }\ntype A = new (this: B) => B;\n",
        "class B { v = 1; }\ninterface A { new (this: B): B }\n",
        "class B { v = 1; }\ntype A = { new (this: B): B };\n",
    ] {
        let messages: Vec<String> = found(source)
            .into_iter()
            .filter(|(at, _, _)| at.starts_with("this"))
            .map(|(_, message, _)| message)
            .collect();
        assert_eq!(
            messages,
            ["A constructor cannot have a 'this' parameter."],
            "{source}"
        );
    }
    // A function type's is the row's.
    let messages: Vec<String> = found("class B { v = 1; }\ntype F = (this: B) => B;\n")
        .into_iter()
        .map(|(_, message, _)| message)
        .collect();
    assert_eq!(messages, [PARAMETER]);
}
