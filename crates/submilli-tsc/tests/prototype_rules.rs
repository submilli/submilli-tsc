//! Row `prototype-mutation` (the operator's O-85; PRF-009,
//! `prototype_rules`, STC0126): an object literal's `__proto__: v`, which
//! sets its prototype, and a class's `prototype` are rejected, each with
//! its repair; what makes an own property of the name is not.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::FileId;
use submilli_tsc::Features;

const FILE: FileId = FileId(0);

const LITERAL: &str =
    "`__proto__` sets the prototype of the object literal, and objects have no prototype to set";
const LITERAL_REPAIR: &str = "spread the value to copy its properties (`{ ...base, x: 1 }`), or write a class that extends its class; for a property of that name, write its key computed (`[\"__proto__\"]: value`)";

/// Each diagnostic of `source`: the text it spans, its message and help.
fn found(source: &str) -> Vec<(String, String, Vec<String>)> {
    let diagnostics = match common::check_script_with(Features::BUILT, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    };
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

fn literal(at: &str) -> (String, String, Vec<String>) {
    (
        at.to_string(),
        LITERAL.to_string(),
        vec![LITERAL_REPAIR.to_string()],
    )
}

fn class(at: &str, name: &str) -> (String, String, Vec<String>) {
    (
        at.to_string(),
        format!("the class `{name}` has no prototype object to read"),
        vec![format!(
            "declare the member in the class `{name}`, and call its methods on an instance"
        )],
    )
}

#[test]
fn a_proto_property_of_an_object_literal_is_rejected_at_its_name() {
    // The one error of the literal: the lowering's refusal is its.
    assert_eq!(
        found(
            "const base = { a: 1 };\nconst p = { __proto__: base, b: 2 };\nconst q = { c: [{ \"__proto__\": null }] };\nconsole.log(p.b, q.c.length);\n"
        ),
        [literal("__proto__"), literal("\"__proto__\"")]
    );
    // In a pattern's default.
    assert_eq!(
        found(
            "let x: unknown;\nconst from: { a?: unknown } = {};\n({ a: x = { __proto__: null, a: 2 } } = from);\nconsole.log(x);\n"
        ),
        [literal("__proto__")]
    );
    // An error of the pin's at the name is the one error.
    let excess = found("const x: { a: number } = { __proto__: null, a: 2 };\nconsole.log(x.a);\n");
    assert_eq!(excess.len(), 1, "{excess:?}");
    assert!(
        excess[0]
            .1
            .starts_with("Object literal may only specify known properties"),
        "{excess:?}"
    );
}

#[test]
fn an_own_property_named_proto_is_accepted() {
    let source = "const __proto__ = 1;\nconst s = { __proto__, b: 2 };\nconst c = { [\"__proto__\"]: 5 };\nconst m = { __proto__(): number { return 1; } };\nlet x = 0;\n({ __proto__: x } = c);\nconst { __proto__: y } = c;\nclass C { prototype = 1; __proto__ = 2; }\nconst o = new C();\nconsole.log(s.b, m.__proto__(), x, y, o.prototype, o.__proto__);\n";
    assert_eq!(found(source), []);
}

#[test]
fn a_classs_prototype_is_rejected_at_the_read() {
    assert_eq!(
        found(
            "class C { m(): number { return 1; } }\nconst p = C.prototype;\nconsole.log(p.m(), C[\"prototype\"].m(), Error.prototype === undefined);\n"
        ),
        [
            class("C.prototype", "C"),
            class("C[\"prototype\"]", "C"),
            (
                "Error.prototype".to_string(),
                "the class `Error` has no prototype object to read".to_string(),
                vec!["call the methods of `Error` on an instance; a member to add to a class declared outside this program is a function of your own that takes the instance".to_string()],
            ),
        ]
    );
    // Of a generic class, whose `prototype` TypeScript types with `any`:
    // the read is the one error.
    assert_eq!(
        found("class G<T> { v?: T; }\nconst g = G.prototype;\nconsole.log(g === undefined);\n"),
        [class("G.prototype", "G")]
    );
    // Through `this`, and where a static member gives the class's name the
    // prototype's `any` (from row `any-ban`'s tests).
    for (body, at) in [
        ("return this.prototype;", "this.prototype"),
        ("const q = G.prototype; return q;", "G.prototype"),
        ("return G[(\"prototype\")];", "G[(\"prototype\")]"),
    ] {
        assert_eq!(
            found(&format!(
                "class G<T> {{ v?: T; static p() {{ {body} }} }}\nconsole.log(1);\n"
            )),
            [class(at, "G")],
            "{body}"
        );
    }
}

#[test]
fn a_prototype_has_one_error_beside_what_reads_or_writes_it() {
    // A method written through it, which is a write to a method too.
    assert_eq!(
        found("class C { m(): number { return 1; } }\nC.prototype.m = () => 2;\n"),
        [class("C.prototype", "C")]
    );
    // The prototype written.
    for target in ["C.prototype", "C[\"prototype\"]", "(C!).prototype"] {
        assert_eq!(
            found(&format!(
                "class C {{ m(): number {{ return 1; }} }}\n{target} = new C();\n"
            )),
            [class(target, "C")],
            "{target}"
        );
    }
    // A function whose inferred result holds a generic class's `any`.
    assert_eq!(
        found("class G<T> { v?: T; }\nfunction p() { return G.prototype; }\nconsole.log(1);\n"),
        [class("G.prototype", "G")]
    );
    // The pin's error in a value beside the name, and no refusal.
    let beside: Vec<String> = found("const n = { __proto__: {}, b: nope };\nconsole.log(1);\n")
        .into_iter()
        .map(|(at, _, _)| at)
        .collect();
    assert_eq!(beside, ["nope", "__proto__"]);
}

#[test]
fn the_other_forms_of_the_row_are_the_pins_errors() {
    let source = "class C {}\nfunction f(): void {}\nconst o = { a: 1 };\nObject.create(o);\nObject.setPrototypeOf(o, o);\nObject.getPrototypeOf(o);\nObject.defineProperty(o, \"a\", {});\nconsole.log(f.prototype, o.__proto__);\nReflect.has(o, \"a\");\n";
    let messages: Vec<String> = found(source)
        .into_iter()
        .map(|(_, message, _)| message)
        .collect();
    assert_eq!(messages.len(), 7, "{messages:?}");
    assert!(
        messages
            .iter()
            .all(|message| message.contains("does not exist on type")
                || message.starts_with("Cannot find name 'Reflect'")),
        "{messages:?}"
    );
}

#[test]
fn the_rule_walks_nested_literals_in_bounded_time() {
    let mut source = String::from("class C { m(): number { return 1; } }\n");
    for index in 0..3_000 {
        writeln!(
            source,
            "const p{index} = {{ __proto__: null, b: C.prototype }};"
        )
        .unwrap();
    }
    source.push_str("let x: unknown;\n");
    source.push_str(&"({ a: ".repeat(300));
    source.push('x');
    source.push_str(&" })".repeat(300));
    source.push_str(";\n");
    let started = Instant::now();
    assert_eq!(found(&source).len(), 6_000);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}
