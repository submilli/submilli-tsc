//! A pattern's iteration and rests (INT-061, D-377, D-383, D-387 to
//! D-393), in binding and assignment patterns: an array pattern of
//! another iterable iterated a step at a time where something runs
//! between its steps (a default at any depth, an assignment's property or
//! element target, a hole's step, the rest's steps), a rest of a tuple
//! with optional elements or of a union, an object rest of a union, of a
//! record and of a type parameter's value, a rest beside a computed key
//! of literal types, a defaulted read by index of a value that may be a
//! primitive or that several groups or a bound read, a key that may name
//! a member, I-290's generic-call form; what stays refused with its owner;
//! programs with errors; their bounds. The parity crate runs them through
//! upstream's back end (`tests/lowering/532_*.ts` to `535_*.ts`).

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
fn a_default_between_an_iterators_steps_takes_each_step_before_it() {
    // The iterator held, an array of the steps' values; each element (a
    // hole too) takes its step, `next()` into the array, before its read
    // by index; the rest takes the steps left in a loop (D-387).
    let source = "function f(s: Set<number>): number {\n  const [, b = 1, ...r] = s;\n  return b + r.length;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    let expected = [
        "const #pattern_1: Iterator<number> = #pattern_0.iterator();",
        "const #pattern_2: number[] = []: number[];",
        "{ const #pattern_3: IteratorResult<number> = #pattern_1.submilli:prelude#Iterator#next(): IteratorResult<number>; if (#pattern_3.done) {  } else { #pattern_2.push([(#pattern_3 viewed IteratorYieldResult<number>).value]: number[]) } };",
        "const #pattern_5: number | undefined = ((1 Lt #pattern_2.length) ? #pattern_2[1] : undefined);",
        "while (true) { const #pattern_6: IteratorResult<number> = #pattern_1.submilli:prelude#Iterator#next(): IteratorResult<number>; if (#pattern_6.done) { break } else {",
        "const r: number[] = #pattern_2.slice(2, inf);",
    ];
    let mut from = 0;
    for part in expected {
        let found = body[from..].find(part).map(|at| at + from);
        assert!(found.is_some(), "{part}\n{body}");
        from = found.unwrap_or(from);
    }
    // Two steps before `b`'s read: the hole's and its own.
    assert_eq!(body.matches("#Iterator#next()").count(), 3, "{body}");
    // Nothing between the steps: the value collected first, as before.
    let source = "function f(s: Set<number>): number {\n  const [a, b] = s;\n  return a + b;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    assert!(!body.contains(".iterator()"), "{body}");
}

#[test]
fn an_interfaces_value_takes_only_its_patterns_steps() {
    // The iterator of an `Iterable`'s value (and of a union holding one,
    // a type parameter's of its bound) may be the program's own `next()`,
    // which a collection would run to its end (an endless one forever):
    // the pattern takes its steps alone, with nothing between them too
    // (PRF-012). A class of the global scope's iterator is the host's:
    // collected first, as before.
    let source = "function f(it: Iterable<number>): number {\n  const [a, b] = it;\n  return a + b;\n}\nfunction g(it: Iterable<number> | number[]): number {\n  const [a] = it;\n  return a;\n}\nfunction h(s: Set<number>): number {\n  const [a] = s;\n  return a;\n}\nfunction k(it: Iterable<number>): number {\n  let a = 0;\n  [a] = it;\n  return a;\n}\nfunction q<T extends Iterable<number> | number[]>(it: T): number {\n  const [a] = it;\n  return a;\n}\nfunction main(): number { return 0; }\n";
    let typed_ast = lowered(source);
    for (name, steps) in [("f", 2), ("g", 1), ("k", 1), ("q", 1)] {
        let body = body_of(&typed_ast, name);
        assert!(body.contains(".iterator()"), "{name}: {body}");
        assert_eq!(
            body.matches("#Iterator#next()").count(),
            steps,
            "{name}: {body}"
        );
    }
    let body = body_of(&typed_ast, "h");
    assert!(!body.contains(".iterator()"), "{body}");
}

#[test]
fn an_iterations_steps_in_each_place_a_pattern_declares() {
    // At the top level (its steps top-level statements in their place),
    // in a parameter's prologue (its steps no initialization), a
    // `for…of`'s head, an assignment used as a value, a nested pattern, a
    // type parameter's value through its bound, a union through the
    // prelude's `Iterable` (D-387).
    let source = "const top = new Set<number | undefined>([undefined]);\nconst [ta = 0, tb] = top;\nfunction p([a = 1, b = 2]: Set<number | undefined>): number {\n  return a + b;\n}\nfunction h(sets: Set<number>[]): number {\n  let t = 0;\n  for (const [a = 0] of sets) {\n    t += a;\n  }\n  return t;\n}\nfunction v(s: Set<string>): number {\n  let a = \"\";\n  let b = \"\";\n  const r = ([a, b = \"d\"] = s);\n  return r.size;\n}\nfunction n(s: Set<number[]>): number {\n  const [[x = 4]] = s;\n  return x;\n}\nfunction g<S extends Set<number>>(s: S): number {\n  const [a = 1] = s;\n  return a;\n}\nfunction u(s: Set<number> | Map<number, number>): number {\n  const [a = 1] = s;\n  return 0;\n}\nfunction main(): number { return ta + (tb ?? 0); }\n";
    let typed_ast = lowered(source);
    let top = top_level(&typed_ast).join("; ");
    assert!(top.contains(".iterator()"), "{top}");
    assert!(top.contains("#Iterator#next()"), "{top}");
    for name in ["p", "h", "v", "n", "g", "u"] {
        let body = body_of(&typed_ast, name);
        assert!(body.contains("#Iterator#next()"), "{name}: {body}");
    }
    assert!(
        body_of(&typed_ast, "g").contains("(#pattern_"),
        "the bound's view"
    );
    // (The union's iterator is the prelude's `Iterable#iterator`: parity
    // `535_*.ts`, which runs since `465e9495`, SUB-2456.)
    assert!(
        body_of(&typed_ast, "u").contains("Iterator<number | [number, number]> = #pattern_"),
        "{}",
        body_of(&typed_ast, "u")
    );
}

#[test]
fn a_rest_of_an_optional_tuple_or_a_union_is_its_slice_viewed_as_the_rest() {
    // D-388: an array of the value's elements from the position, viewed as
    // TypeScript's rest type.
    let source = "function f(t: [number, string?], u: number[] | string[]): number {\n  const [a, ...r] = t;\n  const [, ...q] = u;\n  return a + r.length + q.length;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    for expected in [
        "const #pattern_1: (number | string | undefined)[] = #pattern_0.slice(1, inf); const r: [(string | undefined)?] = (#pattern_1 viewed [(string | undefined)?]);",
        ".slice(1, inf)",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
    assert!(
        body.contains("const q: (number | string)[]")
            || body.contains("const q: (string | number)[]"),
        "{body}"
    );
}

#[test]
fn an_object_rest_of_a_union_a_record_or_a_type_parameters_value() {
    // D-389, D-394: one literal that copies by name; a record's index
    // signature kept; a union's and a generic rest built as `{}` and viewed
    // as TypeScript's type, every run-time field copied (no field checked).
    let source = "function f(u: { a: number; b: number } | { a: number; c: string }, r: Record<string, number>): number {\n  const { a, ...rest } = u;\n  const { x, ...others } = r;\n  return a + x;\n}\nfunction g<T extends { a: number; b: number }>(t: T): number {\n  const { a, ...rest } = t;\n  return a;\n}\nfunction main(): number { return 0; }\n";
    let typed_ast = lowered(source);
    let body = body_of(&typed_ast, "f");
    for expected in [
        "const rest: { b: number } | { c: string } = ({ ...#pattern_0 by name }: {} as { b: number } | { c: string });",
        "const others: { [key: string]: number } = { ...#pattern_1 by name }: { [key: string]: number };",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
    assert!(
        typed_ast
            .spread_mask_fields
            .values()
            .all(std::collections::BTreeMap::is_empty),
        "{:?}",
        typed_ast.spread_mask_fields
    );
    assert!(
        typed_ast
            .spread_omitted_fields
            .values()
            .all(|omitted| omitted.len() == 1),
        "{:?}",
        typed_ast.spread_omitted_fields
    );
    let body = body_of(&typed_ast, "g");
    assert!(body.contains("({ ...#pattern_2 by name }: {} as"), "{body}");
}
#[test]
fn an_object_rest_beside_a_key_of_literals_leaves_out_its_run_time_name() {
    // D-389: a `Ternary` on the key's value, one literal each, each its own
    // name left out (`spread_omitted_fields`); a number literal by its
    // name, in either kind of pattern.
    let source = "function f(o: { a: number; b: number; c: number }, k: \"a\" | \"b\", t: { 0: string; 1: string }, n: 0 | 1): number {\n  const { [k]: v, ...rest } = o;\n  let m = \"\";\n  let others: {} = {};\n  ({ [n]: m, ...others } = t);\n  return v;\n}\nfunction main(): number { return 0; }\n";
    let typed_ast = lowered(source);
    let body = body_of(&typed_ast, "f");
    for expected in [
        "(#pattern_1 Eq \"a\") ? { ...#pattern_0 by name }",
        "Eq 0) ? {",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
    let mut omitted: Vec<Vec<String>> = typed_ast
        .spread_omitted_fields
        .values()
        .map(|names| names.iter().cloned().collect())
        .collect();
    omitted.sort();
    assert_eq!(
        omitted,
        [
            vec!["0".to_string()],
            vec!["1".to_string()],
            vec!["a".to_string()],
            vec!["b".to_string()],
        ]
    );
}

#[test]
fn a_default_by_index_of_a_value_that_may_be_a_primitive_tests_its_presence() {
    // D-390: of a string, `Number.isInteger(i) && 0 <= i ? s.at(i) :
    // undefined`; of a union of a string and an array, in each branch; of
    // an object type a string is a value of, `in` in the objects' branch.
    let source = "function f(s: string, i: number, w: string | string[], o: { [n: number]: string }): string {\n  const { [i]: c = \"z\" } = s;\n  const { \"0\": z = \"d\" } = w;\n  const { [i]: e = \"e\" } = o;\n  return c + z + e;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    for expected in [
        "((Number.submilli:prelude#NumberConstructor#isInteger(#pattern_1): boolean And (0 Le #pattern_1)) ? #pattern_0.submilli:prelude#String#at(#pattern_1): string | undefined : undefined)",
        "#String#at(0)",
        "#Array#at(0)",
        "In #pattern_",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
}

#[test]
fn a_default_through_an_index_signature_the_value_decides_is_tested_in_its_branch() {
    // D-390: the `in` test of the held value inside the objects' branch.
    let source = "function f(v: string | Record<string, number>): number {\n  const { length = 1 } = v;\n  let n = 0;\n  ({ length: n = 2 } = v);\n  return length + n;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("((typeof #member_1 is String) ? (#member_1 as string).length : ((\"length\" In #pattern_0) ? (#member_1 as { [key: string]: number }).length : undefined))"),
        "{body}"
    );
}

#[test]
fn a_key_that_may_name_a_member_reads_by_its_value() {
    // D-391: as `xs[k]` reads it, the key's value picks the read: each
    // literal that names a member, the read of a key written so; else the
    // element by the key (only the members' literals tested, R1); a
    // generic key by its constraint's literals.
    let source = "function f(xs: string[], k: \"length\" | \"0\", j: \"length\" | number): string {\n  const { [k]: v } = xs;\n  const { [j]: w = 9 } = xs;\n  return `${v}${w}`;\n}\nfunction g<K extends \"length\" | \"0\">(xs: string[], k: K): string {\n  const { [k]: v } = xs;\n  return String(v);\n}\nfunction main(): number { return 0; }\n";
    let typed_ast = lowered(source);
    let body = body_of(&typed_ast, "f");
    for expected in [
        "const v: number | string | undefined = ((#pattern_1 Eq \"length\") ? #pattern_0.length : #pattern_0[",
        "((#pattern_4 Eq \"length\") ? #pattern_3.length : ((ToString(#pattern_4) In #pattern_3) ? #pattern_3[",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
    let body = body_of(&typed_ast, "g");
    assert!(body.contains("Eq \"length\") ? #pattern_"), "{body}");
    // A key of one member's literal and many elements' is as tall as the
    // member names (R1): 1,100 literals of a `string[]`.
    let literals: Vec<String> = (0..1_100).map(|i| format!("\"{i}\"")).collect();
    let source = format!(
        "type K = \"length\" | {};\nfunction f(xs: string[], k: K): string {{\n  const {{ [k]: v }} = xs;\n  return `${{v}}`;\n}}\nfunction main(): number {{ return 0; }}\n",
        literals.join(" | ")
    );
    lowered(&source);
}
#[test]
fn i_290s_generic_call_form_lowers() {
    // D-392: the lowering's question about the pattern's parent type checks
    // the default again, with `a` circular there; the program's check's
    // record of it stands.
    let source = "function id<T>(x: T): T {\n  return x;\n}\nfunction f(xs: number[]): number {\n  const [a, d = a + 1] = id(xs);\n  return d;\n}\nfunction main(): number { return f([1]); }\n";
    let body = body_of(&lowered(source), "f");
    assert!(body.contains("(a Add 1)"), "{body}");
}

#[test]
fn what_of_a_patterns_iteration_and_rests_stays_refused_is_refused_with_its_owner() {
    // A key of literal types whose read is refused is that read's error
    // alone beside a rest (R2), as is a key of no literal type's. One
    // error each.
    let source = "function f(o: { a: number; b: number }, k: string): number {\n  const { [({ get v() { return k; } }).v as \"a\" | \"b\"]: v, ...rest } = o;\n  let w = 0;\n  let others: {} = {};\n  ({ [({ get v() { return k; } }).v as \"a\" | \"b\"]: w, ...others } = o);\n  return v + w;\n}\nfunction g(o: Record<string, number>, k: string): number {\n  const { [({ get v() { return k; } }).v]: v, ...rest } = o;\n  return v;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [
            (
                "get v() { return k; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return k; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return k; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
        ]
    );
}
#[test]
fn a_rest_of_no_field_beside_a_key_of_no_literal_type_is_copied_entry_by_entry() {
    // D-393, D-395: a rest beside a key of no literal type: `Object.entries`
    // of the value, each entry whose name is left out skipped, the rest
    // copied and viewed as its type; in either kind of pattern, at the top
    // level too.
    let source = "function f(o: Record<string, number>, k: string, n: number): number {\n  const { a, [k]: v, ...rest } = o;\n  let w = 0;\n  let others: Record<string, number> = {};\n  ({ [n]: w, ...others } = o);\n  return a + v + w;\n}\nconst top: Record<string, number> = { x: 1 };\nconst key: string = \"x\";\nconst { [key]: tv, ...trest } = top;\nfunction main(): number { return tv; }\n";
    let typed_ast = lowered(source);
    let body = body_of(&typed_ast, "f");
    for expected in [
        ": [string, unknown] of Object.submilli:prelude#ObjectConstructor#entries(#pattern_",
        "[0] Eq \"a\")) { continue }",
        "[0] Eq ToString(#pattern_",
        "<AssignIndex",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
    let top = top_level(&typed_ast).join("; ");
    assert!(top.contains("#ObjectConstructor#entries("), "{top}");
}

#[test]
fn a_defaulted_element_of_a_strings_or_a_typed_arrays_group_is_at_of_it() {
    // D-394: a numeric name in the string's branch of an object type a
    // string is a value of is `at` of it; a `Uint8Array`'s element is
    // `Uint8Array#at`.
    let source = "function f(o: { [n: number]: string }, v: string | Uint8Array, i: number): string {\n  const { 2: c = \"C\" } = o;\n  const { [i]: d = 7 } = v;\n  return c + String(d);\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    for expected in ["#String#at(2)", "#Uint8Array#at("] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
}

#[test]
fn a_computed_key_or_a_bound_decides_the_steps() {
    // D-394: a computed key not written as a literal, at any depth of an
    // element that takes a step, runs between the steps (the value
    // iterated a step at a time); a literal key does not. A type
    // parameter's value of an array's bound iterates by `Array#values`, of
    // a string's bound is collected first.
    let source = "function f(s: Set<{ a: number }>, k: \"a\"): number {\n  const [{ [k]: x }] = s;\n  const [{ [\"a\"]: y }] = s;\n  return x + y;\n}\nfunction g<T extends number[], S extends string>(t: T, u: S): string {\n  const [a = 1] = t;\n  const [b = \"b\"] = u;\n  return `${a}${b}`;\n}\nfunction main(): number { return 0; }\n";
    let typed_ast = lowered(source);
    let body = body_of(&typed_ast, "f");
    assert_eq!(body.matches(".iterator()").count(), 1, "{body}");
    let body = body_of(&typed_ast, "g");
    assert!(body.contains(".values()"), "{body}");
    assert_eq!(body.matches("#Iterator#next()").count(), 1, "{body}");
}
#[test]
fn an_object_rest_beside_keys_of_many_literals_or_of_fields_is_copied() {
    // The chains multiply the keys' literals (D-389): up to 64 rests are
    // chains, past them the rest is copied entry by entry (D-395), as a
    // rest of fields beside a key of no literal type is, viewed as its
    // type.
    let fields: Vec<String> = (0..9).map(|i| format!("k{i}: number")).collect();
    let literals: Vec<String> = (0..8).map(|i| format!("\"k{i}\"")).collect();
    let keys = literals.join(" | ");
    let chained = format!(
        "function f(o: {{ {} }}, a: {keys}, b: {keys}): number {{\n  const {{ [a]: x, [b]: y, ...rest }} = o;\n  return x + y;\n}}\nfunction main(): number {{ return 0; }}\n",
        fields.join("; ")
    );
    assert!(!body_of(&lowered(&chained), "f").contains("#entries("));
    let copied = format!(
        "function f(o: {{ {} }}, a: {keys}, b: {keys}, c: \"k8\" | \"k0\"): number {{\n  const {{ [a]: x, [b]: y, [c]: z, ...rest }} = o;\n  return x + y + z;\n}}\nfunction main(): number {{ return 0; }}\n",
        fields.join("; ")
    );
    let body = body_of(&lowered(&copied), "f");
    assert!(body.contains("#entries("), "{body}");
    let source = "function f(o: { a: number; [n: number]: string }, k: number): number {\n  const { [k]: v, ...rest } = o;\n  return rest.a;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    assert!(body.contains("#entries("), "{body}");
    assert!(
        body.contains("viewed { a: number; [key: number]: string })"),
        "{body}"
    );
}
#[test]
fn iteration_and_rests_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // The checker's errors alone where they cover a stepped pattern's
    // element or a rest beside a key (INT-026); a key the checker could
    // not type beside a rest is its error alone.
    let source = "function f(s: Set<number>, o: { a: number; b: number }): number {\n  const [a = nowhere, b] = s;\n  const { [missing]: v, ...rest } = o;\n  let x = 0;\n  [x = alsoNowhere] = s;\n  return a + b + x;\n}\nfunction main(): number { return 0; }\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.contains("cannot lower")),
        "{found:#?}"
    );
    assert!(found.len() >= 3, "{found:#?}");
}

#[test]
fn wide_patterns_of_steps_and_rests_lower_in_bounded_work() {
    // A pattern of 2,000 defaulted elements of a `Set` (a step each), a
    // rest beside a key of 64 literals (a chain as deep as the literals),
    // an object rest of a union of 300 members: each lowers in bounded
    // work.
    let elements: Vec<String> = (0..2_000).map(|i| format!("a{i} = {i}")).collect();
    let source = format!(
        "function f(s: Set<number>): number {{\n  const [{}] = s;\n  return a1999;\n}}\nfunction main(): number {{ return 0; }}\n",
        elements.join(", ")
    );
    let started = std::time::Instant::now();
    let body = body_of(&lowered(&source), "f");
    assert_eq!(body.matches("#Iterator#next()").count(), 2_000);
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
    // A key of 64 literals beside a rest of 300 fields: 64 rests.
    let literals: Vec<String> = (0..64).map(|i| format!("\"k{i}\"")).collect();
    let fields: Vec<String> = (0..300).map(|i| format!("k{i}: number")).collect();
    let source = format!(
        "function f(o: {{ {} }}, k: {}): number {{\n  const {{ [k]: v, ...rest }} = o;\n  return v;\n}}\nfunction main(): number {{ return 0; }}\n",
        fields.join("; "),
        literals.join(" | ")
    );
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
    let members: Vec<String> = (0..300)
        .map(|i| format!("{{ a: number; m{i}: number }}"))
        .collect();
    let source = format!(
        "function f(u: {}): number {{\n  const {{ a, ...rest }} = u;\n  return a;\n}}\nfunction main(): number {{ return 0; }}\n",
        members.join(" | ")
    );
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
}

#[test]
fn an_unconstrained_type_parameters_pattern_is_the_pins_error() {
    // A pattern of a type parameter of no constraint (whose base
    // constraint is none) is TypeScript's TS2488, which a directive does
    // not hide (row `suppression-directives`) and which covers the
    // pattern's refusal; a string-bound one's is collected by code points
    // as before.
    let source = "function f<T>(t: T): number {\n  // @ts-ignore\n  const [a] = t;\n  return 0;\n}\nfunction g<T extends string>(t: T): string {\n  const [a] = t;\n  return a ?? \"\";\n}\nfunction main(): number { return 0; }\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let messages: Vec<&str> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Type 'T' must have a '[Symbol.iterator]()' method that returns an iterator.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        ]
    );
    let body = body_of(&typed_ast, "g");
    assert!(body.contains("Array.from("), "{body}");
    assert!(!body.contains(".iterator()"), "{body}");
}
