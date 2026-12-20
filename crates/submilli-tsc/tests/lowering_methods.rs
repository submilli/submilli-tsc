//! Methods and receivers, through the API (INT-039, D-351): an object
//! literal's methods (computed or not, a generic one converted or passed as
//! it is), the writes of a method of the script's interface, and `this` and
//! `this` parameters, which the operator rejects outside a class (O-60, row
//! `this-outside-class`): the lowering refuses each with the repair until
//! PRF-008's rule reports the row's own diagnostic. The parity crate runs
//! such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/481_*.ts` and on); these
//! tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    TypedExpr, TypedExprKind, TypedObjectFieldSource, TypedObjectMember, TypedStmtKind,
};
use submilli_front_end::{Diagnostic, ExprId, FileId, Shape, Type, TypedAst};

const FILE: FileId = FileId(4);

const THIS_NOTE: &str = "Submilli allows `this` only in a class's methods and constructors \
     (the operator's O-60, row `this-outside-class`): declare a class, or pass the object as \
     a parameter and read it instead";

const THIS_PARAMETER_NOTE: &str = "Submilli rejects `this` parameters (the operator's O-60, row \
     `this-outside-class`): pass the receiver as an ordinary parameter, or declare a class";

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The typed AST of `source`, which writes a method at each of `writes`
/// (row `method-slot-write`'s error, STC0078, O-192, PRF-024, D-949) and
/// must lower with no other diagnostic, as without it (D-235).
fn lowered_writing_methods(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_methods(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The messages of the diagnostics of `source`.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// The warning at a `// @ts-ignore`, which hides no error (row
/// `suppression-directives`, O-10, PRF-002).
const IGNORED: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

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
                // (A checker's error has its related locations elsewhere.)
                if diagnostic.message.starts_with("this compiler cannot lower") {
                    assert_eq!(*span, diagnostic.span, "a note at its construct");
                }
                note.clone()
            })
            .collect(),
    }
}

fn this_at(at: &str) -> Located {
    Located {
        at: at.to_string(),
        message: not_lowered("`this` outside a class"),
        notes: vec![THIS_NOTE.to_string()],
    }
}

fn this_parameter_at(at: &str) -> Located {
    Located {
        at: at.to_string(),
        message: not_lowered("a `this` parameter"),
        notes: vec![THIS_PARAMETER_NOTE.to_string()],
    }
}

fn error(at: &str, message: &str) -> Located {
    Located {
        at: at.to_string(),
        message: message.to_string(),
        notes: Vec::new(),
    }
}

fn expressions(typed_ast: &TypedAst) -> Vec<(ExprId, &TypedExpr)> {
    (0..typed_ast.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .map(|id| (id, typed_ast.try_expr(id).unwrap()))
        .collect()
}

/// The closures of the tree, in the order they were made.
fn closures(typed_ast: &TypedAst) -> Vec<(ExprId, &TypedExpr)> {
    expressions(typed_ast)
        .into_iter()
        .filter(|(_, e)| matches!(e.kind, TypedExprKind::Closure { .. }))
        .collect()
}

/// The object literals of the tree, in the order they were made.
fn object_literals(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    expressions(typed_ast)
        .into_iter()
        .map(|(_, e)| e)
        .filter(|e| matches!(e.kind, TypedExprKind::ObjectLiteral { .. }))
        .collect()
}

fn program(body: &str) -> String {
    format!("function main(): number {{\n{body}\n}}\n")
}

#[test]
fn an_object_literals_method_is_a_property_that_holds_its_closure() {
    let typed_ast = lowered(&program(
        "  const o = { x: 1, m(y: number): number { return y + 1; }, \"a b\"(): number { return 2; }, 3(): number { return 3; } };\n  return o.m(o.x) + o[\"a b\"]() + o[3]();",
    ));
    let found = closures(&typed_ast);
    assert_eq!(found.len(), 3);
    let literal = object_literals(&typed_ast)[0];
    let TypedExprKind::ObjectLiteral { members, fields } = &literal.kind else {
        unreachable!()
    };
    // Each method is a value of the literal's, its field's origin the
    // closure, in the order of the source.
    let values: Vec<ExprId> = members
        .iter()
        .map(|member| match member {
            TypedObjectMember::Value(value) => *value,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(&values[1..], &[found[0].0, found[1].0, found[2].0]);
    let origin = |name: &str| {
        fields
            .iter()
            .find(|field| field.name.name == name)
            .map(|field| field.source.clone())
    };
    assert_eq!(
        origin("m"),
        Some(TypedObjectFieldSource::Literal(found[0].0))
    );
    assert_eq!(
        origin("a b"),
        Some(TypedObjectFieldSource::Literal(found[1].0))
    );
    assert_eq!(
        origin("3"),
        Some(TypedObjectFieldSource::Literal(found[2].0))
    );
    // A method has a receiver of its own, `unknown`, and binds no name in
    // its body.
    for (closure, _) in &found {
        assert_eq!(typed_ast.closure_this.get(closure), Some(&Type::Unknown));
        assert!(!typed_ast.closure_names.contains_key(closure));
    }
    // The literal's type says its fields are methods; it is built with its
    // layout, which says none is, and has its shape.
    let Type::Object {
        fields: declared, ..
    } = &literal.ty
    else {
        panic!("{:?}", literal.ty)
    };
    assert!(declared["m"].method && !declared["x"].method);
    let layout = submilli_front_end::typed_ast::object_literal_layout(&literal.ty, fields);
    assert_ne!(layout, literal.ty);
    assert!(
        typed_ast
            .shapes
            .contains(&Shape::from_type(&layout).unwrap()),
        "{:?}",
        typed_ast.shapes
    );
}

#[test]
fn a_computed_method_is_a_computed_member_of_a_literal_built_by_name() {
    let typed_ast = lowered(&program(
        "  const k = \"m\";\n  const o = { [k](): number { return 4; }, n(): number { return 5; } };\n  return o.m() + o.n();",
    ));
    let found = closures(&typed_ast);
    let literal = object_literals(&typed_ast)[0];
    let TypedExprKind::ObjectLiteral { members, fields } = &literal.kind else {
        unreachable!()
    };
    assert!(fields.is_empty());
    assert!(matches!(
        members.as_slice(),
        [
            TypedObjectMember::Computed { value: first, .. },
            TypedObjectMember::Computed { value: second, .. },
        ] if *first == found[0].0 && *second == found[1].0
    ));
}

#[test]
fn a_method_takes_the_parameters_and_the_body_a_closure_takes() {
    // Optional, defaulted and rest parameters, a nested closure that
    // captures the method's parameter and a local of the function around
    // it, a nested function of its body, a method of a literal inside it,
    // a method in an argument and in a returned literal.
    lowered(
        "interface V { visit(n: number): number }\nfunction run(v: V): number {\n  return v.visit(2);\n}\nfunction make(base: number): V {\n  return { visit(n) { return n + base; } };\n}\nfunction main(): number {\n  let calls = 0;\n  const o = {\n    m(a: number, b?: number, c: number = 3, ...rest: number[]): number {\n      calls = calls + 1;\n      const g = (x: number): number => x + a + calls;\n      function h(): number {\n        return c;\n      }\n      const inner = { k(): number { return h(); } };\n      return g(b ?? 0) + inner.k() + rest.length;\n    },\n  };\n  return o.m(1) + run({ visit(n) { return n * 2; } }) + make(1).visit(1);\n}\n",
    );
}

#[test]
fn a_generic_method_is_converted_where_its_property_is_plain() {
    // At a plain member of the literal's contextual type, the generic
    // method is converted to it at the type arguments the checker
    // instantiates it at (D-326).
    let typed_ast = lowered(
        "interface H {\n  f(x: number): number;\n}\nfunction main(): number {\n  const h: H = { f<T>(x: T): T { return x; } };\n  return h.f(3);\n}\n",
    );
    let found = closures(&typed_ast);
    let [(closure, e)] = found.as_slice() else {
        panic!("{found:?}")
    };
    assert!(
        matches!(&e.kind, TypedExprKind::Closure { generics, .. } if generics.names.len() == 1)
    );
    let converted = expressions(&typed_ast)
        .into_iter()
        .find(|(_, e)| matches!(e.kind, TypedExprKind::InstantiateFunction { .. }))
        .unwrap()
        .1;
    assert!(matches!(
        &converted.kind,
        TypedExprKind::InstantiateFunction { value, type_args }
            if value == closure && type_args == &vec![Type::Number]
    ));
    // At no contextual type, it is the literal's own generic member, called
    // at each call's type arguments; at a generic member of its type
    // parameters by position, passed as it is.
    for source in [
        "function main(): number {\n  const o = { id<T>(x: T): T { return x; } };\n  return o.id(3) + o.id(\"ab\").length;\n}\n",
        "interface G {\n  f<A>(a: A): A;\n}\nfunction main(): number {\n  const g: G = { f<T>(a: T): T { return a; } };\n  return g.f(5);\n}\n",
    ] {
        let typed_ast = lowered(source);
        assert!(
            !expressions(&typed_ast)
                .iter()
                .any(|(_, e)| matches!(e.kind, TypedExprKind::InstantiateFunction { .. })),
            "{source}"
        );
    }
}

#[test]
fn a_method_whose_type_holds_a_generic_function_type_flows_as_a_value_of_its_type() {
    // A method of a parameter of a generic function type is read at its
    // symbol's type (the check records no expression for it): it flows
    // into its own property as it is.
    lowered(&program(
        "  const o = { run(g: <T>(x: T) => T): number { return g(3); } };\n  return o.run(<U,>(x: U) => x);",
    ));
    // A generic method at a union of function types it fits twice has no
    // one instance the program means (INT-047): refused, named by its
    // type.
    assert_eq!(
        messages(&program(
            "  const o: { f: ((x: number) => number) | ((x: string) => string) } = { f<T>(x: T): T { return x; } };\n  return 0;"
        )),
        vec![not_lowered(
            "a conversion of a value of the generic function type `<T>(x: T) => T` to the union type `((x: number) => number) | ((x: string) => string)`, more than one member of which it fits"
        )]
    );
}

#[test]
fn a_method_an_error_covers_is_searched_for_what_the_walk_refuses() {
    // A method in an argument of a call that matched no signature: what
    // its body holds that the walk refuses for its syntax is reported
    // beside the checker's errors, `this` too.
    let header = "function take(o: { a(x: number): number }): number {\n  return o.a(1);\n}\n";
    let source = format!(
        "{header}function main(): number {{\n  return take({{ a(x: string) {{ const xs = [1]; for (const v of xs) {{ class L {{}} }} return x.length; }} }});\n}}\n"
    );
    let found = messages(&source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(
        found[1],
        not_lowered("the class `L` declared below the top level")
    );
    let source = format!(
        "{header}function main(): number {{\n  return take({{ a(x: string) {{ return this.length; }} }});\n}}\n"
    );
    let found = located(&source);
    assert_eq!(found.len(), 3, "{found:#?}");
    assert_eq!(found.last(), Some(&this_at("this")));
}

#[test]
fn a_generic_method_at_a_type_of_several_call_signatures_is_the_rules_error() {
    // G4 of row `generic-value-conversions` (O-141): the rule's error at
    // the method, which covers the lowering's.
    let found = messages(
        "interface Two {\n  (x: number): number;\n  (x: string): string;\n}\ninterface H {\n  f: Two;\n}\nfunction main(): number {\n  const h: H = { f<T>(x: T): T { return x; } };\n  return 0;\n}\n",
    );
    assert!(
        found.contains(
            &"the generic function type `<T>(x: T) => T` is used as `Two`, which has several call signatures"
                .to_string()
        ),
        "{found:#?}"
    );
    assert!(
        !found
            .iter()
            .any(|message| message.contains("typed AST is invalid")),
        "{found:#?}"
    );
}

#[test]
fn a_method_of_the_script_interface_is_written_by_name() {
    // (Each write is row `method-slot-write`'s error, O-192, PRF-024,
    // beside which the program lowers as without it.)
    let typed_ast = lowered_writing_methods(
        "interface I {\n  m(): number;\n  n(): number;\n}\nfunction main(): number {\n  const o: I = { m() { return 1; }, n() { return 2; } };\n  o.m = () => 3;\n  o[\"n\"] = (): number => 4;\n  const k: \"m\" | \"n\" = o.m() > 1 ? \"n\" : \"m\";\n  o[k] = () => 5;\n  const g = (o.m = () => 6);\n  return o.m() + o.n() + g();\n}\n",
        &["o.m", "o[\"n\"]", "o[k]", "o.m"],
    );
    let written: Vec<String> = (0..typed_ast.stmts_len())
        .filter_map(|index| {
            match &typed_ast
                .try_stmt(submilli_front_end::StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
            {
                TypedStmtKind::AssignField { name, .. } => Some(name.name.clone()),
                TypedStmtKind::AssignIndex { .. } => Some("[k]".to_string()),
                _ => None,
            }
        })
        .collect();
    // By its name, by a literal key, by a key of the names of members
    // (by the key's name at run time, as an index signature's key of the
    // script's interface is), and as a value.
    assert_eq!(written, ["m", "n", "[k]", "m"]);
    // A method of a union of two interfaces is written by name as any
    // property of a union's objects is (D-248); its call reads it by name
    // off whatever object the value is (I-441's rule, INT-087). (The write
    // is row `union-member-write`'s error, PRF-021, D-935, and row
    // `method-slot-write`'s, O-192, PRF-024.)
    let union = "interface I {\n  m(): number;\n  i: number;\n}\ninterface J {\n  m(): number;\n  j: number;\n}\nfunction pick(b: boolean): I | J {\n  return b ? { i: 1, m() { return 1; } } : { j: 2, m() { return 2; } };\n}\nfunction main(): number {\n  const v = pick(true);\n  v.m = () => 9;\n  return 0;\n}\n";
    for source in [
        union.to_string(),
        union.replace("return 0;", "return v.m();"),
    ] {
        let (_, others) =
            common::typecheck_writing_methods_through_unions(&source, FILE, &["v.m"], &["v.m"]);
        assert!(others.is_empty(), "{source}\n{others:#?}");
    }
}

#[test]
fn this_outside_a_class_is_refused_with_the_repair() {
    // In an object literal's method, a function expression, an arrow
    // function in one, a nested function's (of its `this` parameter, which
    // is refused too), a computed key's and a parameter's default inside a
    // method, a function of the top level's, and the top level's.
    for (source, at) in [
        (program("  const o = { x: 1, m(): number { return this.x; } };\n  return o.m();"), vec![this_at("this")]),
        (
            program("  const o = { x: 1, m: function (): number { return this.x; } };\n  return o.m();"),
            vec![this_at("this")],
        ),
        (
            program("  const o = { x: 1, m(): number { const g = () => this.x; return g(); } };\n  return o.m();"),
            vec![this_at("this")],
        ),
        (
            program("  const o = { k: \"z\", m(): number { const inner = { [this.k]: 3 }; return inner.z; } };\n  return o.m();"),
            vec![this_at("this")],
        ),
        // (A function of the top level with a `this` parameter is refused
        // at it, its body not walked.)
        (
            "function f(this: { x: number }): number {\n  return this.x;\n}\nfunction main(): number {\n  return 0;\n}\n".to_string(),
            vec![this_parameter_at("this: { x: number }")],
        ),
        (
            "const t = this;\nconst f = () => this;\nfunction main(): number {\n  return t === f() ? 0 : 1;\n}\n".to_string(),
            vec![this_at("this"), this_at("this")],
        ),
    ] {
        assert_eq!(located(&source), at, "{source}");
    }
    // Two in one method: the walk of the closure stops at the first.
    assert_eq!(
        located(&program(
            "  const o = { x: 1, y: 2, m(): number { const a = this.x;\n    return a + this.y; } };\n  return o.m();"
        )),
        vec![this_at("this")]
    );
}

#[test]
fn a_this_parameter_is_refused_with_the_repair() {
    // Of a function expression, a nested function, an interface's method.
    for (source, at) in [
        (
            program(
                "  const f = function (this: { x: number }, y: number): number { return y; };\n  return 0;",
            ),
            "this: { x: number }",
        ),
        (
            program(
                "  function g(this: unknown, y: number): number {\n    return y;\n  }\n  return g(1);",
            ),
            "this: unknown",
        ),
        (
            "interface I {\n  m(this: I): number;\n}\nfunction main(): number {\n  return 0;\n}\n"
                .to_string(),
            "this: I",
        ),
    ] {
        assert_eq!(located(&source), vec![this_parameter_at(at)], "{source}");
    }
    // Of an object literal's method and of a function expression a
    // property holds: at the parameter, before the literal's type, which
    // holds its function type.
    assert_eq!(
        located(&program(
            "  const o = { x: 1, m(this: { x: number }): number { return 1; } };\n  return 0;"
        )),
        vec![this_parameter_at("this: { x: number }")]
    );
    assert_eq!(
        located(&program(
            "  const p = { f: (function (this: unknown): number { return 1; }) };\n  return 0;"
        )),
        vec![this_parameter_at("this: unknown")]
    );
    // Elsewhere a type that holds such a function type is refused first, as
    // the type, with no note (an array's element, a function's result).
    assert_eq!(
        messages(&program(
            "  const fs = [function (this: unknown): number { return 1; }];\n  return 0;"
        )),
        vec![not_lowered("the type `((this: unknown) => number)[]`")]
    );
    // A function type that the script writes with one is outside the
    // subset, refused as the type.
    assert_eq!(
        messages(
            "type F = (this: unknown) => number;\nfunction f(g: F): number {\n  return 1;\n}\n"
        ),
        vec![not_lowered("the type `F`")]
    );
}

#[test]
fn in_a_program_with_errors_a_method_lowers_and_this_is_refused_beside_the_errors() {
    // A method whose body has an error is lowered with its placeholder; a
    // `this` is refused for its syntax, beside the program's errors.
    let source = program(
        "  const o = { x: 1, m(): number { return this.y; }, n(): number { return \"s\"; } };\n  return o.n();",
    );
    assert_eq!(
        located(&source),
        vec![
            error(
                "y",
                "Property 'y' does not exist on type '{ x: number; m(): number; n(): number; }'."
            ),
            error(
                "return",
                "Type 'string' is not assignable to type 'number'."
            ),
            this_at("this"),
        ]
    );
    // A method with no body is the parser's error, which covers it, in a
    // call that matched no signature too.
    for (source, found) in [
        (
            program("  const o = { m(): number };\n  return 0;"),
            vec!["'{' expected.".to_string()],
        ),
        (
            "function take(o: { m(): number }, n: string): number {\n  return 0;\n}\nfunction main(): number {\n  return take({ m(): number }, 1);\n}\n".to_string(),
            vec![
                "'{' expected.".to_string(),
                "Argument of type 'number' is not assignable to parameter of type 'string'.".to_string(),
            ],
        ),
    ] {
        assert_eq!(messages(&source), found, "{source}");
    }
    // A `this` parameter is reported beside the errors where a search
    // meets it: in the header of a function left out for its error, and of
    // a closure in a call that matched no signature.
    let source = "function f(this: unknown): number {\n  return \"s\";\n}\nfunction take(g: (x: number) => number): number {\n  return 0;\n}\nfunction main(): number {\n  return take(function (this: unknown, x: string) { return 1; });\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 4, "{found:#?}");
    assert_eq!(
        &found[2..],
        &[
            this_parameter_at("this: unknown"),
            this_parameter_at("this: unknown")
        ]
    );
    // A method marked optional or definitely assigned is the pin's error
    // at its mark (TS1162, TS1255), which covers it.
    for (source, message) in [
        (
            program("  const o = { a?(): number { return 1; } };\n  return 0;"),
            "An object member cannot be declared optional.",
        ),
        (
            program("  const o = { a!(): number { return 1; } };\n  return 0;"),
            "A definite assignment assertion '!' is not permitted in this context.",
        ),
    ] {
        assert_eq!(messages(&source), vec![message.to_string()], "{source}");
    }
    // A generic method converted where the checker rejects the flow is a
    // placeholder, its closure's side tables taken back (as a function
    // expression's): the checker's error alone.
    for value in [
        "f<T>(a: T, b: T): T { return b; }",
        "f: function <T>(a: T, b: T): T { return b; }",
    ] {
        let source = format!(
            "interface H {{\n  f<A>(a: number, b: A): A;\n}}\nfunction main(): number {{\n  const h: H = {{ {value} }};\n  return 0;\n}}\n"
        );
        let found = messages(&source);
        assert_eq!(
            found,
            vec!["Type '<T>(a: T, b: T) => T' is not assignable to type '<A>(a: number, b: A) => A'.".to_string()],
            "{source}"
        );
    }
}

#[test]
fn a_method_whose_grammar_error_is_under_a_suppression_directive_is_the_pins_error() {
    // A suppression directive hides nothing (row `suppression-directives`,
    // O-10, PRF-002): a method with no body under one is the parser's
    // error, beside the directive's warning, which covers the method, also
    // beside an error elsewhere.
    let bodiless = "function main(): number {\n  const o = {\n    // @ts-ignore\n    m(): number\n  };\n  return 0;\n}\n";
    assert_eq!(
        messages(bodiless),
        vec!["'{' expected.".to_string(), IGNORED.to_string()]
    );
    assert_eq!(
        messages(&bodiless.replace("return 0;", "const s: string = 1;\n  return 0;")),
        vec![
            "'{' expected.".to_string(),
            "Type 'number' is not assignable to type 'string'.".to_string(),
            IGNORED.to_string(),
        ]
    );
    // A modifier no object literal's method can have is the pin's error at
    // it, which covers it, under a suppression directive too.
    assert_eq!(
        messages(&program(
            "  const o = { public m(): number { return 1; } };\n  return o.m();"
        )),
        vec![
            "'public' modifier cannot be used here.".to_string(),
            "Modifiers cannot appear here.".to_string(),
        ]
    );
    assert_eq!(
        messages(&program(
            "  const o = {\n    // @ts-ignore\n    public m(): number { return 1; },\n  };\n  return o.m();"
        )),
        vec![
            "'public' modifier cannot be used here.".to_string(),
            "Modifiers cannot appear here.".to_string(),
            IGNORED.to_string(),
        ]
    );
    // Under a suppression directive, a marked method is the pin's error
    // (TS1162), which covers it.
    assert_eq!(
        messages(&program(
            "  const o = {\n    // @ts-ignore\n    m?(): number { return 1; },\n  };\n  return 0;"
        )),
        vec![
            "An object member cannot be declared optional.".to_string(),
            IGNORED.to_string(),
        ]
    );
    // A `this` parameter that is not first (TS2680) of an interface's
    // method, and an arrow function's (TS2730): the pin's error covers it.
    assert_eq!(
        located(
            "interface I {\n  // @ts-ignore\n  m(a: number, this: number): number;\n}\nfunction main(): number {\n  return 0;\n}\n"
        ),
        vec![
            Located {
                at: "this: number".to_string(),
                message: "A 'this' parameter must be the first parameter.".to_string(),
                notes: vec![
                    "this suppression directive does not hide the error in Submilli".to_string()
                ],
            },
            error("// @ts-ignore", IGNORED),
        ]
    );
    assert_eq!(
        messages(&program(
            "  const o = {\n    // @ts-ignore\n    f: (this: unknown) => 1,\n  };\n  return 0;"
        )),
        vec![
            "An arrow function cannot have a 'this' parameter.".to_string(),
            IGNORED.to_string(),
        ]
    );
}

#[test]
fn a_method_of_a_form_the_lowering_does_not_take_is_refused_by_its_kind() {
    // `async` and a generator (PRF-001), an accessor (row
    // `object-literal-accessors`).
    assert!(
        messages(&program(
            "  const o = { async a() { return 1; } };\n  return 0;"
        ))
        .contains(&not_lowered("an `AsyncKeyword`"))
    );
    assert!(
        messages(&program("  const o = { *a() { yield 1; } };\n  return 0;"))
            .contains(&not_lowered("an `AsteriskToken`"))
    );
    assert_eq!(
        messages(&program(
            "  const o = { get a() { return 1; } };\n  return o.a;"
        )),
        vec![not_lowered("a `GetAccessor`")]
    );
}

#[test]
fn many_methods_and_deeply_nested_ones_are_linear() {
    use std::time::{Duration, Instant};
    // 5,000 methods of one literal, each of a generic one beside it, and a
    // method nested 60 deep, each in a literal of the one around it.
    let mut members = String::new();
    for i in 0..5_000 {
        let _ = write!(
            members,
            "m{i}(x: number): number {{ return x + {i}; }}, g{i}<T>(x: T): T {{ return x; }}, "
        );
    }
    let mut nested = String::from("1");
    for _ in 0..60 {
        nested = format!("{{ m(): number {{ return {nested}; }} }}.m()");
    }
    let source = program(&format!(
        "  const o = {{ {members} }};\n  return o.m0(1) + o.g1(2) + {nested};"
    ));
    let started = Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // Nested 400 deep, past the tree's bound: a limit, no overflow.
    let mut nested = String::from("1");
    for _ in 0..400 {
        nested = format!("{{ m(): number {{ return {nested}; }} }}.m()");
    }
    let failure = common::check_script(&program(&format!("  return {nested};")), FILE)
        .err()
        .and_then(|error| error.fatal);
    assert!(
        matches!(&failure, Some(submilli_front_end::compiler_error::CompilerFailure::Limit { message, .. })
            if message.contains("nesting exceeds the compiler limit")),
        "{failure:?}"
    );
}

#[test]
fn the_tables_are_the_same_in_any_order_of_methods() {
    // A method is lowered as a closure of its own: the order of the
    // literal's members decides no runtime test and no shape.
    let members = [
        "a(x: number): number[] { return [x]; }",
        "b<T>(x: T): { v: T } { return { v: x }; }",
        "c: function (s: string): string { return s; }",
        "[\"d\"](): bigint { return 1n; }",
        "e(): { k: boolean } { return { k: true }; }",
    ];
    let tables = |order: &[usize]| {
        let body: Vec<&str> = order.iter().map(|index| members[*index]).collect();
        let typed_ast = lowered(&program(&format!(
            "  const o = {{ {} }};\n  return 0;",
            body.join(", ")
        )));
        let mut shapes = typed_ast.shapes.clone();
        shapes.sort_by_key(|shape| format!("{shape:?}"));
        (typed_ast.runtime_type_tests, shapes)
    };
    let first = tables(&[0, 1, 2, 3, 4]);
    for order in [
        [4, 3, 2, 1, 0],
        [1, 0, 3, 2, 4],
        [2, 4, 0, 1, 3],
        [3, 1, 4, 0, 2],
    ] {
        assert_eq!(tables(&order), first, "{order:?}");
    }
}
