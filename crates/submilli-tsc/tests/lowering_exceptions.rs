//! `throw` and `try` (INT-056, D-359, D-370): the contract's `Throw` of a
//! value of any type and `Try` with its catch clause (its variable of the
//! checker's type, or a temporary where it has none) and its `finally`;
//! the jumps out of them; what stays refused, with its owner; `throw` and
//! `try` in programs with errors; and their bounds. The parity crate runs
//! them through upstream's back end (`tests/lowering/520_*.ts` to
//! `523_*.ts`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{BindingKind, ExprId, FileId, StmtId, TypedAst};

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

/// Row `any-ban`'s error (STC0065, PRF-015) at a written `any`.
const WRITTEN_ANY: &str = "The type 'any' is excluded from this language profile.";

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
        TypedStmtKind::Throw { value: v } => format!("throw {}", value(*v)),
        TypedStmtKind::Try { .. } => try_statement(typed_ast, id),
        TypedStmtKind::Switch { cases, default, .. } => format!(
            "switch {{ {} }}",
            cases
                .iter()
                .map(|case| child(case.body))
                .chain(default.map(child))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        other => format!("<{other:?}>"),
    }
}

/// The `Try` `id`, rendered: its block, its catch clause's variable, type
/// and block, and its `finally`.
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
            " catch ({}: {}{}) {}",
            clause.binding.name,
            clause.ty,
            if clause.boxed { " boxed" } else { "" },
            child(clause.body)
        );
    }
    if let Some(finally) = finally {
        let _ = write!(out, " finally {}", child(*finally));
    }
    out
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
        // (A class's constructor called through the value of its name, as
        // the prelude of `callable_errors` declares `Error`.)
        TypedExprKind::GenericMethodCall {
            member: submilli_front_end::Member::ConstructSignature(_),
            args,
            ..
        } => format!(
            "call({})",
            args.iter()
                .map(|arg| child(arg.expr))
                .collect::<Vec<_>>()
                .join(", ")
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
        TypedExprKind::Closure { body, .. } => match body {
            submilli_front_end::typed_ast::ClosureBody::Block(block) => {
                format!("() => {}", statement(typed_ast, *block))
            }
            submilli_front_end::typed_ast::ClosureBody::Expr(value) => {
                format!("() => {}", child(*value))
            }
        },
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

#[test]
fn a_throw_is_its_value_of_any_type() {
    // TypeScript takes a value of any type (`checkThrowStatement`): an
    // `Error`, a subclass's, a string, a number, an object, `undefined`, a
    // value of a type parameter. Row `throw-error-only` (O-19, STC0043,
    // PRF-012) rejects each that is no `Error` in `submilli` mode, so the
    // program has errors: the lowering writes each such value as the
    // placeholder of an error's root (INT-026), the rest as it is.
    let source = "function f<T>(k: number, t: T): void {\n  if (k === 0) throw new Error(\"a\");\n  if (k === 1) throw new RangeError(\"r\");\n  if (k === 2) throw \"s\";\n  if (k === 3) throw k;\n  if (k === 4) throw { code: k };\n  if (k === 5) throw undefined;\n  throw t;\n}\nfunction main(): number { f(9, 1); return 0; }\n";
    assert_eq!(
        located(source),
        [
            ("\"s\"", "expected `Error`, got `\"s\"`"),
            ("k", "expected `Error`, got `3`"),
            ("{ code: k }", "expected `Error`, got `{ code: number; }`"),
            ("undefined", "expected `Error`, got `undefined`"),
            ("t", "expected `Error`, got `T`"),
        ]
        .map(|(at, message)| (at.to_string(), message.to_string()))
    );
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        body_of(&typed_ast, "f"),
        "{ if ((k Eq 0)) { throw call(\"a\", undefined) }; if ((k Eq 1)) { throw call(\"r\", undefined) }; \
         if ((k Eq 2)) { throw null }; if ((k Eq 3)) { throw null }; \
         if ((k Eq 4)) { throw null }; if ((k Eq 5)) { throw null }; throw null }"
    );
    // The `Error`s alone are a program of no error.
    let source = "function f<T extends Error>(k: number, t: T): void {\n  if (k === 0) throw new Error(\"a\");\n  if (k === 1) throw new RangeError(\"r\");\n  throw t;\n}\nfunction main(): number { f(9, new Error(\"t\")); return 0; }\n";
    assert_eq!(
        body_of(&lowered(source), "f"),
        "{ if ((k Eq 0)) { throw call(\"a\", undefined) }; if ((k Eq 1)) { throw call(\"r\", undefined) }; throw t }"
    );
}

#[test]
fn a_try_is_its_block_its_catch_clause_and_its_finally() {
    // The catch variable of the checker's type: `Error` where it has no
    // annotation (row `catch-binding-error`, O-19, PRF-012; the pin's is
    // `unknown`, `useUnknownInCatchVariables` under `strict`), `unknown`
    // where it is annotated `unknown`; a clause of no variable binds a
    // temporary of `unknown` (the back end's catch-all, as `Error` is); a
    // `try` of a `finally` alone.
    let source = "function f(k: number): number {\n  let t = 0;\n  try {\n    t = 1;\n  } catch (e) {\n    t = 2;\n  } finally {\n    t++;\n  }\n  try { t = 3; } catch { t = 4; }\n  try { t = 5; } catch (e: unknown) { t = 6; }\n  try { t = 7; } finally { t = 8; }\n  return t;\n}\nfunction main(): number { return f(1); }\n";
    let typed_ast = lowered(source);
    assert_eq!(
        body_of(&typed_ast, "f"),
        "{ let t: number = 0; try { t = 1 } catch (e: Error) { t = 2 } finally { postfix Inc }; \
         try { t = 3 } catch (#catch_0: unknown) { t = 4 }; \
         try { t = 5 } catch (e: unknown) { t = 6 }; \
         try { t = 7 } finally { t = 8 }; return t }"
    );
    // At the top level too: its blocks are blocks of the top level's frame.
    let source = "let g = 0;\ntry {\n  g = 1;\n  throw new Error(\"x\");\n} catch (e) {\n  const c = 2;\n  g = c;\n}\nfunction main(): number { return g; }\n";
    let typed_ast = lowered(source);
    let top: Vec<String> = typed_ast
        .top_level_statements
        .iter()
        .map(|id| statement(&typed_ast, *id))
        .collect();
    assert_eq!(
        top.last().unwrap(),
        "try { g = 1; throw call(\"x\", undefined) } catch (e: Error) { const c: 2 = 2; g = c }"
    );
}

#[test]
fn a_catch_variable_is_read_as_the_checker_types_it() {
    // An `unknown` one (annotated so, row `catch-binding-error` binding
    // an unannotated one `Error`): narrowed by `typeof` (a view of the
    // read, `narrowing`) and by `===`
    // (an `unknown` compared with an object is TypeScript's `object`
    // there), passed on, captured by a closure, written (an ordinary local, as in
    // TypeScript), and a name of its clause alone: an outer one of the
    // same name is read after it.
    let source = "function show(u: unknown): string { return String(u); }\nfunction f(x: Error): string {\n  const e = \"outer\";\n  let r = \"\";\n  try {\n    throw x;\n  } catch (e: unknown) {\n    if (typeof e === \"string\") {\n      r = e;\n    }\n    if (e === x) {\n      r = show(e);\n    }\n    const g = (): unknown => e;\n    e = 1;\n    r = show(g());\n  }\n  return r + e;\n}\nfunction main(): string { return f(new Error(\"m\")); }\n";
    let typed_ast = lowered(source);
    assert_eq!(
        body_of(&typed_ast, "f"),
        "{ const e: \"outer\" = \"outer\"; let r: string = \"\"; try { throw x } catch (e: unknown) { \
         if (<TypeofTag>) { r = (e viewed string) }; \
         if ((e Eq x)) { r = call((e viewed object)) }; \
         const g: () => unknown = () => e; e = 1; r = call(<CallClosure>) }; return (r Add e) }"
    );
}

#[test]
fn jumps_out_of_a_try_are_the_statements_own() {
    // `return`, `break` and `continue` in a `try`'s block, its catch
    // clause and its `finally`, in loops and in a `switch`: the back end
    // runs the `finally` on each way out.
    let source = "function f(xs: number[]): number {\n  let t = 0;\n  for (const x of xs) {\n    try {\n      if (x === 0) continue;\n      if (x === 1) break;\n      switch (x) { case 2: break; default: return x; }\n    } catch {\n      continue;\n    } finally {\n      t++;\n    }\n  }\n  while (t < 9) {\n    try { return t; } finally { if (t > 3) break; }\n  }\n  return -t;\n}\nfunction main(): number { return f([0, 2, 1]); }\n";
    let typed_ast = lowered(source);
    assert_eq!(
        body_of(&typed_ast, "f"),
        "{ let t: number = 0; for (const x: number of xs) [Array] { try { if ((x Eq 0)) { continue }; if ((x Eq 1)) { break }; \
         switch { { break } { return x } } } catch (#catch_0: unknown) { continue } finally { postfix Inc } }; \
         while ((t Lt 9)) { try { return t } finally { if ((t Gt 3)) { break } } }; return <Unary> }"
    );
}

#[test]
fn what_of_a_catch_clause_stays_refused_is_refused_with_its_owner() {
    // A pattern as the catch variable lowers (INT-057), a computed key in
    // it too (INT-060), an assertion there refused for its syntax; an
    // annotation `any` is row `any-ban`'s error where it is written
    // (STC0065, PRF-015), a pattern's too, and no refusal.
    let source = "function f(): string {\n  try { throw new Error(\"m\"); } catch ({ message }: any) { return message; }\n}\nfunction main(): string { return f(); }\n";
    assert_eq!(
        located(source),
        [("any".to_string(), WRITTEN_ANY.to_string())]
    );
    let source = "function f(): number {\n  try { throw new Error(\"m\"); } catch ({ [({ get v() { return \"a\"; } }).v as \"a\"]: a }) { return a; }\n}\nfunction main(): number { return f(); }\n";
    let found: Vec<(String, String)> = located(source)
        .into_iter()
        .filter(|(_, message)| message.starts_with("this compiler"))
        .collect();
    assert_eq!(
        found,
        [(
            "get v() { return \"a\"; }".to_string(),
            not_lowered("a `GetAccessor`")
        )]
    );
    let source = "function f(): string {\n  try { throw new Error(\"m\"); } catch (e: any) { return String(e); }\n}\nfunction main(): string { return f(); }\n";
    assert_eq!(
        located(source),
        [("any".to_string(), WRITTEN_ANY.to_string())]
    );
    // Each refused part of a `try` is its own error, the others still
    // lowered: its block, its clause's and its `finally` (beside the
    // thrown value's written `any`, row `any-ban`'s error, reported
    // first, by the rules after the check).
    let source = "function main(): number {\n  let t = 0;\n  try { class L1 {} } catch (e) { class L2 {} } finally { class L3 {} }\n  throw (t as any);\n}\n";
    assert_eq!(
        located(source),
        [
            ("any".to_string(), WRITTEN_ANY.to_string()),
            (
                "class L1 {}".to_string(),
                not_lowered("the class `L1` declared below the top level")
            ),
            (
                "class L2 {}".to_string(),
                not_lowered("the class `L2` declared below the top level")
            ),
            (
                "class L3 {}".to_string(),
                not_lowered("the class `L3` declared below the top level")
            ),
        ]
    );
}

#[test]
fn a_var_of_a_try_read_by_an_earlier_closure_is_the_vars_error_alone() {
    // I-202: a `var` is the function's name wherever it is (row `var`,
    // the syntax gate's error at its keyword since PRF-001, the
    // lowering's refusal of its statement dropped, D-859); a closure's
    // read of it before it, in a `try`'s block, its clauses' (a later one
    // too) or its `finally`, is that error's.
    for (statement, var) in [
        ("try { var x = 1; } catch { }", "var"),
        ("try { } catch (e) { var x = 1; }", "var"),
        (
            "try { } catch (e: TypeError) { } catch (e) { var x = 1; }",
            "var",
        ),
        ("try { } finally { if (true) { var x = 1; } }", "var"),
    ] {
        let source = format!(
            "function f(): number {{\n  const g = (): number => x;\n  {statement}\n  return g();\n}}\nfunction main(): number {{ return f(); }}\n"
        );
        assert_eq!(
            located(&source),
            [(
                var.to_string(),
                "'var' declarations are excluded from this language profile.".to_string()
            )],
            "{statement}"
        );
    }
}

#[test]
fn throw_and_try_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // The checker's errors alone (INT-026): errors in a `try`'s block, its
    // clause and its `finally`, in a thrown value, a catch variable's
    // annotation of another type (TS1196).
    let source = "function main(): number {\n  let t = 0;\n  try { t = missing; } catch (e) { t = bad; } finally { t += nope; }\n  try { t = 1; } catch (e: string) { t = e.length; }\n  if (t > 1) throw gone;\n  return t;\n}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler")),
        "{found:#?}"
    );
    assert_eq!(found.len(), 5, "{found:#?}");
    // A `try` of neither clause (TS1472) and a `throw` of no value
    // (TS1109): syntax errors, which publish no tree and add no error of
    // the lowering's.
    let source = "function main(): number {\n  let t = 0;\n  try { t = 1; }\n  if (t > 0) { throw; }\n  return t;\n}\n";
    let messages: Vec<String> = located(source)
        .into_iter()
        .map(|(_, message)| message)
        .collect();
    assert_eq!(
        messages,
        ["'catch' or 'finally' expected.", "Expression expected."]
    );
    // A `try` an error covers whole is searched for what the walk refuses
    // for its syntax: in its block, its clause's variable and block, its
    // `finally` and a thrown value.
    let source = "function main(): number {\n  let t = 0;\n  for (const z of 5) {\n    try { const k = { get w() { return 1; } }; } catch ({ [({ get v() { return \"a\"; } }).v as \"a\"]: a, b = ({ get x() { return 1; } }).x }) { t = 3; } finally { class L {} }\n    throw new Error(({ get m() { return \"m\"; } }).m);\n  }\n  return t;\n}\n";
    let found = located(source);
    let refused: Vec<(String, String)> = found
        .into_iter()
        .filter(|(_, message)| message.starts_with("this compiler"))
        .collect();
    assert_eq!(
        refused,
        [
            (
                "get w() { return 1; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return \"a\"; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get x() { return 1; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "class L {}".to_string(),
                not_lowered("the class `L` declared below the top level")
            ),
            (
                "get m() { return \"m\"; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
        ]
    );
    // A covered `try`'s clause that reads its variable, or a pattern's
    // names: no error of the lowering's at a read (round 1).
    for statement in [
        "try { t = 1; } catch (e) { const x = e; t = 2; }",
        "try { t = 1; } catch (e) { const g = () => e; t = show(e); }",
        "switch (t) { case 1: try { t = 1; } catch (e) { t = show(e); } }",
    ] {
        let source = format!(
            "function show(u: unknown): number {{ return 1; }}\nfunction main(): number {{\n  let t = 0;\n  for (const z of 5) {{\n    {statement}\n  }}\n  return t;\n}}\n"
        );
        let found = located(&source);
        assert_eq!(found.len(), 1, "{statement}\n{found:#?}");
        assert!(!found[0].1.starts_with("this compiler"), "{found:#?}");
    }
    let source = "function main(): number {\n  let t = 0;\n  for (const z of 5) {\n    try { t = 1; } catch ({ [({ get v() { return \"a\"; } }).v as \"a\"]: a }: any) { const x: number = a; t = x; }\n  }\n  return t;\n}\n";
    let refused: Vec<(String, String)> = located(source)
        .into_iter()
        .filter(|(_, message)| message.starts_with("this compiler"))
        .collect();
    assert_eq!(
        refused,
        [(
            "get v() { return \"a\"; }".to_string(),
            not_lowered("a `GetAccessor`")
        )]
    );
}

#[test]
fn a_thrown_generic_function_is_the_rules_error_alone() {
    // A value that may hold a generic function flowed into the catch
    // variable's `unknown` (`generic_conversions::slot_type`) until row
    // `throw-error-only` (STC0043, PRF-012): a function is no `Error`, so
    // the `throw` is the rule's error alone, its value the placeholder of
    // the error's root (INT-026), and nothing flows into the variable.
    let source = "function id<T>(x: T): T { return x; }\nfunction main(): number {\n  try { throw id; } catch (e: unknown) { return 1; }\n}\n";
    assert_eq!(
        located(source),
        [(
            "id".to_string(),
            "expected `Error`, got `<T>(x: T) => T`".to_string()
        )]
    );
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        body_of(&typed_ast, "main"),
        "{ try { throw null } catch (e: unknown) { return 1 } }"
    );
}

#[test]
fn many_trys_lower_in_linear_time() {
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
            "function f{i}(k: number): number {{ let t = 0; try {{ if (k > 1) throw new Error(\"e\"); t = 1; }} catch (e) {{ if (typeof e === \"string\") t = 2; }} finally {{ t++; }} try {{ t--; }} catch {{ t = 0; }} return t; }}"
        );
    }
    let _ = writeln!(source, "function main(): number {{ return f0(1); }}");
    timed(&source);
    // One `try` of many statements in each part (of no read the flow walk
    // narrows: the pin's flow analysis takes no chain of many more
    // assignments, TS2563).
    let statements = (0..20_000).fold(String::new(), |mut out, i| {
        let _ = write!(out, "g({i}); ");
        out
    });
    timed(&format!(
        "function g(n: number): void {{}}\nfunction main(): number {{ try {{ {statements} }} catch (e) {{ {statements} }} finally {{ {statements} }} return 0; }}"
    ));
    // `try`s nested as deep as a function's blocks may be, in each part.
    let depth = 120;
    for (open, close) in [
        ("try { ", " } catch { }"),
        ("try { } catch (e) { ", " }"),
        ("try { } finally { ", " }"),
    ] {
        timed(&format!(
            "function main(): number {{\n  let t = 0;\n  {}t++;{}\n  return t;\n}}\n",
            open.repeat(depth),
            close.repeat(depth)
        ));
    }
}

#[test]
fn the_tables_are_the_same_in_any_order_of_trys() {
    // The runtime tests and shapes of the catch variables' narrowings come
    // from the set of the script's: the order of the functions decides none.
    let statements = [
        "function a(): number {\n  try { throw new Error(\"a\"); } catch (e: unknown) { if (typeof e === \"string\") return e.length; }\n  return 0;\n}\n",
        "function b(o: RangeError, r: number[]): number {\n  try { throw o; } catch (e: unknown) { if (e === o) return r.length; } finally { r.push(1); }\n  return 1;\n}\n",
        "function c(k: number): number {\n  try { return k; } finally { if (k > 0) { k = 0; } }\n}\n",
        "function d(xs: string[]): number {\n  let t = 0;\n  for (const x of xs) { try { if (x === \"\") continue; t++; } catch { break; } }\n  return t;\n}\n",
    ];
    let tables = |order: &[usize]| {
        let body: String = order.iter().map(|index| statements[*index]).collect();
        let typed_ast = lowered(&body);
        (typed_ast.runtime_type_tests, typed_ast.shapes.len())
    };
    let first = tables(&[0, 1, 2, 3]);
    for order in [[3, 2, 1, 0], [1, 0, 3, 2], [2, 3, 0, 1]] {
        assert_eq!(tables(&order), first, "{order:?}");
    }
}

/// The fewest blocks around the statement `statement` of a function at
/// which the lowering reports the tree's height limit (the scan of
/// `lowering_switches.rs`).
fn height_threshold(statement: &str) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 1_000..1_024 {
        let source = format!(
            "function main(k: number, e: Error): number {{{}{statement}{} return 1; }}",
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
fn each_try_is_as_deep_as_its_tree() {
    // A `const`'s value is a level below its statement. Each block of a
    // `try` (its own, its clause's, its `finally`) is a level below it; a
    // thrown value is a level below its `throw`.
    let plain = height_threshold(" const v = 1; ");
    assert_eq!(
        height_threshold(" try { const v = 1; } catch {} "),
        plain - 2
    );
    assert_eq!(
        height_threshold(" try {} catch (e) { const v = 1; } "),
        plain - 2
    );
    assert_eq!(
        height_threshold(" try {} finally { const v = 1; } "),
        plain - 2
    );
    // (The `if`'s body is a block of the `throw`.)
    assert_eq!(height_threshold(" if (k) throw e; "), plain - 2);
    assert_eq!(height_threshold(" try {} catch {} "), plain);
}

#[test]
fn typed_catch_clauses_are_the_trys_catches_in_order() {
    // Row `typed-multi-catch` (O-96, PRF-012): each clause of its class,
    // in order (the back end binds the first whose class the error is an
    // instance of, and rethrows one no clause binds after the `finally`);
    // its variable of the class, a pattern's names of its members, a
    // catch-all last of `Error`; each block its own scope.
    let source = "class HttpError extends Error { status = 404; }\nfunction f(k: number): string {\n  let r = \"\";\n  try {\n    if (k > 0) throw new HttpError(\"h\");\n  } catch (e: HttpError) {\n    r = r + e.status;\n  } catch ({ message }: TypeError) {\n    r = message;\n  } catch (e) {\n    r = e.message;\n  } finally {\n    r = r + \"!\";\n  }\n  return r;\n}\nfunction main(): string { return f(1); }\n";
    let typed_ast = lowered(source);
    assert_eq!(
        body_of(&typed_ast, "f"),
        "{ let r: string = \"\"; try { if ((k Gt 0)) { throw call(\"h\", undefined) } } \
         catch (e: HttpError) { r = ((r as string) Add <IntrinsicCall>) } \
         catch (#catch_0: TypeError) { let message: string = <Sequence>; { r = message } } \
         catch (e: Error) { r = <FieldAccess> } finally { r = (r Add \"!\") }; return r }"
    );
    // Without a `finally`, and with clauses of no catch-all: an error no
    // clause binds leaves the statement.
    let source = "function f(k: number): number {\n  try { if (k > 0) throw new RangeError(\"r\"); return 0; }\n  catch (e: TypeError) { return 1; }\n  catch (e: SyntaxError) { return 2; }\n}\nfunction main(): number { return f(1); }\n";
    let typed_ast = lowered(source);
    assert_eq!(
        body_of(&typed_ast, "f"),
        "{ try { if ((k Gt 0)) { throw call(\"r\", undefined) }; return 0 } catch (e: TypeError) { return 1 } catch (e: SyntaxError) { return 2 } }"
    );
}

#[test]
fn a_later_catch_clause_is_lowered_as_the_first_is() {
    // Jumps out of it, a closure that reads and writes its variable, a
    // nested `try` of several clauses, at the top level.
    let source = "function f(xs: number[]): number {\n  let t = 0;\n  for (const x of xs) {\n    try { if (x > 0) throw new RangeError(\"r\"); }\n    catch (e: TypeError) { break; }\n    catch (e: RangeError) {\n      const g = (): string => e.message;\n      e = new RangeError(\"s\");\n      t = t + g().length;\n      try { continue; } catch (u: TypeError) { t = 0; } catch (u) { t = 1; }\n    }\n  }\n  return t;\n}\nlet top = 0;\ntry { top = 1; } catch (e: TypeError) { top = 2; } catch (e) { top = 3; }\nfunction main(): number { return f([1]) + top; }\n";
    let typed_ast = lowered(source);
    assert_eq!(
        body_of(&typed_ast, "f"),
        "{ let t: number = 0; for (const x: number of xs) [Array] { try { if ((x Gt 0)) { throw call(\"r\", undefined) } } \
         catch (e: TypeError) { break } \
         catch (e: RangeError) { const g: () => string = () => <FieldAccess>; e = call(\"s\", undefined); \
         t = (t Add <InterfacePropertyAccess>); try { continue } catch (u: TypeError) { t = 0 } catch (u: Error) { t = 1 } } }; return t }"
    );
    let top: Vec<String> = typed_ast
        .top_level_statements
        .iter()
        .map(|id| statement(&typed_ast, *id))
        .collect();
    assert!(
        top.contains(
            &"try { top = 1 } catch (e: TypeError) { top = 2 } catch (e: Error) { top = 3 }"
                .to_string()
        ),
        "{top:#?}"
    );
}

#[test]
fn several_catch_clauses_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // The checker's errors alone (INT-026), and the rule's: an error in a
    // later clause's block, a later clause's annotation of no `Error`
    // class (TS1196), a clause no error reaches (STC0042).
    for (clauses, count) in [
        (
            "catch (e: TypeError) { t = 1; } catch (e: RangeError) { t = bad; }",
            1,
        ),
        (
            "catch (e: TypeError) { t = 1; } catch (e: string) { t = e.length; }",
            1,
        ),
        (
            "catch (e: string) { t = 1; } catch (e: TypeError) { t = e.message.length; }",
            1,
        ),
        ("catch (e) { t = 1; } catch (e: TypeError) { t = 2; }", 1),
        (
            "catch (e: TypeError) { t = 1; } catch (e: TypeError) { t = missing; }",
            2,
        ),
    ] {
        let source = format!(
            "function main(): number {{\n  let t = 0;\n  try {{ t = 3; }} {clauses}\n  return t;\n}}\n"
        );
        let found = located(&source);
        assert!(
            found
                .iter()
                .all(|(_, message)| !message.starts_with("this compiler")),
            "{source}\n{found:#?}"
        );
        assert_eq!(found.len(), count, "{source}\n{found:#?}");
    }
    // A `try` an error covers whole is searched for what the walk refuses
    // for its syntax in every clause, in order.
    let source = "function main(): number {\n  let t = 0;\n  for (const z of 5) {\n    try { t = 1; } catch (e: TypeError) { const k = { get w() { return 1; } }; } catch ({ [({ get v() { return \"a\"; } }).v as \"a\"]: a }: RangeError) { t = 2; } catch (e) { class L {} }\n  }\n  return t;\n}\n";
    let refused: Vec<(String, String)> = located(source)
        .into_iter()
        .filter(|(_, message)| message.starts_with("this compiler"))
        .collect();
    assert_eq!(
        refused,
        [
            (
                "get w() { return 1; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return \"a\"; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "class L {}".to_string(),
                not_lowered("the class `L` declared below the top level")
            ),
        ]
    );
    // Each refused part of a later clause is its own error, the others
    // still lowered.
    let source = "function main(): number {\n  try { class L1 {} } catch (e: TypeError) { class L2 {} } catch (e) { class L3 {} }\n  return 0;\n}\n";
    let messages: Vec<String> = located(source).into_iter().map(|(at, _)| at).collect();
    assert_eq!(messages, ["class L1 {}", "class L2 {}", "class L3 {}"]);
}

#[test]
fn many_catch_clauses_lower_within_a_time_bound() {
    use std::time::{Duration, Instant};
    let mut classes = String::new();
    for i in 0..2_000 {
        let _ = writeln!(classes, "class E{i} extends Error {{ }}");
    }
    let program = |clauses: usize| {
        let mut source = classes.clone();
        source.push_str(
            "function f(k: number): number {\n  try { if (k > 0) throw new E1(\"e\"); return 0; }",
        );
        for i in 0..clauses {
            let _ = write!(
                source,
                " catch (e: E{i}) {{ return e.message.length + {i}; }}"
            );
        }
        source.push_str(" finally { k++; }\n}\nfunction main(): number { return f(1); }\n");
        source
    };
    let timed = |source: &str| {
        let started = Instant::now();
        lowered(source);
        started.elapsed()
    };
    // Against the same classes with one clause, whose check is the pin's
    // own work over them.
    let (spent, control) = (timed(&program(2_000)), timed(&program(1)));
    assert!(
        spent < control * 2 + Duration::from_secs(1),
        "{spent:?} against {control:?}"
    );
}

#[test]
fn a_later_catch_clause_is_as_deep_as_the_first() {
    let plain = height_threshold(" const v = 1; ");
    assert_eq!(
        height_threshold(" try {} catch (e: TypeError) {} catch (e) { const v = 1; } "),
        plain - 2
    );
    assert_eq!(
        height_threshold(" try {} catch (e: TypeError) {} catch (e: RangeError) {} "),
        plain
    );
}
