//! Functions as objects, through the API (INT-053, D-355): a value of an
//! intersection of one function type and object types called through its
//! function part (I-249), a generic intersection through its constraint's
//! generic call signature at the call's type arguments (I-254), a union
//! the contract reduces to a type parameter through its bound (I-253); a
//! function's `length`, the prelude's `Function`'s; and a function with
//! properties, which the operator rejects (O-84), refused with its repair.
//! The parity crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/496_*.ts` to `500_*.ts`);
//! these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind};
use submilli_front_end::{Diagnostic, ExprId, FileId, Type, TypedAst, mangle};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The typed AST of `source`, which must lower beside O-46's errors alone
/// (STC0054, PRF-013: an interface of a call signature and fields, whose
/// tree the lowering still makes, D-231).
fn lowered_beside_callable_fields(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(
        diagnostics.iter().all(|diagnostic| diagnostic.message
            == "Interfaces with a call signature and fields are excluded from this language profile."),
        "{source}\n{diagnostics:#?}"
    );
    typed_ast
}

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

/// The warning at a suppression directive (row `suppression-directives`).
const WARNING: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

/// Each diagnostic of `source` as the source text it is at and its message.
fn at_messages(source: &str) -> Vec<(String, String)> {
    located(source)
        .into_iter()
        .map(|found| (found.at, found.message))
        .collect()
}

/// The pin's error `message` at `at` and the warning of the directive
/// above it, which hides nothing (row `suppression-directives`).
fn under_a_directive(at: &str, message: &str) -> [(String, String); 2] {
    [
        (at.to_string(), message.to_string()),
        ("// @ts-ignore".to_string(), WARNING.to_string()),
    ]
}

/// The pin's TS2345 of a string passed to a number.
const STRING_TO_NUMBER: &str =
    "Argument of type 'string' is not assignable to parameter of type 'number'.";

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
            .map(|(_, note)| note.clone())
            .collect(),
    }
}

fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .map(|id| typed_ast.try_expr(id).unwrap())
        .collect()
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

/// The callees of the tree's `CallClosure`s, each with the call's type
/// arguments.
fn closure_callees(typed_ast: &TypedAst) -> Vec<(&TypedExpr, &[Type])> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::CallClosure {
                callee, type_args, ..
            } => Some((expr(typed_ast, *callee), type_args.as_slice())),
            _ => None,
        })
        .collect()
}

/// The view of a callee through a part of its type: a `Cast` with no
/// check to the refinement of the value's own type, `Some((original,
/// viewed))`.
fn view<'t>(typed_ast: &'t TypedAst, callee: &'t TypedExpr) -> Option<(&'t Type, &'t Type)> {
    let TypedExprKind::Cast {
        value,
        target_ty: Type::Refined { original, ty },
        check: None,
    } = &callee.kind
    else {
        return None;
    };
    (**original == expr(typed_ast, *value).ty && callee.ty == callee_type(callee))
        .then_some((&**original, &**ty))
}

fn callee_type(callee: &TypedExpr) -> Type {
    match &callee.kind {
        TypedExprKind::Cast { target_ty, .. } => target_ty.clone(),
        _ => callee.ty.clone(),
    }
}

fn number_function() -> Type {
    Type::Function {
        generics: submilli_front_end::GenericParameters::default(),
        params: vec![Type::Number],
        optional: 0,
        ret: Box::new(Type::Number),
        predicate: None,
        has_rest: false,
    }
}

// ---------------------------------------------------------------------
// Intersections of a function type and object types (I-249, I-253, I-254)
// ---------------------------------------------------------------------

#[test]
fn an_intersections_function_part_is_called_through_its_view() {
    // I-249: a parameter, an alias's value, a property, in parentheses,
    // under `!`, an element; each the `CallClosure` of the value viewed as
    // its function part, a level above it.
    for (source, calls) in [
        (
            "function f(k: ((x: number) => number) & { tag?: 1 }): number { return k(1); }",
            1,
        ),
        (
            "type Tagged = ((x: number) => number) & { tag?: string };\nfunction f(k: Tagged): number { return k(1) + (k)(2); }",
            2,
        ),
        (
            "type Tagged = ((x: number) => number) & { tag?: string };\ninterface H { k: Tagged }\nfunction f(h: H): number { return h.k(1); }",
            1,
        ),
        (
            "type Tagged = ((x: number) => number) & { tag?: string };\nfunction f(k: Tagged | undefined, xs: Tagged[]): number { return k!(1) + xs[0]!(2); }",
            2,
        ),
        // The object part first.
        (
            "function f(k: { tag?: 1 } & ((x: number) => number)): number { return k(1); }",
            1,
        ),
    ] {
        let typed_ast = lowered(&format!(
            "{source}\nfunction main(): number {{ return 0; }}"
        ));
        let callees = closure_callees(&typed_ast);
        assert_eq!(callees.len(), calls, "{source}");
        for (callee, type_args) in callees {
            let (original, viewed) =
                view(&typed_ast, callee).unwrap_or_else(|| panic!("{source}: {callee:#?}"));
            assert!(
                matches!(original.peel(), Type::Intersection(parts) if parts.contains(viewed))
                    || matches!(original, Type::Alias { .. }),
                "{source}: {original:?}"
            );
            assert_eq!(*viewed, number_function(), "{source}");
            assert!(type_args.is_empty(), "{source}");
        }
    }
}

#[test]
fn an_intersection_of_two_function_types_is_called_by_the_part_it_resolved_to() {
    // Overloads (I-249, INT-073): the callee viewed as the function type
    // whose signature the checker resolved the call to, `k(1)` the number
    // one's, `k("a")` the string one's; with an object part beside them, in
    // parentheses and under `!` too.
    let string_function = Type::Function {
        generics: submilli_front_end::GenericParameters::default(),
        params: vec![Type::String],
        optional: 0,
        ret: Box::new(Type::String),
        predicate: None,
        has_rest: false,
    };
    for callee in [
        "((x: number) => number) & ((x: string) => string)",
        "((x: number) => number) & { tag?: 1 } & ((x: string) => string)",
    ] {
        for (call, viewed) in [
            ("k(1)", number_function()),
            ("k(\"a\")", string_function.clone()),
            ("(k)(1)", number_function()),
            ("(o.k!)(\"a\")", string_function.clone()),
            // An optional chain's call resolves to the checker's copy of
            // the part's signature (`getOptionalCallSignature`).
            ("o.k?.(\"a\")", string_function.clone()),
        ] {
            let source = format!(
                "function f(k: {callee}, o: {{ k?: {callee} }}): unknown {{ return {call}; }}\nfunction main(): number {{ return 0; }}"
            );
            let typed_ast = lowered(&source);
            let callees = closure_callees(&typed_ast);
            assert_eq!(callees.len(), 1, "{source}");
            let (original, part) = view(&typed_ast, callees[0].0)
                .unwrap_or_else(|| panic!("{source}: {:#?}", callees[0].0));
            assert!(
                matches!(original.peel(), Type::Intersection(parts) if parts.contains(part)),
                "{source}: {original:?}"
            );
            assert_eq!(*part, viewed, "{source}");
        }
    }
    // (Review round 1.) Instances of one generic alias are parts of one
    // declaration, told apart by the signature the call resolved to.
    let source = "type G<T> = (x: T) => T;\ntype F = G<number> & G<string>;\nfunction f(k: F): unknown { return k(\"a\"); }\nfunction main(): number { return 0; }";
    let typed_ast = lowered(source);
    let callees = closure_callees(&typed_ast);
    assert_eq!(callees.len(), 1, "{source}");
    let (_, part) = view(&typed_ast, callees[0].0).expect("the part's view");
    assert!(
        matches!(part.peel(), Type::Function { params, .. } if params == &[Type::String]),
        "{part:?}"
    );
    // An argument that fits no part is the pin's TS2769, which a
    // suppression directive does not hide (row `suppression-directives`):
    // its error covers the call, with the directive's warning (no internal
    // failure, no refusal).
    let callee = "((x: number) => number) & ((x: string) => string)";
    let source = format!(
        "function f(k: {callee}): number {{\n  // @ts-ignore\n  return k(true);\n}}\nfunction main(): number {{ return 0; }}"
    );
    assert_eq!(
        at_messages(&source),
        under_a_directive("true", "No overload matches this call."),
        "{source}"
    );
}

#[test]
fn an_intersection_with_an_interfaces_call_signature_is_called_by_the_one_it_resolved_to() {
    // Overloads too, which the call takes by its arguments: `k("a")` is
    // the interface's call signature, called on the value as a value of
    // the interface is; `k(1)` the function type's, called through the
    // value viewed as that part (I-249, INT-073).
    let source = "interface StrFn { (s: string): string }\nfunction f(k: ((x: number) => number) & StrFn): string { return k(\"a\"); }\nfunction main(): number { return 0; }";
    let typed_ast = lowered(source);
    assert_eq!(call_signature_calls(&typed_ast), ["local k"]);
    assert!(closure_callees(&typed_ast).is_empty());
    let source = "interface StrFn { (s: string): string }\nfunction f(k: ((x: number) => number) & StrFn): number { return k(1); }\nfunction main(): number { return 0; }";
    let typed_ast = lowered(source);
    assert!(call_signature_calls(&typed_ast).is_empty());
    let callees = closure_callees(&typed_ast);
    assert_eq!(callees.len(), 1);
    let (_, part) = view(&typed_ast, callees[0].0).expect("the function part's view");
    assert_eq!(*part, number_function());
}

#[test]
fn a_call_under_a_suppression_directive_is_the_pins_error_and_beside_an_error_is_viewed_as_without()
{
    // An argument's error is the pin's, which the directive does not hide
    // (row `suppression-directives`): it covers the call, with the
    // directive's warning, no internal failure.
    let source = "type T = ((x: number) => number) & { tag?: 1 };\nfunction f(k: T): number {\n  // @ts-ignore\n  return k(\"a\");\n}\nfunction main(): number { return 0; }";
    assert_eq!(
        at_messages(source),
        under_a_directive("\"a\"", STRING_TO_NUMBER)
    );
    // A property of an interface with a call signature, so.
    let source = "interface NumFn { (x: number): number }\ninterface H { f: NumFn }\nfunction g(h: H): number {\n  // @ts-ignore\n  return h.f(\"a\");\n}\nfunction main(): number { return 0; }";
    assert_eq!(
        at_messages(source),
        under_a_directive("\"a\"", STRING_TO_NUMBER)
    );
    // An unrelated error: the checker's alone.
    let source = "const bad: number = \"s\";\nfunction f(k: ((x: number) => number) & { tag?: 1 }): number { return k(1); }\ninterface NumFn { (x: number): number }\nfunction g(h: { f: NumFn }): number { return h.f(2); }\nfunction main(): number { return 0; }";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].message.contains("not assignable"), "{found:#?}");
}

#[test]
fn a_generic_intersections_generic_signature_is_called_at_the_calls_type_arguments() {
    // I-254: the constraint's one call signature is generic; the view is
    // its generic function type, called at the call's type arguments.
    let source = "function k<F extends (<U>(x: U) => U) & { tag?: 1 }>(g: F & {}): string { return g(\"a\"); }\nfunction main(): number { return 0; }";
    let typed_ast = lowered(source);
    let callees = closure_callees(&typed_ast);
    assert_eq!(callees.len(), 1);
    let (callee, type_args) = callees[0];
    let (_, viewed) = view(&typed_ast, callee).expect("a view");
    assert!(
        matches!(viewed.peel(), Type::Function { generics, .. } if generics.names.len() == 1),
        "{viewed:?}"
    );
    assert_eq!(type_args, [Type::StringLiteral("a".to_string())]);
    // The generic constraint alone, as before (INT-049).
    lowered(
        "function k<F extends (<U>(x: U) => U) | undefined>(g: F): number { return g!(3); }\nfunction main(): number { return 0; }",
    );
}

#[test]
fn a_union_the_contract_reduces_to_a_type_parameter_is_called_through_its_bound() {
    // I-253: `F | (F & { tag?: 1 })` is `F` in the contract; its call is
    // through the call's signature, viewed through `F`'s bound.
    let source = "function h<F extends (x: number) => number>(g: F | (F & { tag?: 1 })): number { return g(1); }\nfunction main(): number { return 0; }";
    let typed_ast = lowered(source);
    let callees = closure_callees(&typed_ast);
    assert_eq!(callees.len(), 1);
    let (original, viewed) = view(&typed_ast, callees[0].0).expect("a view");
    assert_eq!(*original, Type::TypeVar("F".to_string()));
    assert_eq!(*viewed, number_function());
    // A property of a union of objects that holds both.
    lowered(
        "function f<F extends (x: number) => number>(o: { m: F; a: 1 } | { m: F & { tag?: 1 }; b: 2 }): number { return o.m(1); }\nfunction main(): number { return 0; }",
    );
}

#[test]
fn a_value_viewed_through_its_bound_is_called_by_what_the_bound_is() {
    // A type parameter bounded by an intersection with a function part, or
    // by an interface with a call signature (a constructor of the global
    // scope, a generic one), its value viewed through the bound first: by
    // name, in parentheses, under `!`, as a property, in a union's groups,
    // a dispatch group's held callee. Each lowers (no internal failure:
    // review round 1).
    for source in [
        "type Tagged = ((x: number) => number) & { tag?: string };\nfunction call<F extends Tagged>(g: F): number { return g(9) + (g)(1) + g!(2); }",
        "function call<F extends ((x: number) => number) & { tag?: 1 }>(o: { g: F }): number { return o.g(9); }",
        "function call<F extends ((x: number) => number) & { tag?: 1 }>(o: { g: F; a: 1 } | { g: F; b: 2 }): number { return o.g(9); }",
        "interface NumFn { (x: number): number }\nfunction f<T extends NumFn>(o: { f: T }): number { return o.f(5); }",
        "interface NumFn { (x: number): string }\nfunction g<F extends NumFn>(x: string | { charAt: F }): string { return x.charAt(1); }",
        "function g<F extends StringConstructor>(h: { f: F }): string { return h.f(12); }",
        "interface Id { <T>(x: T): T }\nfunction g<F extends Id>(h: { f: F }): number { return h.f(3); }",
    ] {
        lowered(&format!(
            "{source}\nfunction main(): number {{ return 0; }}"
        ));
    }
    // Under a suppression directive, an argument's error is the pin's,
    // which the directive does not hide (row `suppression-directives`): it
    // covers the call, with the directive's warning, no internal failure.
    for (source, at) in [
        (
            "type Tagged = ((x: number) => number) & { tag?: string };\nfunction call<F extends Tagged>(g: F): number {\n  // @ts-ignore\n  return g(\"x\");\n}",
            "\"x\"",
        ),
        (
            "interface NumFn { (x: number): number }\nfunction f<T extends NumFn>(o: { f: T }): number {\n  // @ts-ignore\n  return o.f(\"a\");\n}",
            "\"a\"",
        ),
    ] {
        let source = format!("{source}\nfunction main(): number {{ return 0; }}");
        assert_eq!(
            at_messages(&source),
            under_a_directive(at, STRING_TO_NUMBER),
            "{source}"
        );
    }
    // Beside an unrelated error: the checker's alone.
    let found = located(
        "const bad: number = \"s\";\ninterface NumFn { (x: number): number }\nfunction f<T extends NumFn>(o: { f: T }): number { return o.f(5); }\nfunction main(): number { return 0; }",
    );
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].message.contains("not assignable"), "{found:#?}");
}

#[test]
fn a_union_of_intersections_with_function_parts_is_called_through_its_signature() {
    // Each member an intersection of one function type and an object
    // type, or a function type beside one (a property of a union's
    // objects).
    for k in [
        "(x: number) => number",
        "((x: number) => number) & { b?: 1 }",
    ] {
        let source = format!(
            "type A = {{ k: ((x: number) => number) & {{ a?: 1 }}; a: 1 }};\ntype B = {{ k: {k}; b: 2 }};\nfunction f(o: A | B): number {{ return o.k(3); }}\nfunction main(): number {{ return 0; }}"
        );
        let typed_ast = lowered(&source);
        assert!(!closure_callees(&typed_ast).is_empty(), "{source}");
    }
}

#[test]
fn an_interface_with_a_call_signature_a_function_satisfies_has_the_function_carrier() {
    // I-131: the runtime test of an interface whose call signature's
    // function type is assignable to it holds the `Function` carrier of
    // that type, so a closure passes it (upstream's
    // `non_shape_interface_carriers`); one with a member a function lacks
    // has none (only a hybrid has it); a constructor of the global scope
    // has it for the built-in. None holds `FunctionAny` (I-679, D-784).
    let tests = |source: &str| {
        let typed_ast = lowered_beside_callable_fields(&format!(
            "{source}\nfunction main(): number {{ return 0; }}"
        ));
        typed_ast
            .runtime_type_tests
            .iter()
            .filter_map(|(ty, test)| match (ty, test) {
                (
                    Type::InterfaceRef { name, .. },
                    submilli_front_end::FieldNarrowingTest::Interface(test),
                ) => Some((
                    name.clone(),
                    test.non_shape_carriers.iter().any(|carrier| {
                        matches!(carrier, submilli_front_end::InterfaceCarrier::Function(_))
                    }),
                    test.non_shape_carriers
                        .contains(&submilli_front_end::InterfaceCarrier::FunctionAny),
                )),
                _ => None,
            })
            .collect::<Vec<(String, bool, bool)>>()
    };
    for (source, name, carried) in [
        (
            "interface NumFn { (x: number): number }\nfunction f(r: Record<string, NumFn>): number { return r.a!(1); }",
            "NumFn",
            true,
        ),
        (
            "interface WithLen { (x: number): number; readonly length: number }\nfunction f(r: Record<string, WithLen>): number { return r.a!(1); }",
            "WithLen",
            true,
        ),
        (
            "interface Opt { (x: number): number; tag?: string }\nfunction f(r: Record<string, Opt>): number { return r.a!(1); }",
            "Opt",
            true,
        ),
        (
            "interface Counter { (): number; count: number }\nfunction f(r: Record<string, Counter>): number { return r.a!(); }",
            "Counter",
            false,
        ),
        (
            "function f(r: Record<string, StringConstructor>): string { return r.a!(1); }",
            "StringConstructor",
            true,
        ),
    ] {
        // An interface with a call signature admits the functions of its
        // signature's type, never every function (`FunctionAny`, which a
        // function type of no call signature's gets, I-679): TypeScript
        // relates no `(s: string) => string` to `NumFn` or `WithLen`.
        let found = tests(source);
        assert!(
            found.contains(&(name.to_string(), carried, false)),
            "{source}\n{found:?}"
        );
    }
}

#[test]
fn a_dispatch_groups_interface_call_holds_its_arguments() {
    // The object group of `x.charAt(n(1))` of a `string | { charAt: NumFn
    // }` calls the held callee, viewed as `NumFn`'s call signature's
    // function type, with the held receiver as `this` (JavaScript's `this`
    // of `x.charAt(…)`, CD-020 (b), I-271) and the held argument,
    // evaluated once before the dispatch, as the string group's
    // `String#charAt` takes it.
    let source = "interface NumFn { (x: number): string }\nlet log = \"\";\nfunction n(v: number): number { log = log + \"n\"; return v; }\nfunction g(x: string | { charAt: NumFn }): string { return x.charAt(n(1)); }\nfunction main(): number { return 0; }";
    let typed_ast = lowered(source);
    // No call through the interface's call signature: its `MethodCall`
    // passes no `this`.
    assert!(call_signature_calls(&typed_ast).is_empty());
    let calls: Vec<_> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::CallClosure {
                callee, receiver, ..
            } => Some((*callee, *receiver)),
            _ => None,
        })
        .collect();
    let [(callee, Some(receiver))] = calls.as_slice() else {
        panic!("one call with its receiver: {calls:?}");
    };
    // The held callee, asserted present as every group's field is, viewed
    // with no check as the signature's function type.
    let TypedExprKind::Cast {
        value,
        target_ty: Type::Function { params, .. },
        check: None,
    } = &expr(&typed_ast, *callee).kind
    else {
        panic!("{:?}", expr(&typed_ast, *callee));
    };
    assert_eq!(params, &[Type::Number]);
    assert!(matches!(
        &expr(&typed_ast, *value).kind,
        TypedExprKind::NonNullAssert { value }
            if matches!(&expr(&typed_ast, *value).kind, TypedExprKind::LocalRef { ident, .. } if ident.name.starts_with("#callee"))
    ));
    // The receiver: the dispatch's held receiver.
    assert!(matches!(
        &expr(&typed_ast, *receiver).kind,
        TypedExprKind::LocalRef { ident, .. } if ident.name.starts_with("#member")
    ));
    let held_arguments = expressions(&typed_ast)
        .into_iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if ident.name.starts_with("#argument")))
        .count();
    assert!(
        held_arguments >= 2,
        "the argument held and read in each group"
    );
}

#[test]
fn a_closure_at_a_bound_intersection_with_a_tested_object_part_lowers() {
    // I-275 (D-219: the parity script waits for its upstream issue): the
    // tree lowers and the validator accepts it; the back end throws where
    // the tree tests `{ tag?: 1 }` alone too. (The closure is asserted to
    // the bound: a closure declares no `tag`, and at the bound it is row
    // `optional-member-width`'s error, O-33, PRF-020, D-933.)
    lowered(
        "function f<F extends (x: number) => number>(o: { m: F; a: 1 } | { m: F & { tag?: 1 }; b: 2 }): number { return o.m(9); }\nfunction g<G extends ((x: number) => number) & { tag?: 1 }>(o: { g: G; a: 1 } | { g: G; b: 2 }): number { return o.g(4); }\nfunction main(): number { const double = ((x: number): number => x * 2) as ((x: number) => number) & { tag?: 1 }; return g({ g: double, a: 1 }) + g({ g: double, b: 2 }); }",
    );
}

// ---------------------------------------------------------------------
// A function's `length`
// ---------------------------------------------------------------------

/// The receivers' types of the tree's reads of `Function`'s `length`.
fn function_lengths(typed_ast: &TypedAst) -> Vec<Type> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::InterfacePropertyAccess {
                receiver,
                iface,
                name,
            } if *iface == mangle::prelude("Function") && name.name == "length" => {
                assert_eq!(e.ty, Type::Number);
                Some(expr(typed_ast, *receiver).ty.clone())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_functions_length_is_the_preludes_function_length() {
    // A declaration's, an arrow function's, a method's, a parameter's of a
    // function type, a type parameter's bounded by one, an interface's
    // value with a call signature, a call's result, a global function's.
    for (source, reads) in [
        ("function f(a: number): number { return f.length; }", 1),
        (
            "const g = (a: number, b: string): number => a;\nconst n = g.length;",
            1,
        ),
        (
            "const o = { m(a: number): number { return a; } };\nconst n = o.m.length;",
            1,
        ),
        (
            "function f(g: () => number): number { return g.length; }",
            1,
        ),
        (
            "function f<G extends (x: number) => number>(g: G): number { return g.length; }",
            1,
        ),
        (
            "interface N { (x: number): number }\nfunction f(n: N): number { return n.length; }",
            1,
        ),
        (
            "function mk(): (a: number) => number { return (a: number) => a; }\nconst n = mk().length;",
            1,
        ),
        ("const n = parseInt.length + Math.abs.length;", 2),
        // A value of a construct signature only.
        (
            "function f(c: typeof TextEncoder): number { return c.length; }",
            1,
        ),
    ] {
        let typed_ast = lowered(&format!(
            "{source}\nfunction main(): number {{ return 0; }}"
        ));
        assert_eq!(function_lengths(&typed_ast).len(), reads, "{source}");
    }
    // A union of a string and a function: each group reads its own.
    let typed_ast = lowered(
        "function f(x: string | (() => number)): number { return x.length; }\nfunction main(): number { return 0; }",
    );
    assert_eq!(function_lengths(&typed_ast).len(), 1);
}

#[test]
fn a_functions_other_members_are_the_pins_errors() {
    // The prelude's `Function` declares `length` only (O-112): `name`,
    // `call`, `apply` and `bind` are TS2339, whose error alone covers the
    // read, under a suppression directive too, which hides nothing (row
    // `suppression-directives`).
    for member in ["name", "call", "apply", "bind"] {
        let source = format!(
            "function f(): number {{ return 1; }}\nconst m = f.{member};\nfunction main(): number {{ return 0; }}"
        );
        let found = located(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0]
                .message
                .contains(&format!("Property '{member}' does not exist")),
            "{found:#?}"
        );
    }
    // A write of `length` (read-only, TS2540) under a suppression
    // directive: the pin's error, which covers the write (I-277), by name
    // and by a literal key, with the directive's warning.
    let write = |write: &str| {
        format!(
            "function f(g: () => number): number {{\n  // @ts-ignore\n  {write}\n  return 0;\n}}\nfunction main(): number {{ return 0; }}"
        )
    };
    let read_only = "Cannot assign to 'length' because it is a read-only property.";
    assert_eq!(
        at_messages(&write("g.length = 3;")),
        under_a_directive("length", read_only)
    );
    assert_eq!(
        at_messages(&write("g[\"length\"] = 3;")),
        under_a_directive("\"length\"", read_only)
    );
    let source = "function f(): number { return 1; }\n// @ts-ignore\nconst m = f.name;\nfunction main(): number { return 0; }";
    assert_eq!(
        at_messages(source),
        under_a_directive(
            "name",
            "Property 'name' does not exist on type '() => number'."
        )
    );
}

#[test]
fn the_function_type_is_the_checkers_and_o_18s() {
    // O-18 rejects the `Function` type (row `no-function-type`, PRF-017):
    // the name is the checker's (STC0027), and a value the checker narrows
    // to it is the rule's error (STC0072, D-898), which covers the
    // lowering's refusal of the type (INT-053, D-355).
    let found = located("const f: Function = () => 1;\nfunction main(): number { return 0; }");
    assert!(
        found
            .iter()
            .any(|l| l.at == "Function" && l.message == "`Function` is not available in Submilli"),
        "{found:#?}"
    );
    let found = located(
        "function f(x: unknown): number {\n  if (typeof x === \"function\") {\n    return x.length;\n  }\n  return 0;\n}\nfunction main(): number { return 0; }",
    );
    assert!(
        found.iter().any(|l| l.at == "x"
            && l.message
                .starts_with("TypeScript narrows 'x' here to 'Function'")),
        "{found:#?}"
    );
    assert!(
        found
            .iter()
            .all(|l| l.message != not_lowered("the type `Function`")),
        "{found:#?}"
    );
}

// ---------------------------------------------------------------------
// A function with properties (O-84)
// ---------------------------------------------------------------------

/// Row `function-expando`'s error (STC0054, PRF-013) at a write of a
/// property onto a function, which covers the lowering's refusal of the
/// function.
const EXPANDO: &str = "Properties on functions are excluded from this language profile.";

/// The rule's error at the write `at`.
fn expando_at(at: &str) -> Located {
    Located {
        at: at.to_string(),
        message: EXPANDO.to_string(),
        notes: Vec::new(),
    }
}

#[test]
fn a_function_with_properties_is_refused_with_its_repair() {
    // A top-level function, a nested one, a `const` arrow function or
    // function expression, a generic one: the rule's error at each write
    // (PRF-013), which covers the lowering's refusal of the function; its
    // reads and calls are that error's.
    for (source, writes) in [
        (
            "function counter(): number { counter.count += 1; return counter.count; }\ncounter.count = 0;\nfunction main(): number { counter(); return counter.count; }",
            vec!["counter.count"],
        ),
        (
            "function main(): number {\n  function inner(): number { return inner.step; }\n  inner.step = 2;\n  return inner() + inner.step;\n}",
            vec!["inner.step"],
        ),
        (
            "function main(): number {\n  const c = (): number => ++c.count;\n  c.count = 0;\n  return c();\n}",
            vec!["c.count"],
        ),
        (
            "function main(): number {\n  const f = function (): number { return f.bias; };\n  f.bias = 1;\n  return f();\n}",
            vec!["f.bias"],
        ),
        (
            "function id<T>(x: T): T { return x; }\nid.tag = \"t\";\nfunction main(): number { return id(1); }",
            vec!["id.tag"],
        ),
        // By a literal key; each write.
        (
            "function f(): number { return 1; }\nf[\"x\"] = 2;\nf.y = 3;\nfunction main(): number { return f.x; }",
            vec!["f[\"x\"]", "f.y"],
        ),
    ] {
        assert_eq!(
            located(source),
            writes.iter().map(|at| expando_at(at)).collect::<Vec<_>>(),
            "{source}"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(
            common::rule_help(&diagnostics[0]),
            [
                "keep the value in a binding of its own, or make an object that holds the function as a method beside the value"
            ]
        );
    }
    // A property a namespace merged with the function declares: no write,
    // the lowering's refusal, whose note names the declaration (beside the
    // namespace's own refusal).
    let source = "function f(): number { return 1; }\nnamespace f { export const x = 1; }\nfunction main(): number { return f() + f.x; }";
    let found = located(source);
    assert!(
        found
            .iter()
            .any(|l| l.message == not_lowered("a function with properties")
                && l.notes.iter().any(|note| note
                    .starts_with("`x` is a property of the function by this declaration"))),
        "{found:#?}"
    );
    // So beside an unrelated error: no write the rule reports covers it.
    let source = "function f(): number { return 1; }\nnamespace f { export const x = 1; }\nconst bad: number = \"s\";\nfunction main(): number { return f() + f.x; }";
    let found = located(source);
    assert!(
        found
            .iter()
            .any(|l| l.at == "f" && l.message == not_lowered("a function with properties")),
        "{found:#?}"
    );
    // The write under a suppression directive (the pin reports no error
    // there): still the rule's error, which the directive does not
    // suppress, and the directive's warning.
    let source = "function f(): number { return 1; }\n// @ts-ignore\nf.x = 1;\nfunction main(): number { return 0; }";
    assert_eq!(at_messages(source), under_a_directive("f.x", EXPANDO));
    // Beside an unrelated error: both.
    let source = "const bad: number = \"s\";\nfunction f(): number { return 1; }\nf.x = 1;\nfunction main(): number { return 0; }";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found.contains(&expando_at("f.x")), "{found:#?}");
}

#[test]
fn an_interface_with_a_call_signature_and_members_holds_a_function_as_before() {
    // I-131: lowered since INT-016; O-46's rule rejects such an interface
    // (PRF-013) beside the tree. A function held at it is read and called.
    let typed_ast = lowered_beside_callable_fields(
        "interface WithLen { (x: number): number; readonly length: number }\nfunction double(x: number): number { return x * 2; }\nfunction main(): number { const s: WithLen = double; return s.length + s(4); }",
    );
    assert!(!expressions(&typed_ast).is_empty());
}

/// The tree's calls of an interface's call signature: each receiver's
/// kind.
fn call_signature_calls(typed_ast: &TypedAst) -> Vec<String> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::MethodCall {
                receiver, member, ..
            }
            | TypedExprKind::GenericMethodCall {
                receiver, member, ..
            } if member.is_call_signature() => {
                let receiver = expr(typed_ast, *receiver);
                Some(match &receiver.kind {
                    TypedExprKind::FieldAccess { name, .. } => format!("field {}", name.name),
                    TypedExprKind::LocalRef { ident, .. } => format!("local {}", ident.name),
                    TypedExprKind::NonNullAssert { .. } => "asserted".to_string(),
                    other => format!("{other:?}").chars().take(12).collect(),
                })
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_property_of_an_interface_with_a_call_signature_is_called_through_it() {
    // I-131's interface's value held by a property (`h.f(2)` of an `f:
    // NumFn`): the `MethodCall` of the interface's call signature on the
    // field's value, as a value of the interface is called; of a plain
    // and a generic signature, with members beside it or not, of a
    // constructor of the global scope.
    for (source, calls) in [
        (
            "interface NumFn { (x: number): number }\ninterface H { f: NumFn }\nfunction g(h: H): number { return h.f(2); }",
            vec!["field f"],
        ),
        (
            "interface WithLen { (x: number): number; readonly length: number }\ninterface H { w: WithLen }\nfunction g(h: H): number { return h.w(2) + h.w.length; }",
            vec!["field w"],
        ),
        (
            "interface Id { <T>(x: T): T }\ninterface H { id: Id }\nfunction g(h: H): number { return h.id(3); }",
            vec!["field id"],
        ),
        (
            "interface H { s: StringConstructor }\nfunction g(h: H): string { return h.s(12); }",
            vec!["field s"],
        ),
    ] {
        let typed_ast = lowered_beside_callable_fields(&format!(
            "{source}\nfunction main(): number {{ return 0; }}"
        ));
        assert_eq!(call_signature_calls(&typed_ast), calls, "{source}");
    }
    // A union's objects that each hold one: each group's held callee.
    let typed_ast = lowered(
        "interface NumFn { (x: number): number }\nfunction g(o: { f: NumFn; a: 1 } | { f: NumFn; b: 2 }): number { return o.f(3); }\nfunction main(): number { return 0; }",
    );
    assert!(!call_signature_calls(&typed_ast).is_empty());
    // A property of a function type is a closure's call, as before.
    let typed_ast = lowered(
        "interface H { f: (x: number) => number }\nfunction g(h: H): number { return h.f(2); }\nfunction main(): number { return 0; }",
    );
    assert!(call_signature_calls(&typed_ast).is_empty());
    assert_eq!(closure_callees(&typed_ast).len(), 1);
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

/// The fewest blocks around the statement `statement` of `main` (after
/// `prelude`) at which the lowering reports the tree's height limit.
fn height_threshold(prelude: &str, statement: &str) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 990..1_024 {
        let source = format!(
            "{prelude}\nfunction main(): number {{{}{statement}{} return 1; }}",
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
fn each_node_the_lowering_makes_counts_to_the_trees_height() {
    // (`k`'s closure is asserted to its type: a closure declares no `tag`,
    // and at the type it is row `optional-member-width`'s error, O-33,
    // PRF-020, D-933.)
    const VALUES: &str = "const p: (x: number) => number = (x: number) => x;\nconst k = ((x: number) => x) as ((x: number) => number) & { tag?: 1 };";
    // The intersection's view is a level above its value.
    let plain = height_threshold(VALUES, " const v = p(1); ");
    let viewed = height_threshold(VALUES, " const v = k(1); ");
    assert_eq!(viewed, plain - 1);
    // A function's `length` is a getter's read, as a string's is.
    let string = height_threshold("const s = \"ab\";", " const v = s.length; ");
    let function = height_threshold(VALUES, " const v = p.length; ");
    assert_eq!(function, string);
}

/// [`height_threshold`] of a statement in the body of a generic function
/// `h` of the parameters `parameters`.
fn generic_height_threshold(parameters: &str, statement: &str) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 990..1_024 {
        let source = format!(
            "function h<F extends (x: number) => number>({parameters}): number {{{}{statement}{} return 1; }}\nfunction main(): number {{ return 0; }}",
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
        }
    }
    first.expect("a count that meets the limit")
}

#[test]
fn the_view_of_a_union_reduced_to_a_type_parameter_counts_to_the_height() {
    // `F | (F & { tag?: 1 })` is `F`, viewed as the call's signature a
    // level above the value, as `F` alone is through its bound.
    const PARAMETERS: &str = "g: F | (F & { tag?: 1 }), p: F";
    let reduced = generic_height_threshold(PARAMETERS, " const v = g(1); ");
    let plain = generic_height_threshold(PARAMETERS, " const v = p(1); ");
    assert_eq!(reduced, plain);
}

#[test]
fn many_parts_and_many_properties_are_read_in_linear_time() {
    // An intersection of a function type and 400 object types, called 200
    // times; a function with 2,000 properties, an error at each write.
    let mut parts = String::from("((x: number) => number)");
    for index in 0..400 {
        write!(parts, " & {{ p{index}?: {index} }}").unwrap();
    }
    let mut source = format!("type K = {parts};\nfunction f(k: K): number {{\n  let n = 0;\n");
    for _ in 0..200 {
        source.push_str("  n = n + k(1);\n");
    }
    source.push_str("  return n;\n}\nfunction main(): number { return 0; }\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert_eq!(closure_callees(&typed_ast).len(), 200);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    let mut source = String::from("function f(): number { return 1; }\n");
    for index in 0..2_000 {
        writeln!(source, "f.p{index} = {index};").unwrap();
    }
    source.push_str("function main(): number { return 0; }\n");
    let started = std::time::Instant::now();
    let found = located(&source);
    assert_eq!(found.len(), 2_000);
    assert!(found.iter().all(|l| l.message == EXPANDO));
    assert_eq!(found[0], expando_at("f.p0"));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_dispatch_groups_field_function_is_called_with_the_held_receiver() {
    // `x.at(0)` of a `string | { at?: … }` narrowed (I-271's program (c)):
    // the object group calls the held field function (`#callee_n`) with
    // the dispatch's held receiver (`#member_n`) as `this`, as JavaScript
    // calls a built-in method an array holds there (CD-020 (b)). A call of
    // one object's field reads its receiver in the callee itself (the
    // back end's `FieldAccess`): it passes none.
    let receivers = |source: &str| -> Vec<Option<String>> {
        let typed_ast = lowered(source);
        expressions(&typed_ast)
            .into_iter()
            .filter_map(|e| match &e.kind {
                TypedExprKind::CallClosure { receiver, .. } => {
                    Some(
                        receiver.map(|receiver| match &expr(&typed_ast, receiver).kind {
                            TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
                            other => format!("{other:?}"),
                        }),
                    )
                }
                _ => None,
            })
            .collect()
    };
    let found = receivers(
        "type At2 = { at?: (i: number) => unknown };\nfunction t2(x: string | At2): unknown { if (x.at) { return x.at(0); } return 0; }\nfunction main(): number { return 0; }",
    );
    let [Some(name)] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert!(name.starts_with("#member_"), "{name}");
    // Asserted present (`x.at!(0)`), and of a type parameter's value: the
    // same.
    for source in [
        "type At2 = { at?: (i: number) => unknown };\nfunction t2(x: string | At2): unknown { return x.at!(0); }\nfunction main(): number { return 0; }",
        "type At = { at: (i: number) => unknown };\nfunction t<T extends string | At>(x: T): unknown { return x.at(1); }\nfunction main(): number { return 0; }",
    ] {
        let found = receivers(source);
        assert!(
            matches!(found.as_slice(), [Some(name)] if name.starts_with("#member_")),
            "{source}\n{found:?}"
        );
    }
    let found = receivers(
        "type H = { at: (i: number) => unknown; push(x: number): number };\nfunction t(x: H): unknown { return x.at(1); }\nfunction main(): number { return 0; }",
    );
    assert_eq!(found, [None]);
}
