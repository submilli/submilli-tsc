//! Optional chains, through the API (INT-062, D-403): a `?.` that tests a
//! value TypeScript types as maybe nullish is the value held in a
//! temporary (`#chain_n`), a `Ternary` on whether it is `undefined` (or
//! `null`), `undefined` there (`true` for a `delete`) and the rest of the
//! chain on the held value viewed as present otherwise; a `?.` of a value
//! never nullish is the plain access. The parity crate runs such programs
//! through upstream's back end (`submilli-tsc-contract-parity/tests/
//! lowering/554_*.ts` to `564_*.ts`); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{BinOp, Diagnostic, ExprId, FileId, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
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

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn exprs(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| expr(typed_ast, ExprId(u32::try_from(index).unwrap())))
        .collect()
}

/// The names of the chains' held values the tree declares, in order.
fn held(typed_ast: &TypedAst) -> Vec<String> {
    (0..typed_ast.stmts_len())
        .filter_map(|index| {
            match &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
            {
                TypedStmtKind::Const { name, .. } if name.name.starts_with("#chain_") => {
                    Some(name.name.clone())
                }
                _ => None,
            }
        })
        .collect()
}

/// The `Ternary`s of `typed_ast`: test, `then`, `else`.
fn ternaries(typed_ast: &TypedAst) -> Vec<(ExprId, ExprId, ExprId)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|expression| match expression.kind {
            TypedExprKind::Ternary { cond, then_, else_ } => Some((cond, then_, else_)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_testing_question_dot_holds_its_value_and_tests_it() {
    let source =
        "function f(o: { p: number } | undefined): number | undefined {\n  return o?.p;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(held(&typed_ast), ["#chain_0"]);
    let [(cond, then_, else_)] = ternaries(&typed_ast)[..] else {
        panic!("one test");
    };
    // `#chain_0 === undefined`.
    let TypedExprKind::Binary {
        op: BinOp::Eq,
        lhs,
        rhs,
    } = &expr(&typed_ast, cond).kind
    else {
        panic!("{:?}", expr(&typed_ast, cond));
    };
    assert!(
        matches!(&expr(&typed_ast, *lhs).kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "#chain_0")
    );
    assert!(matches!(
        expr(&typed_ast, *rhs).kind,
        TypedExprKind::Undefined
    ));
    assert!(matches!(
        expr(&typed_ast, then_).kind,
        TypedExprKind::Undefined
    ));
    // The rest reads the held value viewed as present.
    let TypedExprKind::FieldAccess { receiver, name } = &expr(&typed_ast, else_).kind else {
        panic!("{:?}", expr(&typed_ast, else_));
    };
    assert_eq!(name.name, "p");
    assert_eq!(expr(&typed_ast, else_).ty, Type::Number);
    let view = expr(&typed_ast, *receiver);
    // (A narrowed read of the held value, D-405.)
    assert!(matches!(view.kind, TypedExprKind::Narrowed { .. }));
    assert!(matches!(view.ty, Type::Object { .. }));
    // No contract chain: its parts are the routes' (D-403).
    assert!(
        !exprs(&typed_ast)
            .iter()
            .any(|expression| matches!(expression.kind, TypedExprKind::OptionalChain { .. }))
    );
}

#[test]
fn a_value_that_may_be_null_and_undefined_is_tested_for_what_its_type_holds() {
    for (declared, tests) in [
        ("{ p: number } | null | undefined", "undefined null"),
        ("{ p: number } | null", "null"),
        // An alias of the union, which the declaration names.
        ("M", "undefined null"),
    ] {
        let source = format!(
            "type M = {{ p: number }} | null | undefined;\nfunction f(o: {declared}): number | undefined {{\n  return o?.p;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let [(cond, ..)] = ternaries(&typed_ast)[..] else {
            panic!("{source}: one test");
        };
        let compared = |id: ExprId| match &expr(&typed_ast, id).kind {
            TypedExprKind::Binary {
                op: BinOp::Eq, rhs, ..
            } => match expr(&typed_ast, *rhs).kind {
                TypedExprKind::Undefined => "undefined",
                TypedExprKind::Null => "null",
                _ => "other",
            },
            _ => "other",
        };
        let found = match &expr(&typed_ast, cond).kind {
            TypedExprKind::Binary {
                op: BinOp::Or,
                lhs,
                rhs,
            } => format!("{} {}", compared(*lhs), compared(*rhs)),
            _ => compared(cond).to_string(),
        };
        assert_eq!(found, tests, "{source}");
    }
}

#[test]
fn a_question_dot_of_a_value_never_nullish_is_the_plain_access() {
    for source in [
        "function f(s: string): number {\n  return s?.length;\n}\n",
        "function f(s: string): string {\n  return s?.trim();\n}\n",
        "function f(xs: number[]): number {\n  return xs?.[0];\n}\n",
        "function g(): number {\n  return 1;\n}\nfunction f(): number {\n  return g?.();\n}\n",
        "function f<T extends { p: number }>(x: T): number {\n  return x?.p;\n}\n",
    ] {
        let typed_ast = lowered(source);
        assert_eq!(held(&typed_ast), [] as [String; 0], "{source}");
        assert!(ternaries(&typed_ast).is_empty(), "{source}");
    }
}

#[test]
fn each_testing_question_dot_holds_the_value_the_chain_has_there() {
    // `a?.b?.c`: two held values, the second the first's held form; `a?.b.c`
    // and `a?.b!.c`: one, whose rest reads `b` and `c`.
    let types = "interface C {\n  c: number;\n}\ninterface B {\n  b?: C;\n  d: C;\n}\n";
    for (chain, holds) in [
        ("a?.b?.c", 2),
        ("a?.d.c", 1),
        ("a?.b!.c", 1),
        // (A `?.` after another whose value only the chain's `undefined`
        // makes nullish tests nothing: where the first found no value, the
        // rest never runs.)
        ("a?.d?.c", 1),
    ] {
        let source = format!(
            "{types}function f(a: B | undefined): number | undefined {{\n  return {chain};\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(held(&typed_ast).len(), holds, "{source}");
        assert_eq!(ternaries(&typed_ast).len(), holds, "{source}");
    }
    // The second held value is the first's held form: where the first finds
    // no value, the second finds `undefined`.
    let source = format!(
        "{types}function f(a: B | undefined): number | undefined {{\n  return a?.b?.c;\n}}\n"
    );
    let typed_ast = lowered(&source);
    let values: Vec<&TypedExprKind> = (0..typed_ast.stmts_len())
        .filter_map(|index| {
            match &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
            {
                TypedStmtKind::Const { name, value, .. } if name.name.starts_with("#chain_") => {
                    Some(&expr(&typed_ast, *value).kind)
                }
                _ => None,
            }
        })
        .collect();
    assert!(matches!(values[0], TypedExprKind::LocalRef { .. }));
    assert!(matches!(values[1], TypedExprKind::Sequence { .. }));
}

#[test]
fn the_value_before_a_question_dot_is_evaluated_once() {
    let source = "function g(): { p: number } | undefined {\n  return { p: 1 };\n}\nfunction f(): number | undefined {\n  return g()?.p;\n}\n";
    let typed_ast = lowered(source);
    let calls = exprs(&typed_ast)
        .into_iter()
        .filter(|expression| matches!(expression.kind, TypedExprKind::Call { .. }))
        .count();
    assert_eq!(calls, 1);
}

#[test]
fn a_chain_steps_read_is_of_its_own_type() {
    // The step at the chain's end is no narrowing of the chain's
    // `undefined` (`getOptionalType`): a field read at its type, an
    // optional field's with its `undefined`, and an element's at the
    // chain's type, which admits a missing one (row `missing-value`).
    for (declared, read, ty) in [
        ("{ p: number }", "o?.p", Type::Number),
        (
            "{ q?: string }",
            "o?.q",
            Type::union(vec![Type::String, Type::Undefined]),
        ),
        (
            "Record<string, number>",
            "o?.[\"k\"]",
            Type::union(vec![Type::Number, Type::Undefined]),
        ),
    ] {
        let source =
            format!("function f(o: {declared} | undefined): unknown {{\n  return {read};\n}}\n");
        let typed_ast = lowered(&source);
        assert!(
            !exprs(&typed_ast)
                .iter()
                .any(|expression| matches!(&expression.kind, TypedExprKind::Narrowed { source, .. }
                    if !matches!(&expr(&typed_ast, *source).kind, TypedExprKind::LocalRef { ident, .. } if ident.name.starts_with("#chain_")))),
            "{source}"
        );
        let [(_, _, else_)] = ternaries(&typed_ast)[..] else {
            panic!("{source}: one test");
        };
        assert_eq!(expr(&typed_ast, else_).ty, ty, "{source}");
    }
}

#[test]
fn a_value_only_ever_nullish_is_the_value_and_then_undefined() {
    // TypeScript narrows `none` to `undefined`: the rest of the chain, at
    // `never`, never runs.
    let source = "function f(): number | undefined {\n  let none: number[] | undefined = undefined;\n  return none?.[0];\n}\n";
    let typed_ast = lowered(source);
    assert!(ternaries(&typed_ast).is_empty());
    assert!(exprs(&typed_ast).iter().any(|expression| matches!(
        &expression.kind,
        TypedExprKind::EffectThen { result, .. }
            if matches!(expr(&typed_ast, *result).kind, TypedExprKind::Undefined)
    )));
}

#[test]
fn an_optional_call_of_a_value_calls_the_held_function() {
    let source = "function f(g: ((n: number) => number) | undefined): number | undefined {\n  return g?.(1);\n}\n";
    let typed_ast = lowered(source);
    let [(_, _, else_)] = ternaries(&typed_ast)[..] else {
        panic!("one test");
    };
    let TypedExprKind::CallClosure { callee, .. } = &expr(&typed_ast, else_).kind else {
        panic!("{:?}", expr(&typed_ast, else_));
    };
    assert!(matches!(
        expr(&typed_ast, *callee).kind,
        TypedExprKind::Narrowed { .. }
    ));
}

#[test]
fn a_member_the_value_decides_is_decided_inside_the_chain() {
    // INT-030's dispatch, on the held value viewed as present.
    let source = "function f(x: string | string[] | undefined): number | undefined {\n  return x?.length;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(held(&typed_ast), ["#chain_0"]);
    let dispatched = (0..typed_ast.stmts_len()).any(|index| {
        matches!(
            &typed_ast.try_stmt(StmtId(u32::try_from(index).unwrap())).unwrap().kind,
            TypedStmtKind::Const { name, value, .. }
                if name.name.starts_with("#member_")
                    && matches!(expr(&typed_ast, *value).kind, TypedExprKind::Narrowed { .. })
        )
    });
    assert!(dispatched);
}

#[test]
fn chains_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // INT-026: the checker's diagnostics alone, a chain's error covering
    // what it holds, and a construct the lowering does not take under an
    // erroneous chain reported beside them.
    let source = "interface O {\n  p?: number;\n  m(n: number): number;\n  xs?: number[];\n}\nfunction h2(n: number): number {\n  return n;\n}\nfunction f(o: O | undefined, k: string): number {\n  const a = o?.q;\n  const b = o?.m(nope);\n  const c = missing?.p;\n  const d: string = o?.p;\n  const e = o?.xs?.[k];\n  const g = (o?.p ?? 1) + nope2;\n  const h = h2(o?.m(1)!.toFixed(), nope3);\n  return 0;\n}\n";
    let found = located(source);
    let ours: Vec<&(String, String)> = found
        .iter()
        .filter(|(_, message)| message.starts_with("this compiler cannot lower"))
        .collect();
    assert_eq!(ours, [] as [&(String, String); 0], "{found:#?}");
    assert_eq!(found.len(), 8, "{found:#?}");
    let source = "interface O {\n  m(n: number): number;\n}\nfunction f(o: O | undefined): number {\n  return h(o?.m(({ get v() { return 1; } }).v), nope);\n}\nfunction h(n: number | undefined): number {\n  return 0;\n}\n";
    let found = located(source);
    assert!(
        found.contains(&(
            "get v() { return 1; }".to_string(),
            not_lowered("a `GetAccessor`")
        )),
        "{found:#?}"
    );
    // An error in a step that reads the held value (an argument the call
    // rejects), with a step after it: the chain is covered.
    for read in [
        "o?.m(\"s\").toFixed()",
        "o?.f(\"s\").toFixed()",
        "h?.(\"s\").toFixed()",
    ] {
        let source = format!(
            "function f(o: {{ m(n: number): number; f: (n: number) => number }} | undefined, h: ((n: number) => number) | undefined): string | undefined {{\n  return {read};\n}}\n"
        );
        let found = located(&source);
        assert!(
            found
                .iter()
                .all(|(_, message)| !message.starts_with("this compiler cannot lower")),
            "{found:#?}"
        );
        assert_eq!(found.len(), 1, "{found:#?}");
    }
    let source = "function f(o: { m(n: number): { q?: number } } | undefined): boolean {\n  return delete o?.m(\"s\").q;\n}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler cannot lower")),
        "{found:#?}"
    );
    // A `delete` in a chain under an erroneous call.
    let source = "function g(b: boolean, n: number): number {\n  return 0;\n}\nfunction f(o: { p?: number } | undefined): number {\n  return g(delete o?.p, nope);\n}\n";
    let found = located(source);
    assert_eq!(
        found,
        [("nope".to_string(), "Cannot find name 'nope'.".to_string())]
    );
}

#[test]
fn a_long_chain_is_walked_once_and_meets_the_typed_height() {
    // A chain of 4,000 links (the binder's bound is about 4,090) past the
    // typed tree's height: the lowering's limit, soon; and one of 500
    // testing `?.`s, each a held form two levels high, within it.
    let types = "interface Deep {\n  d: Deep;\n  e?: Deep;\n  v: number;\n}\n";
    let started = std::time::Instant::now();
    let source = format!(
        "{types}function f(a: Deep | undefined): number | undefined {{\n  return a?{}.v;\n}}\n",
        ".d".repeat(4000)
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        diagnostics.iter().any(|diagnostic| diagnostic
            .message
            .contains("exceeds the compiler limit of 1024 levels")),
        "{:?}",
        diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()
    );
    let source = format!(
        "{types}function f(a: Deep | undefined): number | undefined {{\n  return a{}?.v;\n}}\n",
        "?.e".repeat(500)
    );
    let typed_ast = lowered(&source);
    assert_eq!(held(&typed_ast).len(), 501);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn a_value_nullish_by_void_or_a_type_parameter_is_tested() {
    // TypeScript's criterion: `getNonNullableType` changes the type (a
    // `void`, a type parameter of no bound), not `isNullableType`.
    for (source, tests) in [
        (
            "function f(o: { p: number } | void): number | undefined {\n  return o?.p;\n}\n",
            1,
        ),
        (
            "function f<T>(x: T): string | undefined {\n  return x?.toString();\n}\n",
            1,
        ),
        (
            "function f(g: (() => number) | void): number | undefined {\n  return g?.();\n}\n",
            1,
        ),
        // `T[K]`: tested by the checker's facts of it, as `T`'s value.
        (
            "function f<T, K extends keyof T>(o: T, k: K): string | undefined {\n  return o[k]?.toString();\n}\n",
            1,
        ),
    ] {
        let typed_ast = lowered(source);
        assert_eq!(held(&typed_ast).len(), tests, "{source}");
    }
    // A type parameter's value may be `undefined` or `null`: both tested.
    let typed_ast =
        lowered("function f<T>(x: T): string | undefined {\n  return x?.toString();\n}\n");
    // (`toString` of it is decided by the value inside: the chain's own
    // test is the `||` of the held value's two.)
    let tests_both = ternaries(&typed_ast).into_iter().any(|(cond, ..)| {
        let TypedExprKind::Binary {
            op: BinOp::Or,
            lhs,
            ..
        } = &expr(&typed_ast, cond).kind
        else {
            return false;
        };
        matches!(&expr(&typed_ast, *lhs).kind, TypedExprKind::Binary { lhs, .. }
            if matches!(&expr(&typed_ast, *lhs).kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "#chain_0"))
    });
    assert!(tests_both);
}

#[test]
fn a_chains_last_call_is_of_its_signatures_own_result() {
    // The signature of a call in a chain widens its result by the chain's
    // `undefined` (`getOptionalCallSignature`): the call itself is of the
    // method's result.
    let source = "function f(xs: number[] | undefined): boolean | undefined {\n  return xs?.includes(1);\n}\n";
    let typed_ast = lowered(source);
    let [(_, _, else_)] = ternaries(&typed_ast)[..] else {
        panic!("one test");
    };
    assert_eq!(expr(&typed_ast, else_).ty, Type::Boolean);
}

#[test]
fn a_write_to_an_optional_chain_is_the_pins_error_or_refused() {
    // TS2779 and TS2777, which JavaScript rejects early: under a directive
    // that hides them, refused (PRF-002).
    let types = "interface O {\n  p: number;\n  q: { r: number };\n}\n";
    for write in ["o?.p = 1", "o?.q.r = 1", "o?.p += 1", "o?.p++"] {
        let source = format!(
            "{types}function f(o: O | undefined): number {{\n  // @ts-ignore\n  {write};\n  return 0;\n}}\n"
        );
        let target = write.split([' ', '+']).next().unwrap();
        assert_eq!(
            located(&source),
            [(
                target.to_string(),
                not_lowered("a write to an optional chain")
            )],
            "{source}"
        );
        let source = format!(
            "{types}function f(o: O | undefined): number {{\n  {write};\n  return 0;\n}}\n"
        );
        let found = located(&source);
        assert!(
            found
                .iter()
                .all(|(_, message)| !message.starts_with("this compiler cannot lower")),
            "{found:#?}"
        );
        assert!(!found.is_empty(), "{source}");
    }
}
