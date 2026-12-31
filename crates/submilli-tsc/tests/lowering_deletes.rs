//! `delete` of an optional property, through the API (INT-035, CD-009,
//! O-77): `delete o.p` and `delete o["p"]` (or by a key of one literal
//! type, held after the receiver) are a `DeleteField` of the receiver as
//! it is, of the type `boolean`, where the property the checker resolved is
//! declared optional; anything else TypeScript accepts is row `delete`'s
//! error (PRF-013), which covers the lowering's refusal of it, and a `delete` in an optional chain
//! is `true` where a `?.` finds no value (INT-062). The parity crate runs such trees through upstream's back
//! end (`submilli-tsc-contract-parity/tests/lowering/389_*.ts` and on);
//! these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{Diagnostic, ExprId, FileId, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The typed AST of `source`, which writes through a union at each of
/// `writes` (a `delete`'s operand among them: row `union-member-write`'s
/// error, STC0075, PRF-021, D-935) and must lower with no other diagnostic
/// (D-235).
fn lowered_writing(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_through_unions(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    at_texts(source, &diagnostics)
}

fn at_texts(source: &str, diagnostics: &[Diagnostic]) -> Vec<(String, String)> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// Row `delete`'s error (STC0008, PRF-013) at a `delete` that names no
/// optional property, which covers the lowering's refusal of it (its notes
/// say why, `a_refusals_note_says_why_and_the_repairs`).
const NO_OPTIONAL: &str =
    "'delete' of anything but an optional property is excluded from this language profile.";

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn ids(typed_ast: &TypedAst) -> Vec<ExprId> {
    (0..typed_ast.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .collect()
}

/// The expression `id` as a text of its form.
fn render(typed_ast: &TypedAst, id: ExprId) -> String {
    let typed = expr(typed_ast, id);
    let child = |id: ExprId| render(typed_ast, id);
    match &typed.kind {
        TypedExprKind::DeleteField { receiver, name } => {
            format!("delete {}.{}: {}", child(*receiver), name.name, typed.ty)
        }
        TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
        TypedExprKind::GlobalRef { name, .. } => name.name.clone(),
        TypedExprKind::String(value) => format!("{value:?}"),
        TypedExprKind::FieldAccess { receiver, name, .. } => {
            format!("{}.{}", child(*receiver), name.name)
        }
        TypedExprKind::Call { .. } => "call".to_string(),
        TypedExprKind::Cast {
            value, target_ty, ..
        } => format!("({} as {target_ty})", child(*value)),
        TypedExprKind::Narrowed { .. } => "narrowed".to_string(),
        TypedExprKind::Sequence { stmts, result } => {
            let stmts = stmts
                .iter()
                .map(|stmt| statement(typed_ast, *stmt))
                .collect::<Vec<_>>()
                .join("; ");
            format!("{{ {stmts}; }} {}", child(*result))
        }
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

fn statement(typed_ast: &TypedAst, id: StmtId) -> String {
    match &typed_ast.try_stmt(id).unwrap().kind {
        TypedStmtKind::Const {
            name, ty, value, ..
        } => format!("const {}: {ty} = {}", name.name, render(typed_ast, *value)),
        TypedStmtKind::Expr(value) => render(typed_ast, *value),
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

/// The forms of the `DeleteField`s of `source`, which must lower, in the
/// order of their spans.
fn deletes(source: &str) -> Vec<String> {
    deletes_in(&lowered(source))
}

/// The product's checker diagnostics of `source` (`submilli` mode), each
/// as its code, the source text it is at and its row of
/// `docs/divergences.md` (PRF-020, D-933).
fn rows(source: &str) -> Vec<(String, String, Option<&'static str>)> {
    let [prelude, host, stdlib] = common::runtime_groups();
    let prelude: Vec<&submilli_front_end::PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&submilli_front_end::PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&submilli_front_end::PackageDeclaration> = stdlib.iter().collect();
    let request = submilli_front_end::ScriptRequest {
        stdlib: &stdlib,
        ..submilli_front_end::ScriptRequest::new(&prelude, &host)
    };
    submilli_tsc::oracle::check_submilli_with(common::WITH_DELETE, source, &request)
        .unwrap()
        .unwrap()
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

/// The `delete`s of `typed_ast`, rendered, in source order.
fn deletes_in(typed_ast: &TypedAst) -> Vec<String> {
    let mut found: Vec<(u32, String)> = ids(typed_ast)
        .into_iter()
        .filter(|id| matches!(expr(typed_ast, *id).kind, TypedExprKind::DeleteField { .. }))
        .map(|id| (expr(typed_ast, id).span.start, render(typed_ast, id)))
        .collect();
    found.sort();
    found.into_iter().map(|(_, form)| form).collect()
}

// ---------------------------------------------------------------------
// What lowers
// ---------------------------------------------------------------------

#[test]
fn a_delete_of_an_optional_property_is_its_field_removed() {
    assert_eq!(
        deletes(
            "function f(o: { a?: number; b: number }): boolean {\n  delete o.a;\n  delete o[\"a\"];\n  delete (o).a;\n  delete (o.a);\n  return delete o.a;\n}\n"
        ),
        [
            "delete o.a: boolean",
            "delete o.a: boolean",
            "delete o.a: boolean",
            "delete o.a: boolean",
            "delete o.a: boolean",
        ]
    );
}

#[test]
fn every_receiver_that_declares_the_property_optional_is_the_value_as_it_is() {
    // A script's interface, a union whose members declare the property
    // (one optional), an intersection, a type parameter's value (no view
    // through its bound: the back end removes the property by name), a
    // mapped type, an optional method, an interface and a class of the
    // global scope. (PRF-021, D-935: `delete u.a` deletes through a union,
    // row `union-member-write`'s error; the tree is the same.)
    let source = "interface I { a?: number; m?(): number }\n\
                  function f<T extends { a?: number }>(i: I, u: { a?: number } | { a: number }, n: { a?: number } & { b: number }, t: T, p: Partial<{ a: number }>, q: { [K in \"a\" | \"b\"]?: number }, x: Base64Options, e: Error): void {\n  delete i.a;\n  delete i.m;\n  delete u.a;\n  delete n.a;\n  delete t.a;\n  delete p.a;\n  delete q.b;\n  delete x.alphabet;\n  delete e.cause;\n}\n";
    assert_eq!(
        deletes_in(&lowered_writing(source, &["u.a"])),
        [
            "delete i.a: boolean",
            "delete i.m: boolean",
            "delete u.a: boolean",
            "delete n.a: boolean",
            "delete t.a: boolean",
            "delete p.a: boolean",
            "delete q.b: boolean",
            "delete x.alphabet: boolean",
            "delete e.cause: boolean",
        ]
    );
}

#[test]
fn a_generic_intersections_property_its_bound_declares_is_removed() {
    // The property comes from the type parameter's bound, not from the
    // intersection's object part (INT-035's review, round 2): the receiver
    // is the value as it is, a key held after it.
    let source = "function f<T extends { a?: number }, U extends T>(o: T & { b?: number }, p: { c: 1 } & T, q: U & { c: 1 }, r: T & { c: 1 }): void {\n  const kk = \"a\";\n  delete o.a;\n  delete p.a;\n  delete q.a;\n  delete r[kk];\n}\nfunction g<T extends { 0?: number }>(o: T & { 1?: number }): boolean {\n  return delete o[0];\n}\n";
    let found = deletes(source);
    assert_eq!(found.len(), 5, "{found:#?}");
    assert!(
        found[..3].iter().all(|form| form.ends_with(".a: boolean")),
        "{found:#?}"
    );
    assert!(
        found[3].starts_with("delete { const #member_"),
        "{found:#?}"
    );
    assert!(found[4].ends_with(".0: boolean"), "{found:#?}");
}

#[test]
fn a_key_names_the_property_by_the_checkers_name() {
    // A numeric literal key names the property of its canonical name, a
    // template of no substitution its text; a name with an escape its
    // value.
    let source = "function f(o: { 1?: number; \"x y\"?: number; p?: number }): void {\n  delete o[1.0];\n  delete o[`x y`];\n  delete o.\\u0070;\n}\n";
    assert_eq!(
        deletes(source),
        [
            "delete o.1: boolean",
            "delete o.x y: boolean",
            "delete o.p: boolean"
        ]
    );
}

#[test]
fn a_key_of_one_literal_type_runs_after_the_receiver() {
    // `k` is read after `g()` (a `const` read before its declaration
    // throws), while `g()`'s value is held.
    let source = "const k = \"a\";\nfunction g(): { a?: number } { return {}; }\nfunction f(): boolean {\n  return delete g()[k];\n}\n";
    assert_eq!(
        deletes(source),
        ["delete { const #member_0: { a?: number } = call; k; } #member_0.a: boolean"]
    );
}

#[test]
fn a_receiver_is_any_value_the_lowering_reads() {
    // A global, a captured local in a closure, a property read, an
    // element, a non-null assertion, a call.
    let source = "let g: { a?: number } = { a: 1 };\nfunction h(): { a?: number } { return {}; }\nfunction f(o: { b?: { a?: number }; c: { a?: number } }, xs: { a?: number }[]): void {\n  delete g.a;\n  const l: { a?: number } = {};\n  const clear = (): boolean => delete l.a;\n  delete o.c.a;\n  delete xs[0].a;\n  delete o.b!.a;\n  delete h().a;\n}\n";
    assert_eq!(
        deletes(source),
        [
            "delete g.a: boolean",
            "delete l.a: boolean",
            "delete o.c.a: boolean",
            "delete <IndexAccess>.a: boolean",
            "delete <NonNullAssert>.a: boolean",
            "delete call.a: boolean",
        ]
    );
}

#[test]
fn an_enum_members_key_runs_after_the_receiver() {
    let source = "enum E { P = \"p\" }\nfunction f(o: { p?: number }): boolean {\n  return delete o[E.P];\n}\n";
    assert_eq!(
        deletes(source),
        [
            "delete { const #member_0: { p?: number } = o; <StringEnumMember>; } #member_0.p: boolean"
        ]
    );
}

#[test]
fn a_delete_whose_receiver_has_an_error_is_its_placeholders_delete() {
    // The error is the argument's own: the `delete` of the call's value
    // lowers, with the checker's diagnostic alone.
    let source = "function h(n: number): { a?: number } { return {}; }\nfunction f(): boolean {\n  return delete h(missing).a;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        at_texts(source, &diagnostics),
        [(
            "missing".to_string(),
            "Cannot find name 'missing'.".to_string()
        )]
    );
    assert!(
        ids(&typed_ast)
            .into_iter()
            .any(|id| matches!(expr(&typed_ast, id).kind, TypedExprKind::DeleteField { .. }))
    );
}

#[test]
fn a_narrowed_receiver_is_its_narrowed_read() {
    let source = "type U = { k: 1; a?: number } | { k: 2 };\nfunction f(u: U): void {\n  if (u.k === 1) {\n    delete u.a;\n  }\n}\n";
    assert_eq!(deletes(source), ["delete narrowed.a: boolean"]);
}

#[test]
fn a_delete_as_a_value_is_a_boolean() {
    let typed_ast = lowered(
        "function f(o: { a?: number }): string {\n  const b = delete o.a;\n  return String(b) + String(delete o.a);\n}\n",
    );
    let deleted: Vec<&TypedExpr> = ids(&typed_ast)
        .into_iter()
        .map(|id| expr(&typed_ast, id))
        .filter(|typed| matches!(typed.kind, TypedExprKind::DeleteField { .. }))
        .collect();
    assert_eq!(deleted.len(), 2);
    assert!(deleted.iter().all(|typed| typed.ty == Type::Boolean));
}

// ---------------------------------------------------------------------
// What is refused
// ---------------------------------------------------------------------

/// A `delete` case: the receiver's type, the `delete`, and the other
/// row's error (its operand and message), where one fires.
type Case<'a> = (&'a str, &'a str, Option<(String, String)>);

#[test]
fn a_delete_of_what_is_no_optional_property_is_refused() {
    // TypeScript accepts each (a required property whose type holds
    // `undefined`, or is `unknown`; a key an index signature
    // reads; an element of an array or a tuple, an optional one too; a key
    // of no one literal type), which O-77 does not allow: row `delete`'s
    // rule rejects them (PRF-013). (PRF-021, D-935: a `delete` through a
    // union is row `union-member-write`'s error too, STC0075, and through a
    // brand row `branded-primitive-object-view`'s, STC0076, each at the
    // operand.)
    let union = |operand: &str, ty: &str| {
        Some((
            operand.to_string(),
            format!(
                "'{operand}' writes a member of a value of the union type '{ty}'; {}",
                common::UNION_WRITE
            ),
        ))
    };
    let brand = |operand: &str, ty: &str| {
        Some((
            operand.to_string(),
            format!(
                "'{operand}' writes a member of a value of the branded type '{ty}', whose values are primitives with no such member; a write through a brand is excluded from this language profile."
            ),
        ))
    };
    let cases: [Case<'_>; 13] = [
        ("{ a: number | undefined }", "delete o.a", None),
        ("{ a: unknown }", "delete o.a", None),
        ("Record<string, number>", "delete o.a", None),
        ("Record<string, number>", "delete o[\"a\"]", None),
        ("number[]", "delete o[0]", None),
        ("[number, number?]", "delete o[1]", None),
        (
            "[number, number?] | { 1?: number }",
            "delete o[1]",
            union(
                "o[1]",
                "{ 1?: number | undefined; } | [number, (number | undefined)?]",
            ),
        ),
        // An array's element that an object type beside it declares
        // optional (INT-035's review, round 1), and a string's.
        ("number[] & { 0?: number }", "delete o[0]", None),
        (
            "{ 1?: number } | number[]",
            "delete o[1]",
            union("o[1]", "number[] | { 1?: number | undefined; }"),
        ),
        ("readonly number[] & { 0?: number }", "delete o[0]", None),
        (
            "string & { 0?: string }",
            "delete o[0]",
            brand("o[0]", "string & { 0?: string | undefined; }"),
        ),
        // A key of several names, one a required property's or an
        // element's (INT-080, I-365; of names of optional properties alone,
        // it lowers).
        ("{ a?: number; b: number }", "delete o[k]", None),
        ("{ a?: number; 0?: number } & number[]", "delete o[n]", None),
    ];
    for (ty, statement, write) in cases {
        let source = format!(
            "function f(o: {ty}, k: \"a\" | \"b\", n: \"a\" | \"0\"): void {{\n  {statement};\n}}\n"
        );
        let mut expected = vec![(statement.to_string(), NO_OPTIONAL.to_string())];
        expected.extend(write);
        assert_eq!(located(&source), expected, "{source}");
    }
}

#[test]
fn a_refusals_note_says_why_and_the_repairs() {
    let source = "function f(o: { a: number | undefined }): void {\n  delete o.a;\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        common::rule_help(&diagnostics[0]),
        [
            "`delete` removes only an optional property (`p?: T`), and `o.a` is a required property, an index signature's key or an element",
            "declare the property optional, or keep the keys in a `Map` and call `map.delete(key)`"
        ]
    );
    // A key of no one literal type, whose properties may be optional, has
    // its own (INT-035's review, round 3).
    let source = "interface O { a?: number; b: number }\nfunction f(o: O, k: \"a\" | \"b\"): boolean {\n  return delete o[k];\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].help,
        [
            "`delete` removes only an optional property (`p?: T`), which its key names: the key of `o[k]` may name a property that is not optional, an element or none",
            "delete each property by a literal key, or keep the keys in a `Map` and call `map.delete(key)`"
        ]
    );
}

#[test]
fn an_element_through_a_bound_is_refused() {
    let source = "function f<T extends number[]>(o: T & { 0?: number }): boolean {\n  return delete o[0];\n}\n";
    assert_eq!(
        located(source),
        [("delete o[0]".to_string(), NO_OPTIONAL.to_string())]
    );
}

#[test]
fn an_array_through_an_object_view_is_deleted_by_name() {
    // TypeScript holds an array at an object type that declares `0`
    // optional; JavaScript's `delete o[0]` removes the element (a hole):
    // the tree is the property's removal by its name (the back end leaves
    // the element, row `delete-builtin-element`, I-225). Row
    // `optional-member-width` (O-33) rejects the argument since PRF-020
    // (D-933), an array declaring no `0`: the tree is the one of a program
    // with errors (INT-026).
    let source = "function rm(o: { 0?: number; length: number }): boolean {\n  return delete o[0];\n}\nfunction main(): boolean {\n  let xs: number[] = [1, 2, 3];\n  return rm(xs);\n}\n";
    assert_eq!(
        rows(source),
        [(
            "TS2345".to_string(),
            "xs".to_string(),
            Some("optional-member-width")
        )]
    );
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        at_texts(source, &diagnostics),
        [(
            "xs".to_string(),
            "Argument of type 'number[]' is not assignable to parameter of type '{ 0?: number | undefined; length: number; }'.".to_string()
        )]
    );
    assert_eq!(deletes_in(&typed_ast), ["delete o.0: boolean"]);
}

#[test]
fn a_delete_by_a_held_key_of_a_placeholder_is_the_placeholder() {
    // The receiver the checker typed through its error recovery (TS2554)
    // is no value to hold: the `delete` is its placeholder, with the
    // checker's diagnostic alone.
    let source = "const k = \"a\";\nfunction h(n: number): { a?: number } { return {}; }\nfunction f(): boolean {\n  return delete h(1, 2)[k];\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        at_texts(source, &diagnostics),
        [(
            "2".to_string(),
            "Expected 1 arguments, but got 2.".to_string()
        )]
    );
    assert!(
        !ids(&typed_ast)
            .into_iter()
            .any(|id| matches!(expr(&typed_ast, id).kind, TypedExprKind::DeleteField { .. }))
    );
}

#[test]
fn a_delete_in_an_optional_chain_is_true_where_the_chain_finds_no_value() {
    // INT-062: the chain's held value, tested; `true` where it is nullish,
    // and the `DeleteField` of the held value viewed as present otherwise
    // (the run is parity `562`).
    for statement in ["delete o?.a", "delete o?.b.a", "delete o?.[\"a\"]"] {
        let source = format!(
            "function f(o: {{ a?: number; b: {{ a?: number }} }} | undefined): boolean {{\n  return {statement};\n}}\n"
        );
        let typed_ast = lowered(&source);
        let ternary = ids(&typed_ast)
            .into_iter()
            .find_map(|id| match &expr(&typed_ast, id).kind {
                TypedExprKind::Ternary { then_, else_, .. } => Some((*then_, *else_)),
                _ => None,
            })
            .unwrap();
        assert!(matches!(
            expr(&typed_ast, ternary.0).kind,
            TypedExprKind::Boolean(true)
        ));
        let TypedExprKind::DeleteField { receiver, name } = &expr(&typed_ast, ternary.1).kind
        else {
            panic!("{source}: {:?}", expr(&typed_ast, ternary.1));
        };
        assert_eq!(name.name, "a");
        assert_eq!(expr(&typed_ast, ternary.1).ty, Type::Boolean);
        // The receiver reads the held value: through the view, or the
        // field `b` of it.
        let receiver = &expr(&typed_ast, *receiver).kind;
        assert!(
            matches!(receiver, TypedExprKind::Narrowed { .. })
                || matches!(receiver, TypedExprKind::FieldAccess { name, .. } if name.name == "b"),
            "{source}: {receiver:?}"
        );
    }
}

#[test]
fn a_delete_the_pin_rejects_has_its_errors_only() {
    // TS2790 (a required property), TS2704 (a read-only one), TS2703 (no
    // property reference): the `delete` is a placeholder, with no error of
    // the lowering's.
    let source = "function f(o: { a: number; readonly r?: number }, x: number): boolean {\n  delete o.a;\n  delete o.r;\n  const b = delete o.a!;\n  return delete o.a;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let messages: Vec<&str> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "The operand of a 'delete' operator must be optional.",
            "The operand of a 'delete' operator cannot be a read-only property.",
            "The operand of a 'delete' operator must be a property reference.",
            "The operand of a 'delete' operator must be optional.",
        ],
        "{diagnostics:#?}"
    );
    assert!(
        !ids(&typed_ast)
            .into_iter()
            .any(|id| matches!(expr(&typed_ast, id).kind, TypedExprKind::DeleteField { .. }))
    );
    assert_eq!(common::placeholders(&typed_ast).len(), 4);
}

#[test]
fn a_delete_beside_errors_lowers_and_its_refusals_are_reported() {
    // An error elsewhere: the `delete` of an optional property lowers, and
    // one of no optional property is still refused beside the error.
    let source = "function f(o: { a?: number; c: number | undefined }): void {\n  const n: string = 1;\n  delete o.a;\n  delete o.c;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found = at_texts(source, &diagnostics);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(
        found[1],
        ("delete o.c".to_string(), NO_OPTIONAL.to_string())
    );
    assert_eq!(
        ids(&typed_ast)
            .into_iter()
            .filter(|id| matches!(
                expr(&typed_ast, *id).kind,
                TypedExprKind::DeleteField { .. }
            ))
            .count(),
        1
    );
}

#[test]
fn a_delete_under_an_erroneous_expression_is_searched() {
    // A placeholder's walk (an argument the call rejects, which covers the
    // `delete`'s own refusals) searches the receiver of a `delete` under
    // it as a value, and takes the `delete` itself.
    let source = "function g(n: number): number { return n; }\nfunction h(n: number | undefined): { a?: number } { return {}; }\nfunction f(xs: number[]): number {\n  return g(delete h(({ get v() { return xs[0]; } }).v).a);\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(
        found[1],
        (
            "get v() { return xs[0]; }".to_string(),
            not_lowered("a `GetAccessor`")
        )
    );
}

#[test]
fn a_suppressed_delete_of_no_reference_is_the_pins_error() {
    // The `delete` of what is no property reference, which is no node of
    // the contract, is the pin's TS1102 and TS2703 under a suppression
    // directive too, which hides nothing (row `suppression-directives`,
    // PRF-002): the errors cover it, beside the directive's warning.
    let source = "function f(x: number): void {\n  // @ts-ignore\n  delete x;\n}\n";
    assert_eq!(
        located(source),
        [
            (
                "x".to_string(),
                "'delete' cannot be called on an identifier in strict mode.".to_string()
            ),
            (
                "x".to_string(),
                "The operand of a 'delete' operator must be a property reference.".to_string()
            ),
            (
                "// @ts-ignore".to_string(),
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                    .to_string()
            ),
        ]
    );
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

/// The fewest blocks around the statement `statement` at which the
/// lowering reports the tree's height limit (the scan of
/// `lowering_value_calls.rs`).
fn height_threshold(parameters: &str, statement: &str) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 1_000..1_024 {
        let source = format!(
            "const k = \"a\";\nfunction main{parameters}: number {{{}{statement}{} return 1; }}",
            "{".repeat(count),
            "}".repeat(count)
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert!(
            messages.iter().all(|message| !message.contains("internal")),
            "{count}: {messages:?}"
        );
        if messages.iter().any(|message| message.contains(height)) {
            first.get_or_insert(count);
        } else {
            assert!(messages.is_empty(), "{count}: {messages:?}");
            assert!(first.is_none(), "{count} lowers after {first:?} did not");
        }
    }
    first.expect("a count that meets the limit")
}

#[test]
fn a_delete_is_a_level_above_its_receiver_and_a_held_one_three() {
    // A `delete` is as deep as a read of the property; one by a key that
    // runs is the held receiver's `Sequence` below it, its statement's
    // values two levels below that.
    let read = height_threshold("(o: { a?: number })", " const v = o.a; ");
    let deleted = height_threshold("(o: { a?: number })", " const v = delete o.a; ");
    assert_eq!(deleted, read);
    let held = height_threshold("(o: { a?: number })", " const v = delete o[k]; ");
    assert_eq!(held, read - 2);
}

#[test]
fn many_deletes_are_linear() {
    use std::time::{Duration, Instant};
    let mut source = String::from("const k = \"a\";\n");
    for i in 0..6_000 {
        let _ = writeln!(
            source,
            "function f{i}(o: {{ a?: number; b?: string }}, u: {{ a?: number }} | {{ a: number; c: string }}, r: Record<string, number>): boolean {{ delete o.a; delete o[\"b\"]; delete u[k]; return delete o.b; }}"
        );
    }
    // (PRF-021, D-935: each `delete u[k]` deletes through a union, row
    // `union-member-write`'s error.)
    let writes = vec!["u[k]"; 6_000];
    let started = Instant::now();
    lowered_writing(&source, &writes);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn the_tables_are_the_same_in_any_order_of_deletes() {
    // The receivers' types each have their runtime tests and shapes, built
    // from the set of the script's types: the order of the `delete`s
    // decides none. (PRF-021, D-935: `delete u["a"]` deletes through a
    // union, row `union-member-write`'s error.)
    let statements = [
        "function a(o: { a?: number[] }): boolean {\n  return delete o.a;\n}\n",
        "function b(u: { a?: bigint } | { a: bigint; c: string[] }): boolean {\n  return delete u[\"a\"];\n}\n",
        "function c<T extends { a?: string[] }>(t: T): boolean {\n  return delete t.a;\n}\n",
        "interface I { m?(): number[] }\nfunction d(i: I): boolean {\n  return delete i.m;\n}\n",
        "const k = \"a\";\nfunction e(o: { a?: { b: bigint[] } }): boolean {\n  return delete o[k];\n}\n",
    ];
    let tables = |order: &[usize]| {
        let body: String = order.iter().map(|index| statements[*index]).collect();
        let typed_ast = lowered_writing(&body, &["u[\"a\"]"]);
        (typed_ast.runtime_type_tests, typed_ast.shapes.len())
    };
    let first = tables(&[0, 1, 2, 3, 4]);
    for order in [[4, 3, 2, 1, 0], [1, 0, 4, 3, 2], [2, 4, 0, 3, 1]] {
        assert_eq!(tables(&order), first, "{order:?}");
    }
}
