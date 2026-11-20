//! The `arguments` object and tagged templates through the API (INT-045,
//! D-319). In `submilli` mode the operator rejects the `arguments` object
//! (O-59, row `arguments`): the lowering refuses each read of it and each
//! type of it, with the repair, until PRF-001's rule reports the row's own
//! diagnostic. A tagged template needs a node for its template object that
//! the contract lacks (CD-016, proposed): the lowering refuses it for its
//! syntax until the operator decides the row and its build is pinned.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::{Diagnostic, FileId};

const FILE: FileId = FileId(4);

const ARGUMENTS_NOTE: &str = "Submilli rejects the `arguments` object (the operator's O-59, \
     row `arguments`): declare a rest parameter (`...args: T[]`) and read it instead";

const TEMPLATE_NOTE: &str = "a tagged template passes its tag a template object (the strings, \
     frozen, with their raw text), which the runtime's typed AST has no node for until the \
     operator decides CD-016; call the tag with an array of the strings and the values \
     instead (`tag([\"a\", \"b\"], x)`)";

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

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn refused(at: &str, construct: &str, note: &str) -> Located {
    Located {
        at: at.to_string(),
        message: not_lowered(construct),
        notes: vec![note.to_string()],
    }
}

fn arguments_at(at: &str) -> Located {
    refused(at, "the `arguments` object", ARGUMENTS_NOTE)
}

fn template_at(at: &str) -> Located {
    refused(at, "a tagged template", TEMPLATE_NOTE)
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

const CLEAN: &str = "the program type checks, but it cannot be compiled to run until the lowering supports this construct";

const WITH_ERRORS: &str = "even once the program's errors are fixed, it cannot be compiled to run until the lowering supports this construct";

#[test]
fn a_read_of_the_arguments_object_is_refused_with_the_rest_parameter_repair() {
    let source = "function f(a: number): unknown {\n  return arguments;\n}\nfunction main(): number {\n  f(1);\n  return 0;\n}\n";
    assert_eq!(located(source), vec![arguments_at("arguments")]);
    assert_eq!(helps(source), vec![vec![CLEAN.to_string()]]);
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
    // An arrow function reads its enclosing function's object; its type
    // is refused at the closure, whose signature is lowered first.
    let arrow = "function f(a: number): number {\n  const g = () => arguments;\n  g();\n  return a;\n}\nfunction main(): number {\n  return f(1);\n}\n";
    assert_eq!(located(arrow), vec![arguments_at("() => arguments")]);
    // A function expression has its own.
    let expression = "function f(): unknown {\n  const h = function (): unknown {\n    return arguments;\n  };\n  return h();\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n";
    assert_eq!(located(expression), vec![arguments_at("arguments")]);
    // A nested function too.
    let nested = "function f(): unknown {\n  function h(): unknown {\n    return arguments;\n  }\n  return h();\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n";
    assert_eq!(located(nested), vec![arguments_at("arguments")]);
}

#[test]
fn a_type_that_holds_the_arguments_objects_type_is_refused_as_the_object() {
    for (source, at) in [
        // Its own type, of a local.
        (
            "function f(): number {\n  const x = arguments;\n  return 0;\n}\nfunction main(): number {\n  return f();\n}\n",
            "arguments",
        ),
        // `typeof arguments` in a union.
        (
            "function f(): number {\n  let x: typeof arguments | undefined = undefined;\n  return 0;\n}\nfunction main(): number {\n  return f();\n}\n",
            "typeof arguments | undefined",
        ),
        // A shorthand property's object type.
        (
            "function f(): unknown {\n  return { arguments };\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n",
            "{ arguments }",
        ),
        // An array literal's type (the literal's own).
        (
            "function f(): unknown {\n  const xs: unknown[] = [arguments];\n  return xs;\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n",
            "[arguments]",
        ),
        // An array of it.
        (
            "function f(): unknown {\n  return [arguments, arguments];\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n",
            "[arguments, arguments]",
        ),
        // An object literal's type (the literal's own, not the
        // annotation's).
        (
            "function f(): unknown {\n  const o: { a: unknown } = { a: arguments };\n  return o;\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n",
            "{ a: arguments }",
        ),
        // A function's inferred return type, at its name.
        (
            "function f() {\n  return arguments;\n}\nfunction main(): number {\n  f();\n  return 0;\n}\n",
            "f",
        ),
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0], arguments_at(at), "{source}");
    }
}

#[test]
fn what_the_pin_rejects_of_the_arguments_object_is_its_error() {
    // The internal file's `IArguments` is empty (`global_scope::internal`):
    // its members and elements are the pin's errors.
    let member = "function f(): number {\n  return arguments.length;\n}\nfunction main(): number {\n  return f();\n}\n";
    assert_eq!(
        located(member),
        vec![error(
            "length",
            "Property 'length' does not exist on type 'IArguments'."
        )]
    );
    // An argument the call rejects makes the call a placeholder.
    let argument = "function g(x: number): number {\n  return x;\n}\nfunction f(): number {\n  return g(arguments);\n}\nfunction main(): number {\n  return f();\n}\n";
    assert_eq!(
        located(argument),
        vec![error(
            "arguments",
            "Argument of type 'IArguments' is not assignable to parameter of type 'number'."
        )]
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
    assert_eq!(helps(source)[1], vec![WITH_ERRORS.to_string()]);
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

#[test]
fn a_tagged_template_is_refused_with_the_call_of_its_parts_as_the_repair() {
    let source = "function tag(s: readonly string[], ...v: number[]): string {\n  return s.join(\"|\");\n}\nfunction main(): number {\n  return tag`a${1}b${2}c`.length;\n}\n";
    assert_eq!(located(source), vec![template_at("tag`a${1}b${2}c`")]);
    assert_eq!(helps(source), vec![vec![CLEAN.to_string()]]);
    // Without substitutions, as a statement, at the top level, and with
    // an invalid escape (whose cooked string is `undefined`, row
    // `template-invalid-escape`).
    for (source, at) in [
        (
            "function tag(s: readonly string[]): number {\n  return s.length;\n}\nfunction main(): number {\n  tag`a`;\n  return 0;\n}\n",
            "tag`a`",
        ),
        (
            "function tag(s: readonly string[], ...v: number[]): string {\n  return s.join(\"|\");\n}\nconst x = tag`a${1}b`;\nfunction main(): number {\n  return x.length;\n}\n",
            "tag`a${1}b`",
        ),
        (
            "function tag(s: readonly string[]): number {\n  return s.length;\n}\nfunction main(): number {\n  return tag`a\\unicode`;\n}\n",
            "tag`a\\unicode`",
        ),
    ] {
        assert_eq!(located(source), vec![template_at(at)], "{source}");
    }
    // One tagged template inside another: the outer one is refused, and
    // the walk stops there.
    let nested = "function tag(s: readonly string[], ...v: unknown[]): readonly string[] {\n  return s;\n}\nfunction main(): number {\n  return tag`a${tag`b`}c`.length;\n}\n";
    assert_eq!(located(nested), vec![template_at("tag`a${tag`b`}c`")]);
}

#[test]
fn a_tagged_template_is_refused_beside_the_errors_in_it() {
    // An error in it, at a substitution, at the template, in the tag: the
    // construct stays unlowerable once each is fixed.
    for (source, first, message) in [
        (
            "function tag(s: readonly string[], v: number): string {\n  return s[0];\n}\nfunction main(): number {\n  return tag`a${\"x\"}`.length;\n}\n",
            "\"x\"",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ),
        (
            "function tag(s: number): string {\n  return \"\";\n}\nfunction main(): number {\n  return tag`a`.length;\n}\n",
            "`a`",
            "Argument of type 'TemplateStringsArray' is not assignable to parameter of type 'number'.",
        ),
        (
            "function main(): number {\n  return String.raw`a`.length;\n}\n",
            "raw",
            "Property 'raw' does not exist on type 'StringConstructor'. Do you need to change your target library? Try changing the 'lib' compiler option to 'es2015' or later.",
        ),
    ] {
        let found = located(source);
        assert_eq!(found.len(), 2, "{source}\n{found:#?}");
        assert_eq!(found[0], error(first, message), "{source}");
        assert_eq!(
            found[1].message,
            not_lowered("a tagged template"),
            "{source}"
        );
        assert_eq!(found[1].notes, vec![TEMPLATE_NOTE.to_string()], "{source}");
        assert_eq!(helps(source)[1], vec![WITH_ERRORS.to_string()], "{source}");
    }
}

#[test]
fn a_tagged_template_under_a_placeholder_is_reported_once() {
    // The call of an unresolved name is a placeholder; its argument is
    // walked for its refusals, an error in it or not.
    let clean = "function tag(s: readonly string[], v: number): string {\n  return s[0];\n}\nfunction main(): number {\n  return nope(tag`a${1}`);\n}\n";
    assert_eq!(
        located(clean),
        vec![
            error("nope", "Cannot find name 'nope'."),
            template_at("tag`a${1}`")
        ]
    );
    let erroneous = "function tag(s: readonly string[], v: number): string {\n  return s[0];\n}\nfunction main(): number {\n  return nope(tag`a${nope2}`);\n}\n";
    assert_eq!(
        located(erroneous),
        vec![
            error("nope", "Cannot find name 'nope'."),
            error("nope2", "Cannot find name 'nope2'."),
            template_at("tag`a${nope2}`")
        ]
    );
}
