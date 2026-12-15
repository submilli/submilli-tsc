//! `switch` (INT-055, D-359, D-367): the contract's `Switch` with its
//! typed case values, a clause that runs into the next by the dispatch of
//! its place, `break` and `continue` in a case, exhaustiveness
//! (`exhaustive_switches`, `unmatched`), what of a clause's names stays
//! refused, with its owner; `switch` in programs with errors; and its
//! bounds. The parity crate runs them through upstream's back end
//! (`tests/lowering/514_*.ts` to `519_*.ts`, the engine's rule in
//! `tests/front_end.rs`, the heights in `tests/limits.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{
    BindingKind, ExprId, FileId, Severity, StmtId, TypedAst, TypedSwitchValue,
};

const FILE: FileId = FileId(4);

/// TypeScript's error at a clause that runs into the next: submilli mode
/// sets `noFallthroughCasesInSwitch` (INT-008, row `no-fallthrough`).
const FALLTHROUGH: &str = "Fallthrough case in switch.";

/// The tree of `source`, whose only errors are [`FALLTHROUGH`]: a program
/// with errors keeps its whole tree (INT-026), the one the program runs
/// once the error is fixed (`a_clause_that_runs_on_is_typescripts_error_and_keeps_its_tree`).
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.message == FALLTHROUGH),
        "{source}\n{diagnostics:#?}"
    );
    typed_ast
}

/// The diagnostics of `source` but [`FALLTHROUGH`], each with the text it
/// is at.
fn located(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.message != FALLTHROUGH)
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

/// TypeScript's error at the statements after a `switch` whose clauses
/// all return: submilli mode sets `allowUnreachableCode: false` (TS7027,
/// INT-008).
const UNREACHABLE: &str = "Unreachable code detected.";

/// The warning at each `// @ts-ignore` (row `suppression-directives`).
const IGNORED: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// The body of the function `name`, rendered.
fn body_of(typed_ast: &TypedAst, name: &str) -> String {
    let function = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == name)
        .expect("the function");
    statement(typed_ast, function.body)
}

fn statement(typed_ast: &TypedAst, id: StmtId) -> String {
    let child = |id: StmtId| statement(typed_ast, id);
    let value = |id: ExprId| expression(typed_ast, id);
    match &typed_ast.try_stmt(id).unwrap().kind {
        TypedStmtKind::Block(statements) => format!(
            "{{ {} }}",
            statements
                .iter()
                .map(|id| child(*id))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        TypedStmtKind::Let {
            name, ty, value: v, ..
        } => format!("let {}: {ty} = {}", name.name, value(*v)),
        TypedStmtKind::Const {
            name, ty, value: v, ..
        } => format!("const {}: {ty} = {}", name.name, value(*v)),
        TypedStmtKind::Expr(v) => value(*v),
        TypedStmtKind::AssignLocal {
            ident, value: v, ..
        }
        | TypedStmtKind::AssignGlobal {
            ident, value: v, ..
        } => format!("{} = {}", ident.name, value(*v)),
        TypedStmtKind::Return(v) => match v {
            Some(v) => format!("return {}", value(*v)),
            None => "return".to_string(),
        },
        TypedStmtKind::Break => "break".to_string(),
        TypedStmtKind::Continue => "continue".to_string(),
        TypedStmtKind::If {
            condition,
            then_block,
            else_block,
        } => {
            let mut out = format!("if ({}) {}", value(*condition), child(*then_block));
            if let Some(otherwise) = else_block {
                let _ = write!(out, " else {}", child(*otherwise));
            }
            out
        }
        TypedStmtKind::While { condition, body } => {
            format!("while ({}) {}", value(*condition), child(*body))
        }
        TypedStmtKind::DoWhile { body, condition } => {
            format!("do {} while ({})", child(*body), value(*condition))
        }
        TypedStmtKind::For {
            init,
            condition,
            update,
            body,
        } => format!(
            "for ({}; {}; {}) {}",
            init.iter()
                .map(|id| child(*id))
                .collect::<Vec<_>>()
                .join(", "),
            condition.map(value).unwrap_or_default(),
            update.map(child).unwrap_or_default(),
            child(*body)
        ),
        TypedStmtKind::ForOf {
            binding_kind,
            name,
            element_ty,
            iter,
            body,
            kind,
        } => format!(
            "for ({} {}: {element_ty} of {}) [{kind:?}] {}",
            match binding_kind {
                BindingKind::Let => "let",
                BindingKind::Const => "const",
            },
            name.name,
            value(*iter),
            child(*body)
        ),
        TypedStmtKind::Switch { .. } => switch(typed_ast, id),
        TypedStmtKind::Throw { value: v } => format!("throw {}", value(*v)),
        other => format!("<{other:?}>"),
    }
}

/// The `Switch` `id`, rendered: its discriminant, its cases, its `default`
/// and what it leaves unmatched.
fn switch(typed_ast: &TypedAst, id: StmtId) -> String {
    let TypedStmtKind::Switch {
        discriminant,
        discriminant_ty,
        cases,
        default,
        unmatched,
    } = &typed_ast.try_stmt(id).unwrap().kind
    else {
        unreachable!("a switch");
    };
    let mut out = format!(
        "switch ({}: {discriminant_ty}) {{",
        expression(typed_ast, *discriminant)
    );
    for case in cases {
        let labels: Vec<String> = case
            .values
            .iter()
            .map(|label| case_value(typed_ast, label))
            .collect();
        let _ = write!(
            out,
            " case {}: {}",
            labels.join(", "),
            statement(typed_ast, case.body)
        );
    }
    if let Some(default) = default {
        let _ = write!(out, " default: {}", statement(typed_ast, *default));
    }
    out.push_str(" }");
    if let Some(unmatched) = unmatched {
        let _ = write!(
            out,
            " unmatched {} key {:?} of {}{}",
            unmatched.values,
            unmatched.discriminant_key,
            unmatched.discriminant_ty,
            if unmatched.reads_typeof {
                " typeof"
            } else {
                ""
            }
        );
    }
    out
}

fn case_value(typed_ast: &TypedAst, value: &TypedSwitchValue) -> String {
    match value {
        TypedSwitchValue::Expr {
            comparison,
            literal,
            ..
        } => match literal {
            Some(literal) => format!("[{}] {literal:?}", expression(typed_ast, *comparison)),
            None => format!("[{}]", expression(typed_ast, *comparison)),
        },
        TypedSwitchValue::String { value, .. } => format!("{value:?}"),
        TypedSwitchValue::Number { value, .. } => value.to_string(),
        TypedSwitchValue::Boolean { value, .. } => value.to_string(),
        TypedSwitchValue::Null { .. } => "null".to_string(),
        TypedSwitchValue::Undefined { .. } => "undefined".to_string(),
        TypedSwitchValue::Enum { member, value, .. } => format!("{}={value:?}", member.name),
    }
}

fn expression(typed_ast: &TypedAst, id: ExprId) -> String {
    let typed = typed_ast.try_expr(id).unwrap();
    let child = |id: ExprId| expression(typed_ast, id);
    match &typed.kind {
        TypedExprKind::Number(n) => n.to_string(),
        TypedExprKind::String(s) => format!("{s:?}"),
        TypedExprKind::Boolean(b) => b.to_string(),
        TypedExprKind::Undefined => "undefined".to_string(),
        TypedExprKind::Null => "null".to_string(),
        TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
        TypedExprKind::GlobalRef { name, .. } => name.name.clone(),
        TypedExprKind::Binary { op, lhs, rhs } => {
            format!("({} {op:?} {})", child(*lhs), child(*rhs))
        }
        TypedExprKind::Narrowed { source, .. } => {
            format!("({} viewed {})", child(*source), typed.ty)
        }
        TypedExprKind::Cast {
            value, target_ty, ..
        } => format!("({} as {target_ty})", child(*value)),
        TypedExprKind::Ternary { cond, then_, else_ } => {
            format!("({} ? {} : {})", child(*cond), child(*then_), child(*else_))
        }
        TypedExprKind::ArrayLiteral { elements, .. } => format!(
            "[{}]: {}",
            elements
                .iter()
                .map(|element| child(element.expr_id()))
                .collect::<Vec<_>>()
                .join(", "),
            typed.ty
        ),
        TypedExprKind::GenericMethodCall {
            receiver,
            iface,
            member,
            args,
            ..
        } => format!(
            "{}.{}#{}({}): {}",
            child(*receiver),
            iface.as_str(),
            match member {
                submilli_front_end::Member::Named(name) => name.name.clone(),
                other => format!("{other:?}"),
            },
            args.iter()
                .map(|arg| child(arg.expr))
                .collect::<Vec<_>>()
                .join(", "),
            typed.ty
        ),
        TypedExprKind::PostfixUnary { op, .. } => format!("postfix {op:?}"),
        TypedExprKind::Unary { op, operand } => format!("{op:?} {}", child(*operand)),
        TypedExprKind::NullishCoalesce { lhs, rhs } => {
            format!("({} ?? {})", child(*lhs), child(*rhs))
        }
        TypedExprKind::Sequence { stmts, result } => format!(
            "seq({}; {})",
            stmts
                .iter()
                .map(|id| statement(typed_ast, *id))
                .collect::<Vec<_>>()
                .join("; "),
            child(*result)
        ),
        TypedExprKind::Closure { body, .. } => match body {
            submilli_front_end::typed_ast::ClosureBody::Block(block) => {
                format!("closure {}", statement(typed_ast, *block))
            }
            submilli_front_end::typed_ast::ClosureBody::Expr(value) => {
                format!("closure => {}", child(*value))
            }
        },
        TypedExprKind::CallClosure { callee, args, .. } => format!(
            "{}({})",
            child(*callee),
            args.iter()
                .map(|arg| child(*arg))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypedExprKind::NumberEnumMember { variant, .. }
        | TypedExprKind::StringEnumMember { variant, .. } => format!("E.{}", variant.name),
        TypedExprKind::Call { args, .. } => format!(
            "call({})",
            args.iter()
                .map(|arg| child(*arg))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

/// The `switch`es of the function `name`'s body, rendered, and the
/// exhaustive ones' count.
fn switches_of(source: &str, name: &str) -> (String, usize) {
    let typed_ast = lowered(source);
    (
        body_of(&typed_ast, name),
        typed_ast.exhaustive_switches.len(),
    )
}

#[test]
fn a_switch_is_its_discriminant_its_cases_and_its_default() {
    // Each kind of literal label, labels that share a body, a `default`
    // among the cases (taken where none matches, so after them). The
    // statements after an exhaustive `switch` are unreachable code
    // (TS7027, INT-008), the pin's error: they lower all the same.
    let source = "enum E { A, B = 5 }\nenum S { X = \"x\" }\nfunction f(k: number, b: boolean | null | undefined, e: E, s: S | string): number {\n  let t = 0;\n  switch (k) {\n    case 0: t = 1; break;\n    case -1:\n    case 2: { t = 2; break; }\n    default: t = 3; break;\n    case 1.5: return 9;\n  }\n  switch (b) { case true: return 1; case false: return 2; case null: return 3; case undefined: return 4; }\n  switch (e) { case E.A: return 5; case E.B: return 6; }\n  switch (s) { case S.X: return 7; case `t`: return 8; default: return 0; }\n}\nfunction main(): number { return f(1, true, E.A, \"t\"); }\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found, [UNREACHABLE]);
    let (body, exhaustive) = (
        body_of(&typed_ast, "f"),
        typed_ast.exhaustive_switches.len(),
    );
    assert_eq!(
        body,
        "{ let t: number = 0; \
         switch (k: number) { case 0: { t = 1; break } case -1, 2: { { t = 2; break } } case 1.5: { return 9 } default: { t = 3; break } }; \
         switch (b: boolean | null | undefined) { case true: { return 1 } case false: { return 2 } case null: { return 3 } case undefined: { return 4 } }; \
         switch (e: E) { case A=Number(0.0): { return 5 } case B=Number(5.0): { return 6 } }; \
         switch (s: string) { case X=String(\"x\"): { return 7 } case \"t\": { return 8 } default: { return 0 } } }"
    );
    // The `switch`es on `b` and on `e` cover every value.
    assert_eq!(exhaustive, 2);
}

#[test]
fn an_expression_label_is_compared_with_the_held_discriminant() {
    // The discriminant held once in `#switch_n`, each label that is no
    // literal compared with it, with its one value where it has one.
    let source = "const one = 1;\nlet some: number = 2;\nfunction key(): number { return 1; }\nfunction f(): number {\n  switch (key()) {\n    case one: return 1;\n    case some: return 2;\n    case 3: return 3;\n  }\n  return 0;\n}\nfunction main(): number { return f(); }\n";
    let (body, exhaustive) = switches_of(source, "f");
    assert_eq!(
        body,
        "{ { const #switch_0: number = call(); \
         switch (#switch_0: number) { case [(#switch_0 Eq one)] Number(LiteralF64(1.0)): { return 1 } case [(#switch_0 Eq some)]: { return 2 } case 3: { return 3 } } \
         unmatched number key None of number }; return 0 }"
    );
    assert_eq!(exhaustive, 0);
}

#[test]
fn a_clause_that_runs_into_the_next_is_dispatched_by_its_place() {
    // The place of the clause the `switch` starts at, then each clause in
    // the frame of `break` from it on; a `default` that shares its body
    // with a `case` sets its place from either.
    let source = "function f(s: string): number {\n  let t = 0;\n  switch (s) {\n    case \"a\": t++;\n    case \"b\": t += 2; break;\n    default:\n    case \"c\": t--;\n  }\n  return t;\n}\nfunction main(): number { return f(\"a\"); }\n";
    let (body, _) = switches_of(source, "f");
    assert_eq!(
        body,
        "{ let t: number = 0; \
         { let #case_0: number = 3; \
         switch (s: string) { case \"a\": { #case_0 = 0 } case \"b\": { #case_0 = 1 } case \"c\": { #case_0 = 2 } default: { #case_0 = 2 } }; \
         switch (0: number) { default: { if ((#case_0 Le 0)) { postfix Inc }; if ((#case_0 Le 1)) { t = (t Add 2); break }; if ((#case_0 Le 2)) { postfix Dec } } } }; \
         return t }"
    );
    // A clause whose statements end in no jump runs on, whatever ends it
    // before; one that ends in a block of a jump does not.
    let source = "function f(k: number, c: boolean): number {\n  switch (k) {\n    case 1: { return 1; }\n    case 2: if (c) { return 2; } else { return 3; }\n    case 3: return 4;\n  }\n  return 0;\n}\nfunction main(): number { return f(1, true); }\n";
    let (body, _) = switches_of(source, "f");
    assert!(body.contains("#case_0"), "{body}");
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1: { return 1; }\n    case 2: { { break; } }\n    case 3: return 4;\n  }\n  return 0;\n}\nfunction main(): number { return f(1); }\n";
    let (body, _) = switches_of(source, "f");
    assert!(!body.contains("#case"), "{body}");
}

#[test]
fn a_clause_that_runs_on_is_typescripts_error_and_keeps_its_tree() {
    // Row `no-fallthrough` (INT-008): submilli mode sets
    // `noFallthroughCasesInSwitch`, so a clause of statements that runs
    // into the next is the pin's TS7029, an error at its label; labels
    // that share a body, a clause that ends in a jump and the last clause
    // are not. The program keeps its whole tree (INT-026): the clause runs
    // into the next by the dispatch of its place, as the program runs
    // (parity `515_switch_fallthrough.ts`).
    let body = "  let t = 0;\n  switch (k) {\n    case 1: t++;\n    case 2:\n    case 3: t += 2; break;\n    case 4: return t;\n    default: t--;\n  }\n  return t;\n}\nfunction main(): number { return f(1); }\n";
    let source = format!("function f(k: number): number {{\n{body}");
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let found: Vec<(&str, &str, Severity)> = diagnostics
        .iter()
        .map(|diagnostic| {
            let span = usize::try_from(diagnostic.span.start).unwrap()
                ..usize::try_from(diagnostic.span.end).unwrap();
            (
                &source[span],
                diagnostic.message.as_str(),
                diagnostic.severity,
            )
        })
        .collect();
    assert_eq!(found, [("case 1:", FALLTHROUGH, Severity::Error)]);
    assert_eq!(
        body_of(&typed_ast, "f"),
        "{ let t: number = 0; { let #case_0: number = 4; \
         switch (k: number) { case 1: { #case_0 = 0 } case 2, 3: { #case_0 = 1 } case 4: { #case_0 = 2 } default: { #case_0 = 3 } }; \
         switch (0: number) { default: { if ((#case_0 Le 0)) { postfix Inc }; if ((#case_0 Le 1)) { t = (t Add 2); break }; if ((#case_0 Le 2)) { return t }; if ((#case_0 Le 3)) { postfix Dec } } } }; return t }"
    );
    // A `switch` of no clause that runs on is no error.
    lowered_cleanly(
        "function f(k: number): number {\n  switch (k) {\n    case 1:\n    case 2: return 1;\n    case 3: { break; }\n    default: k++;\n  }\n  return k;\n}\nfunction main(): number { return f(1); }\n",
    );
}

/// [`lowered`] of a program of no error at all.
fn lowered_cleanly(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

#[test]
fn break_ends_a_switch_and_continue_passes_it_to_its_loop() {
    let source = "function f(xs: number[]): number {\n  let t = 0;\n  for (const x of xs) {\n    switch (x) {\n      case 0: continue;\n      case 1: while (true) { break; } t++; break;\n    }\n    t += 10;\n  }\n  switch (t) { case 0: break; }\n  return t;\n}\nfunction main(): number { return f([0, 1]); }\n";
    let (body, _) = switches_of(source, "f");
    assert_eq!(
        body,
        "{ let t: number = 0; \
         for (const x: number of xs) [Array] { switch (x: number) { case 0: { continue } case 1: { while (true) { break }; postfix Inc; break } } \
         unmatched number key None of number; t = (t Add 10) }; \
         switch (t: number) { case 0: { break } } unmatched number key None of number; return t }"
    );
    // A `continue` in a `switch` of no loop is the pin's error, which no
    // suppression directive hides: it covers the statement.
    let jump = "Jump target cannot cross function boundary.";
    let source = "function main(): number {\n  switch (1) {\n    case 1:\n      // @ts-ignore\n      continue;\n  }\n  return 0;\n}\n";
    assert_eq!(
        located(source),
        [
            ("continue;".to_string(), jump.to_string()),
            ("// @ts-ignore".to_string(), IGNORED.to_string())
        ]
    );
    // A closure in a case is a frame of its own: a `break` there ends no
    // `switch` of the closure's (TS1107, under a directive too), and the
    // tree stays valid (round 2).
    let source = "function main(): number {\n  let t = 0;\n  switch (t) {\n    case 0:\n      const g = (): void => {\n        // @ts-ignore\n        break;\n      };\n      g();\n      t = 1;\n  }\n  return t;\n}\n";
    assert_eq!(
        located(source),
        [
            ("break;".to_string(), jump.to_string()),
            ("// @ts-ignore".to_string(), IGNORED.to_string())
        ]
    );
    let source = "function main(): number {\n  switch (1) {\n    case 1:\n      continue;\n  }\n  return 0;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(!found[0].1.starts_with("this compiler"), "{found:#?}");
}

/// The `unmatched` of the one `switch` of `f`, of the parameters
/// `parameters` and the statement `statement` (the `return` after it
/// unreachable code where the `switch`'s clauses all return, the pin's
/// [`UNREACHABLE`], INT-008, its one error then).
fn unmatched_of(parameters: &str, statement: &str) -> String {
    let source = format!(
        "type Shape = {{ kind: \"a\"; a: number }} | {{ kind: \"b\"; b: string }} | {{ kind: \"c\" }};\nfunction make(): Shape {{ return {{ kind: \"c\" }}; }}\nfunction f{parameters}: number {{\n  {statement}\n  return 0;\n}}\nfunction main(): number {{ return 0; }}\n"
    );
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert!(
        found.is_empty() || found == [UNREACHABLE],
        "{source}\n{found:#?}"
    );
    let body = body_of(&typed_ast, "f");
    let unmatched = body
        .split(" unmatched ")
        .nth(1)
        .map(|rest| rest.split("; return").next().unwrap().to_string())
        .unwrap_or_default();
    format!("{unmatched} | {}", typed_ast.exhaustive_switches.len())
}

#[test]
fn what_a_switch_leaves_unmatched_is_typescripts() {
    // TypeScript's implicit `default`: the values no case matches.
    assert_eq!(
        unmatched_of(
            "(k: \"x\" | \"y\" | \"z\")",
            "switch (k) { case \"x\": return 1; }"
        ),
        "\"y\" | \"z\" key None of \"x\" | \"y\" | \"z\" | 0"
    );
    // Every value matched, with no `default`: exhaustive.
    assert_eq!(
        unmatched_of(
            "(k: \"x\" | \"y\")",
            "switch (k) { case \"x\": return 1; case \"y\": return 2; }"
        ),
        " | 1"
    );
    // A `default` leaves nothing and is no exhaustive `switch`.
    assert_eq!(
        unmatched_of("(k: \"x\" | \"y\")", "switch (k) { default: return 1; }"),
        " | 0"
    );
    // A discriminant of a union read off a reference: its values left,
    // with its key; off no reference, the members left.
    assert_eq!(
        unmatched_of("(s: Shape)", "switch (s.kind) { case \"a\": return 1; }"),
        "\"b\" | \"c\" key Some(\"kind\") of \"a\" | \"b\" | \"c\" | 0"
    );
    assert_eq!(
        unmatched_of("()", "switch (make().kind) { case \"a\": return 1; }"),
        "{ b: string; kind: \"b\" } | { kind: \"c\" } key None of \"a\" | \"b\" | \"c\" | 0"
    );
    assert_eq!(
        unmatched_of(
            "(p: [0, string] | [1, number])",
            "switch (p[0]) { case 0: return 1; }"
        ),
        "1 key Some(\"[0]\") of 0 | 1 | 0"
    );
    // A `typeof` value, the expression or a name of its type.
    assert_eq!(
        unmatched_of(
            "(v: string | number)",
            "switch (typeof v) { case \"string\": return 1; }"
        ),
        "\"bigint\" | \"boolean\" | \"function\" | \"number\" | \"object\" | \"symbol\" | \"undefined\" key None of \"bigint\" | \"boolean\" | \"function\" | \"number\" | \"object\" | \"string\" | \"symbol\" | \"undefined\" typeof | 0"
    );
    assert!(
        unmatched_of(
            "(v: string | number)",
            "const tag = typeof v; switch (tag) { case \"string\": return 1; }"
        )
        .contains(" typeof |")
    );
    // A `typeof` switch whose cases cover the operand's tags is
    // TypeScript's exhaustive one.
    assert_eq!(
        unmatched_of(
            "(v: string | number)",
            "switch (typeof v) { case \"string\": return 1; case \"number\": return 2; }"
        ),
        " | 1"
    );
    // A `switch` of no clause.
    assert_eq!(
        unmatched_of("(k: 1 | 2)", "switch (k) {}"),
        "1 | 2 key None of 1 | 2 | 0"
    );
}

/// The test of the guarded name `name`'s flag `ready` (`guarded`).
fn guard(name: &str, ready: &str) -> String {
    format!(
        "if (Not {ready}) {{ throw call(\"Cannot access '{name}' before initialization\", undefined) }}"
    )
}

#[test]
fn a_use_of_a_clauses_name_outside_it_lowers_in_the_shared_form() {
    // (INT-072, D-453.) A `let` read in a later clause: the discriminant
    // held, the case block's names declared after it, each set where its
    // declaration runs, and the read tested first (JavaScript's
    // `ReferenceError` where the `switch` starts at that clause).
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let y: number | undefined = 2;\n      break;\n    case 2:\n      return y ?? 0;\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n";
    assert_eq!(
        body_of(&lowered(source), "f"),
        format!(
            "{{ {{ const #switch_0: number = k; let y: number | undefined = undefined; let #ready_1: boolean = false; switch (#switch_0: number) {{ case 1: {{ y = 2; #ready_1 = true; break }} case 2: {{ return (seq({}; y) ?? 0) }} }} unmatched number key None of number }}; return 0 }}",
            guard("y", "#ready_1")
        )
    );
    // A function of another clause, bound and created where the case
    // block starts: no test.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      function h(): number { return 5; }\n      return h();\n    case 2:\n      return h();\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n";
    assert_eq!(
        body_of(&lowered(source), "f"),
        "{ { const #switch_0: number = k; let h: () => number = closure {  }; h = closure { return 5 }; switch (#switch_0: number) { case 1: { return h() } case 2: { return h() } } unmatched number key None of number }; return 0 }"
    );
    // A closure of another clause that reads a clause's local.
    let source = "function f(k: number): () => number {\n  switch (k) {\n    case 1:\n      let n: number | undefined = 2;\n      break;\n    default:\n      return () => n ?? 1;\n  }\n  return () => 0;\n}\nfunction main(): number { return f(2)(); }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("let n: number | undefined = undefined; let #ready_1: boolean = false;"),
        "{body}"
    );
    assert!(body.contains("n = 2; #ready_1 = true"), "{body}");
    // A label, which runs before any clause's statements, is an `Expr`
    // label whose read is tested.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let m: number | undefined = 1;\n      return 1;\n    case m:\n      return 2;\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n";
    assert_eq!(
        body_of(&lowered(source), "f"),
        format!(
            "{{ {{ const #switch_0: number = k; let m: number | undefined = undefined; let #ready_1: boolean = false; switch (#switch_0: number) {{ case 1: {{ m = 1; #ready_1 = true; return 1 }} case [(#switch_0 Eq seq({}; m))]: {{ return 2 }} }} unmatched number key None of number }}; return 0 }}",
            guard("m", "#ready_1")
        )
    );
    // An enum of a clause read in another (I-127): its flag alone, its
    // member's value read after the test; a `const enum`'s members are
    // their values anywhere.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      enum E { A = 1 }\n      return E.A;\n    case 2:\n      return E.A;\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n";
    assert_eq!(
        body_of(&lowered(source), "f"),
        format!(
            "{{ {{ const #switch_0: number = k; let #ready_1: boolean = false; switch (#switch_0: number) {{ case 1: {{ #ready_1 = true; return E.A }} case 2: {{ return seq({}; E.A) }} }} unmatched number key None of number }}; return 0 }}",
            guard("E", "#ready_1")
        )
    );
    let typed_ast = lowered(
        "function f(k: number): number {\n  switch (k) {\n    case 1:\n      const enum C { A = 1 }\n      return C.A;\n    case 2:\n      return C.A;\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n",
    );
    assert!(!body_of(&typed_ast, "f").contains("#ready"));
    // A clause's own names, in it and in its closures, and a name of a
    // block of another clause, lower in the plain form.
    let typed_ast = lowered(
        "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let a = 1;\n      const g = (): number => a + h();\n      function h(): number { return a; }\n      return g();\n    case 2: {\n      const a = 2;\n      return a;\n    }\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n",
    );
    assert!(!body_of(&typed_ast, "f").contains("#ready"));
}

#[test]
fn switches_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // The checker's errors alone (INT-026): a read of another clause's
    // local TypeScript takes as unassigned (TS2454), an error in a
    // discriminant, in a label and in a body.
    let source = "function main(): number {\n  let t = 0;\n  switch (t) {\n    case 1:\n      let x = 1;\n      break;\n    case 2:\n      t = x;\n  }\n  switch (missing) { case 1: t = 1; }\n  switch (t) { case nope: t = 2; break; case 3: t += bad; }\n  return t;\n}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler")),
        "{found:#?}"
    );
    assert_eq!(found.len(), 4, "{found:#?}");
    // A `switch` an error covers whole is searched for what the walk
    // refuses for its syntax; the names its clauses declare are no new
    // errors.
    let source = "function main(): number {\n  let t = 0;\n  for (const z of 5) {\n    switch (t) {\n      case 1:\n        let j = 1;\n        t += j;\n        break;\n      default:\n        const o = { get v() { return 2; } };\n    }\n  }\n  return t;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(
        found[1],
        (
            "get v() { return 2; }".to_string(),
            not_lowered("a `GetAccessor`")
        )
    );
}

#[test]
fn many_switches_lower_in_linear_time() {
    use std::time::{Duration, Instant};
    let timed = |source: &str| {
        let started = Instant::now();
        lowered(source);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    };
    let mut source = String::new();
    for i in 0..3_000 {
        let _ = writeln!(
            source,
            "function f{i}(k: number, s: \"a\" | \"b\"): number {{ let t = 0; switch (k) {{ case 0: t = 1; break; case 1: case 2: t = 2; default: t++; }} switch (s) {{ case \"a\": return t; case \"b\": return k; }} }}"
        );
    }
    timed(&source);
    // One `switch` of many clauses, in each form: each clause's names
    // noted once, each label lowered once.
    let clauses = (0..20_000).fold(String::new(), |mut out, i| {
        let _ = write!(out, "case {i}: let v{i} = {i}; t += v{i}; break; ");
        out
    });
    timed(&format!(
        "function main(): number {{ let t = 0; switch (t) {{ {clauses} }} return t; }}"
    ));
    // (Of no read the flow walk narrows: the pin's flow analysis takes no
    // chain of many more clauses that run on, TS2563.)
    let clauses = (0..20_000).fold(String::new(), |mut out, i| {
        let _ = write!(out, "case {i}: g(); ");
        out
    });
    timed(&format!(
        "function g(): void {{}}\nfunction f(k: number): void {{ switch (k) {{ {clauses} }} }}\nfunction main(): number {{ return 0; }}"
    ));
    let labels = (0..20_000).fold(String::new(), |mut out, i| {
        let _ = write!(out, "case t + {i}: ");
        out
    });
    timed(&format!(
        "function main(): number {{ let t = 0; switch (t) {{ {labels} t++; }} return t; }}"
    ));
    // `switch`es nested as deep as a function's blocks may be.
    let depth = 120;
    timed(&format!(
        "function main(): number {{\n  let t = 0;\n  {}t++;{}\n  return t;\n}}\n",
        "switch (t) { case 0: ".repeat(depth),
        " }".repeat(depth)
    ));
}

#[test]
fn the_tables_are_the_same_in_any_order_of_switches() {
    // The exhaustive discriminants, the runtime tests and shapes of the
    // `switch`es' types come from the set of the script's: the order of
    // the functions decides none.
    let statements = [
        "function a(s: { kind: \"p\"; p: number[] } | { kind: \"q\"; q: string }): number {\n  switch (s.kind) { case \"p\": return s.p.length; case \"q\": return s.q.length; }\n}\n",
        "function b(o: { r: bigint } | null): number {\n  switch (o) { case null: return 0; default: return 1; }\n}\n",
        "function c(k: 1 | 2 | 3): number {\n  switch (k) { case 1: return 1; }\n  return 0;\n}\n",
        "function d(k: number): number {\n  let t = 0;\n  switch (k) { case 1: t++; case 2: t++; }\n  return t;\n}\n",
    ];
    let tables = |order: &[usize]| {
        let body: String = order.iter().map(|index| statements[*index]).collect();
        let typed_ast = lowered(&body);
        (
            typed_ast.runtime_type_tests,
            typed_ast.shapes.len(),
            typed_ast.exhaustive_switches.len(),
        )
    };
    let first = tables(&[0, 1, 2, 3]);
    for order in [[3, 2, 1, 0], [1, 0, 3, 2], [2, 3, 0, 1]] {
        assert_eq!(tables(&order), first, "{order:?}");
    }
}

/// The fewest blocks around the statement `statement` of a function of the
/// parameters `parameters` at which the lowering reports the tree's height
/// limit (the scan of `lowering_loops.rs`).
fn height_threshold(parameters: &str, statement: &str) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 1_000..1_024 {
        let source = format!(
            "function main{parameters}: number {{{}{statement}{} return 1; }}",
            "{".repeat(count),
            "}".repeat(count)
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let messages: Vec<&str> = diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .filter(|message| *message != FALLTHROUGH)
            .collect();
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
fn each_switch_is_as_deep_as_its_tree() {
    // A `const`'s value is a level below its statement. A case's body is a
    // block a level below the `switch`; held, the `switch` is a level below
    // the block of its hold; run on, a clause's statement is five levels
    // below the block (the frame, its `default`'s block, the `if`, its
    // block), and an expression label two below its `switch`.
    let plain = height_threshold("(k: number)", " const v = 1; ");
    assert_eq!(
        height_threshold("(k: number)", " switch (k) { case 1: const v = 1; } "),
        plain - 2
    );
    assert_eq!(
        height_threshold("(k: number)", " switch (k) { default: const v = 1; } "),
        plain - 2
    );
    assert_eq!(
        height_threshold("(k: number)", " switch (k) { case k: const v = 1; } "),
        plain - 3
    );
    assert_eq!(
        height_threshold(
            "(k: number)",
            " switch (k) { case 1: const v = 1; case 2: k++; } "
        ),
        plain - 5
    );
    // (The label's operand is a level below it, its comparison's.)
    assert_eq!(
        height_threshold("(k: number)", " switch (k) { case -k: break; } "),
        plain - 3
    );
    // A literal label is no node of the tree: the case's `break` is two
    // levels below the `switch`, its discriminant one.
    assert_eq!(
        height_threshold("(k: number)", " switch (k) { case 1: break; } "),
        plain - 1
    );
    assert_eq!(height_threshold("(k: number)", " switch (k) {} "), plain);
}

#[test]
fn each_refused_part_of_a_switch_is_its_own_error() {
    // A construct the lowering refuses in the discriminant, in a label and
    // in a body: each its own error, the others' parts still lowered (the
    // `switch` a placeholder), in each form.
    for statement in [
        "switch (({ get v() { return \"a\"; } }).v) { case \"a\": break; }",
        "switch (k) { case (({ get v() { return \"a\"; } }).v).length: break; case 2: class L2 {} }",
        "switch (k) { case 1: class L3 {} case 2: class L4 {} break; default: }",
        "switch (k) { case k: class L5 {} }",
        // (A refused discriminant is the one root of its expression
        // labels', which compare with it.)
        "switch (k as number | symbol) { case k: return 1; default: return 2; }",
    ] {
        let source = format!(
            "function f(k: number): number {{\n  {statement}\n  return 0;\n}}\nfunction main(): number {{ return f(1); }}\n"
        );
        // (The `return` after a `switch` whose clauses all return is
        // TypeScript's unreachable code, TS7027, INT-008: not counted.)
        let mut found = located(&source);
        found.retain(|(_, message)| message != "Unreachable code detected.");
        assert!(!found.is_empty(), "{statement}");
        assert!(
            found
                .iter()
                .all(|(_, message)| message.starts_with("this compiler")
                    && !message.contains("internal")),
            "{statement}\n{found:#?}"
        );
    }
    let source = "function f(k: number): number {\n  switch (k) { case (({ get v() { return \"a\"; } }).v).length: break; case 2: class L2 {} }\n  return 0;\n}\nfunction main(): number { return f(1); }\n";
    assert_eq!(
        located(source),
        [
            (
                "get v() { return \"a\"; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "class L2 {}".to_string(),
                not_lowered("the class `L2` declared below the top level")
            ),
        ]
    );
    let source = "function f(n: number, k: number): number {\n  switch (n as number | symbol) { case k: return 1; default: return 2; }\n}\nfunction main(): number { return f(1, 1); }\n";
    assert_eq!(
        located(source),
        [(
            "n as number | symbol".to_string(),
            not_lowered("the type `number | symbol`")
        )]
    );
    // A discriminant of a written `any`: row `any-ban`'s error at the
    // keyword (STC0065, PRF-015) is the root, of the labels too.
    let source = source.replace("n as number | symbol", "n as any");
    assert_eq!(
        located(&source),
        [(
            "any".to_string(),
            "The type 'any' is excluded from this language profile.".to_string()
        )]
    );
}

#[test]
fn a_nullish_label_of_a_value_of_no_nullish_type_lowers() {
    // TypeScript compares any value with `null` and `undefined`: the
    // labels are the contract's, which match nothing here. (The pinned
    // back end's codegen compares them as references with a number's or a
    // boolean's unboxed value, which fails its module's load: I-285, row
    // `switch-nullish-case-unboxed`, D-190.)
    let source = "function f(x: number, b: boolean): number {\n  switch (x) { case null: return 1; case undefined: return 2; default: break; }\n  switch (b) { case null: return 3; default: return 4; }\n}\nfunction main(): number { return f(1, true); }\n";
    let (body, _) = switches_of(source, "f");
    assert_eq!(
        body,
        "{ switch (x: number) { case null: { return 1 } case undefined: { return 2 } default: { break } }; \
         switch (b: boolean) { case null: { return 3 } default: { return 4 } } }"
    );
}

#[test]
fn a_switch_a_placeholder_replaces_leaves_nothing_in_the_side_tables() {
    // An exhaustive `switch` lowered inside a statement that is then
    // refused or covered (round 1): its discriminant is no exhaustive one
    // of the tree, so the tree stays whole and valid, with each error
    // reported once.
    for statement in [
        "if ((k as K | symbol) === \"a\") { switch (k) { case \"a\": return 1; case \"b\": return 2; } }",
        "switch (n as number | symbol) { case 1: switch (k) { case \"a\": return 1; case \"b\": return 2; } }",
        "switch (n) { case 1: switch (k) { case \"a\": return 1; case \"b\": return 2; } case (n as number | symbol): break; }",
    ] {
        let source = format!(
            "type K = \"a\" | \"b\";\nfunction f(n: number, k: K): number {{\n  {statement}\n  return 0;\n}}\nfunction main(): number {{ return f(1, \"a\"); }}\n"
        );
        let found = located(&source);
        assert_eq!(found.len(), 1, "{statement}\n{found:#?}");
        assert!(
            found[0].1.starts_with("this compiler"),
            "{statement}\n{found:#?}"
        );
    }
}

#[test]
fn a_second_default_is_the_pins_error_and_every_body_stays() {
    // TS1113, a grammar error of the checker's: the program is lowered
    // (INT-026), its `switch` in the form that runs on, so that no body is
    // dropped (round 1).
    let source = "type K = \"a\" | \"b\";\nfunction f(n: number, k: K): number {\n  switch (n) {\n    default: { const g = (x: K): number => { switch (x) { case \"a\": return 1; case \"b\": return 2; } }; return g(k); }\n    case 1: return 3;\n    default: return 2;\n  }\n}\nfunction main(): number { return f(1, \"a\"); }\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["A 'default' clause cannot appear more than once in a 'switch' statement."]
    );
    let body = body_of(&typed_ast, "f");
    assert!(body.contains("#case_"), "{body}");
    assert!(
        body.contains("return 3") && body.contains("return 2"),
        "{body}"
    );
}

#[test]
fn a_call_of_a_function_another_clause_declares_lowers() {
    // Before the clause that declares it (`lower_named_call`) and after
    // it: the function is bound where the case block starts (INT-072,
    // D-453).
    for source in [
        "function f(k: number): number {\n  switch (k) {\n    case 1: return g();\n    case 2:\n      function g(): number { return 5; }\n      return g();\n  }\n  return 0;\n}\nfunction main(): number { return f(1); }\n",
        "function f(k: number): number {\n  switch (k) {\n    case 2:\n      function g(): number { return 5; }\n      return g();\n    case 1: return g();\n  }\n  return 0;\n}\nfunction main(): number { return f(1); }\n",
    ] {
        let body = body_of(&lowered(source), "f");
        assert!(
            body.contains("let g: () => number = closure {  }; g = closure { return 5 }; switch"),
            "{body}"
        );
    }
}

#[test]
fn a_use_of_a_later_clauses_name_lowers() {
    // Before the clause that declares it is lowered: a closure's read of a
    // `let`, a function read as a value, a pattern's names (INT-057), each
    // of the shared form (INT-072, D-453).
    let source = "function f(n: number, o: { a: number }): number {\n  switch (n) {\n    case 1: { const g = (): number => a; return g(); }\n    case 2: let a = o.a; return a;\n  }\n  return -1;\n}\nfunction main(): number { return f(2, { a: 3 }); }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("let a: number | undefined = undefined"),
        "{body}"
    );
    assert!(body.contains(&guard("a", "#ready_1")), "{body}");
    let source = "function apply(g: () => number): number { return g(); }\nfunction f(n: number): number {\n  switch (n) {\n    case 1: return apply(h);\n    case 2: function h(): number { return 2; } return 0;\n  }\n  return -1;\n}\nfunction main(): number { return f(1); }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("let h: () => number = closure {  }; h = closure { return 2 };"),
        "{body}"
    );
    let source = "function f(n: number, o: { a: number }): number {\n  switch (n) {\n    case 1: const g = (): number => a; return g();\n    case 2: const { a } = o; return a;\n  }\n  return -1;\n}\nfunction main(): number { return f(2, { a: 3 }); }\n";
    // (`g`, a name of the case block too, is guarded beside it; its call
    // after its declaration in its own clause is not tested.)
    assert_eq!(
        body_of(&lowered(source), "f"),
        format!(
            "{{ {{ const #switch_0: number = n; let g: (() => number) | undefined = undefined; let #ready_1: boolean = false; let a: number | undefined = undefined; let #ready_2: boolean = false; switch (#switch_0: number) {{ case 1: {{ g = closure => seq({}; (a viewed number)); #ready_1 = true; return (g viewed () => number)() }} case 2: {{ const #pattern_3: {{ a: number }} = o; a = <FieldAccess>; #ready_2 = true; return (a viewed number) }} }} unmatched number key None of number }}; return Neg 1 }}",
            guard("a", "#ready_2")
        )
    );
}

#[test]
fn a_shared_scope_tests_each_use_where_javascript_checks_it() {
    // (INT-072, D-453.) A write from another clause, tested after its
    // value is computed (`PutValue`); the use in its own clause after the
    // declaration, untested.
    let source = "function f(k: number, s: () => number): number {\n  switch (k) {\n    case 1:\n      let y = 3;\n      return y;\n    case 2:\n      y = s();\n      return 0;\n  }\n  return 0;\n}\nfunction main(): number { return f(2, () => 1); }\n";
    assert_eq!(
        body_of(&lowered(source), "f"),
        format!(
            "{{ {{ const #switch_0: number = k; let y: number | undefined = undefined; let #ready_1: boolean = false; switch (#switch_0: number) {{ case 1: {{ y = 3; #ready_1 = true; return (y viewed number) }} case 2: {{ {{ const #assigned_2: number | undefined = s(); {}; y = #assigned_2 }}; return 0 }} }} unmatched number key None of number }}; return 0 }}",
            guard("y", "#ready_1")
        )
    );
    // An update and a compound assignment, which read first: the test
    // before the update, before the compound's read (and its write after
    // the value, a second test that holds).
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let c = 0;\n      return c;\n    case 2:\n      const up = (): number => c++;\n      const add = (): void => { c += 2; };\n      add();\n      return up();\n  }\n  return 0;\n}\nfunction main(): number { return f(1); }\n";
    let test = guard("c", "#ready_1");
    assert_eq!(
        body_of(&lowered(source), "f"),
        format!(
            "{{ {{ const #switch_0: number = k; let c: number | undefined = undefined; let #ready_1: boolean = false; let up: (() => number) | undefined = undefined; let #ready_2: boolean = false; let add: (() => void) | undefined = undefined; let #ready_3: boolean = false; switch (#switch_0: number) {{ case 1: {{ c = 0; #ready_1 = true; return (c viewed number) }} case 2: {{ up = closure => seq({test}; postfix Inc); #ready_2 = true; add = closure {{ {{ const #assigned_4: number | undefined = (seq({test}; (c viewed number)) Add 2); {test}; c = #assigned_4 }} }}; #ready_3 = true; (add viewed () => void)(); return (up viewed () => number)() }} }} unmatched number key None of number }}; return 0 }}"
        )
    );
    // A closure of the own clause created before the declaration, and a
    // function of the case block, which may run anywhere in it, test their
    // reads; an evolving `let x;` is of an `unknown` slot.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      const early = (): number => z;\n      let z = 1;\n      function g(): number { return z; }\n      return g() + early();\n    case 2:\n      let e;\n      e = 4;\n      return g();\n  }\n  return 0;\n}\nfunction main(): number { return f(1); }\n";
    let test = guard("z", "#ready_2");
    assert_eq!(
        body_of(&lowered(source), "f"),
        format!(
            "{{ {{ const #switch_0: number = k; let early: (() => number) | undefined = undefined; let #ready_1: boolean = false; let z: number | undefined = undefined; let #ready_2: boolean = false; let e: unknown = undefined; let #ready_3: boolean = false; let g: () => number = closure {{  }}; g = closure {{ return seq({test}; (z viewed number)) }}; switch (#switch_0: number) {{ case 1: {{ early = closure => seq({test}; (z viewed number)); #ready_1 = true; z = 1; #ready_2 = true; return (g() Add (early viewed () => number)()) }} case 2: {{ e = undefined; #ready_3 = true; e = 4; return g() }} }} unmatched number key None of number }}; return 0 }}"
        )
    );
    // The form that runs on holds its names after its place and its
    // discriminant.
    let source = "function f(k: number): number {\n  let r = 0;\n  switch (k) {\n    case 0: let y: number | undefined = 3;\n    case 1: r = y ?? -1; break;\n  }\n  return r;\n}\nfunction main(): number { return f(0); }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("{ let #case_2: number = 2; const #switch_0: number = k; let y: number | undefined = undefined; let #ready_1: boolean = false; switch (#switch_0: number)"),
        "{body}"
    );
}

#[test]
fn a_shared_scope_keeps_each_refusal_of_its_names_as_its_root() {
    // A `var` of a clause is the syntax gate's error (row `var`), its use
    // from another clause no second error.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      var v: number | undefined = 1;\n      let w: number | undefined = 2;\n      return w;\n    case 2:\n      return (v ?? 0) + (w ?? 0);\n  }\n  return 0;\n}\nfunction main(): number { return f(1); }\n";
    assert_eq!(
        located(source),
        [(
            "var".to_string(),
            "'var' declarations are excluded from this language profile.".to_string()
        )]
    );
    // A name whose type has no lowering: the declaration's own error, its
    // use from another clause none.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let q: symbol | undefined = undefined;\n      return 1;\n    case 2:\n      return q === undefined ? 0 : 1;\n  }\n  return 0;\n}\nfunction main(): number { return f(1); }\n";
    assert_eq!(
        located(source),
        [(
            "symbol | undefined".to_string(),
            not_lowered("the type `symbol | undefined`")
        )]
    );
    // A function of a clause the lowering refuses: its error alone, its
    // call from another clause none.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      function g(): number { const o = { get u() { return 1; } }; return o.u; }\n      return 1;\n    case 2:\n      return g();\n  }\n  return 0;\n}\nfunction main(): number { return f(1); }\n";
    assert_eq!(
        located(source),
        [(
            "get u() { return 1; }".to_string(),
            not_lowered("a `GetAccessor`")
        )]
    );
    // One whose header is refused is left out where the case block
    // starts, its calls from any clause no second error.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1: function g(a: number | symbol): number { return 1; } return g(1);\n    case 2: return g(2);\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n";
    assert_eq!(
        located(source),
        [(
            "number | symbol".to_string(),
            not_lowered("the type `number | symbol`")
        )]
    );
}

#[test]
fn many_shared_switches_lower_in_linear_time() {
    use std::time::{Duration, Instant};
    let timed = |source: &str| {
        let started = Instant::now();
        lowered(source);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    };
    // Each of 3,000 functions of a `switch` of the shared form: one walk
    // of the script finds them.
    let mut source = String::new();
    for i in 0..3_000 {
        let _ = writeln!(
            source,
            "function f{i}(k: number): number {{ switch (k) {{ case 0: let y: number | undefined = {i}; return y ?? 0; case 1: return y ?? 1; }} return 2; }}"
        );
    }
    timed(&source);
    // One `switch` of 5,000 clauses, each read in the next.
    let clauses = (0..5_000u32).fold(String::new(), |mut out, i| {
        let _ = write!(
            out,
            "case {i}: let v{i}: number | undefined = {i}; t += v{} ?? 0; break; ",
            i.saturating_sub(1)
        );
        out
    });
    timed(&format!(
        "function main(): number {{ let t = 0; switch (t) {{ {clauses} }} return t; }}"
    ));
    // Shared `switch`es nested as deep as a function's blocks may be.
    let depth = 40;
    timed(&format!(
        "function main(): number {{\n  let t = 0;\n  {}t++;{}\n  return t;\n}}\n",
        "switch (t) { case 0: let a: number | undefined = 1; break; case 1: t += a ?? 0; "
            .repeat(depth),
        " }".repeat(depth)
    ));
}

#[test]
fn a_merged_enum_and_a_shorthand_property_of_a_shared_scope() {
    // A merged enum of two clauses has one flag, its first declaration's,
    // which it sets and the later part tests (INT-072, D-453, D-454).
    let source = "function f(x: number): number {\n  switch (x) {\n    case 0: enum E { A = 1 }\n    case 1: enum E { B = 2 } return E.A + E.B;\n    case 2: return E.B;\n  }\n  return 0;\n}\nfunction main(): number { return f(0); }\n";
    let body = body_of(&lowered(source), "f");
    assert_eq!(body.matches("let #ready_").count(), 1, "{body}");
    assert_eq!(body.matches("#ready_1 = true").count(), 1, "{body}");
    assert!(body.contains(&guard("E", "#ready_1")), "{body}");
    // A shorthand property's read of another clause's name is a use the
    // scan finds: the shared form (its test inside the object literal,
    // which parity 664's sibling probes run).
    let source = "function f(x: number): number {\n  switch (x) {\n    case 0: const y: number | undefined = 4; return y ?? 0;\n    case 1: return { y }.y ?? 1;\n  }\n  return 0;\n}\nfunction main(): number { return f(0); }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("let y: number | undefined = undefined; let #ready_1: boolean = false;"),
        "{body}"
    );
}

#[test]
fn a_shared_scopes_writes_used_as_values_test_before_their_store() {
    // (INT-072, review round 1.) An assignment and a prefix update used as
    // values, and an assignment pattern used as a value: the value held,
    // then the test, then the store (`PutValue`), which the validator takes
    // between the held value and its write.
    let test = guard("n", "#ready_1");
    let source = "function run(g: () => string): string { return g(); }\nfunction f(x: number): string {\n  let r = \"\";\n  switch (x) {\n    case 0: r += run(() => String(n = 5) + String(--n)); break;\n    case 1: let n: number = 0; r += String(n); break;\n  }\n  return r;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains(&format!(
            "seq(const #assigned_2: 5 = 5; {test}; n = #assigned_2; #assigned_2)"
        )),
        "{body}"
    );
    assert!(
        body.contains(&format!("seq(const #assigned_3: number = (seq({test}; (n viewed number)) Sub 1); {test}; n = #assigned_3; #assigned_3)")),
        "{body}"
    );
    let source = "function run(g: () => string): string { return g(); }\nfunction f(x: number): string {\n  let r = \"\";\n  switch (x) {\n    case 0: r += run(() => String([n] = [5])); break;\n    case 1: let n: number = 0; r += String(n); break;\n  }\n  return r;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains(&format!(
            "{{ const #assigned_3: number | undefined = <IndexAccess>; {test}; n = #assigned_3 }}"
        )),
        "{body}"
    );
    // An update of a value that may be a number or a bigint, used as a
    // value.
    lowered(
        "function run(g: () => string): string { return g(); }\nfunction f(x: number): string {\n  let r = \"\";\n  switch (x) {\n    case 0: r += run(() => String(n++)); break;\n    case 1: let n: number | bigint = 0; r += String(n); break;\n  }\n  return r;\n}\n",
    );
}

#[test]
fn a_shared_scopes_const_of_a_closure_writes_its_slot() {
    // (INT-072, review round 1.) A `const` of a closure of the case block
    // is its slot, which the closure's body does not bind again
    // (`initialized_const`): the write is of the slot.
    let source = "function run(g: () => string): string { return g(); }\nfunction f(x: number): string {\n  let r = \"\";\n  switch (x) {\n    case 0: r += run(() => cb()); break;\n    case 1: const cb = (): string => \"cb\"; break;\n  }\n  return r;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("let cb: (() => string) | undefined = undefined;"),
        "{body}"
    );
    assert!(
        body.contains("cb = closure => \"cb\"; #ready_1 = true"),
        "{body}"
    );
    // A closure of the `const` that reads its own name reads the slot,
    // tested.
    let source = "function f(x: number): number {\n  switch (x) {\n    case 0: const fact = (n: number): number => (n <= 1 ? 1 : n * fact(n - 1)); return fact(3);\n    case 1: const g = (): number => fact(2); return g();\n  }\n  return 0;\n}\n";
    let body = body_of(&lowered(source), "f");
    assert!(body.contains(&guard("fact", "#ready_1")), "{body}");
}

#[test]
fn a_merged_enums_later_part_in_another_clause_tests_the_flag() {
    // (INT-072, review round 1.) TypeScript's later part reads the enum
    // (`E || (E = {})`): its statement tests the flag the first part
    // sets, and a later part in another clause makes the `switch` shared.
    let source = "function f(x: number): number {\n  switch (x) {\n    case 0: enum E { A = 1 }\n    case 1: enum E { B = 2 } return E.B;\n  }\n  return 0;\n}\nfunction main(): number { return f(0); }\n";
    let body = body_of(&lowered(source), "f");
    let test = guard("E", "#ready_1");
    assert!(
        body.contains(&format!("if ((#case_2 Le 0)) {{ #ready_1 = true }}; if ((#case_2 Le 1)) {{ {test}; return seq({test}; E.B) }}")),
        "{body}"
    );
}

#[test]
fn a_guarded_use_is_as_deep_as_its_tree() {
    // (INT-072, review round 2.) A guarded read is a `Sequence` at the
    // read's place whose test reaches five levels below it (the `if`, its
    // block, the `throw`, the error's construction, its arguments): five
    // levels deeper than a plain read of a name. A guarded write is a
    // block of the held value, the test and the store, which the walk
    // counts five levels deeper than a plain write (its test's arguments sit
    // four levels below a plain write's value: the count is a level above
    // the tree's height, never below it).
    let base = " switch (k) { case 1: let y: number | undefined = 1; break; case 2: ";
    let plain_read = height_threshold("(k: number)", &format!("{base}const v = k; }} "));
    assert_eq!(
        height_threshold("(k: number)", &format!("{base}const v = y; }} ")),
        plain_read - 5
    );
    let plain_write = height_threshold("(k: number)", &format!("{base}k = 2; }} "));
    assert_eq!(
        height_threshold("(k: number)", &format!("{base}y = 2; }} ")),
        plain_write - 5
    );
}

#[test]
fn a_shared_scope_lowered_again_starts_from_no_guard() {
    // (INT-072, review round 3.) A static method that reads `this` is
    // lowered once for each class it runs on (D-435): each copy of its
    // shared `switch` declares its own flags, an enum's and a merged one's.
    for source in [
        "class B {\n  static s = 1;\n  static m(x: number): string {\n    switch (x) {\n      case 1:\n        enum E { A = 5 }\n        return String(this.s + E.A);\n      case 2:\n        return String(E.A);\n    }\n    return String(this.s);\n  }\n}\nclass D extends B { static s = 2; }\nfunction main(): string { return B.m(1) + D.m(1); }\n",
        "class B {\n  static s = 1;\n  static m(x: number): string {\n    switch (x) {\n      case 1:\n        enum E { A = 5 }\n        return String(this.s + E.A);\n      case 2:\n        enum E { B = 6 }\n        return String(E.B);\n    }\n    return String(this.s);\n  }\n}\nclass D extends B { static s = 2; }\nfunction main(): string { return B.m(1) + D.m(1); }\n",
    ] {
        let typed_ast = lowered(source);
        let copies = typed_ast
            .functions
            .iter()
            .filter(|function| statement(&typed_ast, function.body).contains("let #ready_"))
            .count();
        assert_eq!(copies, 2, "{source}");
    }
}

#[test]
fn a_label_reading_a_shared_scopes_enum_member_is_tested() {
    // (INT-072, review round 5.) A label that reads a member of an enum of
    // the case block is an `Expr` label, its read after the enum's test.
    let source = "function t(x: number): number {\n  switch (x) {\n    case 0: enum E { A = 3 } return 0;\n    case E.A: return 3;\n  }\n  return 1;\n}\n";
    let body = body_of(&lowered(source), "t");
    assert!(
        body.contains(&format!(
            "case [(#switch_0 Eq seq({}; E.A))]",
            guard("E", "#ready_1")
        )),
        "{body}"
    );
}
