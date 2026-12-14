//! Calls of a value's method by a key of several names through the API
//! (INT-082, I-401, D-483): `s[k]()` of a `k: "toUpperCase" |
//! "toLowerCase"`, a union's and a class's instance's. The parity crate
//! runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/722_*.ts`, `723_*.ts`);
//! these tests hold the tree's form, its order and its refusals.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{BinOp, ExprId, FileId, StmtId, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The warning at each `// @ts-ignore` (row `suppression-directives`).
const IGNORED: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| expr(typed_ast, ExprId(u32::try_from(index).unwrap())))
        .collect()
}

/// The name a `Const` statement declares.
fn declared(typed_ast: &TypedAst, id: StmtId) -> String {
    match &typed_ast.try_stmt(id).unwrap().kind {
        TypedStmtKind::Const { name, .. } => name.name.clone(),
        other => panic!("{other:?}"),
    }
}

/// The text of `source` the expression `typed` spans.
fn text<'s>(source: &'s str, typed: &TypedExpr) -> &'s str {
    &source[usize::try_from(typed.span.start).unwrap()..usize::try_from(typed.span.end).unwrap()]
}

/// The `Sequence` of the call at `at` in `source`: the names its
/// statements declare, and the names of the methods its chain calls, in
/// the chain's order, each with the name the test before it compares the
/// key with (`None` for the last, untested).
fn key_name_call(source: &str, at: &str) -> (Vec<String>, Vec<(Option<String>, String)>) {
    let typed_ast = lowered(source);
    let sequence = expressions(&typed_ast)
        .into_iter()
        .find(|typed| {
            text(source, typed) == at && matches!(typed.kind, TypedExprKind::Sequence { .. })
        })
        .unwrap_or_else(|| panic!("no sequence at `{at}` in\n{source}"));
    let TypedExprKind::Sequence { stmts, result } = &sequence.kind else {
        unreachable!()
    };
    let held = stmts
        .iter()
        .map(|stmt| declared(&typed_ast, *stmt))
        .collect();
    let mut calls = Vec::new();
    let mut next = Some(*result);
    while let Some(id) = next {
        next = None;
        match &expr(&typed_ast, id).kind {
            TypedExprKind::Ternary { cond, then_, else_ } => {
                let TypedExprKind::Binary {
                    op: BinOp::Eq, rhs, ..
                } = &expr(&typed_ast, *cond).kind
                else {
                    panic!("a key's test: {:?}", expr(&typed_ast, *cond).kind);
                };
                let TypedExprKind::String(name) = &expr(&typed_ast, *rhs).kind else {
                    panic!("a key's name");
                };
                calls.push((Some(name.clone()), method_name(&typed_ast, *then_)));
                next = Some(*else_);
            }
            _ => calls.push((None, method_name(&typed_ast, id))),
        }
    }
    (held, calls)
}

/// The name of the method the call `id` calls.
fn method_name(typed_ast: &TypedAst, id: ExprId) -> String {
    match &expr(typed_ast, id).kind {
        TypedExprKind::MethodCall { member, .. }
        | TypedExprKind::GenericMethodCall { member, .. } => match member {
            submilli_front_end::typed_ast::Member::Named(name) => name.name.clone(),
            other => format!("{other:?}"),
        },
        TypedExprKind::Call { mangled, .. } => mangled.as_str().to_string(),
        other => panic!("a method's call: {other:?}"),
    }
}

#[test]
fn a_call_by_a_key_of_several_names_calls_the_method_each_name_names() {
    // The receiver, the key by its name and the arguments held in that
    // order, then a test of the key's name per method but the last.
    let source = "function f(s: string, k: \"padStart\" | \"padEnd\"): string {\n  return s[k](3, \"*\");\n}\n";
    let (held, calls) = key_name_call(source, "s[k](3, \"*\")");
    assert_eq!(held.len(), 4, "{held:?}");
    assert!(held[0].starts_with("#member_"), "{held:?}");
    assert!(held[1].starts_with("#key_"), "{held:?}");
    assert!(
        held[2].starts_with("#argument_") && held[3].starts_with("#argument_"),
        "{held:?}"
    );
    // (In the order of the key's union, the checker's.)
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[0].0.as_deref() == Some(calls[0].1.as_str()) && calls[1].0.is_none());
    let mut called: Vec<&str> = calls.iter().map(|(_, name)| name.as_str()).collect();
    called.sort_unstable();
    assert_eq!(called, ["padEnd", "padStart"]);
    // An array's, an enum's key of string members.
    let source =
        "function g(xs: number[], k: \"push\" | \"unshift\"): number {\n  return xs[k](3);\n}\n";
    let (_, calls) = key_name_call(source, "xs[k](3)");
    assert_eq!(calls.len(), 2);
    let source = "enum M { U = \"toUpperCase\", L = \"toLowerCase\" }\nfunction f(s: string, k: M): string {\n  return s[k]();\n}\n";
    let (held, calls) = key_name_call(source, "s[k]()");
    assert_eq!(held.len(), 2, "{held:?}");
    let mut called: Vec<&str> = calls.iter().map(|(_, name)| name.as_str()).collect();
    called.sort_unstable();
    assert_eq!(called, ["toLowerCase", "toUpperCase"]);
}

#[test]
fn a_class_instances_methods_by_a_key_of_several_names_are_its_classs() {
    // One class's instance, viewed as the class in each branch; three
    // names, two tests.
    let source = "class P {\n  v = 1;\n  a(x: number): number {\n    return this.v + x;\n  }\n  b(x: number): number {\n    return this.v * 10 + x;\n  }\n  c(x: number): number {\n    return x * 100;\n  }\n}\nfunction f(o: P, k: \"a\" | \"b\" | \"c\"): number {\n  return o[k](2);\n}\n";
    let (held, calls) = key_name_call(source, "o[k](2)");
    assert_eq!(held.len(), 3, "{held:?}");
    let tested = calls.iter().filter(|(tested, _)| tested.is_some()).count();
    assert_eq!((calls.len(), tested), (3, 2), "{calls:?}");
    // (Review round 1.) A type parameter's value of a class bound, viewed
    // as the class.
    let source = "class P {\n  v = 3;\n  a(): number {\n    return this.v;\n  }\n  b(): number {\n    return this.v * 10;\n  }\n}\nfunction f<T extends P>(t: T, k: \"a\" | \"b\"): number {\n  return t[k]();\n}\n";
    let (held, calls) = key_name_call(source, "t[k]()");
    assert_eq!((held.len(), calls.len()), (2, 2), "{held:?} {calls:?}");
    // A union of classes is dispatched by class in each name's branch, and
    // a union of a string and an array by its values' tags.
    for source in [
        "class P {\n  a(): number {\n    return 1;\n  }\n  b(): number {\n    return 2;\n  }\n}\nclass Q {\n  a(): number {\n    return 10;\n  }\n  b(): number {\n    return 20;\n  }\n}\nfunction f(o: P | Q, k: \"a\" | \"b\"): number {\n  return o[k]();\n}\n",
        "function f(v: string | string[], k: \"indexOf\" | \"includes\"): unknown {\n  return v[k](\"b\");\n}\n",
    ] {
        let typed_ast = lowered(source);
        let tests = expressions(&typed_ast)
            .into_iter()
            .filter(|typed| matches!(typed.kind, TypedExprKind::Binary { op: BinOp::Eq, .. }))
            .count();
        assert_eq!(tests, 1, "{source}");
    }
}

#[test]
fn a_call_by_a_key_of_names_of_no_method_alone_keeps_its_route() {
    // A key whose names are all fields' functions: the value its read
    // reads, called (no held arguments).
    let source = "function f(o: { a(): number; b(): number }, k: \"a\" | \"b\"): number {\n  return o[k]();\n}\n";
    let typed_ast = lowered(source);
    assert!(
        expressions(&typed_ast)
            .into_iter()
            .any(|typed| matches!(typed.kind, TypedExprKind::CallClosure { .. })),
        "{source}"
    );
    // A key of one name: the member's call (I-270).
    let source = "function f(s: string, k: \"toUpperCase\"): string {\n  return s[k]();\n}\n";
    lowered(source);
}

#[test]
fn a_call_by_a_key_that_names_a_method_and_a_fields_function_holds_the_function_first() {
    // (I-413, INT-085, D-507.) The field's function held where the key
    // names it, before the arguments (`#callee_n`), and called with the
    // receiver as `this`; the method by its call.
    let source = "class P {\n  v = 1;\n  a(x: number): number {\n    return this.v + x;\n  }\n  b = (x: number) => 7 + x;\n}\nfunction f(o: P, k: \"a\" | \"b\"): number {\n  return o[k](1);\n}\n";
    let typed_ast = lowered(source);
    let sequence = expressions(&typed_ast)
        .into_iter()
        .find_map(|typed| match &typed.kind {
            TypedExprKind::Sequence { stmts, .. } => Some(stmts.clone()),
            _ => None,
        });
    let Some(stmts) = sequence else {
        panic!("no sequence: {source}");
    };
    let names: Vec<String> = stmts
        .iter()
        .filter_map(|stmt| match &typed_ast.try_stmt(*stmt).unwrap().kind {
            TypedStmtKind::Const { name, .. } => Some(name.name.clone()),
            _ => None,
        })
        .collect();
    let roles: Vec<&str> = names
        .iter()
        .map(|name| name.trim_start_matches('#').split('_').next().unwrap_or(""))
        .collect();
    assert_eq!(roles, ["member", "key", "callee", "argument"], "{names:?}");
    assert!(
        expressions(&typed_ast).into_iter().any(|typed| matches!(
            typed.kind,
            TypedExprKind::CallClosure {
                receiver: Some(_),
                ..
            }
        )),
        "{source}"
    );
    assert!(
        expressions(&typed_ast).into_iter().any(|typed| matches!(
            typed.kind,
            TypedExprKind::VirtualCall { .. } | TypedExprKind::MethodCall { .. }
        )),
        "{source}"
    );
    // The union forms (a string's method and an object's field) and a
    // class's bodyless optional method through `?.`: lowered.
    for source in [
        "type F = (n: number) => string;\nfunction f(v: string | { padStart: F; padEnd: F }, k: \"padStart\" | \"padEnd\"): string {\n  return v[k](3);\n}\n",
        "function f(v: string | { toUpperCase: () => string; toLowerCase: () => string }, k: \"toUpperCase\" | \"toLowerCase\"): string {\n  return v[k]();\n}\n",
        "class P {\n  v = 3;\n  a?(): number;\n  b(): number {\n    return this.v;\n  }\n}\nfunction f(o: P, k: \"a\" | \"b\"): number {\n  return o[k]?.() ?? -1;\n}\n",
        "class P {\n  v = 3;\n  a?: () => number;\n  b(): number {\n    return this.v;\n  }\n}\nfunction f(o: P, k: \"a\" | \"b\"): number {\n  return o[k]!();\n}\n",
    ] {
        lowered(source);
    }
}

#[test]
fn a_call_by_a_key_of_generic_methods_or_with_type_arguments_is_not_this_routes() {
    // Generic methods: the callee's union of generic function types is row
    // `generic-value-conversions`' (STC0036, O-141), reported first.
    let source = "class P {\n  a<T>(x: T): T {\n    return x;\n  }\n  b<T>(x: T): T {\n    return x;\n  }\n}\nfunction f(o: P, k: \"a\" | \"b\"): number {\n  return o[k](3);\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(
        diagnostics[0]
            .message
            .starts_with("a call of a value of the union type"),
        "{diagnostics:#?}"
    );
    // A name no value has: the pin's TS7015, under a directive too (which
    // hides nothing), covers the call: not this route's.
    let source = "function f(s: string, k: \"toUpperCase\" | \"nope\"): string {\n  // @ts-ignore\n  return s[k]();\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "Element implicitly has an 'any' type because index expression is not of type 'number'.",
            IGNORED
        ]
    );
    // Type arguments to methods of none, which the pin rejects (TS2558),
    // under a directive too: the pin's error covers the call.
    let source = "function f(s: string, k: \"toUpperCase\" | \"toLowerCase\"): string {\n  // @ts-ignore\n  return s[k]<number>();\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages, ["Expected 0 type arguments, but got 1.", IGNORED]);
}

#[test]
fn a_call_by_a_key_of_several_names_in_a_program_with_errors_adds_no_error_of_the_lowerings() {
    // (INT-026.) The checker's error beside it, and an error inside an
    // argument.
    for source in [
        "function f(s: string, k: \"toUpperCase\" | \"toLowerCase\"): string {\n  const n: number = \"x\";\n  return s[k]() + n;\n}\n",
        "function f(s: string, k: \"padStart\" | \"padEnd\"): string {\n  return s[k](missing, \"*\");\n}\n",
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(!diagnostics.is_empty(), "{source}");
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| !diagnostic.message.starts_with("this compiler cannot lower")),
            "{source}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn calls_by_keys_of_many_names_lower_in_linear_time() {
    // A class of many methods called by a key of all their names, and many
    // such calls: one test a name, each name's groups looked up once.
    let lower = |methods: usize| {
        let mut source = String::from("class P {\n");
        for index in 0..methods {
            write!(
                source,
                "  m{index}(): number {{
    return {index};
  }}
"
            )
            .unwrap();
        }
        source.push_str("}\ntype K = ");
        let names: Vec<String> = (0..methods).map(|index| format!("\"m{index}\"")).collect();
        source.push_str(&names.join(" | "));
        source.push_str(";\nfunction f(o: P, k: K): number {\n  let n = 0;\n");
        for _ in 0..methods {
            source.push_str("  n += o[k]();\n");
        }
        source.push_str("  return n;\n}\n");
        let started = Instant::now();
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        (started.elapsed(), diagnostics)
    };
    let (small, diagnostics) = lower(20);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let (large, diagnostics) = lower(80);
    // (A chain past the tree's height is refused at its limit, not lowered
    // past it.)
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| !diagnostic.message.contains("internal compiler failure")),
        "{diagnostics:#?}"
    );
    // Sixteen times the work of the small one (four times the names, four
    // times the calls), with slack for the machine.
    assert!(
        large < small.saturating_mul(64) + Duration::from_secs(2),
        "{small:?} {large:?}"
    );
}
