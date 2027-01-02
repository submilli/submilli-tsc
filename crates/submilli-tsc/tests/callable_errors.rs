//! The prelude's `Error` classes beside a value of their name (INT-630,
//! I-4379): since upstream's SUB-2953 each of `Error`, `RangeError`,
//! `ReferenceError`, `SyntaxError`, `TypeError` and `URIError` is a class
//! and a `const` of its constructor's interface, which the global scope
//! renders as an interface beside the value (D-703). Every answer about a
//! class is the same for both forms (D-2243), but for the three that are
//! TypeScript's own of a class over an interface
//! (`a_member_over_errors_is_as_typescript_has_it`), which two things hold:
//!
//! - the programs of `both_forms`, each checked and lowered with the
//!   contract pin's declarations, the classes alone, and with the later
//!   form (`common::constructor_values`);
//! - the tests of the rules of exceptions and of nominal classes, which this
//!   target runs again: its name has `common::runtime` give the later form.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    // Each file run again loads the helpers as its own target does.
    clippy::duplicate_mod
)]

mod common;

#[path = "exception_rules.rs"]
mod exception_rules;
#[path = "lowering_exceptions.rs"]
mod lowering_exceptions;
#[path = "lowering_field_checks.rs"]
mod lowering_field_checks;
#[path = "nominal_hooks.rs"]
mod nominal_hooks;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{FileId, FrontEnd, PackageDeclaration, ScriptRequest, TypedAst};
use submilli_tsc::{FeaturedFrontEnd, Features};

const FILE: FileId = FileId(4);

/// The tree and the errors, `<code> <text it is at>`, of `source` where the
/// errors' classes are values (`are_values`) or classes alone.
fn checked(source: &str, are_values: bool) -> (TypedAst, Vec<String>) {
    let mut declarations = common::runtime_of(are_values);
    let stdlib = declarations.split_off(3);
    let host = declarations.split_off(1);
    let prelude: Vec<&PackageDeclaration> = declarations.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    };
    let found = submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .expect("no syntax error");
    let text = |start: u32, end: u32| {
        &source[usize::try_from(start).unwrap()..usize::try_from(end).unwrap()]
    };
    let mut errors: Vec<String> = found
        .iter()
        .map(|found| format!("{} {}", found.code, text(found.span.start, found.span.end)))
        .collect();
    let lowered = FeaturedFrontEnd(Features::BUILT)
        .parse_script(source.to_string(), FILE)
        .check(&request)
        .unwrap();
    // The lowering's own refusals, of a program the rules accept.
    if errors.is_empty() {
        errors.extend(lowered.diagnostics.iter().map(|found| {
            format!(
                "{} {}",
                found.message,
                text(found.span.start, found.span.end)
            )
        }));
    }
    (lowered.typed_ast, errors)
}

/// Asserts the errors of each of `cases`, a program with the errors it has,
/// at both forms of the prelude.
fn both_forms(cases: &[(&str, &[&str])]) {
    let mut wrong = String::new();
    for (source, expected) in cases {
        for are_values in [false, true] {
            let (_, found) = checked(source, are_values);
            if found != *expected {
                let _ = writeln!(
                    wrong,
                    "{source}\n  values: {are_values}\n  expected {expected:?}\n  found    {found:?}"
                );
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

#[test]
fn a_caught_error_and_a_thrown_one_are_as_their_rules_have_them() {
    both_forms(&[
        (
            "try { throw new Error(\"a\"); } catch (e) { console.log(e.message, e.name); }\n",
            &[],
        ),
        (
            "try { throw new TypeError(\"a\"); } catch (e: TypeError) { console.log(e.message); } catch (e: Error) { console.log(e.name); }\n",
            &[],
        ),
        (
            "throw { message: \"m\" };\n",
            &["STC0043 { message: \"m\" }"],
        ),
        (
            "throw { name: \"n\", message: \"m\" };\n",
            &["STC0043 { name: \"n\", message: \"m\" }"],
        ),
        ("throw \"s\";\n", &["STC0043 \"s\""]),
        ("throw TypeError;\n", &["STC0043 TypeError"]),
        (
            "const e: RangeError = new TypeError(\"t\");\nconsole.log(e.message);\n",
            &["TS2322 e"],
        ),
        (
            "const e: Error = { name: \"n\", message: \"m\" };\nconsole.log(e.message);\n",
            &["TS2322 e"],
        ),
        (
            "const e: Error = new RangeError(\"t\");\nconsole.log(e.message);\n",
            &[],
        ),
    ]);
}

#[test]
fn a_literal_of_two_errors_holds_both_classes() {
    both_forms(&[
        (
            "const all = [new TypeError(\"t\"), new RangeError(\"r\")];\nconst first: TypeError | RangeError | undefined = all[0];\nconsole.log(first?.message, all.length);\n",
            &[],
        ),
        (
            "const all: (TypeError | RangeError)[] = [new TypeError(\"t\"), new RangeError(\"r\")];\nfor (const e of all) { if (e instanceof TypeError) console.log(\"t\", e.message); else { const r: RangeError = e; console.log(r.message); } }\n",
            &[],
        ),
        (
            "const all = [new TypeError(\"t\"), new RangeError(\"r\")];\nconst one: TypeError[] = all;\nconsole.log(one.length);\n",
            &["TS2322 one"],
        ),
    ]);
}

#[test]
fn a_predicate_of_a_generic_subclass_is_a_predicate() {
    both_forms(&[
        (
            "class W<T> extends Error { held: T; constructor(m: string, held: T) { super(m); this.held = held; } }\nfunction is(e: Error): e is W<unknown> { return e instanceof W; }\nconst e: Error = new W(\"w\", 5);\nif (is(e)) console.log(e.held);\n",
            &[],
        ),
        // `RegExp` is a class beside a value at both forms.
        (
            "class P<T> extends RegExp { held: T; constructor(m: string, held: T) { super(m); this.held = held; } }\nfunction is(e: RegExp): e is P<unknown> { return e instanceof P; }\nconst e: RegExp = new P(\"w\", 5);\nif (is(e)) console.log(e.held);\n",
            &[],
        ),
    ]);
}

#[test]
fn an_instance_of_a_class_is_narrowed_to_it() {
    both_forms(&[
        (
            "function f(e: unknown): string { if (e instanceof RangeError) { const r: RangeError = e; return r.message; } return e instanceof Error ? e.name : \"-\"; }\nconsole.log(f(new RangeError(\"r\")), f(1));\n",
            &[],
        ),
        (
            "function f(e: TypeError | RangeError): string { if (e instanceof RangeError) { return e.message; } const t: TypeError = e; return t.name; }\nconsole.log(f(new RangeError(\"r\")));\n",
            &[],
        ),
        (
            "const e: RangeError | TypeError = Math.random() > 2 ? new TypeError(\"t\") : new RangeError(\"x\");\nif (e instanceof RangeError) e.message = \"y\";\nelse e.message = \"z\";\nconsole.log(e.message);\n",
            &[],
        ),
    ]);
}

/// A class's constructor has no prototype object to read (row
/// `prototype-mutation`, O-85); a value's interface has no such member
/// either, so that no type with one takes the value.
#[test]
fn a_constructors_prototype_is_no_member() {
    both_forms(&[(
        "console.log(RegExp.prototype.source);\n",
        &["TS2339 prototype"],
    )]);
    let (_, found) = checked("console.log(Error.prototype === undefined);\n", false);
    assert_eq!(found, ["STC0126 Error.prototype"]);
    for (source, expected) in [
        (
            "console.log(Error.prototype === undefined);\n",
            "TS2339 prototype",
        ),
        (
            "const { prototype } = TypeError;\nconsole.log(prototype);\n",
            "TS2339 prototype",
        ),
        (
            "const C: { prototype: Error } = TypeError;\nconsole.log(C.prototype.name);\n",
            "TS2741 C",
        ),
    ] {
        let (_, found) = checked(source, true);
        assert_eq!(found, [expected], "{source}");
    }
}

/// The instance a constructor makes is asked of its type: the class of the
/// value it is the type of, and TypeScript's union of every construct
/// signature for a program's own interface.
#[test]
fn the_value_beside_a_class_constructs_that_class() {
    let (_, found) = checked(
        "interface Own extends ErrorConstructor { new (k: number): RangeError; }\ndeclare const C: Own;\nfunction f(e: unknown): void { if (e instanceof C) { const r: RangeError = e; console.log(r.message); } }\nf(1);\n",
        true,
    );
    assert!(found.contains(&"TS2322 r".to_string()), "{found:?}");
    both_forms(&[(
        "function f(e: unknown): void { if (e instanceof Temporal.PlainDate) { const d: Temporal.PlainDate = e; console.log(d.year); } else if (e instanceof RegExp) console.log(e.source); }\nf(1);\n",
        &[],
    )]);
}

#[test]
fn a_class_extends_each_of_the_six() {
    for class in common::constructor_values::CLASSES {
        both_forms(&[(
            &format!(
                "class Own extends {class} {{ code = 1; }}\nclass Deep extends Own {{ constructor(m: string) {{ super(m, {{ cause: 1 }}); }} }}\nconst own: {class} = new Deep(\"m\");\nconsole.log(own.message, own.name, own instanceof Own ? own.code : 0, Deep.isError(own), Own.isError(1));\n"
            ),
            &[],
        )]);
    }
    // A static through a class alone of the prelude that extends `Error`.
    both_forms(&[
        (
            "class Own extends TimeoutError {}\nconsole.log(Own.isError(new Own(\"t\")));\n",
            &[],
        ),
        (
            "class Own extends Error { override message: \"fixed\" = \"fixed\"; }\nconsole.log(new Own().message);\n",
            &[],
        ),
        (
            "class Own extends Error { override message = 1; }\nconsole.log(new Own().message);\n",
            &["TS2416 message"],
        ),
        (
            "class Own extends Error { code = 1; }\nconst own: Own = new Error(\"m\");\nconsole.log(own.code);\n",
            &["TS2741 own"],
        ),
    ]);
}

#[test]
fn a_pattern_reads_a_member_every_class_of_a_union_inherits() {
    both_forms(&[(
        "class One extends Error { a = 1; }\nclass Two extends Error { b = 2; }\nfunction f(e: One | Two): string { const { message } = e; return message + e.name; }\nconsole.log(f(new One(\"o\")), f(new Two(\"t\")));\n",
        &[],
    )]);
}

#[test]
fn a_declaration_of_the_program_of_an_errors_name_is_the_programs() {
    both_forms(&[
        // A class of the name hides the global one: it is no `Error`.
        (
            "class TypeError { message = \"m\"; }\ntry { throw new TypeError(); } catch (e) { console.log(e.message); }\n",
            &["STC0043 new TypeError()"],
        ),
        // An interface of the program is no class, whatever it is named.
        (
            "interface Failed { message: string; name: string; }\nconst f: Failed = { message: \"m\", name: \"n\" };\nconst g: Failed = new Error(\"e\");\nconsole.log(f.message, g.message);\n",
            &[],
        ),
    ]);
}

#[test]
fn an_error_is_made_by_a_call_and_through_a_constructor_held() {
    for source in [
        "const e = Error(\"x\");\nconst own: Error = e;\nconsole.log(own.message);\n",
        "const e = Error();\nconst t: TypeError = TypeError(\"x\", { cause: e });\nconsole.log(t.message, t.cause === e, t instanceof TypeError);\n",
        "function make(C: ErrorConstructor, m: string): Error { return C(m); }\nconsole.log(make(Error, \"a\").message, make(TypeError, \"b\").name);\n",
        "function make(C: ErrorConstructor, m: string): Error { return new C(m, { cause: 1 }); }\nconsole.log(make(RangeError, \"a\").message);\n",
        "const C: ErrorConstructor = TypeError;\nconsole.log(C === TypeError, C.isError(C(\"x\")));\n",
        "throw SyntaxError(\"s\");\n",
        "const C = RangeError;\nconst e: RangeError = C(\"m\");\nconsole.log(e.message);\n",
    ] {
        let (typed_ast, found) = checked(source, true);
        assert_eq!(found, [""; 0], "{source}");
        assert_eq!(common::placeholders(&typed_ast), [], "{source}");
    }
    // The classes alone are called with `new` only, as TypeScript has it.
    let (_, found) = checked("const e = Error(\"x\");\nconsole.log(e.message);\n", false);
    assert_eq!(found, ["TS2348 Error(\"x\")"]);
}

#[test]
fn a_constructor_takes_what_its_signature_does() {
    for (source, expected) in [
        ("console.log(Error(1).message);\n", "TS2345 1"),
        ("console.log(TypeError(\"a\", 1).message);\n", "TS2769 1"),
        (
            "const t: TypeError = RangeError(\"r\");\nconsole.log(t.message);\n",
            "TS2322 t",
        ),
        // The interface has one signature, whose second parameter takes no
        // index: TypeScript's library has a second overload of `message`
        // alone, which this takes (SUB-2953's record, I-4440).
        (
            "console.log([\"a\", \"b\"].map(Error).length);\n",
            "TS2345 Error",
        ),
        (
            "console.log(TimeoutError(\"t\").message);\n",
            "TS2348 TimeoutError(\"t\")",
        ),
    ] {
        let (_, found) = checked(source, true);
        assert_eq!(found, [expected], "{source}");
    }
}

/// The class asked of each type of a union is found in constant time, a
/// class beside a value's too: a literal of `count` errors of the classes of
/// as many of the program.
#[test]
fn a_literal_of_many_errors_is_checked_in_bounded_time() {
    let mut source = String::new();
    for index in 0..300 {
        let _ = writeln!(
            source,
            "class E{index} extends Error {{ k{index} = {index}; }}"
        );
    }
    let elements: Vec<String> = (0..300)
        .map(|index| format!("new E{index}(\"m\")"))
        .collect();
    let _ = writeln!(
        source,
        "const all = [{}];\nconsole.log(all.length);",
        elements.join(", ")
    );
    let started = Instant::now();
    let (_, found) = checked(&source, true);
    assert_eq!(found, [""; 0]);
    let limit = common::time_limits::time_limit(Duration::from_secs(20));
    assert!(started.elapsed() < limit, "{:?}", started.elapsed());
}

/// A union of constructors holds each one, as one of their instances holds
/// each class: the interfaces differ by what they construct alone.
#[test]
fn constructors_of_two_classes_are_held_together() {
    for source in [
        "const all: ErrorConstructor[] = [RangeError, TypeError];\nconsole.log(all.length);\n",
        "for (const C of [RangeError, TypeError, SyntaxError]) console.log(new C(\"m\").name, C(\"n\").name);\n",
        "const C = Math.random() > 2 ? RangeError : TypeError;\nconst e: RangeError | TypeError = C(\"m\");\nconsole.log(e.name);\n",
        "function pick(k: number): ErrorConstructor { return k > 0 ? RangeError : TypeError; }\nconsole.log(new (pick(1))(\"m\").name);\n",
        "const by: Record<string, ErrorConstructor> = { r: RangeError, t: TypeError };\nconsole.log(by[\"r\"] === RangeError);\n",
    ] {
        let (_, found) = checked(source, true);
        assert_eq!(found, [""; 0], "{source}");
    }
    let (_, found) = checked(
        "const C = Math.random() > 2 ? RangeError : TypeError;\nconst e: RangeError = C(\"m\");\nconsole.log(e.name);\n",
        true,
    );
    assert_eq!(found, ["TS2322 e"]);
}

/// An interface that extends a class declares a type and no value of the
/// class (D-924): its heritage is no error, and a value of it is held at no
/// place of the class, wherever the check meets the pair first (the strict
/// relation keeps what it related).
#[test]
fn a_value_of_an_interface_over_a_class_is_no_instance_of_it() {
    const USE: &str = "const i: I = { name: \"a\", message: \"b\", code: 1 };\n";
    let before = format!(
        "function g(i: I): Error {{ return i; }}\ninterface I extends Error {{ code: number }}\n{USE}console.log(g(i).message);\n"
    );
    let after = format!(
        "interface I extends Error {{ code: number }}\nfunction f(e: Error): string {{ return e.message; }}\n{USE}console.log(f(i));\n"
    );
    let united = format!(
        "interface I extends Error {{ code: number }}\nfunction f(e: Error | undefined): string {{ return e?.message ?? \"\"; }}\n{USE}console.log(f(i));\n"
    );
    let thrown = format!("interface I extends Error {{ code: number }}\n{USE}throw i;\n");
    both_forms(&[
        (&before, &["TS2322 return"]),
        (&after, &["TS2345 i"]),
        (&united, &["TS2345 i"]),
        (&thrown, &["STC0043 i"]),
        (
            "interface I extends RangeError { code: number }\ninterface J extends Error { }\nfunction f(i: I): J { return i; }\nconsole.log(typeof f);\n",
            &["TS2322 return"],
        ),
    ]);
}

#[test]
fn an_interface_that_adds_nothing_to_a_class_extends_it() {
    both_forms(&[
        (
            "interface NetError extends TypeError { }\nfunction f(e: NetError): string { return e.message; }\nconsole.log(f(new TypeError(\"x\")));\n",
            &[],
        ),
        (
            "interface N extends RangeError { }\ninterface M<T> extends N { }\nfunction f(e: M<string>): string { return e.message; }\nconsole.log(f(new RangeError(\"x\")));\n",
            &[],
        ),
        // The heritage of a program's own classes, whose chain the
        // normalization walks too.
        (
            "class A { a = 1; }\nclass B extends A { }\ninterface I extends B { }\nfunction f(i: I): number { return i.a; }\nconsole.log(f(new B()));\n",
            &[],
        ),
        (
            "class A { a = 1; }\nclass B extends A { }\ninterface I extends B { }\nfunction f(i: I): A { return i; }\nconsole.log(typeof f);\n",
            &[],
        ),
        // It is that class, and holds its instances alone.
        (
            "interface N extends TypeError { }\nfunction f(e: N): TypeError { return e; }\nconsole.log(f(new TypeError(\"x\")).message);\n",
            &[],
        ),
        (
            "interface N extends TypeError { }\nconst e: N = new Error(\"x\");\nconsole.log(e.message);\n",
            &["TS2322 e"],
        ),
        (
            "class B extends TypeError { }\ninterface N extends B { }\nfunction f(e: N): TypeError { return e; }\nconsole.log(f(new TypeError(\"x\")).message);\n",
            &[],
        ),
        (
            "class B extends TypeError { }\ninterface N extends B { }\nfunction f(e: N): string { return e.message; }\nconsole.log(f(new Error(\"x\")));\n",
            &["TS2345 new Error(\"x\")"],
        ),
        (
            "interface N extends Error { }\nconst e: N = { name: \"n\", message: \"m\" };\nconsole.log(e.message);\n",
            &["TS2322 e"],
        ),
        // (One of type parameters TypeScript compares by its members.)
        (
            "class Box<T> { v: T; constructor(v: T) { this.v = v; } }\nclass Sub<T> extends Box<T> { }\ninterface J<T> extends Sub<T> { }\nfunction f(j: J<string>): Sub<string> { return j; }\nconsole.log(f(new Sub(\"x\")).v);\n",
            &["TS2322 return"],
        ),
        (
            "interface N extends TypeError { message: number }\nconsole.log(1);\n",
            &["TS2430 N"],
        ),
        // The message names the class that is given, as TypeScript's does.
        (
            "class A extends Error { a = 1; }\nfunction f(x: RangeError): A { return x; }\nconsole.log(typeof f);\n",
            &["TS2741 return"],
        ),
    ]);
}

#[test]
fn a_static_constructs_the_class_it_runs_on() {
    both_forms(&[
        (
            "class A extends Error { static of(m: string): A { return new this(m); } }\nconsole.log(A.of(\"s\").message);\n",
            &[],
        ),
        (
            "class A extends RangeError { }\nclass B extends A { static of(m: string): B { return new this(m); } }\nclass C extends B { }\nconsole.log(B.of(\"s\").message, C.of(\"t\") instanceof C);\n",
            &[],
        ),
        (
            "class B extends RangeError { static of(m: string): B { return new this(m); } }\nclass C<T> extends B { held: T | undefined; }\nconsole.log(C.of(\"t\") instanceof C);\n",
            &[],
        ),
        // A constructor of its own that takes less than the base's is O-160's.
        (
            "class B extends RangeError { static of(m: string): B { return new this(m); } }\nclass C extends B { constructor(n: number) { super(String(n)); } }\nconsole.log(C.of(\"t\").message);\n",
            &["STC0037 n: number"],
        ),
        (
            "class A extends RegExp { static of(m: string): A { return new this(m); } }\nconsole.log(A.of(\"s\").source);\n",
            &[],
        ),
    ]);
}

/// The reduction of a union asks a program's own interface for no signature:
/// one may be of the type of the value whose union is made.
#[test]
fn a_constructor_of_the_program_is_not_resolved_by_a_union() {
    let source = "interface E { a: number }\nfunction g(e: E) {\n  interface K { new (m: string): typeof x; a: number }\n  const kk = null as unknown as K;\n  const x = [kk, e];\n  return x.length;\n}\nconsole.log(g({ a: 1 }));\n";
    for are_values in [false, true] {
        let (_, found) = checked(source, are_values);
        let of_typescript: Vec<&String> = found
            .iter()
            .filter(|error| error.starts_with("TS"))
            .collect();
        assert!(of_typescript.is_empty(), "{are_values}: {of_typescript:?}");
    }
}

/// A class over an interface redeclares its members freely, where one over a
/// class does not: the later form has the answers of TypeScript's library.
#[test]
fn a_member_over_errors_is_as_typescript_has_it() {
    let cause = "class E extends Error { cause?: string; }\nconsole.log(new E(\"m\").cause);\n";
    assert_eq!(checked(cause, false).1, ["TS2612 cause"]);
    assert_eq!(checked(cause, true).1, Vec::<String>::new());
    // (Both are not lowered yet, I-4444.)
    for (source, before, at) in [
        (
            "class E extends Error { get message(): string { return \"x\"; } set message(v: string) { } }\nconsole.log(new E(\"a\").message);\n",
            "TS2611 ",
            "STC0025 get message()",
        ),
        (
            "class A extends Error { f(): string { return super.message; } }\nconsole.log(new A(\"a\").f());\n",
            "TS2855 ",
            "STC0025 super.message",
        ),
    ] {
        for (are_values, expected) in [(false, before), (true, at)] {
            let (_, found) = checked(source, are_values);
            assert!(
                !found.is_empty() && found.iter().all(|error| error.starts_with(expected)),
                "{found:?}"
            );
        }
    }
}
