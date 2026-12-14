//! A pattern's keys and the reads its value decides (INT-060, D-377,
//! D-382), in binding and assignment patterns: a computed key (of one
//! literal type, named; of another, the element it names, held and read
//! as `o[k]` reads it), a read decided by the value (`dispatch`'s chain on
//! the held value: a union with primitives, a type parameter's or a
//! generic intersection's value), a numeric name that is no array index,
//! a defaulted property an object literal lacks, a method read through a
//! pattern (refused where its value is kept, INT-054), and I-290's and
//! I-292's programs; what stays refused with its owner; their bounds. The
//! parity crate runs them through upstream's back end
//! (`tests/lowering/530_*.ts`, `531_*.ts`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExprKind, TypedObjectMember, TypedStmtKind};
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

/// The warning at a suppression directive (row `suppression-directives`).
const WARNING: &str =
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
    if let Some(read) = read_expression(typed_ast, id) {
        return read;
    }
    match &typed.kind {
        TypedExprKind::Number(n) => n.to_string(),
        TypedExprKind::String(s) => format!("{s:?}"),
        TypedExprKind::Boolean(b) => b.to_string(),
        TypedExprKind::Undefined => "undefined".to_string(),
        TypedExprKind::Null => "null".to_string(),
        TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
        TypedExprKind::Binary { op, lhs, rhs } => {
            format!("({} {op:?} {})", child(*lhs), child(*rhs))
        }
        TypedExprKind::Sequence { stmts, result } => format!(
            "{{ {} }} {}",
            stmts
                .iter()
                .map(|id| statement(typed_ast, *id))
                .collect::<Vec<_>>()
                .join("; "),
            child(*result)
        ),
        TypedExprKind::TypeofTag { value, tag } => {
            format!("(typeof {} is {tag:?})", child(*value))
        }
        TypedExprKind::IntrinsicCall { kind, args } => format!(
            "{kind:?}({})",
            args.iter()
                .map(|id| child(*id))
                .collect::<Vec<_>>()
                .join(", ")
        ),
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

/// The reads and the built values of a pattern's statements, rendered;
/// `None` for any other expression.
fn read_expression(typed_ast: &TypedAst, id: ExprId) -> Option<String> {
    let typed = typed_ast.try_expr(id).unwrap();
    let child = |id: ExprId| expression(typed_ast, id);
    Some(match &typed.kind {
        TypedExprKind::FieldAccess { receiver, name, .. }
        | TypedExprKind::InterfacePropertyAccess { receiver, name, .. } => {
            format!("{}.{}", child(*receiver), name.name)
        }
        TypedExprKind::IndexAccess { receiver, index } => {
            format!("{}[{}]", child(*receiver), child(*index))
        }
        TypedExprKind::MethodCall {
            receiver,
            member,
            args,
            ..
        } => format!(
            "{}.{}({})",
            child(*receiver),
            match member {
                submilli_front_end::Member::Named(name) => name.name.clone(),
                other => format!("{other:?}"),
            },
            args.iter()
                .map(|arg| child(*arg))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypedExprKind::TupleLiteral { elements, .. } => format!(
            "[{}]",
            elements
                .iter()
                .map(|element| child(*element))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypedExprKind::ObjectLiteral { members, fields } => format!(
            "{{ {} }}: {}{}",
            members
                .iter()
                .map(|member| match member {
                    TypedObjectMember::Value(value) => child(*value),
                    TypedObjectMember::Spread { source, by_name } => {
                        format!(
                            "...{}{}",
                            child(*source),
                            if *by_name { " by name" } else { "" }
                        )
                    }
                    computed @ TypedObjectMember::Computed { .. } => format!("{computed:?}"),
                })
                .collect::<Vec<_>>()
                .join(", "),
            typed.ty,
            if fields.is_empty() { "" } else { " (fields)" }
        ),
        TypedExprKind::GlobalRef { name, .. } => name.name.clone(),
        _ => return None,
    })
}

/// The statements of the top level, rendered.
fn top_level(typed_ast: &TypedAst) -> Vec<String> {
    typed_ast
        .top_level_statements
        .iter()
        .map(|id| statement(typed_ast, *id))
        .collect()
}

#[test]
fn a_computed_key_of_one_literal_type_reads_its_property_after_the_key() {
    // The key evaluated first, held for its effect (a literal is not), and
    // the property it names read as a key written so reads it.
    let source = "function f(o: { a: number; b: string }, g: () => \"a\"): number {\n  const k = \"b\";\n  const { [k]: b, [g()]: a, [\"a\"]: c } = o;\n  return a + c + b.length;\n}\nfunction main(): number { return f({ a: 1, b: \"s\" }, () => \"a\"); }\n";
    assert_eq!(
        body_of(&lowered(source), "f"),
        "{ const k: \"b\" = \"b\"; const #pattern_0: { a: number; b: string } = o; const #pattern_1: \"b\" = k; \
         const b: string = #pattern_0.b; const #pattern_2: \"a\" = <CallClosure>; const a: number = #pattern_0.a; \
         const c: number = #pattern_0.a; return ((a Add c) Add b.length) }"
    );
    // An object rest leaves the name out.
    let source = "function f(o: { a: number; b: number; c: number }): number {\n  const k = \"a\";\n  const { [k]: a, ...rest } = o;\n  return a + rest.b;\n}\nfunction main(): number { return 0; }\n";
    assert!(
        body_of(&lowered(source), "f")
            .contains("const rest: { b: number; c: number } = { ...#pattern_0 by name }"),
    );
}

#[test]
fn a_computed_key_of_another_type_reads_the_element_it_names() {
    // Held, then the element by its name (a number by ToString) of an
    // object, by its index of an array (a string's canonical number); with
    // a default where the element's type has no `undefined`, tested by `in`.
    let source = "function f(r: Record<string, number>, k: string, n: number, xs: number[], t: `${number}`): number {\n  const { [k]: a, [n]: b = 2 } = r;\n  const { [n]: c, [t]: d, [n + 1]: e = 3 } = xs;\n  return a + b + c + d + e;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    for expected in [
        "const #pattern_1: string = k; const a: number | undefined = #pattern_0[#pattern_1];",
        "const #pattern_2: number = n; const #pattern_3: number | undefined = ((ToString(#pattern_2) In #pattern_0) ? #pattern_0[ToString(#pattern_2)] : undefined);",
        "const #pattern_5: number = n; const c: number | undefined = #pattern_4[#pattern_5];",
        "const #pattern_6: `${number}` = t; const d: number | undefined = #pattern_4[{ const #key_7: string = #pattern_6 }",
        "((ToString(#pattern_8) In #pattern_4) ? #pattern_4[#pattern_8] : undefined)",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
}

#[test]
fn a_computed_key_of_a_generic_or_a_union_value_reads_as_its_element_access_does() {
    // A type parameter's value by the key's name, as it is (`keyed`'s
    // generic element); a union whose values read elements in two ways,
    // `dispatch`'s chain over the held value, each branch by the key.
    let source = "function f<T extends Record<string, number>>(t: T, k: string, u: string | string[], i: number): number {\n  const { [k]: b } = t;\n  let c = 0;\n  ({ [k]: c } = t);\n  const { [i]: s } = u;\n  return b + c + s.length;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    for expected in [
        "const #pattern_1: string = k; const b: number | undefined = #pattern_0[#pattern_1];",
        "const #pattern_3: string = k; c = #pattern_2[#pattern_3]",
        "const s: string | undefined = { const #member_6: string | string[] = #pattern_4 } ((typeof #member_6 is String) ? (#member_6 as string)[#pattern_5] : (#member_6 as string[])[#pattern_5]);",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
}

#[test]
fn an_assignment_patterns_computed_key_runs_before_its_target_and_its_read() {
    // JavaScript evaluates the key, then the target's reference, then the
    // read and its default.
    let source = "function f(src: Record<string, number>, o: { p: number }, key: (n: string) => string): number {\n  let a = 0;\n  ({ [key(\"x\")]: o.p, [key(\"y\")]: a = 1 } = src);\n  return a;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    let key = body
        .find("const #pattern_1: string = <CallClosure>")
        .expect(&body);
    let target = body.find("const #object_2").expect(&body);
    let read = body.find("#pattern_0[#pattern_1]").expect(&body);
    assert!(key < target && target < read, "{body}");
}

#[test]
fn a_read_the_value_decides_is_dispatched_on_the_held_value() {
    // `dispatch`'s chain over the held value: a union with a primitive, an
    // object type a string is a value of (D-234), a type parameter's value
    // through its bound; in an assignment pattern too.
    let source = "function f(w: string | string[], t: { length: number }): number {\n  const { length } = w;\n  const { length: n } = t;\n  return length + n;\n}\nfunction main(): number { return f(\"ab\", [1]); }\n";
    assert_eq!(
        body_of(&lowered(source), "f"),
        "{ const #pattern_0: string | string[] = w; const length: number = { const #member_1: string | string[] = #pattern_0 } \
         ((typeof #member_1 is String) ? (#member_1 as string).length : (#member_1 as string[]).length); \
         const #pattern_2: { length: number } = t; const n: number = { const #member_3: { length: number } = #pattern_2 } \
         ((typeof #member_3 is String) ? (#member_3 as string).length : (#member_3 as { length: number }).length); return (length Add n) }"
    );
    let source = "function f<T extends { a: number }>(t: T): number {\n  const { a } = t;\n  let b = 0;\n  ({ a: b } = t);\n  return a + b;\n}\nfunction main(): number { return f({ a: 1 }); }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("const a: number = { const #member_1: T = #pattern_0 } (#member_1 as T & { a: number }).a;")
            && body.contains("b = { const #member_3: T = #pattern_2 } (#member_3 as T & { a: number }).a"),
        "{body}"
    );
}

#[test]
fn a_numeric_name_that_is_no_array_index_reads_no_element() {
    // `"-1"` and `"1.5"` name no element of an array or a tuple (row
    // `array-out-of-range`): a default is the value; without one, the
    // element at that number, as `xs["1.5"]` reads it (row
    // `missing-value`).
    let source = "function f(xs: number[], t: [number, number]): number {\n  const { \"-1\": m = 5, \"1.5\": h } = xs;\n  const { \"-1\": q = 8 } = t;\n  let z = 0;\n  ({ \"-1\": z = 3 } = xs);\n  return m + h + q + z;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    for expected in [
        "const m: number = 5; const h: number | undefined = #pattern_0[1.5];",
        "const q: number = 8;",
        "z = 3",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
}

#[test]
fn a_defaulted_property_an_object_literal_lacks_is_its_default() {
    // TypeScript reads it as `undefined` of the literal's own type
    // (`AllowMissing`); a widened value of it has no such property, the
    // pin's TS2339, which is the one error.
    let source = "function f(): number {\n  const { b = 2 } = {};\n  let d = 0;\n  ({ d = 3 } = {});\n  const { e = 4, g } = { g: 1 };\n  return b + d + e + g;\n}\nconst { top = 10 } = {};\nfunction main(): number { return f() + top; }\n";
    let typed_ast = lowered(source);
    let body = body_of(&typed_ast, "f");
    for expected in [
        "const b: 2 = 2;",
        "d = 3",
        "const e: 4 = 4; const g: number = #pattern_3.g;",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
    assert!(top_level(&typed_ast).contains(&"top = 10".to_string()));
    let source = "function f(): number {\n  const v = {};\n  const { c = 2 } = v;\n  return c;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [(
            "c".to_string(),
            "Property 'c' does not exist on type '{}'.".to_string()
        )]
    );
}

#[test]
fn a_method_read_through_a_pattern_is_its_function_where_its_object_holds_it() {
    // A method of the script's interface is the function its object holds,
    // read by name; one read off a built-in's prototype keeps
    // JavaScript's unbound method, refused as its plain read is where its
    // value is kept (INT-054), with the repair.
    let source = "interface I { m(): number; v: number }\nfunction f(i: I): number {\n  const { m, v } = i;\n  return m() + v;\n}\nfunction main(): number { return f({ m: () => 1, v: 2 }); }\n";
    assert!(body_of(&lowered(source), "f").contains("const m: () => number = #pattern_0.m;"));
    let source = "function f(xs: number[]): boolean {\n  const { includes } = xs;\n  return includes(1);\n}\nfunction main(): number { return 0; }\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        not_lowered("the method `includes` of a value of the type `number[]` read as a value")
    );
    assert!(
        diagnostics[0].notes[0]
            .1
            .contains("(the operator's decision on CD-020, owner EXT-001)")
    );
}

#[test]
fn what_of_a_patterns_keys_and_reads_stays_refused_is_refused_with_its_owner() {
    // A key of `never` lowers (no run reaches it), and so does a computed
    // key of no literal type of a union of objects that read elements in
    // two ways (told apart by `Array.isArray`, as `u[i]`, since INT-120:
    // parity script 835); a read objects take as a method and a field
    // (INT-131); a defaulted element
    // of an object literal by a key of no literal type, which TypeScript
    // reads as `undefined` (row `literal-computed-key`, `Proposed`,
    // PRF-007). Each one error. (A default of a string's element by a
    // key, an object rest beside a key of literals and a default of a
    // read through an index signature the value decides lower since
    // INT-061: `lowering_pattern_rests`.)
    let source = "function f(o: Record<string, number>, n: never, u: number[] | Record<number, number>, w: number[] | { push: number }, i: number): number {\n  const { [n]: a } = o;\n  const { [i]: c } = u;\n  const { push } = w;\n  const { [i]: lit = 1 } = { a: 1, 1: 2 };\n  return 0;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [
            (
                "push".to_string(),
                not_lowered(
                    "the read of `push` in a pattern, of a value of the type `number[] | { push: number; }`"
                )
            ),
            (
                "[i]".to_string(),
                not_lowered(
                    "a defaulted element by a key of the type `number` of the object literal `{ a: number; 1: number; }`, which TypeScript reads as `undefined`"
                )
            ),
        ]
    );
}

#[test]
fn a_patterns_key_in_a_program_with_errors_adds_no_error_of_the_lowerings() {
    // A key the checker rejects (TS2464) covers its element; a key's
    // construct the walk refuses for its syntax is reported beside an
    // error that covers the statement.
    let source = "function f(r: Record<string, number>, o: object): number {\n  const { [o]: v } = r;\n  const { [(({ get v() { return \"a\"; } }).v)]: w } = nowhere;\n  return v;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [
            (
                "[o]".to_string(),
                "A computed property name must be of type 'string', 'number', 'symbol', or 'any'."
                    .to_string()
            ),
            (
                "o".to_string(),
                "Type 'object' cannot be used as an index type.".to_string()
            ),
            (
                "nowhere".to_string(),
                "Cannot find name 'nowhere'.".to_string()
            ),
            (
                "get v() { return \"a\"; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
        ]
    );
}

#[test]
fn i_290s_and_i_292s_programs() {
    // I-290: a default of an unannotated array pattern that reads an
    // earlier name of it lowers (no longer reproduced at INT-060's base).
    for source in [
        "function f(xs: number[]): number {\n  const [a, d = a + 1] = xs;\n  return d;\n}\nfunction main(): number { return f([4]); }\n",
        "const xs: number[] = [1];\nconst [a, d = a + 1] = xs;\nfunction main(): number { return d; }\n",
        "function f(xs: number[]): number {\n  let a = 0, d = 0;\n  [a, d = a + 1] = xs;\n  return d;\n}\nfunction main(): number { return f([4]); }\n",
    ] {
        lowered(source);
    }
    // I-292: a plain function default of an element of an array of generic
    // functions flows into the name (of the union TypeScript reduces to
    // the plain type), not its contextual type: no STC0036 at the default.
    // The element's read into that plain type is D-339's fail-safe
    // (I-293, INT-047).
    let source = "function f(xs: (<T>(x: T) => T)[]): number {\n  const [h = (x: number) => x] = xs;\n  return h(3);\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [(
            "h = (x: number) => x".to_string(),
            not_lowered(
                "a value of the type `<T>(x: T) => T`, which may hold a generic function, flowing into a pattern's name"
            )
        )]
    );
}

#[test]
fn wide_patterns_of_keys_and_decided_reads_lower_in_bounded_work() {
    // Many computed keys of a record and many reads decided by the value:
    // the lowering's work grows with the pattern. (A type parameter's
    // value is viewed through its bound at each read, the bound written
    // out there, as a plain read of it is: D-204's copies, HRD-002.)
    let wide = |count: usize| {
        let keys: Vec<String> = (0..count).map(|i| format!("[k{i}]: a{i}")).collect();
        let parameters: Vec<String> = (0..count).map(|i| format!("k{i}: string")).collect();
        let reads: Vec<String> = (0..count).map(|i| format!("length: b{i}")).collect();
        format!(
            "function f(r: Record<string, number>, {parameters}): number {{\n  const {{ {keys} }} = r;\n  return a0;\n}}\nfunction g(w: string | string[]): number {{\n  const {{ {reads} }} = w;\n  return b0;\n}}\nfunction main(): number {{ return 0; }}\n",
            parameters = parameters.join(", "),
            keys = keys.join(", "),
            reads = reads.join(", "),
        )
    };
    let time = |count: usize| {
        let source = wide(count);
        let started = std::time::Instant::now();
        lowered(&source);
        started.elapsed()
    };
    let small = time(500);
    let large = time(2_000);
    assert!(large < small * 12, "{small:?} {large:?}");
}
#[test]
fn a_numeric_name_of_a_value_read_by_index_is_its_element_access() {
    // Of a string (no element at a name that is no array index), and of a
    // union of a string and an array, or a bound that is one (`keyed`'s
    // groups, by the name's number): as `s["1.5"]` and `w[1]` read it,
    // not as a property of an index signature (review round 1).
    let source = "function f(s: string, w: string | string[]): string {\n  const { \"-1\": a = \"q\", \"1.5\": b } = s;\n  const { \"1\": c } = w;\n  let d = \"\";\n  ({ \"0\": d } = w);\n  return a + b + c + d;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    for expected in [
        "const a: string = \"q\"; const b: string | undefined = #pattern_0[1.5];",
        "const c: string | undefined = { const #member_2: string | string[] = #pattern_1 } ((typeof #member_2 is String) ? (#member_2 as string)[1] : (#member_2 as string[])[1]);",
        "d = { const #member_4: string | string[] = #pattern_3 } ((typeof #member_4 is String) ? (#member_4 as string)[0] : (#member_4 as string[])[0])",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
    let source = "function f<S extends string, T extends number[]>(s: S, t: T, i: number): number {\n  const { \"-1\": c = \"d\" } = s;\n  const { [i]: v } = t;\n  return c.length + v;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    for expected in [
        "const c: string = \"d\";",
        "const v: number | undefined = { const #member_3: T = #pattern_1 } (#member_3 as T & number[])[#pattern_2];",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
}

#[test]
fn a_generic_key_and_a_union_of_literal_keys_read_their_elements() {
    // A key of a type parameter reads by its name as `t[k]` does (review
    // round 1: it was refused as a key of no string's or number's type);
    // a union of literal keys of an object literal is read by each
    // literal's property (TypeScript distributes it), tested by `in`.
    let source = "function f<T, K extends keyof T>(t: T, k: K, l: \"a\" | \"b\"): number {\n  const { [k]: v } = t;\n  const { [l]: w = 0 } = { a: 1, b: 2 };\n  return w;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    for expected in [
        "const v: T[K] = #pattern_0[ToString(#pattern_1)];",
        "((#pattern_3 In #pattern_2) ? #pattern_2[#pattern_3] : undefined)",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
}

#[test]
fn a_name_every_object_inherits_is_no_literals_missing_property() {
    // `__proto__` and the members of `Object.prototype` the checker's
    // `Object` does not declare (the prelude's `hasOwnProperty`): TypeScript
    // reads `undefined`, JavaScript the inherited member (row
    // `literal-inherited-member`, `Proposed`, PRF-007; review round 1).
    for name in ["__proto__", "hasOwnProperty", "__defineGetter__"] {
        let source = format!(
            "function main(): number {{\n  const {{ {name}: p = 3 }} = {{}};\n  return 0;\n}}\n"
        );
        assert_eq!(
            located(&source),
            [(
                format!("{name}: p = 3"),
                not_lowered(&format!(
                    "a defaulted `{name}` of the object literal `{{}}`, which TypeScript reads as `undefined` and JavaScript reads from `Object.prototype`"
                ))
            )]
        );
    }
}

#[test]
fn a_computed_keys_guards_in_programs_with_errors_and_under_a_directive() {
    // A key the checker could not type beside an object rest is its error
    // alone (review round 1); a read the pin rejects under a directive is
    // the pin's error, which a directive does not hide (row
    // `suppression-directives`) and which covers the read, with the
    // directive's warning. (A key that may name a member of an array
    // lowers since INT-061: `lowering_pattern_rests`.)
    let source = "function f(r: { a: number; b: number }): number {\n  const { [nowhere]: v, ...rest } = r;\n  return 0;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [
            (
                "nowhere".to_string(),
                "Cannot find name 'nowhere'.".to_string()
            ),
            (
                "nowhere".to_string(),
                "Type 'any' cannot be used as an index type.".to_string()
            ),
        ]
    );
    let source = "function f(xs: number[], k: string): number {\n  // @ts-ignore\n  const { [k]: v } = xs;\n  return 0;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [
            (
                "k".to_string(),
                "Type 'number[]' has no matching index signature for type 'string'.".to_string()
            ),
            ("// @ts-ignore".to_string(), WARNING.to_string()),
        ]
    );
}

#[test]
fn a_literals_spread_or_an_inherited_name_by_any_key_is_refused_for_its_row() {
    // A literal with a spread, whose value may hold the property TypeScript
    // reads as `undefined` (row `literal-spread-member`), and a key of
    // literals that names an inherited member (row
    // `literal-inherited-member`), in either kind of pattern (review round
    // 2); a key of literals each a missing property's, and a branded key,
    // lower.
    let spread = |name: &str| {
        not_lowered(&format!(
            "a defaulted `{name}` of the object literal `{{ a: number; }}`, which TypeScript reads as `undefined` and its spread may hold"
        ))
    };
    let inherited = |name: &str| {
        not_lowered(&format!(
            "a defaulted `{name}` of the object literal `{{ a: number; }}`, which TypeScript reads as `undefined` and JavaScript reads from `Object.prototype`"
        ))
    };
    let source = "function f(x: { a: number }, l: \"a\" | \"b\", p: \"a\" | \"__proto__\"): number {\n  const { b = 2 } = { ...x };\n  let c = 0;\n  ({ c = 3 } = { ...x });\n  const { [l]: w = 0 } = { ...x };\n  const { [p]: q = 0 } = { a: 1 };\n  let r = 0;\n  ({ [p]: r = 0 } = { a: 1 });\n  return 0;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [
            ("b = 2".to_string(), spread("b")),
            ("c = 3".to_string(), spread("c")),
            ("[l]".to_string(), spread("b")),
            ("[p]".to_string(), inherited("__proto__")),
            ("[p]".to_string(), inherited("__proto__")),
        ]
    );
    let source = "type Id = string & { readonly __brand?: \"id\" };\nfunction f(l: \"a\" | \"b\", r: Record<string, number>, k: Id): number {\n  const { [l]: w = 0 } = { a: 1 };\n  const { [k]: v } = r;\n  return w + v;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("const v: number | undefined = #pattern_3[#pattern_4];"),
        "{body}"
    );
}

#[test]
fn the_guards_of_a_read_by_index_decided_by_the_value() {
    // In `dispatch`'s chain over a union's values (review round 2): a
    // numeric name of objects that read elements in two ways, the arrays
    // told apart by `Array.isArray` (refused until INT-120; parity script
    // 835). (A key that may name a member and a default of a numeric
    // name's element lower since INT-061: `lowering_pattern_rests`.)
    let source = "function f(w: string[] | Record<number, string>): string {\n  const { \"1\": c } = w;\n  return `${c}`;\n}\nfunction main(): number { return 0; }\n";
    assert!(located(source).is_empty());
    let body = body_of(&lowered(source), "f");
    assert!(body.contains("isArray"), "{body}");
}
#[test]
fn a_primitive_generic_intersections_value_is_held_as_it_is_in_its_dispatch() {
    // `T & { e?: number }`, `T extends string`: a string at run time, held
    // as it is and viewed through its constraint where a group reads
    // through it (`hold_pattern_receiver`, as a written receiver); its
    // brand's member is JavaScript's `undefined` (round 3).
    let source = "function f<T extends string>(t: T & { e?: number }): number {\n  const { e = 1 } = t;\n  let g: number | undefined = 0;\n  ({ e: g } = t);\n  return e + (g === undefined ? 10 : g);\n}\nfunction main(): number { return f(\"abc\"); }\n";
    let body = body_of(&lowered(source), "f");
    for expected in [
        "const #pattern_2: number | undefined = { const #member_1: T & { e?: number } = #pattern_0 } undefined;",
        "g = { const #member_4: T & { e?: number } = #pattern_3 } undefined",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
}

#[test]
fn a_key_the_pin_rejects_under_a_directive_and_a_default_of_a_value_a_string_may_be() {
    // A key of no string's or number's type is the pin's TS2464 and
    // TS2538, which a directive does not hide (row
    // `suppression-directives`) and which cover the read, in either kind of
    // pattern (round 3), with each directive's warning.
    let source = "function f(xs: number[], k: boolean, o: { [n: number]: string }, i: number): number {\n  let w = 0;\n  let e = \"\";\n  // @ts-ignore\n  const { [k]: v } = xs;\n  // @ts-ignore\n  ({ [k]: w } = xs);\n  const { [i]: c = \"d\" } = o;\n  ({ [i]: e = \"e\" } = o);\n  return 1;\n}\nfunction main(): number { return 0; }\n";
    let computed = (
        "[k]".to_string(),
        "A computed property name must be of type 'string', 'number', 'symbol', or 'any'."
            .to_string(),
    );
    let index = (
        "k".to_string(),
        "Type 'boolean' cannot be used as an index type.".to_string(),
    );
    let warning = ("// @ts-ignore".to_string(), WARNING.to_string());
    // (The default lowers since INT-061: `lowering_pattern_rests`.)
    assert_eq!(
        located(source),
        [
            computed.clone(),
            index.clone(),
            computed,
            index,
            warning.clone(),
            warning
        ]
    );
}

#[test]
fn a_union_key_and_a_rejected_key_beside_a_rest() {
    // A key of a union of a string's and a number's types reads its
    // element (each member by TypeScript's kind test; round 4); a key the
    // pin rejects (TS2464) beside an object rest is its error alone.
    let source = "function f(r: Record<string, number>, k: string | number, xs: number[], j: 0 | \"1\" | number): number {\n  const { [k]: w } = r;\n  const { [j]: z } = xs;\n  return w + z;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("const w: number | undefined = #pattern_0[ToString(#pattern_1)];"),
        "{body}"
    );
    let source = "function f(r: { a: number; b: number }, o: object): number {\n  const { [o]: q, ...rest } = r;\n  return 0;\n}\nfunction main(): number { return 0; }\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("cannot lower")),
        "{found:#?}"
    );
    assert!(!found.is_empty());
}
