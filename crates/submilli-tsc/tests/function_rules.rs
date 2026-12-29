//! Rows `arguments` (the operator's O-59) and `function-expando` (O-84;
//! PRF-013, `function_rules`): a read of the `arguments` object is rejected
//! (STC0055) at the read; a write of a property onto a function, and an
//! interface of a call signature and a field, are rejected (STC0054) at
//! the write's target and at the interface's name. Each has the row's
//! repair, and the lowering's refusals of the same forms are those
//! errors'. TypeScript accepts each (`tsc --strict`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use submilli_front_end::{Diagnostic, FileId};
use submilli_tsc::Features;

const FILE: FileId = FileId(0);

const ARGUMENTS: &str = "The 'arguments' object is excluded from this language profile.";
const ARGUMENTS_REPAIR: &str = "declare a rest parameter (`...args: T[]`) and read it instead: it holds the arguments, each of its type";
const PROPERTY: &str = "Properties on functions are excluded from this language profile.";
const PROPERTY_REPAIR: &str = "keep the value in a binding of its own, or make an object that holds the function as a method beside the value";
const INTERFACE: &str =
    "Interfaces with a call signature and fields are excluded from this language profile.";
const INTERFACE_REPAIR: &str = "declare an interface of the fields with the function as a method beside them, or a function type of the call signature alone";

const REFUSAL: &str = "this compiler cannot lower ";

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    match common::check_script_with(Features::NONE, source, FILE) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.into_diagnostics(FILE),
    }
}

/// Each diagnostic of `source`: the text it spans, its message and help.
fn found(source: &str) -> Vec<(String, String, Vec<String>)> {
    diagnostics(source)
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

fn error(at: &str, message: &str, repair: &str) -> (String, String, Vec<String>) {
    (
        at.to_string(),
        message.to_string(),
        vec![repair.to_string()],
    )
}

#[test]
fn a_read_of_the_arguments_object_is_rejected_at_the_read() {
    let source = "function f(): unknown { const a = arguments; return a; }\nfunction g(): unknown { const h = () => arguments; return h(); }\nfunction k(): unknown { let t: typeof arguments | undefined; return { arguments, t }; }\nf(); g(); k();\n";
    assert_eq!(
        found(source),
        [
            error("arguments", ARGUMENTS, ARGUMENTS_REPAIR),
            error("arguments", ARGUMENTS, ARGUMENTS_REPAIR),
            error("arguments", ARGUMENTS, ARGUMENTS_REPAIR),
            error("arguments", ARGUMENTS, ARGUMENTS_REPAIR),
        ]
    );
}

#[test]
fn a_read_in_a_shorthand_propertys_default_is_rejected_at_it() {
    // The default of a pattern's shorthand property, `{ x = arguments }`,
    // is a read (not the shorthand's name, whose value symbol is `x`'s).
    let source = "function f(): unknown { let x: unknown; ({ x = arguments } = {}); return x; }\nconsole.log(f());\n";
    assert_eq!(
        found(source),
        [error("arguments", ARGUMENTS, ARGUMENTS_REPAIR)]
    );
}

#[test]
fn a_name_arguments_that_is_no_read_of_the_object_is_no_error_of_the_row() {
    // A member named `arguments`, and a rest parameter.
    let source = "const o = { arguments: 1 };\nfunction f(...args: number[]): number { return args.length + o.arguments; }\nf(1);\n";
    assert_eq!(found(source), []);
    // At the top level the name resolves to nothing: the pin's error alone.
    let all = found("console.log(arguments);\n");
    assert!(
        all.iter().all(|(_, message, _)| message != ARGUMENTS),
        "{all:?}"
    );
}

#[test]
fn a_write_of_a_property_onto_a_function_is_rejected_at_its_target() {
    let source = "function f(): number { return 1; }\nf.p = 2;\nf[\"q\"] = 3;\nconst g = () => 1;\ng.r = 4;\nconst h = function (): number { return 2; };\nh.s = 5;\nconsole.log(f.p, f.q, g.r, h.s);\n";
    assert_eq!(
        found(source),
        [
            error("f.p", PROPERTY, PROPERTY_REPAIR),
            error("f[\"q\"]", PROPERTY, PROPERTY_REPAIR),
            error("g.r", PROPERTY, PROPERTY_REPAIR),
            error("h.s", PROPERTY, PROPERTY_REPAIR),
        ]
    );
    // The lowering's refusal of the function with properties is theirs.
    assert!(
        diagnostics(source)
            .iter()
            .all(|d| !d.message.starts_with(REFUSAL))
    );
}

#[test]
fn a_read_of_a_property_written_onto_a_closure_is_that_writes_error() {
    // The read, in a function or stored, by name or by a literal key: the
    // rule's error at the write is its root (no refusal that stays once
    // the write is gone).
    for (source, write) in [
        (
            "const f = (): number => 1;\nf.x = 1;\nfunction main(): number { return f.x; }\nconsole.log(main());\n",
            "f.x",
        ),
        (
            "const f = () => 1;\nf[\"p\"] = 1;\nconst r = f[\"p\"];\nconsole.log(r);\n",
            "f[\"p\"]",
        ),
        (
            "const f = function (): number { return 1; };\nf.x = 1;\nfunction main(): number { return f[\"x\"]; }\nconsole.log(main());\n",
            "f.x",
        ),
    ] {
        assert_eq!(
            found(source),
            [error(write, PROPERTY, PROPERTY_REPAIR)],
            "{source}"
        );
    }
}

#[test]
fn a_write_of_a_property_onto_what_is_no_functions_declaration_is_no_error_of_the_row() {
    // An object's property, and a function's existing member.
    let source = "const o = { p: 1 };\no.p = 2;\nconsole.log(o.p);\n";
    assert_eq!(found(source), []);
    // A `let` of a function is no expando declaration: the pin's TS2339.
    let all = found("let g = () => 1;\ng.r = 4;\n");
    assert!(
        all.iter().all(|(_, message, _)| message != PROPERTY),
        "{all:?}"
    );
}

#[test]
fn an_interface_of_a_call_signature_and_a_field_is_rejected_once_at_its_first_name() {
    // (An interface's accessor is a field too; the lowering's refusal of
    // it, beside, is its own.)
    let source = "interface F { (x: number): number; p: number; }\ninterface G { (x: number): number; }\ninterface G { get q(): number; }\ninterface B { r: string; }\ninterface H extends B { (): void; }\n";
    let rules: Vec<_> = found(source)
        .into_iter()
        .filter(|(_, message, _)| !message.starts_with("this compiler cannot lower"))
        .collect();
    assert_eq!(
        rules,
        [
            error("F", INTERFACE, INTERFACE_REPAIR),
            error("G", INTERFACE, INTERFACE_REPAIR),
            error("H", INTERFACE, INTERFACE_REPAIR),
        ]
    );
}

#[test]
fn an_interface_of_a_call_signature_and_methods_alone_is_no_error_of_the_row() {
    let source = "interface F { (x: number): number; m(): void; }\ninterface P { p: number; }\ninterface N { new (): P; p: number; }\n";
    let all = found(source);
    assert!(
        all.iter().all(|(_, message, _)| message != INTERFACE),
        "{all:?}"
    );
}

#[test]
fn many_reads_and_writes_are_checked_within_a_time_bound() {
    let mut source = String::new();
    for index in 0..2_000 {
        writeln!(
            source,
            "function f{index}(): unknown {{ return arguments; }}\nf{index}.p = {index};\ninterface I{index} {{ (): void; p: number; }}"
        )
        .unwrap();
    }
    let started = Instant::now();
    let all = found(&source);
    assert_eq!(all.len(), 6_000);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}
