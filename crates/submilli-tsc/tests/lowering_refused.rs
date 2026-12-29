//! The `arguments` object through the API (INT-045, D-319). In `submilli`
//! mode the operator rejects it (O-59, row `arguments`): the row's rule
//! (PRF-013) reports each read of it, with the repair, which covers the
//! lowering's refusal of the read and of each type of it. (Tagged templates,
//! refused here until CD-016's node was pinned, are lowered since:
//! `lowering_templates.rs`.)

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::{Diagnostic, FileId};

const FILE: FileId = FileId(4);

/// Row `arguments`' error (STC0055, PRF-013).
const ARGUMENTS: &str = "The 'arguments' object is excluded from this language profile.";

/// Its repair.
const ARGUMENTS_REPAIR: &str = "declare a rest parameter (`...args: T[]`) and read it instead: it holds the arguments, each of its type";

/// One diagnostic as a test reads it: the source text it is at, its
/// message, and the texts of its notes.
#[derive(Debug, PartialEq)]
struct Located {
    at: String,
    message: String,
    notes: Vec<String>,
}

fn located(source: &str) -> Vec<Located> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .map(|diagnostic| at_text(source, diagnostic))
        .collect()
}

fn at_text(source: &str, diagnostic: &Diagnostic) -> Located {
    let text = |start: u32, end: u32| {
        source[usize::try_from(start).unwrap()..usize::try_from(end).unwrap()].to_string()
    };
    Located {
        at: text(diagnostic.span.start, diagnostic.span.end),
        message: diagnostic.message.clone(),
        notes: diagnostic
            .notes
            .iter()
            .map(|(span, note)| {
                assert_eq!(*span, diagnostic.span, "a note at its construct");
                note.clone()
            })
            .collect(),
    }
}

/// The rule's error at the read `at`.
fn arguments_at(at: &str) -> Located {
    error(at, ARGUMENTS)
}

fn error(at: &str, message: &str) -> Located {
    Located {
        at: at.to_string(),
        message: message.to_string(),
        notes: Vec::new(),
    }
}

fn helps(source: &str) -> Vec<Vec<String>> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.help)
        .collect()
}

#[test]
fn a_read_of_the_arguments_object_is_refused_with_the_rest_parameter_repair() {
    let source = "function f(a: number): unknown {\n  return arguments;\n}\nfunction main(): number {\n  f(1);\n  return 0;\n}\n";
    assert_eq!(located(source), vec![arguments_at("arguments")]);
    assert_eq!(helps(source), vec![vec![ARGUMENTS_REPAIR.to_string()]]);
    // In an argument of any type, the operand of `typeof`, a condition.
    for (source, at) in [
        (
            "function g(x: unknown): number {\n  return 0;\n}\nfunction f(): number {\n  return g(arguments);\n}\nfunction main(): number {\n  return f();\n}\n",
            "arguments",
        ),
        (
            "function f(): string {\n  return typeof arguments;\n}\nfunction main(): number {\n  return f().length;\n}\n",
            "arguments",
        ),
        (
            "function f(): number {\n  if (arguments) {\n    return 1;\n  }\n  return 0;\n}\nfunction main(): number {\n  return f();\n}\n",
            "arguments",
        ),
    ] {
        assert_eq!(located(source), vec![arguments_at(at)], "{source}");
    }
}

#[test]
fn the_arguments_object_of_an_enclosing_function_is_refused_in_its_closures() {
    // An arrow function reads its enclosing function's object: the rule's
    // error at the read covers the refusal of the closure's type.
    let arrow = "function f(a: number): number {\n  const g = () => arguments;\n  g();\n  return a;\n}\nfunction main(): number {\n  return f(1);\n}\n";
    assert_eq!(located(arrow), vec![arguments_at("arguments")]);
    // A function expression has its own.
    let expression = "function f(): unknown {\n  const h = function (): unknown {\n    return arguments;\n  };\n  return h();\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n";
    assert_eq!(located(expression), vec![arguments_at("arguments")]);
    // A nested function too.
    let nested = "function f(): unknown {\n  function h(): unknown {\n    return arguments;\n  }\n  return h();\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n";
    assert_eq!(located(nested), vec![arguments_at("arguments")]);
}

#[test]
fn a_type_that_holds_the_arguments_objects_type_is_refused_as_the_object() {
    for (source, reads) in [
        // Its own type, of a local.
        (
            "function f(): number {\n  const x = arguments;\n  return 0;\n}\nfunction main(): number {\n  return f();\n}\n",
            1,
        ),
        // `typeof arguments` in a union.
        (
            "function f(): number {\n  let x: typeof arguments | undefined = undefined;\n  return 0;\n}\nfunction main(): number {\n  return f();\n}\n",
            1,
        ),
        // A shorthand property's object type.
        (
            "function f(): unknown {\n  return { arguments };\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n",
            1,
        ),
        // An array literal's type (the literal's own).
        (
            "function f(): unknown {\n  const xs: unknown[] = [arguments];\n  return xs;\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n",
            1,
        ),
        // An array of it.
        (
            "function f(): unknown {\n  return [arguments, arguments];\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n",
            2,
        ),
        // An object literal's type (the literal's own, not the
        // annotation's).
        (
            "function f(): unknown {\n  const o: { a: unknown } = { a: arguments };\n  return o;\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n",
            1,
        ),
        // A function's inferred return type, at its name.
        (
            "function f() {\n  return arguments;\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n",
            1,
        ),
    ] {
        // The rule's error at each read covers the refusal of the type.
        let found = located(source);
        let expected: Vec<Located> = (0..reads).map(|_| arguments_at("arguments")).collect();
        assert_eq!(found, expected, "{source}");
    }
}

#[test]
fn what_the_pin_rejects_of_the_arguments_object_is_its_error() {
    // The internal file's `IArguments` is empty (`global_scope::internal`):
    // its members and elements are the pin's errors.
    // (Beside it, the rule's error at the read, PRF-013: the program reads
    // the object whatever it reads of it.)
    let member = "function f(): number {\n  return arguments.length;\n}\nfunction main(): number {\n  return f();\n}\n";
    assert_eq!(
        located(member),
        vec![
            error(
                "length",
                "Property 'length' does not exist on type 'IArguments'."
            ),
            arguments_at("arguments")
        ]
    );
    // An argument the call rejects makes the call a placeholder (and the
    // rule reports the read beside the pin's error).
    let argument = "function g(x: number): number {\n  return x;\n}\nfunction f(): number {\n  return g(arguments);\n}\nfunction main(): number {\n  return f();\n}\n";
    assert_eq!(
        located(argument),
        vec![
            error(
                "arguments",
                "Argument of type 'IArguments' is not assignable to parameter of type 'number'."
            ),
            arguments_at("arguments")
        ]
    );
    // At the top level no function declares it.
    let top = "const g = (): unknown => arguments;\nfunction main(): number {\n  return 0;\n}\n";
    assert_eq!(
        located(top),
        vec![error("arguments", "Cannot find name 'arguments'.")]
    );
}

#[test]
fn a_read_of_the_arguments_object_beside_errors_is_refused_under_a_placeholder_too() {
    // The element read the pin rejects is a placeholder; the object it
    // reads has no error in it and is refused beside it.
    let source = "function f(): unknown {\n  return arguments[0];\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(found[0].at, "arguments[0]");
    assert_eq!(found[1], arguments_at("arguments"));
    assert_eq!(
        helps(source)[1],
        [
            ARGUMENTS_REPAIR,
            "declare a rest parameter and read it: `function f(...args: unknown[]): unknown {\n  return args[0];`"
        ]
    );
    // Beside an unrelated error.
    let beside = "function f(): unknown {\n  return arguments ?? nope;\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n";
    assert_eq!(
        located(beside),
        vec![
            error("nope", "Cannot find name 'nope'."),
            arguments_at("arguments")
        ]
    );
}

#[test]
fn a_name_arguments_that_is_no_arguments_object_lowers() {
    // A property named `arguments`, and the repair: a rest parameter.
    for source in [
        "function g(): number {\n  const o = { arguments: 2 };\n  return o.arguments;\n}\nfunction main(): number {\n  return g();\n}\n",
        "function g(...args: number[]): number {\n  return args.length;\n}\nfunction main(): number {\n  return g(1, 2);\n}\n",
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    }
}
