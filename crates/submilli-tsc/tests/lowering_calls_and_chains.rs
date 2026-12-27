//! Calls and chains left of the full lowering, through the API (INT-073,
//! D-462): a `?.` call of a member some values of the receiver have as a
//! method (I-349), a method of a type parameter's value made non-nullable
//! (I-258), an instantiation expression (I-360) and a default that reads an
//! earlier name of its pattern (I-301). (A call's `?.` of a member ending a
//! chain in parentheses, I-346, is `lowering_chains`'; a member called
//! through a cast, I-340, `lowering_casts`'; an intersection of function
//! types, I-249, `lowering_functions_as_objects`'.) The parity crate runs
//! such programs through upstream's back end (`submilli-tsc-contract-parity/
//! tests/lowering/673_*.ts` on); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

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

/// The diagnostics of `source`.
fn diagnostics(source: &str) -> Vec<Diagnostic> {
    typecheck_to_typed_ast(source, FILE).1
}

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    diagnostics(source)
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

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn exprs(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| expr(typed_ast, ExprId(u32::try_from(index).unwrap())))
        .collect()
}

/// The name a temporary's role gives it, without its number (`#member`).
fn role(name: &str) -> String {
    name.rsplit_once('_')
        .map_or_else(|| name.to_string(), |(role, _)| role.to_string())
}

/// The expression `id` as a text of its form, temporaries by their role.
fn render(typed_ast: &TypedAst, id: ExprId) -> String {
    let typed = expr(typed_ast, id);
    let child = |id: ExprId| render(typed_ast, id);
    match &typed.kind {
        TypedExprKind::LocalRef { ident, .. } => role(&ident.name),
        TypedExprKind::Number(value) => value.to_string(),
        TypedExprKind::Undefined => "undefined".to_string(),
        TypedExprKind::Boolean(value) => value.to_string(),
        TypedExprKind::FieldAccess { receiver, name, .. } => {
            format!("{}.{}", child(*receiver), name.name)
        }
        TypedExprKind::NonNullAssert { value } => format!("{}!", child(*value)),
        TypedExprKind::Binary { op, lhs, rhs } => {
            format!("({} {op:?} {})", child(*lhs), child(*rhs))
        }
        TypedExprKind::Cast { value, .. } => format!("view {}", child(*value)),
        TypedExprKind::TypeofTag { value, tag } => format!("typeof {} {tag:?}", child(*value)),
        TypedExprKind::Ternary { cond, then_, else_ } => {
            format!("({} ? {} : {})", child(*cond), child(*then_), child(*else_))
        }
        TypedExprKind::Sequence { stmts, result } => {
            let stmts = stmts
                .iter()
                .map(|stmt| statement(typed_ast, *stmt))
                .collect::<Vec<_>>()
                .join("; ");
            format!("{{ {stmts}; {} }}", child(*result))
        }
        TypedExprKind::CallClosure {
            callee,
            receiver,
            args,
            ..
        } => {
            let args = args.iter().map(|arg| child(*arg)).collect::<Vec<_>>();
            match receiver {
                Some(receiver) => format!(
                    "{}.call({}, {})",
                    child(*callee),
                    child(*receiver),
                    args.join(", ")
                ),
                None => format!("{}({})", child(*callee), args.join(", ")),
            }
        }
        TypedExprKind::GenericMethodCall {
            receiver,
            member,
            args,
            ..
        } => format!(
            "{}.{}({})",
            child(*receiver),
            match member {
                submilli_front_end::typed_ast::Member::Named(name) => name.name.clone(),
                other => format!("{other:?}"),
            },
            args.iter()
                .map(|arg| child(arg.expr))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

fn statement(typed_ast: &TypedAst, id: StmtId) -> String {
    match &typed_ast.try_stmt(id).unwrap().kind {
        TypedStmtKind::Const { name, value, .. } => {
            format!("const {} = {}", role(&name.name), render(typed_ast, *value))
        }
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

/// The value the function `name` returns, rendered.
fn returned(typed_ast: &TypedAst, name: &str) -> String {
    let function = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == name)
        .expect("the function");
    let TypedStmtKind::Block(statements) = &typed_ast.try_stmt(function.body).unwrap().kind else {
        panic!("a body");
    };
    statements
        .iter()
        .find_map(|id| match &typed_ast.try_stmt(*id).unwrap().kind {
            TypedStmtKind::Return(Some(value)) => Some(render(typed_ast, *value)),
            _ => None,
        })
        .expect("a return")
}

// ---------------------------------------------------------------------
// A `?.` call of a member some values have as a method (I-349)
// ---------------------------------------------------------------------

#[test]
fn a_question_dot_call_its_dispatch_tests_holds_the_arguments_where_a_function_is_held() {
    // `h.at?.(1)` of an `h: { at?: F }`, which a string is a value of
    // (D-234): the receiver and the field's function held, `undefined`
    // where the value's group holds none (a string's `at` is a method, never
    // absent), and only then the arguments held and the call dispatched:
    // JavaScript evaluates no argument where the `?.` finds no function.
    let source = "type H = { at?: (i: number) => unknown };\nfunction t(h: H): unknown {\n  return h.at?.(1);\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        returned(&typed_ast, "t"),
        "{ const #member = h; const #callee = (typeof #member String ? undefined : view #member.at); \
         ((typeof #member String ? false : (#callee Eq undefined)) ? undefined : \
         { const #argument = 1; (typeof #member String ? view #member.at(#argument) : \
         #callee!.call(#member, #argument)) }) }"
    );
    // (Review round 3.) A field of a type parameter whose bound holds
    // `null`, which the tree's type does not name: tested for `null` too,
    // by the checker's facts.
    let source = "function t<F extends ((i: number) => unknown) | null>(h: string | { at: F }): unknown {\n  return h.at?.(1);\n}\n";
    let typed_ast = lowered(source);
    assert!(
        returned(&typed_ast, "t").contains("((#callee Eq undefined) Or (#callee Eq <Null>))"),
        "{}",
        returned(&typed_ast, "t")
    );
    // A field that may hold `null` is tested for it too.
    let source = "type H = { at?: ((i: number) => unknown) | null };\nfunction t(h: H): unknown {\n  return h.at?.(1);\n}\n";
    let typed_ast = lowered(source);
    assert!(
        returned(&typed_ast, "t").contains("((#callee Eq undefined) Or (#callee Eq <Null>))"),
        "{}",
        returned(&typed_ast, "t")
    );
}

#[test]
fn a_question_dot_call_its_dispatch_tests_is_any_receivers_and_after_another_question_dot() {
    // A union with a primitive (`string | { at?: F }`), an element named by
    // a literal key, a receiver an earlier `?.` tests (`x?.h.at?.(1)`, the
    // call in that `?.`'s rest), and a number's method: each tests the
    // field in its dispatch.
    for (parameters, call) in [
        ("h: string | { at?: (i: number) => unknown }", "h.at?.(1)"),
        ("h: { at?: (i: number) => unknown }", "h[\"at\"]?.(1)"),
        (
            "x: { h: { at?: (i: number) => unknown } } | undefined",
            "x?.h.at?.(1)",
        ),
        (
            "h: number | { toFixed?: (d: number) => string }",
            "h.toFixed?.(2)",
        ),
    ] {
        let source = format!("function t({parameters}): unknown {{\n  return {call};\n}}\n");
        let typed_ast = lowered(&source);
        let ternaries = exprs(&typed_ast)
            .into_iter()
            .filter(|e| {
                matches!(&e.kind, TypedExprKind::Ternary { then_, .. }
                    if matches!(expr(&typed_ast, *then_).kind, TypedExprKind::Undefined))
            })
            .count();
        // The absence test's `Ternary`, and the hold of an earlier `?.`'s.
        let expected = if call.starts_with("x?.") { 2 } else { 1 };
        assert!(ternaries >= expected, "{source}");
        assert!(
            exprs(&typed_ast).iter().any(|e| matches!(
                &e.kind,
                TypedExprKind::CallClosure {
                    receiver: Some(_),
                    ..
                }
            )),
            "{source}"
        );
    }
}

#[test]
fn a_question_dot_call_its_dispatch_tests_of_a_receiver_an_earlier_question_dot_tests() {
    // (Review round 1.) `h?.at?.(1)`, `x.h?.at?.(1)`, `x?.h?.at?.(1)`: the
    // receiver is the value an earlier `?.` tests, read without its
    // `undefined` where the call is dispatched, as the hole holds it.
    for (parameters, call) in [
        (
            "h: { at?: (i: number) => unknown } | undefined",
            "h?.at?.(1)",
        ),
        ("x: { h?: { at?: (i: number) => unknown } }", "x.h?.at?.(1)"),
        (
            "x: { h?: { at?: (i: number) => unknown } } | undefined",
            "x?.h?.at?.(1)",
        ),
        (
            "h: string | { at?: (i: number) => number } | undefined",
            "h?.at?.(0)",
        ),
    ] {
        let source = format!("function t({parameters}): unknown {{\n  return {call};\n}}\n");
        let typed_ast = lowered(&source);
        assert!(
            exprs(&typed_ast).iter().any(|e| matches!(
                &e.kind,
                TypedExprKind::CallClosure {
                    receiver: Some(_),
                    ..
                }
            )),
            "{source}"
        );
    }
}

#[test]
fn a_question_dot_call_its_dispatch_tests_under_satisfies_is_dispatched() {
    // (Review round 2.) `(x?.h.at satisfies unknown)?.(1)`: the call's
    // route steps through the `satisfies`, and so does the dispatch's.
    let source = "type H = { at?: (i: number) => unknown };\nfunction a(x: { h: string | H } | undefined): unknown {\n  return (x?.h.at satisfies unknown)?.(1);\n}\n";
    let typed_ast = lowered(source);
    assert!(exprs(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::CallClosure {
            receiver: Some(_),
            ..
        }
    )));
}

#[test]
fn a_question_dot_call_its_dispatch_tests_holds_its_value_where_the_chain_goes_on() {
    // `h.at?.(1)?.length` (I-394, INT-084): the call's dispatch gives
    // `undefined` where no group holds a function, and holds the call's
    // value (`#called_n`) and builds the rest of the chain on it where one
    // does. So in parentheses and under a `satisfies` (INT-073's review,
    // round 3).
    for call in ["h.at?.(1)", "(h.at)?.(1)", "(h.at satisfies unknown)?.(1)"] {
        let source = format!(
            "type H = {{ at?: (i: number) => string | undefined }};\nfunction t(h: H): unknown {{\n  return {call}?.length;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let called = (0..typed_ast.stmts_len()).any(|index| {
            matches!(
                &typed_ast.try_stmt(StmtId(u32::try_from(index).unwrap())).unwrap().kind,
                TypedStmtKind::Const { name, .. } if name.name.starts_with("#called_")
            )
        });
        assert!(called, "{source}");
        assert!(
            exprs(&typed_ast).iter().any(|e| matches!(
                &e.kind,
                TypedExprKind::CallClosure {
                    receiver: Some(_),
                    ..
                }
            )),
            "{source}"
        );
    }
}

#[test]
fn a_question_dot_call_its_dispatch_tests_in_a_program_with_errors_adds_no_error_of_the_lowerings()
{
    // (INT-026.) Beside an unrelated error, and with an argument the
    // checker rejects: the checker's errors alone.
    for (body, error) in [
        (
            "const z: number = \"x\";\n  return h.at?.(1);",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "return h.at?.(\"s\");",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ),
        // (Review round 2.) A chain going on after it, which the checker
        // rejects.
        (
            "return h.at?.(1).toFixed();",
            "Object is of type 'unknown'.",
        ),
    ] {
        let source = format!(
            "type H = {{ at?: (i: number) => unknown }};\nfunction t(h: H): unknown {{\n  {body}\n}}\n"
        );
        let messages: Vec<_> = diagnostics(&source)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect();
        assert_eq!(messages, [error], "{source}");
    }
}

// ---------------------------------------------------------------------
// A type parameter's value made non-nullable (I-258)
// ---------------------------------------------------------------------

/// The views of a generic value through its constraint: the `Cast`s with
/// no check to a refinement of a non-nullable value of a type parameter,
/// by the type they view it as.
fn non_nullable_views(typed_ast: &TypedAst) -> Vec<String> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                target_ty: Type::Refined { original, ty },
                check: None,
                ..
            } if matches!(**original, Type::AliasRef { .. } | Type::Refined { .. }) => {
                Some(ty.to_string())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_member_of_a_type_parameters_value_made_non_nullable_is_read_through_its_constraint() {
    // `t!` of a `t: T` is `T & {}` (the prelude's `NonNullable<T>`), whose
    // own lowering holds none of its constraint's members: its methods,
    // fields and elements are read on its view as that constraint, as a `T`
    // is viewed through its bound; so a written `T & {}`.
    for (bound, body, view) in [
        ("number[] | undefined", "return t!.indexOf(3);", "number[]"),
        ("number[] | undefined", "return t!.push(4);", "number[]"),
        ("number[]", "return (t as T & {}).indexOf(3);", "number[]"),
        ("M | undefined", "return t!.m();", "M"),
        ("M | undefined", "return t!.k;", "M"),
        ("M | undefined", "t!.k = 5;\n  return 0;", "M"),
        (
            "Map<string, number> | undefined",
            "return t!.get(\"a\") ?? 0;",
            "Map<string, number>",
        ),
        // A parameter of a written `T & {}` (I-312).
        ("M", "const x: T & {} = t;\n  return x.k;", "M"),
    ] {
        let source = format!(
            "interface M {{\n  k: number;\n  m(): number;\n}}\nfunction f<T extends {bound}>(t: T): number {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(non_nullable_views(&typed_ast), [view], "{source}");
    }
}

#[test]
fn a_non_nullable_value_a_primitive_may_be_is_held_and_viewed_in_each_branch() {
    // (Review round 1.) `t!` of a `T extends number[] | string |
    // undefined`: its values are told apart by the value, the held
    // receiver viewed through the bound in each branch (`hold_receiver`),
    // in a member's read, a method's call and a pattern's read.
    for body in [
        "return t!.length;",
        "return t!.toString().length;",
        "const { length } = t!;\n  return length;",
    ] {
        let source = format!(
            "function f<T extends number[] | string | undefined>(t: T): number {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            exprs(&typed_ast)
                .iter()
                .any(|e| matches!(e.kind, TypedExprKind::TypeofTag { .. })),
            "{source}"
        );
    }
}

#[test]
fn a_non_nullable_value_of_no_bound_or_of_an_own_part_is_read_on_itself() {
    // Of a `T` of no bound, `T & {}` has the empty object type as its
    // constraint: `Object`'s members are read on the value; an intersection
    // whose own part holds the member (`T & { extra?: number }`) reads it
    // on itself.
    for source in [
        "function f<T>(x: T): string {\n  return x!.toString();\n}\n",
        "function f<T>(x: T): string | undefined {\n  return x?.toString();\n}\n",
        "function f<T extends { a: number }>(x: T & { extra?: number }): number {\n  return x.extra ?? 0;\n}\n",
    ] {
        let typed_ast = lowered(source);
        assert_eq!(
            non_nullable_views(&typed_ast),
            Vec::<String>::new(),
            "{source}"
        );
    }
}

// ---------------------------------------------------------------------
// Instantiation expressions (I-360)
// ---------------------------------------------------------------------

const GENERICS: &str = "function id<T>(x: T): T {\n  return x;\n}\nfunction pick<T, U = string>(x: T, u?: U): string {\n  return String(x) + String(u);\n}\nclass C {\n  static s = 1;\n  static m<T>(x: T): number {\n    return this.s;\n  }\n  id<T>(x: T): T {\n    return x;\n  }\n}\nclass G<T> {\n  constructor(public v: T) {}\n}\n";

/// The type arguments of the tree's generic calls and instantiations that
/// pass any, by kind, in the order made.
fn type_arguments(typed_ast: &TypedAst) -> Vec<(String, Vec<String>)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| {
            let (kind, args) = match &e.kind {
                TypedExprKind::GenericCall { type_args, .. } => ("call", type_args),
                TypedExprKind::GenericMethodCall { type_args, .. } => ("method", type_args),
                TypedExprKind::InstantiateFunction { type_args, .. } => ("instance", type_args),
                _ => return None,
            };
            if args.is_empty() {
                return None;
            }
            Some((
                kind.to_string(),
                args.iter().map(ToString::to_string).collect(),
            ))
        })
        .collect()
}

fn args(kind: &str, args: &[&str]) -> (String, Vec<String>) {
    (
        kind.to_string(),
        args.iter().map(ToString::to_string).collect(),
    )
}

#[test]
fn a_call_of_an_instantiation_expression_is_the_call_at_its_type_arguments() {
    for (body, expected) in [
        ("return (id<number>)(3);", vec![args("call", &["number"])]),
        (
            "return (pick<number>)(1);",
            vec![args("call", &["number", "string"])],
        ),
        (
            "return (C.m<string>)(\"q\");",
            vec![args("call", &["string"])],
        ),
        (
            "return (new C().id<number>)(4);",
            vec![args("method", &["number"])],
        ),
        (
            "return (id<number>)?.(3) ?? 0;",
            vec![args("call", &["number"])],
        ),
        // A `new` of a built-in class's instantiation expression constructs
        // it there too: `Map` is a class since SUB-489 (INT-123), whose
        // constructor's call is the one upstream's front end writes for
        // `new Map<string, number>()`.
        (
            "return new (Map<string, number>)().size;",
            vec![args("call", &["string", "number"])],
        ),
        // A `new` of a class's instantiation expression constructs it there
        // (its constructor's call).
        (
            "return new (G<number>)(3).v;",
            vec![args("call", &["number"])],
        ),
    ] {
        let source = format!("{GENERICS}function main(): unknown {{\n  {body}\n}}\n");
        let typed_ast = lowered(&source);
        assert_eq!(type_arguments(&typed_ast), expected, "{source}");
    }
}

#[test]
fn a_call_of_an_instantiation_expression_of_a_value_calls_it_at_its_type_arguments() {
    // (INT-082, I-395.) Of a property's or a parameter's generic function
    // value, and of one that may be `undefined` through `?.` (JavaScript's
    // `(o.h)?.(4)`, the receiver passed): the value's call at the
    // instantiation's type arguments, a `CallClosure` of them.
    for body in [
        "return (o.f<number>)(4);",
        "return (g<number>)(4);",
        "return (o.h<number>)?.(4) ?? 0;",
        "return (k?.id<string>)?.(\"s\") ?? \"\";",
    ] {
        let source = format!(
            "{GENERICS}function main(o: {{ f: typeof id; h?: typeof id }}, g: typeof id, k: C | undefined): unknown {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        let called: Vec<Vec<String>> = exprs(&typed_ast)
            .into_iter()
            .filter_map(|e| match &e.kind {
                TypedExprKind::CallClosure { type_args, .. }
                | TypedExprKind::GenericMethodCall { type_args, .. } => {
                    Some(type_args.iter().map(ToString::to_string).collect())
                }
                _ => None,
            })
            .collect();
        assert!(
            called
                .iter()
                .any(|args| args == &["number"] || args == &["string"]),
            "{source}\n{called:?}"
        );
    }
    // Read as a value, of one that may be `undefined`: held, `undefined`
    // where it is, its instance otherwise; of one that may be `null`, the
    // `null` where it is (I-414).
    let source = format!(
        "{GENERICS}function main(o: {{ h?: typeof id }}): unknown {{\n  const g = o.h<number>;\n  return g === undefined ? 0 : g(4);\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert_eq!(
        type_arguments(&typed_ast),
        [args("instance", &["number"])],
        "{source}"
    );
    assert!(
        exprs(&typed_ast).into_iter().any(|e| matches!(
            &e.kind,
            TypedExprKind::Ternary { else_, .. }
                if matches!(expr(&typed_ast, *else_).kind, TypedExprKind::InstantiateFunction { .. })
        )),
        "{source}"
    );
}

#[test]
fn an_instantiation_expression_of_a_value_that_may_be_absent_keeps_the_absent_value() {
    // (I-414.) Of one that may be `null`, `undefined`, both, or of a type
    // parameter's value whose bound is a generic function type (that may be
    // `undefined` or not): the absent value kept, each kind tested, and the
    // instance otherwise, through the bound's view for a type parameter's.
    // (A union with `void` there is row `void-position`'s error, STC0064.)
    for (parameters, kept) in [
        ("h: typeof id | null", vec!["null"]),
        ("h: typeof id | undefined", vec!["undefined"]),
        ("h: typeof id | null | undefined", vec!["null", "undefined"]),
        ("h: F | undefined", vec!["undefined"]),
        ("h: F", vec![]),
    ] {
        let source = format!(
            "{GENERICS}function main<F extends typeof id>({parameters}): unknown {{\n  const g = h<number>;\n  return g;\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(
            type_arguments(&typed_ast),
            [args("instance", &["number"])],
            "{source}"
        );
        let branches: Vec<&str> = exprs(&typed_ast)
            .into_iter()
            .filter_map(|e| match &e.kind {
                TypedExprKind::Ternary { then_, .. } => match expr(&typed_ast, *then_).kind {
                    TypedExprKind::Null => Some("null"),
                    TypedExprKind::Undefined => Some("undefined"),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let mut sorted = branches.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, kept, "{source}");
        let viewed = exprs(&typed_ast).into_iter().any(|e| {
            matches!(&e.kind, TypedExprKind::InstantiateFunction { value, .. }
                if matches!(expr(&typed_ast, *value).kind, TypedExprKind::Cast { .. }))
        });
        assert_eq!(viewed, parameters.starts_with("h: F"), "{source}");
    }
    // Of a union of generic function types, which TypeScript instantiates
    // member by member: no contract form (CD-033, rejected for now,
    // D-537), refused with its owner, EXT-001.
    let source = format!(
        "{GENERICS}function main(h: typeof id | (<T>(x: T) => T[])): unknown {{\n  const g = h<number>;\n  return g;\n}}\n"
    );
    let found = diagnostics(&source);
    assert_eq!(found.len(), 1, "{source}\n{found:#?}");
    assert!(
        found[0].notes[0].1.contains("CD-033")
            && found[0].notes[0].1.contains("owner EXT-001, I-414"),
        "{source}\n{found:#?}"
    );
    // (INT-026.) In a program with errors: the checker's alone.
    let source = format!(
        "{GENERICS}function main(o: {{ h?: typeof id }}): unknown {{\n  const z: number = \"x\";\n  const g = o.h<number>;\n  return (o.h<number>)?.(4) ?? g;\n}}\n"
    );
    let messages: Vec<String> = diagnostics(&source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(
        messages,
        ["Type 'string' is not assignable to type 'number'."],
        "{source}"
    );
    // An optional chain's call of the generic value itself at the type
    // arguments it writes stays the rule's (STC0036, row
    // `generic-value-conversions`, O-141).
    let source = format!(
        "{GENERICS}function main(o: {{ h?: typeof id }}): unknown {{\n  return o.h?.<number>(4) ?? 0;\n}}\n"
    );
    let messages: Vec<String> = diagnostics(&source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(
        messages,
        ["a call in an optional chain of a value of the generic function type `<T>(x: T) => T`"]
    );
}

#[test]
fn an_instantiation_expression_of_an_interface_or_a_generic_intersection_lowers() {
    // (Round 2; INT-100.) Of an interface's generic call signature (of a
    // type parameter bound by one, or not), of a generic intersection (`F &
    // {}` written or narrowed to) and of an indexed access: lowered, each an
    // `InstantiateFunction` at `number` (I-470).
    for (declarations, parameters) in [
        (
            "interface Gen {\n  <T>(x: T): T;\n}\n",
            "<F extends Gen>(h: F)",
        ),
        ("interface Gen {\n  <T>(x: T): T;\n}\n", "(h: Gen)"),
        ("", "<F extends typeof id | null>(h: F & {})"),
    ] {
        let source = format!(
            "{GENERICS}{declarations}function main{parameters}: unknown {{\n  const g = h<number>;\n  return g;\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(
            type_arguments(&typed_ast),
            [args("instance", &["number"])],
            "{source}"
        );
    }
    for body in [
        "function main<F extends typeof id | null>(h: F): unknown {\n  if (h !== null) {\n    const n = h<number>;\n    return n;\n  }\n  return 0;\n}\n",
        "function main<F extends typeof id, K extends \"a\">(o: { a: F | null }, k: K): unknown {\n  const n = o[k]<number>;\n  return n;\n}\n",
    ] {
        let source = format!("{GENERICS}{body}");
        let typed_ast = lowered(&source);
        assert_eq!(
            type_arguments(&typed_ast),
            [args("instance", &["number"])],
            "{source}"
        );
    }
    // (INT-100.) Of a type parameter of a bound that may be `void`, whose
    // value may be any value: refused with its owner, I-520's kind test
    // (INT-101), beside row `void-position`'s error at the `void` of the
    // union (STC0064, PRF-022).
    let source = format!(
        "{GENERICS}function main<F extends typeof id | void>(h: F): unknown {{\n  const g = h<number>;\n  return g;\n}}\n"
    );
    let found = diagnostics(&source);
    assert_eq!(found.len(), 2, "{source}\n{found:#?}");
    assert_eq!(
        found[0].message,
        "A union with 'void' outside a return type is excluded from this language profile."
    );
    assert!(
        found[1].notes[0].1.contains("owner INT-101, I-520"),
        "{source}\n{found:#?}"
    );
    // (INT-100.) Of a bound holding a generic function type beside values of
    // other types, which TypeScript instantiates member by member, and of
    // an interface whose generic call signature is beside other members:
    // refused with their owner (I-517).
    for (declarations, parameters) in [
        ("", "<F extends typeof id | number>(h: F)"),
        (
            "",
            "<F extends typeof id, K extends \"a\" | \"b\">(h: { a: F | null; b: number }[K])",
        ),
        // (Beside O-46's error at the interface, PRF-013.)
        (
            "interface Gen {\n  <T>(x: T): T;\n  tag: number;\n}\n",
            "(h: Gen)",
        ),
    ] {
        let source = format!(
            "{GENERICS}{declarations}function main{parameters}: unknown {{\n  const g = h<number>;\n  return g;\n}}\n"
        );
        let found: Vec<_> = diagnostics(&source)
            .into_iter()
            .filter(|diagnostic| {
                diagnostic.message
                    != "Interfaces with a call signature and fields are excluded from this language profile."
            })
            .collect();
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0].notes[0].1.contains("owner INT-101, I-517"),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn an_instantiation_expression_read_as_a_value_instantiates_its_function() {
    // `InstantiateFunction` of the generic value at the type arguments the
    // checker instantiated its signature at (a default filled in), of the
    // instance's type; passed where a plain function type is taken too.
    for (body, expected) in [
        (
            "const f = id<number>;\n  return f(3);",
            vec![args("instance", &["number"])],
        ),
        (
            "const f = pick<number>;\n  return f(3);",
            vec![args("instance", &["number", "string"])],
        ),
        (
            "const g = <T,>(x: T): T => x;\n  const h = g<string>;\n  return h(\"w\");",
            vec![args("instance", &["string"])],
        ),
        (
            "return [1, 2].map(id<number>).length;",
            vec![args("instance", &["number"])],
        ),
    ] {
        let source = format!("{GENERICS}function main(): unknown {{\n  {body}\n}}\n");
        let typed_ast = lowered(&source);
        let found = type_arguments(&typed_ast);
        assert!(
            expected.iter().all(|one| found.contains(one)),
            "{source}\n{found:?}"
        );
    }
}

#[test]
fn an_instantiation_expression_of_a_class_is_refused_and_of_no_generic_value_is_the_pins_error() {
    // A class's value is row `class-values`' (EXT-001): its read's refusal.
    let source = format!("{GENERICS}function main(): unknown {{\n  return G<number>;\n}}\n");
    assert_eq!(
        located(&source),
        [(
            "G".to_string(),
            not_lowered("the class `G` read as a value")
        )]
    );
    // A value of no generic signature: the pin's TS2635, which a directive
    // does not hide (row `suppression-directives`), beside the directive's
    // warning.
    let source = "function plain(x: number): number {\n  return x;\n}\nfunction main(): unknown {\n  // @ts-ignore\n  return plain<number>;\n}\n";
    assert_eq!(
        located(source),
        [
            (
                "number".to_string(),
                "Type '(x: number) => number' has no signatures for which the type argument list is applicable.".to_string()
            ),
            (
                "// @ts-ignore".to_string(),
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors".to_string()
            ),
        ]
    );
}

#[test]
fn an_instantiation_expression_in_a_program_with_errors_adds_no_error_of_the_lowerings() {
    for (body, error) in [
        (
            "const z: number = \"x\";\n  const f = id<number>;\n  return (id<string>)(\"a\") + f(1);",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "return (id<number>)(\"a\");",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ),
        // (Review round 2.) Type arguments the checker rejects.
        (
            "const f = id<number, string>;\n  return f;",
            "Type '<T>(x: T) => T' has no signatures for which the type argument list is applicable.",
        ),
    ] {
        let source = format!("{GENERICS}function main(): unknown {{\n  {body}\n}}\n");
        let messages: Vec<_> = diagnostics(&source)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect();
        assert_eq!(messages, [error], "{source}");
    }
}

// ---------------------------------------------------------------------
// A default that reads an earlier name of its pattern (I-301)
// ---------------------------------------------------------------------

#[test]
fn a_default_read_of_an_earlier_name_its_check_found_circular_is_the_plain_read() {
    // TypeScript checks `t`'s default for the pattern's implied type while
    // `s`'s own type waits for the initializer: it reads `s` as `any` and
    // infers `id(s)` at `unknown`, and no later check reads `s` again. The
    // read is the plain read of `s`'s slot, of its type; the call is the
    // checker's, at `unknown`.
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction main(): unknown {\n  const [s, t = id(s)] = id([\"x\"]);\n  return t;\n}\n";
    let typed_ast = lowered(source);
    let read = exprs(&typed_ast)
        .into_iter()
        .find(|e| matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "s"))
        .expect("the read of `s`");
    assert_eq!(read.ty, Type::String);
    assert!(type_arguments(&typed_ast).contains(&args("call", &["unknown"])));
    // Where TypeScript's `any` lets the value reach a place of another type
    // (`id<{ k: number }>(s)`, `id<number>(s)`), the read is rejected (row
    // `circular-pattern-read`, the operator's O-171: STC0039, the rule
    // after the check, INT-076), whose error covers the lowering's refusal.
    for call in ["id<{ k: number }>(s).k", "id<number>(s)"] {
        let source = format!(
            "function id<T>(x: T): T {{\n  return x;\n}}\nfunction main(): unknown {{\n  const [s, t = {call}] = id([\"x\"]);\n  return t;\n}}\n"
        );
        let found = diagnostics(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(
            found[0].message,
            "`s` is read in a default of its own pattern, where TypeScript types it `any` while its type is circular, and the value reaches a place of another type"
        );
        assert!(
            found[0]
                .help
                .iter()
                .any(|help| help.contains("annotate the pattern")),
            "{found:#?}"
        );
    }
    // An object pattern, and a pattern in a parameter.
    for source in [
        "function id<T>(x: T): T {\n  return x;\n}\nfunction main(): unknown {\n  const { a, b = id(a) } = id({ a: 5 } as { a: number; b?: number });\n  return b;\n}\n",
        "function id<T>(x: T): T {\n  return x;\n}\nfunction f([s, t = id(s)]: string[]): unknown {\n  return t;\n}\n",
    ] {
        lowered(source);
    }
}

/// A default's record is of its own check, where the names before it have
/// their types, and not of a later one for the type its pattern implies,
/// which reads them as `any` (D-1056): the tree reads each at its type,
/// and what TypeScript reports of the default stands alone.
#[test]
fn a_default_reads_the_names_before_it_at_their_types() {
    let reads = |default: &str, first: &str| {
        let source = format!(
            "function id<T>(x: T): T {{ return x; }}\nfunction main(): unknown {{ const {{ a, b = {default} }} = {{ a: {first} }}; return b; }}"
        );
        let typed_ast = lowered(&source);
        let mut found: Vec<Type> = exprs(&typed_ast)
            .into_iter()
            .filter(
                |e| matches!(&e.kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "a"),
            )
            .map(|e| e.ty.clone())
            .collect();
        found.dedup();
        found
    };
    for default in [
        "a",
        "a + 1",
        "a * 2",
        "(a)",
        "-a",
        "[a]",
        "{ a }",
        "{ ...{ a } }",
        "() => a",
        "a === 1",
        "`${a}`",
        "a ? 1 : 2",
        "id(a)",
        "[a, a].length",
    ] {
        assert_eq!(reads(default, "1"), [Type::Number], "{default}");
    }
    assert_eq!(reads("a + \"!\"", "\"x\""), [Type::String]);
    let source = "function main(): unknown { const { a, b = a * 2 } = { a: \"x\" }; return b; }";
    let messages: Vec<String> = diagnostics(source).into_iter().map(|d| d.message).collect();
    assert_eq!(
        messages,
        [
            "The left-hand side of an arithmetic operation must be of type 'any', 'number', 'bigint' or an enum type."
        ]
    );
}

/// A call that fails in the right operand of `||`, whose callback is
/// checked again, is the pin's error alone (I-890).
#[test]
fn a_failed_generic_call_beside_an_or_is_the_checkers_error_alone() {
    let source =
        "function id<T>(x: T): T { return x; } const p = id(-1) || [1].reduce((a, b) => b);";
    let messages: Vec<String> = diagnostics(source).into_iter().map(|d| d.message).collect();
    assert_eq!(messages, ["Expected 2 arguments, but got 1."]);
}

// ---------------------------------------------------------------------
// Time bounds of the new walks
// ---------------------------------------------------------------------

#[test]
fn calls_through_casts_and_deep_callees_lower_in_linear_time() {
    // Each call through a cast walks its callee's casts down to the member
    // (`casts`' `cast_callee_access`); a callee under many casts and
    // `satisfies` is walked for each cast the call steps through, within
    // the parser's nesting.
    let mut source = String::from(
        "class C {\n  static s = 2;\n  static m(x: number): number {\n    return this.s + x;\n  }\n}\n",
    );
    for index in 0..2_000 {
        use std::fmt::Write as _;
        let _ = writeln!(
            source,
            "function f{index}(): unknown {{\n  return (C.m as (x: {index}) => unknown)({index});\n}}"
        );
    }
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    let depth = 400;
    let callee = format!(
        "{}C.m{}",
        "(".repeat(depth),
        " satisfies (x: number) => number)".repeat(depth)
    );
    let source = format!(
        "class C {{\n  static s = 2;\n  static m(x: number): number {{\n    return this.s + x;\n  }}\n}}\nfunction main(): unknown {{\n  return ({callee} as (x: number) => unknown)(1);\n}}\n"
    );
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn many_overloads_and_dispatched_question_dot_calls_lower_in_linear_time() {
    use std::fmt::Write as _;
    // A call of a value of an intersection of many function types looks its
    // resolved signature up in each part once.
    let parts: Vec<String> = (0..300)
        .map(|index| format!("((x: {index}) => {index})"))
        .collect();
    let mut source = format!("type F = {};\n", parts.join(" & "));
    for index in 0..300 {
        let _ = writeln!(
            source,
            "function f{index}(k: F): number {{\n  return k({index});\n}}"
        );
    }
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // Many `?.` calls its dispatch tests, each its own groups' tests.
    let mut source = String::from("type H = { at?: (i: number) => unknown };\n");
    for index in 0..2_000 {
        let _ = writeln!(
            source,
            "function t{index}(h: H): unknown {{\n  return h.at?.({index});\n}}"
        );
    }
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn the_forms_are_the_same_in_any_order_of_the_functions() {
    // The checker's queries these forms ask after the check (a cast's
    // assignability, an instantiation's signature, a receiver's
    // constraint, a pattern's resolved type) and the state their lowering
    // keeps (the chain's dispatched calls, the calls through casts) decide
    // nothing by the order of the functions.
    let parts = [
        "type H = { at?: (i: number) => unknown };\nfunction id<T>(x: T): T {\n  return x;\n}\nclass C {\n  static s = 2;\n  static m(): number {\n    return this.s;\n  }\n}\ninterface M {\n  k: number;\n}\n",
        "function a(h: H): unknown {\n  return h.at?.(1);\n}\n",
        "function b(): unknown {\n  return (C.m as () => unknown)();\n}\n",
        "function c(): unknown {\n  const f = id<number>;\n  return f;\n}\n",
        "function d<T extends M | undefined>(t: T): unknown {\n  return t!.k;\n}\n",
        "function e(): unknown {\n  const [s, t = id(s)] = id([\"x\"]);\n  return t;\n}\n",
    ];
    let mut orders = vec![parts.to_vec()];
    let mut reversed = parts[1..].to_vec();
    reversed.reverse();
    reversed.insert(0, parts[0]);
    orders.push(reversed);
    orders.push(vec![
        parts[0], parts[3], parts[5], parts[1], parts[4], parts[2],
    ]);
    let forms: Vec<Vec<String>> = orders
        .iter()
        .map(|order| {
            let typed_ast = lowered(&order.concat());
            ["a", "b", "c", "d", "e"]
                .iter()
                .map(|name| returned(&typed_ast, name))
                .collect()
        })
        .collect();
    assert!(forms.iter().all(|form| *form == forms[0]), "{forms:#?}");
}

#[test]
fn a_field_of_a_host_calls_result_is_read_off_the_call() {
    // (I-582.) `ask`'s declaration types its result by a bare reference to
    // the alias `Answer`, which the call keeps as its type (D-200, round
    // 4: the back end keeps such a value as a reference of no shape), and
    // its field is read off the call itself, in a `try` and out of one.
    // (The back end's module did not load until `e319ffe7`, row
    // `alias-reference-field`.)
    for body in [
        "try {\n    return ask({ text: \"q?\", answer: \"text\" }).answer;\n  } catch (e) {\n    return \"c\";\n  }",
        "return ask({ text: \"q?\", answer: \"text\" }).answeredBy;",
    ] {
        let source = format!(
            "import {{ ask }} from \"submilli:human\";\nfunction main(): string {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        let read = exprs(&typed_ast).into_iter().find_map(|e| match &e.kind {
            TypedExprKind::FieldAccess { receiver, .. } => Some(expr(&typed_ast, *receiver)),
            _ => None,
        });
        let Some(receiver) = read else {
            panic!("{source}");
        };
        assert!(
            matches!(&receiver.kind, TypedExprKind::Call { .. })
                && matches!(&receiver.ty, Type::AliasRef { name, .. } if name == "Answer"),
            "{receiver:#?}"
        );
    }
}
