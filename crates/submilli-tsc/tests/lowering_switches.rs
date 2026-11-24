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
use submilli_front_end::{BindingKind, ExprId, FileId, StmtId, TypedAst, TypedSwitchValue};

const FILE: FileId = FileId(4);

fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The diagnostics of `source`, each with the text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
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
    // among the cases (taken where none matches, so after them).
    let source = "enum E { A, B = 5 }\nenum S { X = \"x\" }\nfunction f(k: number, b: boolean | null | undefined, e: E, s: S | string): number {\n  let t = 0;\n  switch (k) {\n    case 0: t = 1; break;\n    case -1:\n    case 2: { t = 2; break; }\n    default: t = 3; break;\n    case 1.5: return 9;\n  }\n  switch (b) { case true: return 1; case false: return 2; case null: return 3; case undefined: return 4; }\n  switch (e) { case E.A: return 5; case E.B: return 6; }\n  switch (s) { case S.X: return 7; case `t`: return 8; default: return 0; }\n}\nfunction main(): number { return f(1, true, E.A, \"t\"); }\n";
    let (body, exhaustive) = switches_of(source, "f");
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
    // A `continue` in a `switch` of no loop is the pin's error (TS1104);
    // under a suppression directive it is refused.
    let source = "function main(): number {\n  switch (1) {\n    case 1:\n      // @ts-ignore\n      continue;\n  }\n  return 0;\n}\n";
    assert_eq!(
        located(source),
        [(
            "continue;".to_string(),
            not_lowered("a `ContinueStatement`")
        )]
    );
    // A closure in a case is a frame of its own: a `break` there ends no
    // `switch` of the closure's (TS1107, refused under a directive), and
    // the tree stays valid (round 2).
    let source = "function main(): number {\n  let t = 0;\n  switch (t) {\n    case 0:\n      const g = (): void => {\n        // @ts-ignore\n        break;\n      };\n      g();\n      t = 1;\n  }\n  return t;\n}\n";
    assert_eq!(
        located(source),
        [("break;".to_string(), not_lowered("a `BreakStatement`"))]
    );
    let source = "function main(): number {\n  switch (1) {\n    case 1:\n      continue;\n  }\n  return 0;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(!found[0].1.starts_with("this compiler"), "{found:#?}");
}

/// The `unmatched` of the one `switch` of `f`, of the parameters
/// `parameters` and the statement `statement`.
fn unmatched_of(parameters: &str, statement: &str) -> String {
    let source = format!(
        "type Shape = {{ kind: \"a\"; a: number }} | {{ kind: \"b\"; b: string }} | {{ kind: \"c\" }};\nfunction make(): Shape {{ return {{ kind: \"c\" }}; }}\nfunction f{parameters}: number {{\n  {statement}\n  return 0;\n}}\nfunction main(): number {{ return 0; }}\n"
    );
    let typed_ast = lowered(&source);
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

#[test]
fn a_use_of_a_clauses_name_outside_it_is_refused() {
    let outside = |name: &str| {
        not_lowered(&format!(
            "a use of `{name}` outside the `case` clause that declares it"
        ))
    };
    // A `let` read in a later clause (of a type with `undefined`, which
    // TypeScript takes as assigned there): JavaScript's `ReferenceError`
    // where the `switch` starts at that clause.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let y: number | undefined = 2;\n      break;\n    case 2:\n      return y ?? 0;\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n";
    assert_eq!(located(source), [("y".to_string(), outside("y"))]);
    // A function of another clause, and a closure of another clause that
    // reads a clause's local.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      function h(): number { return 5; }\n      return h();\n    case 2:\n      return h();\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n";
    assert_eq!(located(source), [("h".to_string(), outside("h"))]);
    let source = "function f(k: number): () => number {\n  switch (k) {\n    case 1:\n      let n: number | undefined = 2;\n      break;\n    default:\n      return () => n ?? 1;\n  }\n  return () => 0;\n}\nfunction main(): number { return f(2)(); }\n";
    assert_eq!(located(source), [("n".to_string(), outside("n"))]);
    // A label, which runs before any clause's statements.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let m: number | undefined = 1;\n      return 1;\n    // @ts-ignore\n    case m:\n      return 2;\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n";
    assert_eq!(located(source), [("m".to_string(), outside("m"))]);
    // An enum of a clause read in another (I-127), whose variable is
    // EXT-001's; a `const enum`'s members are their values anywhere.
    let source = "function f(k: number): number {\n  switch (k) {\n    case 1:\n      enum E { A = 1 }\n      return E.A;\n    case 2:\n      return E.A;\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n";
    assert_eq!(
        located(source),
        [(
            "E.A".to_string(),
            not_lowered(
                "the enum member `E.A` read outside the `case` clause that declares the enum"
            )
        )]
    );
    lowered(
        "function f(k: number): number {\n  switch (k) {\n    case 1:\n      const enum C { A = 1 }\n      return C.A;\n    case 2:\n      return C.A;\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n",
    );
    // A clause's own names, in it and in its closures, and a name of a
    // block of another clause, lower.
    lowered(
        "function f(k: number): number {\n  switch (k) {\n    case 1:\n      let a = 1;\n      const g = (): number => a + h();\n      function h(): number { return a; }\n      return g();\n    case 2: {\n      const a = 2;\n      return a;\n    }\n  }\n  return 0;\n}\nfunction main(): number { return f(2); }\n",
    );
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
    let source = "function main(): number {\n  let t = 0;\n  for (const z of 5) {\n    switch (t) {\n      case 1:\n        let j = 1;\n        t += j;\n        break;\n      default:\n        var v = 2;\n    }\n  }\n  return t;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert_eq!(
        found[1],
        (
            "var v = 2;".to_string(),
            not_lowered("a `VariableStatement`")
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
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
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
        "switch (k as any) { case k: return 1; default: return 2; }",
    ] {
        let source = format!(
            "function f(k: number): number {{\n  {statement}\n  return 0;\n}}\nfunction main(): number {{ return f(1); }}\n"
        );
        let found = located(&source);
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
    let source = "function f(n: number, k: number): number {\n  switch (n as any) { case k: return 1; default: return 2; }\n}\nfunction main(): number { return f(1, 1); }\n";
    assert_eq!(
        located(source),
        [("n as any".to_string(), not_lowered("the type `any`"))]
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
        "if ((k as any) === 1) { switch (k) { case \"a\": return 1; case \"b\": return 2; } }",
        "// @ts-ignore\n  while (nope) { switch (k) { case \"a\": return 1; case \"b\": return 2; } }",
        "switch (n as any) { case 1: switch (k) { case \"a\": return 1; case \"b\": return 2; } }",
        "switch (n) { case 1: switch (k) { case \"a\": return 1; case \"b\": return 2; } case (k as any): break; }",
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
fn a_call_of_a_function_another_clause_declares_is_refused() {
    // Before the clause that declares it is lowered (`lower_named_call`)
    // and after it, with the note of a function JavaScript creates where
    // the `switch` starts.
    let construct = not_lowered("a use of `g` outside the `case` clause that declares it");
    for source in [
        "function f(k: number): number {\n  switch (k) {\n    case 1: return g();\n    case 2:\n      function g(): number { return 5; }\n      return g();\n  }\n  return 0;\n}\nfunction main(): number { return f(1); }\n",
        "function f(k: number): number {\n  switch (k) {\n    case 2:\n      function g(): number { return 5; }\n      return g();\n    case 1: return g();\n  }\n  return 0;\n}\nfunction main(): number { return f(1); }\n",
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].message, construct, "{source}");
        assert!(
            diagnostics[0]
                .notes
                .iter()
                .any(|(_, note)| note.contains("creates the function `g` when the `switch` starts")),
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn a_use_of_a_later_clauses_name_is_its_refusal() {
    // Before the clause that declares it is lowered (round 3): a closure's
    // read of a `let`, a function read as a value, each the clause
    // refusal; a pattern's names too (INT-057).
    let outside = |name: &str| {
        not_lowered(&format!(
            "a use of `{name}` outside the `case` clause that declares it"
        ))
    };
    let source = "function f(n: number, o: { a: number }): number {\n  switch (n) {\n    case 1: { const g = (): number => a; return g(); }\n    case 2: let a = o.a; return a;\n  }\n  return -1;\n}\nfunction main(): number { return f(2, { a: 3 }); }\n";
    assert_eq!(located(source), [("a".to_string(), outside("a"))]);
    let source = "function apply(g: () => number): number { return g(); }\nfunction f(n: number): number {\n  switch (n) {\n    case 1: return apply(h);\n    case 2: function h(): number { return 2; } return 0;\n  }\n  return -1;\n}\nfunction main(): number { return f(1); }\n";
    assert_eq!(located(source), [("h".to_string(), outside("h"))]);
    let source = "function f(n: number, o: { a: number }): number {\n  switch (n) {\n    case 1: const g = (): number => a; return g();\n    case 2: const { a } = o; return a;\n  }\n  return -1;\n}\nfunction main(): number { return f(2, { a: 3 }); }\n";
    assert_eq!(located(source), [("a".to_string(), outside("a"))]);
}
