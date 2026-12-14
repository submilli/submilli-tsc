//! Labels (INT-058, D-359, D-397): a label no jump names adds nothing; a
//! jump with no frame between it and its target is the contract's `Break`
//! or `Continue`; a labeled construct a `break` names that is no loop or
//! `switch` is a frame `switch (0) { default: … }`; any other jump is
//! flagged, its flag tested after each frame it leaves and held through
//! each `finally` it leaves through; a label's declaration is the
//! binder's error (TS1344) with its names; labels in programs with
//! errors; and the bounds. The parity crate runs them through upstream's
//! back end (`tests/lowering/536_*.ts` to `540_*.ts`, the heights in
//! `tests/limits.rs`).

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

/// The warning of STC0022 at a `// @ts-ignore`, which hides no error in
/// `submilli` mode (row `suppression-directives`, PRF-002), located.
fn ignore_warning() -> (String, String) {
    (
        "// @ts-ignore".to_string(),
        "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
            .to_string(),
    )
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
        TypedStmtKind::Try { .. } => try_statement(typed_ast, id),
        TypedStmtKind::Throw { value: v } => format!("throw {}", value(*v)),
        other => format!("<{other:?}>"),
    }
}

/// The `Try` `id`, rendered: its block, its catch clause and its `finally`.
fn try_statement(typed_ast: &TypedAst, id: StmtId) -> String {
    let child = |id: StmtId| statement(typed_ast, id);
    let TypedStmtKind::Try {
        body,
        catches,
        finally,
    } = &typed_ast.try_stmt(id).unwrap().kind
    else {
        unreachable!("a try");
    };
    let mut out = format!("try {}", child(*body));
    for clause in catches {
        let _ = write!(
            out,
            " catch ({}) {}",
            clause.binding.name,
            child(clause.body)
        );
    }
    if let Some(finally) = finally {
        let _ = write!(out, " finally {}", child(*finally));
    }
    out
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

/// The body of `f` of the statements `statements` in a function of the
/// parameters `parameters`, rendered.
fn body(parameters: &str, statements: &str) -> String {
    let source = format!(
        "function f{parameters}: number {{\n  let t = 0;\n  {statements}\n  return t;\n}}\nfunction main(): number {{ return 0; }}\n"
    );
    body_of(&lowered(&source), "f")
}

#[test]
fn a_label_no_jump_names_adds_nothing() {
    // A loop's, a block's, an expression statement's and a `switch`'s
    // label, and labels on a label: the statement as it is without them.
    for (labeled, plain) in [
        (
            "l: for (const x of xs) { t += x; }",
            "for (const x of xs) { t += x; }",
        ),
        ("l: { t++; }", "{ t++; }"),
        ("l: t++;", "t++;"),
        ("a: b: c: while (t < 3) t++;", "while (t < 3) t++;"),
        (
            "l: switch (t) { case 1: t = 2; break; }",
            "switch (t) { case 1: t = 2; break; }",
        ),
        ("l: if (t > 0) { t--; }", "if (t > 0) { t--; }"),
    ] {
        assert_eq!(
            body("(xs: number[])", labeled),
            body("(xs: number[])", plain),
            "{labeled}"
        );
    }
}

#[test]
fn a_jump_that_leaves_no_frame_is_the_contracts() {
    // A `break` or `continue` of its own innermost loop's label, of each
    // kind of loop; a `continue` through a `switch` to its loop; a `break`
    // of a labeled `switch` in a case.
    assert_eq!(
        body(
            "(xs: number[])",
            "outer: for (const x of xs) { if (x > 2) break outer; if (x < 0) continue outer; t += x; }"
        ),
        "{ let t: number = 0; for (const x: number of xs) [Array] { if ((x Gt 2)) { break }; if ((x Lt 0)) { continue }; t = (t Add x) }; return t }"
    );
    assert_eq!(
        body(
            "(xs: number[])",
            "w: while (t < 9) { t++; if (t === 2) continue w; } d: do { break d; } while (true); f: for (let i = 0; i < 2; i++) { continue f; }"
        ),
        "{ let t: number = 0; while ((t Lt 9)) { postfix Inc; if ((t Eq 2)) { continue } }; do { break } while (true); for (let i: number = 0; (i Lt 2); postfix Inc) { continue }; return t }"
    );
    assert_eq!(
        body(
            "(xs: number[])",
            "loop: for (const x of xs) { switch (x) { case 0: continue loop; default: t++; } }"
        ),
        "{ let t: number = 0; for (const x: number of xs) [Array] { switch (x: number) { case 0: { continue } default: { postfix Inc } } }; return t }"
    );
    assert_eq!(
        body("(k: number)", "s: switch (k) { case 1: t++; break s; }"),
        "{ let t: number = 0; switch (k: number) { case 1: { postfix Inc; break } } unmatched number key None of number; return t }"
    );
}

#[test]
fn a_labeled_construct_a_break_names_is_a_frame() {
    // A block, an `if`, a `try`, and a `break` that names its own label:
    // each in a frame `switch (0) { default: … }`, a block its body; labels
    // on a label are one frame.
    assert_eq!(
        body("(k: number)", "l: { if (k > 1) break l; t++; }"),
        "{ let t: number = 0; switch (0: number) { default: { if ((k Gt 1)) { break }; postfix Inc } }; return t }"
    );
    assert_eq!(
        body("(k: number)", "l: if (k > 1) { break l; } else t++;"),
        "{ let t: number = 0; switch (0: number) { default: { if ((k Gt 1)) { break } else { postfix Inc } } }; return t }"
    );
    assert_eq!(
        body("(k: number)", "l: try { break l; } finally { t++; }"),
        "{ let t: number = 0; switch (0: number) { default: { try { break } finally { postfix Inc } } }; return t }"
    );
    assert_eq!(
        body("(k: number)", "l: break l;"),
        "{ let t: number = 0; switch (0: number) { default: { break } }; return t }"
    );
    assert_eq!(
        body("(k: number)", "a: b: { if (k) break a; break b; }"),
        "{ let t: number = 0; switch (0: number) { default: { if (k) { break }; break } }; return t }"
    );
}

#[test]
fn a_jump_that_leaves_frames_is_flagged_and_each_frame_tests_its_flag() {
    // A `continue` and a `break` of an outer loop from an inner one: the
    // flags before the outer loop, each written before the inner loop's
    // `break`, and tested after the inner loop, where the `continue`'s is
    // cleared before it goes on.
    assert_eq!(
        body(
            "(xs: number[])",
            "outer: for (const x of xs) { for (const y of xs) { if (y > x) continue outer; if (y < 0) break outer; t++; } }"
        ),
        "{ let t: number = 0; { let #continue_0: boolean = false; let #break_1: boolean = false; \
         for (const x: number of xs) [Array] { for (const y: number of xs) [Array] { if ((y Gt x)) { { #continue_0 = true; break } }; if ((y Lt 0)) { { #break_1 = true; break } }; postfix Inc }; \
         if (#continue_0) { #continue_0 = false; continue }; if (#break_1) { break } } }; return t }"
    );
    // Three loops deep: the middle loop's test ends the middle loop, the
    // outermost's goes on to the target.
    assert_eq!(
        body(
            "(xs: number[])",
            "a: for (const x of xs) { for (const y of xs) { for (const z of xs) { continue a; } } }"
        ),
        "{ let t: number = 0; { let #continue_0: boolean = false; \
         for (const x: number of xs) [Array] { for (const y: number of xs) [Array] { for (const z: number of xs) [Array] { { #continue_0 = true; break } }; if (#continue_0) { break } }; \
         if (#continue_0) { #continue_0 = false; continue } } }; return t }"
    );
    // A `break` of an outer loop from a `switch` (a frame), and a
    // `continue` from a loop inside a `switch`'s clause.
    assert_eq!(
        body(
            "(xs: number[])",
            "loop: for (const x of xs) { switch (x) { case 0: break loop; case 1: for (;;) { continue loop; } } }"
        ),
        "{ let t: number = 0; { let #break_0: boolean = false; let #continue_1: boolean = false; \
         for (const x: number of xs) [Array] { switch (x: number) { case 0: { { #break_0 = true; break } } case 1: { for (; ; ) { { #continue_1 = true; break } }; if (#continue_1) { break } } } unmatched number key None of number; \
         if (#break_0) { break }; if (#continue_1) { #continue_1 = false; continue } } }; return t }"
    );
    // A `break` of a labeled block from a loop in it.
    assert_eq!(
        body(
            "(xs: number[])",
            "search: { for (const x of xs) { if (x === 7) break search; } t = -1; }"
        ),
        "{ let t: number = 0; { let #break_0: boolean = false; \
         switch (0: number) { default: { for (const x: number of xs) [Array] { if ((x Eq 7)) { { #break_0 = true; break } } }; if (#break_0) { break }; t = <Unary> } } }; return t }"
    );
    // A `break` with no label in a labeled block ends the loop around the
    // block: flagged past the block's frame; a `continue` with no label
    // passes the frame (a `Switch`) to the loop.
    assert_eq!(
        body(
            "(xs: number[])",
            "for (const x of xs) { l: { if (x > 1) break; if (x > 0) continue; if (x < 0) break l; t++; } t += 10; }"
        ),
        "{ let t: number = 0; { let #break_0: boolean = false; \
         for (const x: number of xs) [Array] { switch (0: number) { default: { if ((x Gt 1)) { { #break_0 = true; break } }; if ((x Gt 0)) { continue }; if ((x Lt 0)) { break }; postfix Inc } }; \
         if (#break_0) { break }; t = (t Add 10) } }; return t }"
    );
}

#[test]
fn a_finally_a_flagged_jump_leaves_through_holds_its_flags() {
    // The flag held in `#saved_n` and cleared while the `finally` runs, and
    // given back at its end; a jump from the catch clause leaves through
    // it too; the `finally` of a `try` whose `finally` the jump is in is
    // not left through.
    assert_eq!(
        body(
            "(xs: number[])",
            "outer: for (const x of xs) { try { for (const y of xs) { break outer; } } finally { t++; } }"
        ),
        "{ let t: number = 0; { let #break_0: boolean = false; \
         for (const x: number of xs) [Array] { try { for (const y: number of xs) [Array] { { #break_0 = true; break } }; if (#break_0) { break } } \
         finally { const #saved_1: boolean = #break_0; #break_0 = false; { postfix Inc }; #break_0 = #saved_1 } } }; return t }"
    );
    let catch_clause = body(
        "(xs: number[])",
        "outer: for (const x of xs) { for (const y of xs) { try { t++; } catch (e) { continue outer; } finally { t--; } } }",
    );
    assert!(
        catch_clause.contains(
            "finally { const #saved_1: boolean = #continue_0; #continue_0 = false; { postfix Dec }; #continue_0 = #saved_1 }"
        ),
        "{catch_clause}"
    );
    // A `try` the jump does not leave holds nothing.
    let inside = body(
        "(xs: number[])",
        "outer: for (const x of xs) { for (const y of xs) { try { t++; } finally { t--; } break outer; } }",
    );
    assert!(!inside.contains("#saved"), "{inside}");
    let in_finally = body(
        "(xs: number[])",
        "outer: for (const x of xs) { for (const y of xs) { try { t++; } finally { continue outer; } } }",
    );
    assert!(!in_finally.contains("#saved"), "{in_finally}");
    assert!(in_finally.contains("#continue_0 = true"), "{in_finally}");
}

#[test]
fn the_flags_of_a_top_level_construct_are_in_a_block_of_the_top_level() {
    // A `let` of the top level is a global: the flags are locals of a
    // block, as the contract's top level has them.
    let source = "let t = 0;\nrows: for (let i = 0; i < 3; i++) {\n  for (let j = 0; j < 3; j++) {\n    if (j === 2) continue rows;\n    t++;\n  }\n}\ndone: {\n  if (t > 0) break done;\n  t = 9;\n}\nfunction main(): number { return t; }\n";
    let typed_ast = lowered(source);
    let top: Vec<String> = typed_ast
        .top_level_statements
        .iter()
        .map(|id| statement(&typed_ast, *id))
        .collect();
    assert_eq!(
        top,
        [
            "t = 0",
            "{ let #continue_0: boolean = false; for (let i: number = 0; (i Lt 3); postfix Inc) { for (let j: number = 0; (j Lt 3); postfix Inc) { if ((j Eq 2)) { { #continue_0 = true; break } }; postfix Inc }; if (#continue_0) { #continue_0 = false; continue } } }",
            "switch (0: number) { default: { if ((t Gt 0)) { break }; t = 9 } }",
        ]
    );
}

#[test]
fn a_labels_declaration_is_the_binders_error_with_its_names() {
    // A label of a `let` or `const`, of a function or an interface, is the
    // binder's TS1344 at the label (a module's code is strict): the
    // labeled statement is covered, and the names its statement declares
    // are refused with it, so a read of one, in a function, at the top
    // level, or in a closure created before it, is that error's (the rest
    // of I-202).
    let not_here = "A label is not allowed here.".to_string();
    for (source, label) in [
        (
            "function f(): number { here: const x = 1; return x; }\nfunction main(): number { return f(); }\n",
            "here",
        ),
        (
            "here: const y = 1;\nfunction f(): number { return y; }\nfunction main(): number { return f(); }\n",
            "here",
        ),
        (
            "function f(): number { const g = (): number => z; lab: let z = 2; return g(); }\nfunction main(): number { return f(); }\n",
            "lab",
        ),
        (
            "function f(): number { l: function h(): number { return 1; } return h(); }\nfunction main(): number { return f(); }\n",
            "l",
        ),
        (
            "l: function h2(): number { return 1; }\nfunction f(): number { return h2(); }\nfunction main(): number { return f(); }\n",
            "l",
        ),
        (
            "function f(): number { l: interface I { a: number } return 0; }\nfunction main(): number { return f(); }\n",
            "l",
        ),
        (
            "function f(): number { a: b: const w = 2; return w; }\nfunction main(): number { return f(); }\n",
            "b",
        ),
        // A function's name read before its labeled declaration (a
        // function is hoisted), in a function, at the top level and in a
        // block; an enum's.
        (
            "function f(): number { const r = h(); l: function h(): number { return 1; } return r; }\nfunction main(): number { return f(); }\n",
            "l",
        ),
        (
            "const r = h2();\nl: function h2(): number { return 1; }\nfunction main(): number { return r; }\n",
            "l",
        ),
        (
            "function f(): number { { const r = h(); l: function h(): number { return 1; } return r; } }\nfunction main(): number { return f(); }\n",
            "l",
        ),
        (
            "l: enum E { A, B }\nfunction main(): number { return E.B; }\n",
            "l",
        ),
        (
            "function f(): number { l: enum E { A, B } return E.B; }\nfunction main(): number { return f(); }\n",
            "l",
        ),
    ] {
        assert_eq!(
            located(source),
            [(label.to_string(), not_here.clone())],
            "{source}"
        );
    }
    // A suppression directive hides no TS1344 (row
    // `suppression-directives`): the error, which covers the labeled
    // statement, beside the directive's warning (of labels on a label, at
    // the one of the declaration).
    for (source, label) in [
        (
            "function f(): number {\n  // @ts-ignore\n  here: const x = 1;\n  return x;\n}\nfunction main(): number { return f(); }\n",
            "here",
        ),
        (
            "// @ts-ignore\nl: enum E { A, B }\nfunction main(): number { return E.B; }\n",
            "l",
        ),
        (
            "function f(): number {\n  // @ts-ignore\n  l: enum E { A, B }\n  return E.B;\n}\nfunction main(): number { return f(); }\n",
            "l",
        ),
        (
            "function f(): number {\n  // @ts-ignore\n  a: b: const x = 1;\n  return x;\n}\nfunction main(): number { return f(); }\n",
            "b",
        ),
    ] {
        assert_eq!(
            located(source),
            [(label.to_string(), not_here.clone()), ignore_warning()],
            "{source}"
        );
    }
}

#[test]
fn labels_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // A jump with no target (TS1107 across a function, TS1115 a
    // `continue` of a block's label, TS1116 a label of no enclosing
    // statement), a label of a label of its own name (TS1114), and errors
    // inside labeled statements, flagged jumps and frames: the checker's
    // errors alone (INT-026).
    for (source, count) in [
        ("function f(): number { for (;;) { break missing; } }", 1),
        ("function f(): number { l: { continue l; } return 0; }", 1),
        (
            "function f(): number { l: for (;;) { const g = (): void => { break l; }; g(); } }",
            1,
        ),
        (
            "function f(): number { let t = 0; l: l: for (;;) { t++; if (t > 2) break l; } return t; }",
            1,
        ),
        (
            "function f(): number { let t = 0; l: for (const x of [1]) { t += missing; break l; } return t; }",
            1,
        ),
        (
            "function f(): number { let t = 0; outer: for (const x of [1]) { for (const y of [2]) { if (bad) continue outer; t++; } } return t; }",
            1,
        ),
        (
            "function f(): number { let t = 0; outer: for (const x of [1]) { try { for (const y of [2]) { break outer; } } finally { t = nope; } } return t; }",
            1,
        ),
        (
            "function f(): number { let t = 0; l: { if (t) break l; t = gone; } return t; }",
            1,
        ),
    ] {
        let source = format!("{source}\nfunction main(): number {{ return 0; }}\n");
        let found = located(&source);
        assert_eq!(found.len(), count, "{source}\n{found:#?}");
        assert!(
            found
                .iter()
                .all(|(_, message)| !message.starts_with("this compiler")),
            "{source}\n{found:#?}"
        );
    }
    // At the top level, where no function is crossed: TS1116, TS1105,
    // TS1104.
    for source in [
        "for (;;) { break missing; }\nfunction main(): number { return 0; }\n",
        "l: { break; }\nfunction main(): number { return 0; }\n",
        "l: { continue; }\nfunction main(): number { return 0; }\n",
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(!found[0].1.starts_with("this compiler"), "{found:#?}");
    }
    // A suppression directive hides no jump's error (row
    // `suppression-directives`): the error, which covers the jump, beside
    // the directive's warning.
    let source = "function f(): number {\n  l: {\n    // @ts-ignore\n    continue l;\n  }\n  return 0;\n}\nfunction main(): number { return f(); }\n";
    assert_eq!(
        located(source),
        [
            (
                "continue l;".to_string(),
                "A 'continue' statement can only jump to a label of an enclosing iteration statement.".to_string()
            ),
            ignore_warning(),
        ]
    );
    // A labeled statement an error covers whole is searched for what the
    // walk refuses for its syntax; the names a label's declaration
    // declares there are no new errors.
    let source = "function f(): number {\n  let t = 0;\n  for (const z of 5) {\n    l: { const k = { get w() { return 1; } }; break l; }\n    n: m: const w = 2;\n    t = w;\n  }\n  return t;\n}\nfunction main(): number { return 0; }\n";
    let found = located(source);
    assert_eq!(found.len(), 3, "{found:#?}");
    assert_eq!(found[1].0, "m");
    assert_eq!(
        found[2],
        (
            "get w() { return 1; }".to_string(),
            not_lowered("a `GetAccessor`")
        )
    );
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
fn each_label_is_as_deep_as_its_tree() {
    // A `const`'s value is a level below its statement.
    let plain = height_threshold("(k: number)", " const v = 1; ");
    // A label no jump names is no node of the tree.
    assert_eq!(
        height_threshold("(k: number)", " l: { const v = 1; } "),
        plain - 1
    );
    // A frame: the `switch`, its `default`'s block (the labeled block),
    // its statement; a labeled statement that is no block is in a block
    // of the `default`.
    assert_eq!(
        height_threshold("(k: number)", " l: { const v = 1; break l; } "),
        plain - 2
    );
    assert_eq!(
        height_threshold("(k: number)", " l: if (k) { const v = 1; break l; } "),
        plain - 4
    );
    // A direct jump is a level below its block.
    assert_eq!(
        height_threshold("(k: number)", " for (;;) { break; } "),
        plain - 1
    );
    // A flagged jump: the block of the flags, the outer loop and its
    // block, the inner loop and its block, the jump's block, the write
    // and its value.
    assert_eq!(
        height_threshold("(k: number)", " o: for (;;) { for (;;) { break o; } } "),
        plain - 6
    );
    // A test after a frame: the `if`, its block, the write and its value,
    // with the frame's own: a `switch` whose case breaks an outer loop, a
    // level shallower than the jump's write in it.
    assert_eq!(
        height_threshold(
            "(k: number)",
            " o: for (;;) { switch (k) { case 1: break o; } } "
        ),
        plain - 6
    );
    // A `finally` that holds a flag: its block of the hold around the
    // source's block (a `const` three blocks into it is deeper than the
    // jump's write, as it would not be with no hold).
    assert_eq!(
        height_threshold(
            "(k: number)",
            " o: for (;;) { try { for (;;) { break o; } } finally { { { { const v = 1; } } } } } "
        ),
        plain - 9
    );
}

#[test]
fn many_labels_and_jumps_lower_in_linear_time() {
    use std::time::{Duration, Instant};
    let timed = |source: &str| {
        let started = Instant::now();
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| !diagnostic.message.starts_with("this compiler")),
            "{diagnostics:#?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    };
    // Many functions of labels and flagged jumps.
    let mut source = String::new();
    for i in 0..3_000 {
        let _ = writeln!(
            source,
            "function f{i}(xs: number[]): number {{ let t = 0; o: for (const x of xs) {{ for (const y of xs) {{ if (y > x) continue o; if (y < 0) break o; t++; }} }} l: {{ if (t > 3) break l; t = 0; }} return t; }}"
        );
    }
    let _ = writeln!(source, "function main(): number {{ return 0; }}");
    timed(&source);
    // Many jumps, each leaving many frames to one target: the walk from
    // each jump to its target is as the checker's.
    let depth = 100;
    let jumps = (0..depth).fold(String::new(), |mut out, i| {
        let _ = write!(out, "for (;;) {{ if (k === {i}) break o; ");
        out
    });
    timed(&format!(
        "function main(): number {{ let k = 0; o: for (;;) {{ {jumps}{} }} return k; }}",
        "} ".repeat(depth)
    ));
    // One loop of many flagged jumps, each through a `finally`.
    let body = (0..5_000).fold(String::new(), |mut out, i| {
        let _ = write!(out, "try {{ if (k === {i}) break o; }} finally {{ k++; }} ");
        out
    });
    timed(&format!(
        "function main(): number {{ let k = 0; o: for (;;) {{ for (;;) {{ {body} }} }} return k; }}"
    ));
    // Loops nested past the tree's height, each with a jump to the
    // outermost: the analysis of the script walks each jump's ancestors
    // once, as the checker does, before the lowering meets its limit.
    let depth = 1_500;
    let started = Instant::now();
    let _ = typecheck_to_typed_ast(
        &format!(
            "function main(): number {{ let k = 0; o: for (;;) {{ {}{} }} return k; }}",
            "while (k < 9) { if (k === 1) break o; ".repeat(depth),
            "} ".repeat(depth)
        ),
        FILE,
    );
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // Many jumps to many targets at depth, each leaving every labeled
    // block inside its target: the analysis's time on the deepest shape
    // the binder's budget lets reach it. (Each entry is kept once by a set,
    // `Jumps::noted`; a wall-clock bound cannot tell that from a scan of a
    // frame's list at this depth, whose cost is a small multiple.)
    let depth = 1_000;
    let jumps = (0..48_000).fold(String::new(), |mut out, j| {
        let _ = write!(out, "if (k > 1) break l{}; ", j % depth);
        out
    });
    let started = Instant::now();
    let _ = typecheck_to_typed_ast(
        &format!(
            "function main(): number {{ let k = 0; {}for (;;) {{ {jumps}k++; }}{} return k; }}",
            (0..depth).fold(String::new(), |mut out, i| {
                let _ = write!(out, "l{i}: {{ ");
                out
            }),
            " }".repeat(depth)
        ),
        FILE,
    );
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // Many labeled blocks, nested as deep as a function's blocks may be.
    let depth = 300;
    timed(&format!(
        "function main(): number {{ let k = 0; {}k++;{} return k; }}",
        (0..depth).fold(String::new(), |mut out, i| {
            let _ = write!(out, "l{i}: {{ if (k > {i}) break l{i}; ");
            out
        }),
        " }".repeat(depth)
    ));
}

#[test]
fn the_tables_are_the_same_in_any_order_of_labels() {
    // The runtime tests, shapes and exhaustive discriminants of functions
    // with labels come from the set of the script's: the order of the
    // functions decides none.
    let statements = [
        "function a(s: { kind: \"p\"; p: number[] } | { kind: \"q\"; q: string }): number {\n  o: for (const x of [1]) { switch (s.kind) { case \"p\": break o; case \"q\": continue o; } }\n  return 0;\n}\n",
        "function b(o: { r: bigint } | null): number {\n  l: { if (o === null) break l; return 1; }\n  return 0;\n}\n",
        "function c(k: 1 | 2 | 3): number {\n  w: while (true) { try { for (;;) { break w; } } finally { k = 1; } }\n  return k;\n}\n",
        "function d(xs: (string | number)[]): number {\n  let t = 0;\n  e: for (const x of xs) { if (typeof x === \"string\") continue e; t += x; }\n  return t;\n}\n",
    ];
    let tables = |order: &[usize]| {
        let body: String = order.iter().map(|index| statements[*index]).collect();
        let typed_ast = lowered(&format!("{body}function main(): number {{ return 0; }}\n"));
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
