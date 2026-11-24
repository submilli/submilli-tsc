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
    // value of a type parameter. (Row `throw-error-only`, O-19, PRF-003,
    // rejects one that is no `Error` in `submilli` mode; the pinned back
    // end runs only an `Error`'s, I-286.)
    let source = "function f<T>(k: number, t: T): void {\n  if (k === 0) throw new Error(\"a\");\n  if (k === 1) throw new RangeError(\"r\");\n  if (k === 2) throw \"s\";\n  if (k === 3) throw k;\n  if (k === 4) throw { code: k };\n  if (k === 5) throw undefined;\n  throw t;\n}\nfunction main(): number { f(9, 1); return 0; }\n";
    let typed_ast = lowered(source);
    assert_eq!(
        body_of(&typed_ast, "f"),
        "{ if ((k Eq 0)) { throw call(\"a\", undefined) }; if ((k Eq 1)) { throw call(\"r\", undefined) }; \
         if ((k Eq 2)) { throw \"s\" }; if ((k Eq 3)) { throw (k viewed 3) }; \
         if ((k Eq 4)) { throw <ObjectLiteral> }; if ((k Eq 5)) { throw undefined }; throw t }"
    );
}

#[test]
fn a_try_is_its_block_its_catch_clause_and_its_finally() {
    // The catch variable of the checker's type: `unknown` where it has no
    // annotation (`useUnknownInCatchVariables`, under `strict`) and where
    // it is annotated `unknown`; a clause of no variable binds a
    // temporary of `unknown`; a `try` of a `finally` alone.
    let source = "function f(k: number): number {\n  let t = 0;\n  try {\n    t = 1;\n  } catch (e) {\n    t = 2;\n  } finally {\n    t++;\n  }\n  try { t = 3; } catch { t = 4; }\n  try { t = 5; } catch (e: unknown) { t = 6; }\n  try { t = 7; } finally { t = 8; }\n  return t;\n}\nfunction main(): number { return f(1); }\n";
    let typed_ast = lowered(source);
    assert_eq!(
        body_of(&typed_ast, "f"),
        "{ let t: number = 0; try { t = 1 } catch (e: unknown) { t = 2 } finally { postfix Inc }; \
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
        "try { g = 1; throw call(\"x\", undefined) } catch (e: unknown) { const c: 2 = 2; g = c }"
    );
}

#[test]
fn a_catch_variable_is_read_as_the_checker_types_it() {
    // Narrowed by `typeof` (a view of the read, `narrowing`) and by `===`
    // (an `unknown` compared with an object is TypeScript's `object`
    // there), passed on, captured by a closure, written (an ordinary local, as in
    // TypeScript), and a name of its clause alone: an outer one of the
    // same name is read after it.
    let source = "function show(u: unknown): string { return String(u); }\nfunction f(x: Error): string {\n  const e = \"outer\";\n  let r = \"\";\n  try {\n    throw x;\n  } catch (e) {\n    if (typeof e === \"string\") {\n      r = e;\n    }\n    if (e === x) {\n      r = show(e);\n    }\n    const g = (): unknown => e;\n    e = 1;\n    r = show(g());\n  }\n  return r + e;\n}\nfunction main(): string { return f(new Error(\"m\")); }\n";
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
    // annotation `any` is the type `any`, refused
    // where it is written, a pattern's too.
    let source = "function f(): string {\n  try { throw new Error(\"m\"); } catch ({ message }: any) { return message; }\n}\nfunction main(): string { return f(); }\n";
    assert_eq!(
        located(source),
        [("any".to_string(), not_lowered("the type `any`"))]
    );
    let source = "function f(): number {\n  try { throw 1; } catch ({ [({ get v() { return \"a\"; } }).v as \"a\"]: a }) { return a; }\n}\nfunction main(): number { return f(); }\n";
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
    let source = "function f(): string {\n  try { throw 1; } catch (e: any) { return String(e); }\n}\nfunction main(): string { return f(); }\n";
    assert_eq!(
        located(source),
        [("any".to_string(), not_lowered("the type `any`"))]
    );
    // Each refused part of a `try` is its own error, the others still
    // lowered: its block, its clause's and its `finally`.
    let source = "function main(): number {\n  let t = 0;\n  try { class L1 {} } catch (e) { class L2 {} } finally { class L3 {} }\n  throw (t as any);\n}\n";
    assert_eq!(
        located(source),
        [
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
            ("t as any".to_string(), not_lowered("the type `any`")),
        ]
    );
}

#[test]
fn a_var_of_a_try_read_by_an_earlier_closure_is_the_vars_error_alone() {
    // I-202: a `var` is the function's name wherever it is (row `var`,
    // PRF-001, refused with its statement); a closure's read of it before
    // it, in a `try`'s block, its clause's or its `finally`, is that error's.
    for (statement, var) in [
        ("try { var x = 1; } catch { }", "var x = 1;"),
        ("try { } catch (e) { var x = 1; }", "var x = 1;"),
        ("try { } finally { if (true) { var x = 1; } }", "var x = 1;"),
    ] {
        let source = format!(
            "function f(): number {{\n  const g = (): number => x;\n  {statement}\n  return g();\n}}\nfunction main(): number {{ return f(); }}\n"
        );
        assert_eq!(
            located(&source),
            [(var.to_string(), not_lowered("a `VariableStatement`"))],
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
    let source = "function main(): number {\n  let t = 0;\n  for (const z of 5) {\n    try { var v = 1; } catch ({ [({ get v() { return \"a\"; } }).v as \"a\"]: a, b = (t as any) }) { t = 3; } finally { class L {} }\n    throw (t as any);\n  }\n  return t;\n}\n";
    let found = located(source);
    let refused: Vec<(String, String)> = found
        .into_iter()
        .filter(|(_, message)| message.starts_with("this compiler"))
        .collect();
    assert_eq!(
        refused,
        [
            (
                "var v = 1;".to_string(),
                not_lowered("a `VariableStatement`")
            ),
            (
                "get v() { return \"a\"; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            ("t as any".to_string(), not_lowered("the type `any`")),
            (
                "class L {}".to_string(),
                not_lowered("the class `L` declared below the top level")
            ),
            ("t as any".to_string(), not_lowered("the type `any`")),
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
fn a_thrown_generic_function_flows_into_the_catch_variable() {
    // A value that may hold a generic function flows into the catch
    // variable's `unknown` (`generic_conversions::slot_type`): no
    // conversion, as for any other value held at `unknown`.
    let source = "function id<T>(x: T): T { return x; }\nfunction main(): number {\n  try { throw id; } catch (e) { return 1; }\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        body_of(&typed_ast, "main"),
        "{ try { throw <FunctionRef> } catch (e: unknown) { return 1 } }"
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
        "function a(): number {\n  try { throw new Error(\"a\"); } catch (e) { if (typeof e === \"string\") return e.length; }\n  return 0;\n}\n",
        "function b(o: { r: number[] }): number {\n  try { throw o; } catch (e) { if (e === o) return o.r.length; } finally { o.r.push(1); }\n  return 1;\n}\n",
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
            "function main(k: number): number {{{}{statement}{} return 1; }}",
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
    assert_eq!(height_threshold(" if (k) throw 1; "), plain - 2);
    assert_eq!(height_threshold(" try {} catch {} "), plain);
}
