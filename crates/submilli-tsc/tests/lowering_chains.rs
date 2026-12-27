//! Optional chains, through the API (INT-062, D-403): a `?.` that tests a
//! value TypeScript types as maybe nullish is the value held in a
//! temporary (`#chain_n`), a `Ternary` on whether it is `undefined` (or
//! `null`), `undefined` there (`true` for a `delete`) and the rest of the
//! chain on the held value viewed as present otherwise; a `?.` of a value
//! never nullish is the plain access. A `?.` of a variable that is a
//! constant reference, which the checker did not narrow there, tests the
//! variable and the rest reads it again (I-715, D-816), so the back end
//! names it in the errors of the rest. The parity crate runs such programs
//! through upstream's back end (`submilli-tsc-contract-parity/tests/
//! lowering/554_*.ts` to `564_*.ts`); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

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
    // (`v` is assigned after its declaration: no constant reference, so a
    // temporary holds its value.)
    let source = "function f(o: { p: number } | undefined): number | undefined {\n  let v = o;\n  v = o;\n  return v?.p;\n}\n";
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
    let TypedExprKind::FieldAccess { receiver, name, .. } = &expr(&typed_ast, else_).kind else {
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

/// The `?.` test and the rest's read of the variable `name` in the tree of
/// a chain that reads it again: whether the one `Ternary` tests
/// `name === undefined` and its `else` reads `name` narrowed (by a path of
/// the variable itself) as the receiver of its member.
fn reads_the_variable_again(typed_ast: &TypedAst, name: &str) -> bool {
    let [(cond, _, else_)] = ternaries(typed_ast)[..] else {
        return false;
    };
    let reads = |id: ExprId| match &expr(typed_ast, id).kind {
        TypedExprKind::LocalRef { ident, .. } => ident.name == name,
        TypedExprKind::GlobalRef { name: read, .. } => read.name == name,
        _ => false,
    };
    let tested = matches!(&expr(typed_ast, cond).kind,
        TypedExprKind::Binary { op: BinOp::Eq, lhs, .. } if reads(*lhs));
    let receiver = match &expr(typed_ast, else_).kind {
        TypedExprKind::FieldAccess { receiver, .. }
        | TypedExprKind::IndexAccess { receiver, .. }
        | TypedExprKind::InterfacePropertyAccess { receiver, .. } => Some(*receiver),
        _ => None,
    };
    let viewed = receiver.is_some_and(|receiver| {
        matches!(&expr(typed_ast, receiver).kind,
            TypedExprKind::Narrowed { source, path, .. }
                if reads(*source) && path.chain.is_empty() && path.root.render() == name)
    });
    tested && viewed
}

#[test]
fn a_question_dot_of_a_constant_reference_reads_the_variable_again() {
    // I-715, D-816: a `const`, a parameter or a `let` nothing assigns after
    // its declaration, a destructured `const`, a top-level `const` (in a
    // function and at the top level): no temporary; the test reads the
    // variable, and the rest reads it narrowed as the held value is.
    let types = "interface O {\n  p: number;\n}\n";
    for (declarations, read, name) in [
        ("", "o?.p", "o"),
        ("  const c: O | undefined = o;\n", "c?.p", "c"),
        ("  let l: O | undefined = o;\n", "l?.p", "l"),
        ("  const { d } = { d: o };\n", "d?.p", "d"),
    ] {
        let source = format!(
            "{types}function f(o: O | undefined): number | undefined {{\n{declarations}  return {read};\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(held(&typed_ast), [] as [String; 0], "{source}");
        assert!(reads_the_variable_again(&typed_ast, name), "{source}");
    }
    // (Of a value the checker does not narrow by the initializer.)
    let pick = "function pick(): O | undefined {\n  return { p: 1 };\n}\n";
    for source in [
        format!(
            "{types}{pick}const t: O | undefined = pick();\nfunction f(): number | undefined {{\n  return t?.p;\n}}\n"
        ),
        format!("{types}{pick}const t: O | undefined = pick();\nconst u = t?.p;\n"),
    ] {
        let typed_ast = lowered(&source);
        assert_eq!(held(&typed_ast), [] as [String; 0], "{source}");
        assert!(reads_the_variable_again(&typed_ast, "t"), "{source}");
    }
    // An element read, which the back end names by its receiver.
    let source =
        "function f(xs: number[] | undefined): number | undefined {\n  return xs?.[4];\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(held(&typed_ast), [] as [String; 0]);
    assert!(reads_the_variable_again(&typed_ast, "xs"));
}

#[test]
fn a_question_dot_of_a_variable_no_constant_reference_holds_its_value() {
    // A temporary holds what JavaScript reads once: a parameter or a `let`
    // assigned after its declaration (here or in a closure), a variable the
    // checker narrowed at the `?.`, a member, a call.
    let types = "interface O {\n  p: number;\n}\n";
    for (body, read) in [
        ("  o = o;\n", "o?.p"),
        (
            "  let l = o;\n  const set = () => {\n    l = undefined;\n  };\n  set();\n",
            "l?.p",
        ),
        (
            "  const n: O | string | undefined = o;\n  if (typeof n === \"string\") {\n    return 0;\n  }\n",
            "n?.p",
        ),
        ("  const h = { o };\n", "h.o?.p"),
        ("  const g = () => o;\n", "g()?.p"),
        // A closure that reads a `const` declared after it (no binding of
        // the tree yet where the closure is lowered, `closures`).
        (
            "  const g = () => later?.p;\n  const later: O | undefined = o;\n",
            "g()",
        ),
    ] {
        let source = format!(
            "{types}function f(o: O | undefined): number | undefined {{\n{body}  return {read};\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(!held(&typed_ast).is_empty(), "{source}");
    }
    // A guarded local's use (a `case` clause's `const` read by a function
    // the case block declares, which may run before it, `guarded`).
    let source = format!(
        "{types}function f(k: number, o: O | undefined): number | undefined {{\n  switch (k) {{\n    case 0:\n      const l: O | undefined = o;\n      function g(): number | undefined {{\n        return l?.p;\n      }}\n      return g();\n    default:\n      return 0;\n  }}\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert_eq!(held(&typed_ast).len(), 1, "{source}");
    // A `const` holding a read that may find no value (row `missing-value`,
    // INT-140), whose held form names the read where it finds none.
    let source = "function f(xs: number[], i: number): string {\n  const a = xs[i];\n  return a?.toFixed(1) ?? \"u\";\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(held(&typed_ast).len(), 1, "{source}");
}

#[test]
fn many_constant_references_tested_are_read_again_in_bounded_time() {
    // Each `?.` asks the checker whether its variable is a constant
    // reference (`isConstantReference`, whose assignment marks are made
    // once per function): 40 functions of 200 `const`s each and 40 of 200
    // parameters each, every variable tested and read again. (A function
    // of thousands is the pin's TS2563, too large for its flow analysis.)
    let types = "interface O {\n  p: number;\n}\n";
    let (functions, count) = (40, 200);
    let (mut consts, mut reads) = (String::new(), String::new());
    for i in 0..count {
        let _ = write!(
            consts,
            "  const c{i}: O | undefined = o;\n  s += c{i}?.p ?? 0;\n"
        );
        let _ = writeln!(reads, "  s += p{i}?.p ?? 0;");
    }
    let params: Vec<String> = (0..count).map(|i| format!("p{i}: O | undefined")).collect();
    let params = params.join(", ");
    let source: String = std::iter::once(types.to_string())
        .chain((0..functions).map(|n| {
            format!(
                "function f{n}(o: O | undefined): number {{\n  let s = 0;\n{consts}  return s;\n}}\nfunction g{n}({params}): number {{\n  let s = 0;\n{reads}  return s;\n}}\n"
            )
        }))
        .collect();
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    assert_eq!(held(&typed_ast), [] as [String; 0]);
    assert_eq!(ternaries(&typed_ast).len(), 2 * functions * count);
}

#[test]
fn a_narrowed_read_through_a_question_dot_of_a_variable_read_again_is_valid() {
    // A later `?.` of a chain whose first `?.` reads its variable again
    // holds that conditional; a narrowing of the whole chain (not of the
    // variable) gives a narrowed read whose path the validator follows
    // through the conditional's rest to the variable (I-715's review).
    let types = "interface I { s?: string }\ninterface O { inner?: I }\n";
    let bodies = [
        "function f(o: O | undefined): string {\n  delete o?.inner?.s;\n  return String(o?.inner?.s);\n}\n",
        "const xo: O | undefined = pick();\nfunction pick(): O | undefined { return undefined; }\nfunction f(): string {\n  delete xo?.inner?.s;\n  return String(xo?.inner?.s);\n}\n",
        "function f(o: O | undefined): string {\n  if (o?.inner?.s === undefined) return String(o?.inner?.s);\n  return \"s\";\n}\n",
        "function f(c: { a?: { flag?: boolean } } | undefined): string {\n  if (!c?.a?.flag) return String(c?.a?.flag);\n  return \"t\";\n}\n",
        "function f(c: { a?: { name?: string } } | undefined): string {\n  if (c?.a?.name === undefined) return c?.a?.name ?? \"anon\";\n  return \"n\";\n}\n",
        "function f(m: { xs?: number[] } | undefined): string {\n  if (m?.xs?.[0] === undefined) return String(m?.xs?.[0]);\n  return \"x\";\n}\n",
        "function f(o: { a?: { k?: number } } | undefined): string {\n  switch (o?.a?.k) {\n    case undefined:\n      return \"u\" + String(o?.a?.k);\n    default:\n      return \"d\";\n  }\n}\n",
        "function f(o: { a?: { b?: number } } | undefined): string {\n  if (o?.a!.b === undefined) return String(o?.a!.b);\n  return \"b\";\n}\n",
        "function f(o: { a?: { b?: number } } | undefined): string {\n  if ((o?.a)!.b === undefined) return String((o?.a)!.b);\n  return \"b\";\n}\n",
        "function f(o: { a?: { b?: { c?: number } } } | undefined): string {\n  if (o?.a!.b?.c === undefined) return String(o?.a!.b?.c);\n  return \"c\";\n}\n",
        "function f(xs: ({ p?: number } | undefined)[], i: number): string {\n  const x = xs[i];\n  if (x?.p === undefined) return String(x?.p);\n  return \"p\";\n}\n",
        "function f(o: { a?: { b?: number } } | undefined): boolean {\n  return delete o?.a?.b;\n}\n",
        // One `?.`: the narrowed read is the conditional itself.
        "function f(o: { p?: number } | undefined): string {\n  if (o?.p === undefined) return String(o?.p);\n  return \"p\";\n}\n",
    ];
    for body in bodies {
        let source = format!("{types}{body}");
        let typed_ast = lowered(&source);
        assert!(!ternaries(&typed_ast).is_empty(), "{source}");
    }
}

#[test]
fn a_constant_reference_only_ever_nullish_is_read_and_then_undefined() {
    // A variable read again whose type is only `null` (the declared type,
    // no narrowing): the chain is its read, then `undefined`; at the last
    // `?.`, or at the first of two (the head's).
    for body in ["return p?.[0];", "return p?.[0]?.[1];"] {
        let source = format!("function f(p: null): number | undefined {{\n  {body}\n}}\n");
        let typed_ast = lowered(&source);
        assert!(ternaries(&typed_ast).is_empty(), "{source}");
        assert!(held(&typed_ast).is_empty(), "{source}");
        assert!(
            exprs(&typed_ast).iter().any(|expression| matches!(
                &expression.kind,
                TypedExprKind::EffectThen { effect, result }
                    if matches!(&expr(&typed_ast, *effect).kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "p")
                        && matches!(expr(&typed_ast, *result).kind, TypedExprKind::Undefined)
            )),
            "{source}"
        );
    }
}

#[test]
fn a_value_that_may_be_null_and_undefined_is_tested_for_what_its_type_holds() {
    for (declared, tests) in [
        ("{ p: number } | null | undefined", "undefined null"),
        ("{ p: number } | null", "null"),
        // An alias of the union, which the declaration names.
        ("M", "undefined null"),
    ] {
        // Read again (`o` never assigned), and held (`o = o;`): the test
        // reads the variable, or the temporary.
        for (assigned, read) in [("", "o"), ("o = o;\n  ", "#chain_")] {
            let source = format!(
                "type M = {{ p: number }} | null | undefined;\nfunction f(o: {declared}): number | undefined {{\n  {assigned}return o?.p;\n}}\n"
            );
            let typed_ast = lowered(&source);
            let [(cond, ..)] = ternaries(&typed_ast)[..] else {
                panic!("{source}: one test");
            };
            let reads = |id: ExprId| match &expr(&typed_ast, id).kind {
                TypedExprKind::Binary {
                    op: BinOp::Eq, lhs, ..
                } => {
                    matches!(&expr(&typed_ast, *lhs).kind,
                    TypedExprKind::LocalRef { ident, .. } if ident.name.starts_with(read))
                }
                _ => false,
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
            let each_reads = match &expr(&typed_ast, cond).kind {
                TypedExprKind::Binary {
                    op: BinOp::Or,
                    lhs,
                    rhs,
                } => reads(*lhs) && reads(*rhs),
                _ => reads(cond),
            };
            assert!(each_reads, "{source}");
        }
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
    // (`a` is assigned after its declaration, so a temporary holds it.)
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
            "{types}function f(a: B | undefined): number | undefined {{\n  a = a;\n  return {chain};\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(held(&typed_ast).len(), holds, "{source}");
        assert_eq!(ternaries(&typed_ast).len(), holds, "{source}");
        // (A parameter nothing assigns is read again: one temporary less.)
        let source = format!(
            "{types}function f(a: B | undefined): number | undefined {{\n  return {chain};\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(held(&typed_ast).len(), holds - 1, "{source}");
        assert_eq!(ternaries(&typed_ast).len(), holds, "{source}");
    }
    // The second held value is the first's held form: where the first finds
    // no value, the second finds `undefined`.
    let source = format!(
        "{types}function f(a: B | undefined): number | undefined {{\n  a = a;\n  return a?.b?.c;\n}}\n"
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
    // So of a variable read again, whose form is its `Ternary`.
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
    assert!(matches!(values[..], [TypedExprKind::Ternary { .. }]));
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
                    if !matches!(&expr(&typed_ast, *source).kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "o"))),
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
    assert_eq!(held(&typed_ast), [] as [String; 0]);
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
    // (`a` is read again: one temporary per `?.` after it.)
    assert_eq!(held(&typed_ast).len(), 500);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn a_value_nullish_by_void_or_a_type_parameter_is_tested() {
    // TypeScript's criterion: `getNonNullableType` changes the type (a
    // `void`, a type parameter of no bound), not `isNullableType`. (A
    // union with `void` outside a return type is the profile's STC0064,
    // PRF-022, beside which the program lowers, INT-026.)
    let void_type = [(
        "void".to_string(),
        "A union with 'void' outside a return type is excluded from this language profile."
            .to_string(),
    )];
    for (source, errors, tests) in [
        // (Each parameter assigned, so that a temporary holds it.)
        (
            "function f(o: { p: number } | void): number | undefined {\n  o = o;\n  return o?.p;\n}\n",
            &void_type[..],
            1,
        ),
        (
            "function f<T>(x: T): string | undefined {\n  x = x;\n  return x?.toString();\n}\n",
            &[],
            1,
        ),
        (
            "function f(g: (() => number) | void): number | undefined {\n  g = g;\n  return g?.();\n}\n",
            &void_type[..],
            1,
        ),
        // `T[K]`: tested by the checker's facts of it, as `T`'s value.
        (
            "function f<T, K extends keyof T>(o: T, k: K): string | undefined {\n  return o[k]?.toString();\n}\n",
            &[],
            1,
        ),
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(at_texts(source, &diagnostics), errors, "{source}");
        assert_eq!(held(&typed_ast).len(), tests, "{source}");
    }
    // A type parameter's value may be `undefined` or `null`: both tested.
    let typed_ast = lowered(
        "function f<T>(x: T): string | undefined {\n  x = x;\n  return x?.toString();\n}\n",
    );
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
    // So of a variable read again: its test reads the variable, the `||`'s
    // second operand too.
    let typed_ast =
        lowered("function f<T>(x: T): string | undefined {\n  return x?.toString();\n}\n");
    assert_eq!(held(&typed_ast), [] as [String; 0]);
    let reads_x = |id: ExprId| {
        matches!(&expr(&typed_ast, id).kind, TypedExprKind::Binary { lhs, .. }
            if matches!(&expr(&typed_ast, *lhs).kind, TypedExprKind::LocalRef { ident, .. } if ident.name == "x"))
    };
    let tests_both = ternaries(&typed_ast).into_iter().any(|(cond, ..)| {
        matches!(&expr(&typed_ast, cond).kind,
            TypedExprKind::Binary { op: BinOp::Or, lhs, rhs } if reads_x(*lhs) && reads_x(*rhs))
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
fn a_write_to_an_optional_chain_is_the_pins_error() {
    // TS2779 and TS2777, which JavaScript rejects early, cover the write's
    // refusal; under a suppression directive, which hides nothing (row
    // `suppression-directives`, PRF-002), the same beside the directive's
    // warning.
    let types = "interface O {\n  p: number;\n  q: { r: number };\n}\n";
    let assignment =
        "The left-hand side of an assignment expression may not be an optional property access.";
    let update =
        "The operand of an increment or decrement operator may not be an optional property access.";
    let possibly = "'o.p' is possibly 'undefined'.";
    for (write, errors) in [
        ("o?.p = 1", vec![("o?.p", assignment)]),
        ("o?.q.r = 1", vec![("o?.q.r", assignment)]),
        ("o?.p += 1", vec![("o?.p", assignment), ("o?.p", possibly)]),
        ("o?.p++", vec![("o?.p", update), ("o?.p", possibly)]),
    ] {
        let mut expected: Vec<(String, String)> = errors
            .iter()
            .map(|(at, message)| ((*at).to_string(), (*message).to_string()))
            .collect();
        let source = format!(
            "{types}function f(o: O | undefined): number {{\n  {write};\n  return 0;\n}}\n"
        );
        assert_eq!(located(&source), expected, "{source}");
        let source = format!(
            "{types}function f(o: O | undefined): number {{\n  // @ts-ignore\n  {write};\n  return 0;\n}}\n"
        );
        expected.push((
            "// @ts-ignore".to_string(),
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                .to_string(),
        ));
        assert_eq!(located(&source), expected, "{source}");
    }
}

/// The names of the receivers the chains hold for their calls
/// (`#object_n`), in order.
fn held_receivers(typed_ast: &TypedAst) -> Vec<String> {
    (0..typed_ast.stmts_len())
        .filter_map(|index| {
            match &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
            {
                TypedStmtKind::Const { name, .. } if name.name.starts_with("#object_") => {
                    Some(name.name.clone())
                }
                _ => None,
            }
        })
        .collect()
}

/// The receivers the tree's `CallClosure`s pass, by the names they read
/// (`None` for a call that passes none).
fn passed_receivers(typed_ast: &TypedAst) -> Vec<Option<String>> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|expression| match &expression.kind {
            TypedExprKind::CallClosure { receiver, .. } => {
                Some(
                    receiver.map(|receiver| match &expr(typed_ast, receiver).kind {
                        TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
                        other => format!("{other:?}"),
                    }),
                )
            }
            _ => None,
        })
        .collect()
}

const HOLDER: &str =
    "type H = { at?: (i: number) => number | undefined; push(x: number): number };\n";

#[test]
fn a_call_question_dot_of_a_member_passes_the_held_receiver() {
    // `x.at?.(1)`: the receiver held first, then the member read off it and
    // tested, the call passing the receiver as `this` (CD-020 (b)).
    let source =
        format!("{HOLDER}function f(x: H): number | undefined {{\n  return x.at?.(1);\n}}\n");
    let typed_ast = lowered(&source);
    assert_eq!(held_receivers(&typed_ast), ["#object_0"]);
    assert_eq!(held(&typed_ast), ["#chain_1"]);
    assert_eq!(
        passed_receivers(&typed_ast),
        [Some("#object_0".to_string())]
    );
    // The held form: the receiver's declaration, then the member's.
    let form = exprs(&typed_ast)
        .into_iter()
        .find_map(|expression| match &expression.kind {
            TypedExprKind::Sequence { stmts, .. } if stmts.len() == 2 => Some(stmts.clone()),
            _ => None,
        });
    let Some(stmts) = form else {
        panic!("a held form of two declarations");
    };
    let names: Vec<String> = stmts
        .iter()
        .map(|id| match &typed_ast.try_stmt(*id).unwrap().kind {
            TypedStmtKind::Const { name, .. } => name.name.clone(),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(names, ["#object_0", "#chain_1"]);
    // By a literal key, of a call's receiver: the same.
    for body in ["x[\"at\"]?.(1)", "get(x).at?.(1)", "(x.at)?.(1)"] {
        let source = format!(
            "{HOLDER}function get(x: H): H {{\n  return x;\n}}\nfunction f(x: H): number | undefined {{\n  return {body};\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(held_receivers(&typed_ast).len(), 1, "{body}");
        assert_eq!(passed_receivers(&typed_ast).len(), 1, "{body}");
        assert!(passed_receivers(&typed_ast)[0].is_some(), "{body}");
    }
}

#[test]
fn a_call_question_dot_of_a_signatures_member_passes_the_receiver_through_its_view() {
    // A member of an interface with a call signature: the held value viewed
    // as the signature's function type, called with the receiver (its
    // `MethodCall` passes no `this`).
    let source = "interface AtFn {\n  (i: number): unknown;\n}\ntype HS = { at?: AtFn; push(x: number): number };\nfunction f(x: HS): unknown {\n  return x.at?.(1);\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        passed_receivers(&typed_ast),
        [Some("#object_0".to_string())]
    );
    let callee = exprs(&typed_ast)
        .into_iter()
        .find_map(|expression| match &expression.kind {
            TypedExprKind::CallClosure { callee, .. } => Some(*callee),
            _ => None,
        });
    assert!(matches!(
        &expr(&typed_ast, callee.unwrap()).kind,
        TypedExprKind::Cast {
            target_ty: submilli_front_end::Type::Function { .. },
            check: None,
            ..
        }
    ));
}

#[test]
fn a_call_question_dot_after_another_holds_the_rest_where_its_receiver_is() {
    // `x?.h.at?.(1)`: the receiver `x?.h` is read inside the first `?.`'s
    // rest, so the call's held form is that rest, nested in it. (`x` is
    // assigned, so that a temporary holds it too.)
    let source = format!(
        "{HOLDER}function f(x: {{ h: H }} | undefined): string | undefined {{\n  x = x;\n  return x?.h.at?.(1)?.toFixed(2);\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert_eq!(held_receivers(&typed_ast), ["#object_1"]);
    assert_eq!(held(&typed_ast).len(), 3);
    assert_eq!(
        passed_receivers(&typed_ast),
        [Some("#object_1".to_string())]
    );
    // The first held form's `else` holds the call's form.
    let tests = ternaries(&typed_ast);
    assert_eq!(tests.len(), 3);
}

#[test]
fn a_call_question_dot_of_a_member_ending_a_chain_in_parentheses_passes_its_receiver() {
    // `(x?.h.at)?.(1)` (I-346): JavaScript's parentheses keep the
    // reference, so the call passes `x.h` as `this`; the call's chain
    // continues the inner one, which holds the receiver before the member,
    // and where the inner chain finds no value the call's `?.` gives
    // `undefined`. So under a `satisfies` and a cast to its own type.
    for callee in [
        "(x?.h.at)",
        "((x?.h.at))",
        "(x?.h.at satisfies unknown)",
        "(x?.h.at as H[\"at\"])",
    ] {
        let source = format!(
            "{HOLDER}function f(x: {{ h: H }} | undefined): unknown {{\n  return {callee}?.(1);\n}}\n"
        );
        let typed_ast = lowered(&source);
        let held = held_receivers(&typed_ast);
        assert_eq!(held.len(), 1, "{source}");
        assert_eq!(
            passed_receivers(&typed_ast),
            [Some(held[0].clone())],
            "{source}"
        );
    }
    // A member in parentheses that ends no chain of its own: the receiver
    // held as for `x.at?.(1)`.
    let source = format!("{HOLDER}function f(x: H): unknown {{\n  return (x.at)?.(1);\n}}\n");
    let typed_ast = lowered(&source);
    let held = held_receivers(&typed_ast);
    assert_eq!(held.len(), 1, "{source}");
    assert_eq!(
        passed_receivers(&typed_ast),
        [Some(held[0].clone())],
        "{source}"
    );
    // (Review round 2.) A cast to another type is erased too: its member's
    // receiver is held and passed, in a chain of its own in parentheses or
    // of none (I-340).
    for (parameter, callee) in [
        (
            "x: { h: H } | undefined",
            "(x?.h.at as ((i: number) => unknown) | undefined)",
        ),
        ("x: H", "(x.at as ((i: number) => unknown) | undefined)"),
    ] {
        let source =
            format!("{HOLDER}function f({parameter}): unknown {{\n  return {callee}?.(1);\n}}\n");
        let typed_ast = lowered(&source);
        let held = held_receivers(&typed_ast);
        assert_eq!(held.len(), 1, "{source}");
        assert_eq!(
            passed_receivers(&typed_ast),
            [Some(held[0].clone())],
            "{source}"
        );
    }
    // A member that is not optional under a `satisfies`, a cast to its own
    // type or `<T>`: its own read holds no `undefined`, which TypeScript's
    // record of the wrapper does; the call continues the inner chain, its
    // `?.` testing the member's own read (I-396, INT-084).
    for callee in [
        "(x?.at satisfies unknown)",
        "(x?.at as F | undefined)",
        "(<F | undefined>x?.at)",
    ] {
        let source = format!(
            "type F = (i: number) => number;\nfunction f(x: {{ at: F }} | undefined): unknown {{\n  return {callee}?.(1);\n}}\n"
        );
        lowered(&source);
    }
    let source = "interface M {\n  m(): number;\n}\nfunction f(x: M | undefined): unknown {\n  return (x?.m satisfies unknown)?.();\n}\n";
    lowered(source);
}

#[test]
fn a_call_question_dot_of_no_member_or_a_named_one_holds_no_receiver() {
    // A value (no member), a class's optional method (its property read by
    // the call's dispatch, which holds the receiver itself, `own_calls`), a
    // class's static field (the class has no value): no chain's receiver
    // held. (A
    // namespace's member: `lowering_global_scope`'s
    // `a_callers_methods_are_called_under_optional_chains`.)
    for source in [
        "function f(g: ((n: number) => number) | undefined): number | undefined {\n  return g?.(1);\n}\n".to_string(),
        "class C {\n  m?(): number {\n    return 1;\n  }\n}\nfunction f(c: C): number | undefined {\n  return c.m?.();\n}\n".to_string(),
        "class C {\n  static sf: ((i: number) => number) | undefined = undefined;\n}\nfunction f(): number | undefined {\n  return C.sf?.(1);\n}\n".to_string(),
    ] {
        let typed_ast = lowered(&source);
        assert!(held_receivers(&typed_ast).is_empty(), "{source}");
    }
}

#[test]
fn a_held_receiver_of_a_program_with_errors_adds_no_error_of_the_lowerings() {
    // A receiver the checker typed through its error recovery: its error
    // covers the chain.
    let source = format!("{HOLDER}function f(): unknown {{\n  return missing().at?.(1);\n}}\n");
    let found = located(&source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler cannot lower")),
        "{found:?}"
    );
    assert!(!found.is_empty());
}

#[test]
fn many_calls_that_hold_their_receivers_nest_within_the_typed_height() {
    // Calls' `?.`s of members after a testing `?.`, each nesting the rest
    // two levels deeper: 508 lower, each holding its receiver, and 509 meet
    // the typed height, one error (the parity crate's `limits` row runs
    // the bound through the contract's own measure and the back end).
    let source = |calls: usize| {
        format!(
            "class R {{\n  v = 7;\n  d: R = this;\n  f?: () => R = () => this;\n}}\nfunction g(a: R | undefined): number | undefined {{\n  return a?{}.v;\n}}\n",
            ".d.f?.()".repeat(calls)
        )
    };
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source(508));
    assert_eq!(held_receivers(&typed_ast).len(), 508);
    let (_, diagnostics) = typecheck_to_typed_ast(&source(509), FILE);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].contains("exceeds the compiler limit of 1024 levels"),
        "{messages:?}"
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn a_call_question_dot_through_a_transparent_cast_or_of_a_static_this_holds_what_it_may() {
    // `(x.at satisfies …)?.(1)` and `(x.at as …)?.(1)`: the chain holds the
    // callee as written, and the member's receiver under it (I-309); a
    // class's `this` in its static member names the class, which holds
    // nothing (the behavior review, round 1).
    for body in [
        "(x.at satisfies H[\"at\"])?.(1)",
        "(x.at as H[\"at\"])?.(1)",
    ] {
        let source = format!("{HOLDER}function f(x: H): unknown {{\n  return {body};\n}}\n");
        let typed_ast = lowered(&source);
        assert_eq!(held_receivers(&typed_ast).len(), 1, "{body}");
        assert_eq!(
            passed_receivers(&typed_ast),
            [Some("#object_0".to_string())],
            "{body}"
        );
    }
    for member in [
        "static g(): number {\n    return this.f?.(1) ?? 0;\n  }",
        "static get h(): number {\n    return this.f?.(5) ?? 0;\n  }",
    ] {
        let source = format!(
            "class C {{\n  static f: ((i: number) => number) | undefined = (i: number) => i * 2;\n  {member}\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(held_receivers(&typed_ast).is_empty(), "{member}");
    }
}

#[test]
fn a_chain_that_tests_nothing_reads_a_step_by_key_at_its_own_type() {
    // I-320 (INT-025): `?.` of a value TypeScript types as never nullish
    // tests nothing, so no step is widened by the chain's `undefined`; the
    // method read by a literal key under `typeof` was a narrowed read of a
    // held value, an internal failure.
    for source in [
        "const c = { f: 1 };\nfunction main(): string {\n  return typeof c?.[\"toString\"];\n}\n",
        "const c = { f: 1 };\nfunction main(): string {\n  return typeof c?.[\"f\"];\n}\n",
        "interface I {\n  m(): number;\n}\nfunction f(i: I): string {\n  return typeof i?.[\"m\"];\n}\n",
    ] {
        let typed_ast = lowered(source);
        // No narrowed read: the read is the plain access.
        assert!(
            !exprs(&typed_ast)
                .iter()
                .any(|e| matches!(e.kind, TypedExprKind::Narrowed { .. })),
            "{source}"
        );
    }
    // A step the flow walk narrowed is still narrowed, by its own type.
    let source = "function f(o: { k?: number }): number {\n  if (o?.[\"k\"] !== undefined) {\n    return o?.[\"k\"] + 1;\n  }\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let narrowed: Vec<(String, String)> = exprs(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Narrowed { cast_info, .. } => {
                Some((cast_info.from_ty.to_string(), cast_info.to_ty.to_string()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        narrowed,
        [("number | undefined".to_string(), "number".to_string())]
    );
}
