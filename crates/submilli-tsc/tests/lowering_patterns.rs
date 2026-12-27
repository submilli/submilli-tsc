//! Binding patterns (INT-057, D-372, D-373): the statements that take a
//! pattern's value apart in a `let` or `const` (a local, a global), a
//! parameter, a `for…of`'s head and a catch clause; each element's read
//! by the plain read of it, defaults, holes, nested patterns and rests;
//! what stays refused, with its owner (INT-061); patterns in programs with
//! errors; and their bounds. The parity crate runs them through upstream's
//! back end (`tests/lowering/524_*.ts` to `526_*.ts`).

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
fn a_declarations_pattern_takes_its_value_apart_in_order() {
    // The value held once, then each element in order: a property by
    // name, a nested pattern held at its element's type, a default where
    // the read is `undefined` (an array's element past its end reads
    // `undefined` there), a hole that reads nothing, an array's rest by
    // `slice`, a tuple's as a tuple, an object's copied by name.
    let source = "function decl(o: { a: number; b: { c: string; d?: boolean } }, xs: number[], t: [number, string, boolean]): number {\n  const { a, b: { c, d = true } } = o;\n  const [x, , y = 5, ...zs] = xs;\n  const [n, ...more] = t;\n  const { a: _a, ...others } = o;\n  return a + x + y + n;\n}\nfunction main(): number { return decl({ a: 1, b: { c: \"c\" } }, [1], [1, \"s\", true]); }\n";
    let typed_ast = lowered(source);
    assert_eq!(
        body_of(&typed_ast, "decl"),
        "{ const #pattern_0: { a: number; b: { c: string; d?: boolean } } = o; const a: number = #pattern_0.a; \
         const #pattern_1: { c: string; d?: boolean } = #pattern_0.b; const c: string = #pattern_1.c; \
         const #pattern_2: boolean | undefined = #pattern_1.d; \
         const d: boolean = ((#pattern_2 Eq undefined) ? true : (#pattern_2 viewed boolean)); \
         const #pattern_3: number[] = xs; const x: number | undefined = #pattern_3[0]; \
         const #pattern_4: number | undefined = ((2 Lt #pattern_3.length) ? #pattern_3[2] : undefined); \
         const y: number = ((#pattern_4 Eq undefined) ? 5 : (#pattern_4 viewed number)); \
         const zs: number[] = #pattern_3.slice(3, inf); \
         const #pattern_5: [number, string, boolean] = t; const n: number = #pattern_5[0]; \
         const more: [string, boolean] = [#pattern_5[1], #pattern_5[2]]; \
         const #pattern_6: { a: number; b: { c: string; d?: boolean } } = o; const _a: number = #pattern_6.a; \
         const others: { b: { c: string; d?: boolean } } = { ...#pattern_6 by name }: { b: { c: string; d?: boolean } } (fields); \
         return (((a Add x) Add y) Add n) }"
    );
    // The object rest's source is read by name, its mask empty (one
    // object type's value), less the pattern's names whatever their
    // values (upstream's `object_rest`).
    let (source_expr, omitted) = typed_ast.spread_omitted_fields.iter().next().unwrap();
    assert_eq!(omitted.iter().collect::<Vec<_>>(), ["a"]);
    assert!(typed_ast.spread_mask_fields[source_expr].is_empty());
    // At the top level the temporaries are globals; a string's `length`
    // is its interface's property.
    let source =
        "const [g, { length }] = [1, \"ab\"];\nfunction main(): number { return g + length; }\n";
    let typed_ast = lowered(source);
    assert_eq!(
        top_level(&typed_ast),
        [
            "#pattern_0 = [1, \"ab\"]",
            "g = #pattern_0[0]",
            "#pattern_1 = #pattern_0[1]",
            "length = #pattern_1.length"
        ]
    );
    let globals: Vec<&str> = typed_ast
        .globals
        .iter()
        .map(|global| global.name.name.as_str())
        .collect();
    assert_eq!(globals, ["#pattern_0", "g", "#pattern_1", "length"]);
    // Another iterable is collected into an array first (I-032).
    let source = "function iter(s: Set<number>): number {\n  const [first, ...rest] = s;\n  return first + rest.length;\n}\nfunction main(): number { return iter(new Set<number>([1])); }\n";
    assert_eq!(
        body_of(&lowered(source), "iter"),
        "{ const #pattern_0: Set<number> = s; const #pattern_1: number[] = Array.from(#pattern_0, undefined); \
         const first: number | undefined = #pattern_1[0]; const rest: number[] = #pattern_1.slice(1, inf); \
         return (first Add rest.length) }"
    );
    // A key that names an array index of an array or a tuple is its
    // element (round 1); a `let` statement's temporaries are no globals
    // code rebinds.
    let source = "let { 0: first, 1: second, length } = [1, 2, 3];\nfunction main(): number { return first + second + length; }\n";
    let typed_ast = lowered(source);
    assert_eq!(
        top_level(&typed_ast),
        [
            "#pattern_0 = [1, 2, 3]",
            "first = #pattern_0[0]",
            "second = #pattern_0[1]",
            "length = #pattern_0.length"
        ]
    );
    let rebindable: Vec<&str> = typed_ast
        .rebindable_globals
        .values()
        .map(String::as_str)
        .collect();
    assert_eq!(rebindable, ["first", "length", "second"]);
}

#[test]
fn a_key_an_index_signature_reads_with_a_default_is_tested_first() {
    // A key that names no property may be absent, where JavaScript reads
    // `undefined`, which the default replaces (`in` first, as an array's
    // element is guarded by its length); a property declared, or one
    // whose type holds `undefined`, is read as it is.
    let source = "function r(o: Record<string, number>, d: { p: number; [k: string]: number }): number {\n  const { p, q = 5 } = o;\n  const { p: dp = 1, z = 2 } = d;\n  return p + q + dp + z;\n}\nfunction main(): number { return r({}, { p: 1 }); }\n";
    assert_eq!(
        body_of(&lowered(source), "r"),
        "{ const #pattern_0: { [key: string]: number } = o; const p: number | undefined = #pattern_0.p; \
         const #pattern_1: number | undefined = ((\"q\" In #pattern_0) ? #pattern_0.q : undefined); \
         const q: number = ((#pattern_1 Eq undefined) ? 5 : (#pattern_1 viewed number)); \
         const #pattern_2: { p: number; [key: string]: number } = d; const #pattern_3: number = #pattern_2.p; \
         const dp: number = ((#pattern_3 Eq undefined) ? 1 : #pattern_3); \
         const #pattern_4: number | undefined = ((\"z\" In #pattern_2) ? #pattern_2.z : undefined); \
         const z: number = ((#pattern_4 Eq undefined) ? 2 : (#pattern_4 viewed number)); \
         return (((p Add q) Add dp) Add z) }"
    );
}

#[test]
fn a_name_whose_type_typescript_narrows_is_its_read_viewed() {
    // `getFlowTypeOfDestructuring`: the name's type is the read's
    // narrowed by the flow walk, a view of the held read.
    let source = "function h(o: { a?: number }): number {\n  if (o.a !== undefined) {\n    const { a } = o;\n    return a;\n  }\n  return 0;\n}\nfunction main(): number { return h({}); }\n";
    assert_eq!(
        body_of(&lowered(source), "h"),
        "{ if ((o.a NotEq undefined)) { const #pattern_0: { a?: number } = o; \
         const #pattern_1: number | undefined = #pattern_0.a; const a: number = (#pattern_1 viewed number); \
         return a }; return 0 }"
    );
}

#[test]
fn a_parameters_pattern_is_taken_apart_in_its_prologue() {
    // Each parameter's initialization in order, a pattern's followed by
    // its statements (`let`s, as a parameter is one), so a later default
    // reads an earlier pattern's name; the parameter is a temporary.
    let source = "function f({ a, b = 2 }: { a: number; b?: number }, [c]: number[] = [9], d = a): number {\n  return a + b + c + d;\n}\nfunction main(): number { return f({ a: 1 }); }\n";
    let typed_ast = lowered(source);
    let function = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == "f")
        .unwrap();
    let names: Vec<&str> = function
        .params
        .iter()
        .map(|param| param.name.name.as_str())
        .collect();
    // (Named `#pattern_p_<n>`, upstream's form, INT-118, D-664 (7).)
    assert_eq!(names, ["#pattern_p_0", "#pattern_p_1", "d"]);
    assert_eq!(
        body_of(&typed_ast, "f"),
        "{ #pattern_p_0 = #pattern_p_0; let a: number = #pattern_p_0.a; const #pattern_2: number | undefined = #pattern_p_0.b; \
         let b: number = ((#pattern_2 Eq undefined) ? 2 : (#pattern_2 viewed number)); \
         #pattern_p_1 = ((#pattern_p_1 Eq undefined) ? [9]: number[] : (#pattern_p_1 as number[])); \
         let c: number = (#pattern_p_1 viewed number[])[0]; d = ((d Eq undefined) ? a : (d as number)); \
         { return (((a Add b) Add c) Add (d viewed number)) } }"
    );
    // Every statement before the body is one of the prologue's.
    assert_eq!(typed_ast.parameter_default_prologues[&function.body], 7);
    assert_eq!(typed_ast.parameter_initializations.len(), 7);
    // A closure's, of an expression body: a block that returns it.
    let source = "const g = ([k, v]: [string, number]): string => k + v;\nfunction main(): number { return g([\"a\", 1]).length; }\n";
    assert_eq!(
        top_level(&lowered(source)),
        [
            "g = () => { #pattern_p_0 = #pattern_p_0; let k: string = #pattern_p_0[0]; let v: number = #pattern_p_0[1]; return ((k as string) Add <IntrinsicCall>) }"
        ]
    );
}

#[test]
fn a_loop_heads_and_a_catch_clauses_pattern_bind_their_names_in_a_block() {
    // A fresh `const` of the iterated type, taken apart before the body
    // each pass; a catch clause's temporary, likewise before its block (of
    // the `Error` an unannotated clause binds, row `catch-binding-error`,
    // PRF-012).
    let source = "function loops(m: Map<string, number>): number {\n  let t = 0;\n  for (const [k, v] of m) {\n    t += v;\n  }\n  try {\n    t += 1;\n  } catch ({}) {\n    t = 0;\n  }\n  return t;\n}\nfunction main(): number { return loops(new Map<string, number>()); }\n";
    assert_eq!(
        body_of(&lowered(source), "loops"),
        "{ let t: number = 0; for (const #element_0: [string, number] of m) [Iterable] { const k: string = #element_0[0]; \
         const v: number = #element_0[1]; { t = (t Add v) } }; try { t = (t Add 1) } catch (#catch_1: Error) { { t = 0 } }; return t }"
    );
}

#[test]
fn what_of_a_pattern_stays_refused_is_refused_with_its_owner() {
    // A computed key's construct (an object literal's accessor, PRF-001; a cast
    // lowers since INT-023), searched where the
    // initializer is refused too (computed keys and the reads the value
    // decides lower since INT-060, `lowering_pattern_reads`; a default in
    // an array pattern of another iterable, a rest of a tuple with
    // optional elements, an object rest of a union and one beside a
    // computed key of no literal type since INT-061,
    // `lowering_pattern_rests`). Each is one error, its
    // statement's names refused with it: their reads are no second one.
    let source = "function f<T extends { a: number }>(t: T, s: Set<number>, u: [number, string?], o: { a: number } | { a: number; b: string }, w: { length: number }, k: string, r: { a: number; [n: number]: number }, n: number): number {\n  const { [({ get v() { return k; } }).v as typeof k]: viaKey } = ({ get v() { return { a: 1 }; } }).v as Record<string, number>;\n  const { a } = t;\n  const [x = 1] = s;\n  const [h, ...tail] = u;\n  const { a: oa, ...orest } = o;\n  const { length } = w;\n  const { [({ get v() { return n; } }).v as number]: byKey, ...others } = r;\n  const sum = a + x + h + oa + length + viaKey + byKey;\n  return sum + tail.length + JSON.stringify(orest).length + JSON.stringify(others).length;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [
            (
                "get v() { return k; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return { a: 1 }; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return n; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
        ]
    );
    // A refused element's siblings are lowered: each refusal of a pattern
    // is reported, and a nested one's.
    let source = "function f(o: { a: { [key: string]: number; c: number } }, k: string): number {\n  const { a: { [({ get v() { return k; } }).v as typeof k]: one, c, ...rest } } = ({ get v() { return o; } }).v as { a: { [key: string]: number; c: number } };\n  return c;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [
            (
                "get v() { return k; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return o; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
        ]
    );
}

#[test]
fn patterns_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // The checker's errors alone where they cover a pattern's element (a
    // property no type has, an element past a tuple's end, a property of
    // a parameter's pattern) or a loop with one (INT-026); what the walk
    // refuses for its syntax is reported beside them, in a covered loop's
    // pattern too (a computed key, a default's construct).
    let source = "function f(o: { a: number }, xs: number[]): number {\n  const { a, missing } = o;\n  const [p, q]: [number] = [1];\n  let t = a + p;\n  for (const z of 5) {\n    const { [({ get v() { return String(z); } }).v as string]: v, w = (({ get v() { return t; } }).v as number) } = o;\n    t = v;\n  }\n  for (const [m, n] of 7) {\n    t = m + n;\n  }\n  return t;\n}\nfunction g({ a, nope }: { a: number }): number {\n  return a + nope;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [
            (
                "missing".to_string(),
                "Property 'missing' does not exist on type '{ a: number; }'.".to_string()
            ),
            (
                "q".to_string(),
                "Tuple type '[number]' of length '1' has no element at index '1'.".to_string()
            ),
            (
                "5".to_string(),
                "Type '5' must have a '[Symbol.iterator]()' method that returns an iterator."
                    .to_string()
            ),
            (
                "({ get v() { return String(z); } }).v as string".to_string(),
                "Type '{ a: number; }' has no matching index signature for type 'string'."
                    .to_string()
            ),
            (
                "w".to_string(),
                "Property 'w' does not exist on type '{ a: number; }'.".to_string()
            ),
            (
                "7".to_string(),
                "Type '7' must have a '[Symbol.iterator]()' method that returns an iterator."
                    .to_string()
            ),
            (
                "nope".to_string(),
                "Property 'nope' does not exist on type '{ a: number; }'.".to_string()
            ),
            (
                "get v() { return String(z); }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return t; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
        ]
    );
}

#[test]
fn a_pattern_of_a_value_an_error_types_adds_no_error_of_the_lowerings() {
    // A value the checker typed by its error recovery (a name that
    // resolves to nothing, a call of one, a part of one, a loop over one,
    // a parameter of a type that resolves to nothing): the error covers
    // the pattern, its reads add nothing (round 1); what the walk refuses
    // for its syntax is still reported beside the error, of a covered
    // element too (its default, its nested pattern).
    let source = "function f(): number {\n  const { a, b: [c] } = nowhere;\n  const [d, { e }] = alsoNowhere();\n  for (const { g } of missingList) { console.log(g); }\n  const { d: { e2 } } = { d: nowhere };\n  const [[g2]] = [unknownFn()];\n  return a + c + d + e + e2 + g2;\n}\nfunction h({ p }: Unknown, [q]: number[] = nope): number { return p + q; }\nfunction main(): number { return f() + h({}, []); }\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler")),
        "{found:#?}"
    );
    assert_eq!(found.len(), 7, "{found:#?}");
    let source = "function main(): number {\n  const o = { a: 1 };\n  const { missing = (({ get v() { return 1; } }).v) } = o;\n  function g({ nope = (({ get v() { return 3; } }).v) }: { a: number }): number { return 1; }\n  const k = \"a\";\n  const { zz: { [({ get v() { return k; } }).v as typeof k]: v } } = o;\n  const { q = (({ get v() { return 4; } }).v) } = nowhere;\n  return 1;\n}\n";
    let refused: Vec<(String, String)> = located(source)
        .into_iter()
        .filter(|(_, message)| message.starts_with("this compiler"))
        .collect();
    assert_eq!(
        refused,
        [
            (
                "get v() { return 1; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return 3; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return k; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return 4; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
        ]
    );
}

#[test]
fn a_closure_of_a_default_reads_a_later_parameters_pattern_name() {
    // A closure of an earlier element's default, or of an earlier
    // parameter's, reads a name a later parameter's pattern binds (CD-014,
    // round 1); a pattern refused there still binds the name read ahead,
    // holding a placeholder.
    for source in [
        "function h({ f = () => b, b }: { f?: () => number; b: number }): number {\n  return f();\n}\nfunction main(): number { return h({ b: 4 }); }\n",
        "function h(f: () => number = () => b, { b }: { b: number } = { b: 3 }): number {\n  return f();\n}\nfunction main(): number { return h(); }\n",
    ] {
        let body = body_of(&lowered(source), "h");
        assert!(
            body.contains("let b: number = #pattern_p_0.b")
                || body.contains("let b: number = (#pattern_p_0 viewed { b: number }).b"),
            "{body}"
        );
    }
    let source = "function h(f: () => number = () => b, { [({ get v() { return \"b\"; } }).v as \"b\"]: b }: { b: number } = { b: 3 }): number {\n  return f();\n}\nfunction main(): number { return h(); }\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].message, not_lowered("a `GetAccessor`"));
    assert!(body_of(&typed_ast, "h").contains("let b: number = null"));
}

#[test]
fn a_default_between_an_iterators_steps_runs_between_them_at_any_depth() {
    // JavaScript runs a default of an element that takes a step before
    // the next one (INT-061, D-387): the value is iterated a step at a
    // time; a rest's pattern takes the steps left, its defaults after
    // them all.
    let source = "function f(s: Set<{ a?: number }>): number {\n  const [{ a = 1 }] = s;\n  return a;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    assert!(body.contains(".iterator()"), "{body}");
    assert!(body.contains("#Iterator#next()"), "{body}");
    let source = "function f(s: Set<number>): number {\n  const [x, ...[y = 2]] = s;\n  return x + y;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("Array.from") || body.contains("from("),
        "{body}"
    );
}

#[test]
fn a_defaulted_patterns_parameter_of_a_type_with_undefined_takes_apart_the_type_less_undefined() {
    // Where the default cannot be `undefined`, the parameter holds no
    // `undefined` once it ran (round 2): its pattern reads the declared
    // type less `undefined`, the slot viewed as it.
    let source = "function f({ a }: { a: number } | undefined = { a: 1 }): number {\n  return a;\n}\nconst g: (o?: { a: number }) => number = ({ a } = { a: 1 }) => a;\nfunction main(): number { return f() + g(); }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("let a: number = (#pattern_p_1 viewed { a: number }).a"),
        "{body}"
    );
}

#[test]
fn a_key_naming_an_index_of_a_string_is_its_element() {
    // `s[0]`'s UTF-16 unit, as the element access reads it (round 2).
    let source = "function f(s: string): string {\n  const { 0: c, length } = s;\n  return c + length;\n}\nfunction main(): number { return f(\"ab\").length; }\n";
    assert_eq!(
        body_of(&lowered(source), "f"),
        "{ const #pattern_0: string = s; const c: string | undefined = #pattern_0[0]; const length: number = #pattern_0.length; return ((c as string) Add <IntrinsicCall>) }"
    );
}

#[test]
fn a_pattern_initializer_flows_into_the_value_the_pattern_takes_apart() {
    // Not into the pattern's implied type, its contextual type, which a
    // default widens (round 2, I-292): a nested pattern of a value of an
    // interface, a generic function default of an unannotated pattern, an
    // element of an array of generic functions.
    for source in [
        "interface R { a: [number, string]; v: number }\nfunction f(r: R): number {\n  const { a: [x, y] } = r;\n  return x + y.length;\n}\nfunction main(): number { return f({ a: [1, \"s\"], v: 2 }); }\n",
        "function main(): number {\n  const o: { f?: (x: number) => number } = {};\n  const { f = <T,>(x: T): T => x } = o;\n  return f(4);\n}\n",
        "function f(xs: (<T>(x: T) => T)[]): number {\n  const { 0: g } = xs;\n  return g(1);\n}\nfunction main(): number { return f([<T>(x: T) => x]); }\n",
    ] {
        lowered(source);
    }
}

#[test]
fn a_closure_of_a_loop_heads_default_reads_a_later_name_of_it() {
    // CD-014 in a `for…of`'s head (round 2).
    let source = "function f(os: { a?: () => number; b: number }[]): number {\n  let t = 0;\n  for (const { a = () => b, b } of os) {\n    t += a();\n  }\n  return t;\n}\nfunction main(): number { return f([{ b: 2 }]); }\n";
    let body = body_of(&lowered(source), "f");
    assert!(
        body.contains("() => b") && body.contains("const b: number = #element_0.b"),
        "{body}"
    );
}

#[test]
fn a_refused_parameters_pattern_takes_back_its_object_rests_side_tables() {
    // The function stays, its pattern's statements left out with what
    // their walk kept (round 2).
    let source = "function f({ b: { [({ get v() { return \"k\"; } }).v as \"k\"]: c }, ...r }: { b: { k: number }; q: number }): number {\n  return r.q;\n}\nfunction main(): number { return 0; }\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(typed_ast.spread_omitted_fields.is_empty());
    assert!(typed_ast.spread_mask_fields.is_empty());
    assert!(
        typed_ast
            .functions
            .iter()
            .any(|function| function.name.name == "f")
    );
}

#[test]
fn a_closure_reads_a_later_patterns_name() {
    // A local or a global a closure created before the pattern reads
    // (CD-014); of a pattern the lowering refuses, its names still stand
    // in the tree, holding a placeholder, beside the refusal.
    let source = "const early = (): number => ga + gb;\nconst { ga, gb } = { ga: 1, gb: 2 };\nconst late = (): number => ra;\nconst { ra, [({ get v() { return String(1); } }).v as string]: rb } = ({ get v() { return { ra: 1 }; } }).v as Record<string, number>;\nfunction f(): number {\n  const g = (): number => a + b;\n  const { a, b } = { a: 1, b: 2 };\n  const h = (): number => c;\n  const { c, [({ get v() { return String(2); } }).v as string]: d } = ({ get v() { return { c: 3 }; } }).v as Record<string, number>;\n  return g() + h();\n}\nfunction main(): number { return early() + late() + f(); }\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 4, "{diagnostics:#?}");
    assert_eq!(
        top_level(&typed_ast)[1..],
        [
            "#pattern_0 = { 1, 2 }: { ga: number; gb: number } (fields)",
            "ga = #pattern_0.ga",
            "gb = #pattern_0.gb",
            "late = () => ra",
            "null",
            "ra = null"
        ]
    );
    let body = body_of(&typed_ast, "f");
    assert!(
        body.contains("const g: () => number = () => (a Add b); const #pattern_1:")
            && body.contains("const a: number = #pattern_1.a; const b: number = #pattern_1.b; const h: () => number = () => c; null; const c: number = null;"),
        "{body}"
    );
}

#[test]
fn an_object_rests_side_tables_go_with_a_placeholder() {
    // A statement left out for a later declarator takes back its object
    // rest's mask and left-out names (`Kept`).
    let source = "function f(o: { a: number; b: number }): number {\n  const { a, ...rest } = o, z = ({ get v() { return 1; } }).v;\n  return 0;\n}\nfunction main(): number { return 0; }\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(typed_ast.spread_omitted_fields.is_empty());
    assert!(typed_ast.spread_mask_fields.is_empty());
}

/// The fewest blocks around the statement `statement` of a function at
/// which the lowering reports the tree's height limit (the scan of
/// `lowering_exceptions.rs`): a count below it lowers with no diagnostic,
/// so the tree the validator measures is within the limit there.
fn height_threshold(statement: &str) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 1_000..1_024 {
        let source = format!(
            "function main(k: number, xs: number[], o: {{ a: {{ b: string }} }}): number {{{}{statement}{} return 1; }}",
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
fn each_pattern_is_as_deep_as_its_tree() {
    // A `const`'s value is a level below its statement; a pattern's
    // statements are its declaration's level: a read's receiver two
    // below, a default's test's operands three, a guarded element's
    // receiver four (`index < length`'s `length`'s). Below each threshold
    // the tree lowers with no diagnostic, so the validator's measure of it
    // is within the limit there.
    let plain = height_threshold(" const v = 1; ");
    assert_eq!(height_threshold(" const { length } = \"s\"; "), plain - 1);
    assert_eq!(height_threshold(" const [a = 1] = [k]; "), plain - 2);
    assert_eq!(height_threshold(" const [b = 1] = xs; "), plain - 3);
    // A nested pattern's statements are no deeper, but its recursion
    // takes a level of the bound at each pattern (`enter`).
    assert_eq!(
        height_threshold(" const { a: { b: { length } } } = o; "),
        plain - 3
    );
}

#[test]
fn deep_and_wide_patterns_lower_in_bounded_work() {
    // A pattern nested 200 deep (the check's own work grows with the
    // square of the depth, I-291), and one of many names, with a rest: the
    // lowering's work grows with the pattern.
    let deep = |depth: usize| {
        let pattern = (0..depth).fold("{ v }".to_string(), |inner, _| format!("{{ a: {inner} }}"));
        format!(
            "interface R {{ a: R; v: number }}\nfunction f(r: R): number {{\n  const {pattern} = r;\n  return v;\n}}\nfunction main(): number {{ return 0; }}\n"
        )
    };
    let typed_ast = lowered(&deep(200));
    let body = body_of(&typed_ast, "f");
    assert!(
        body.ends_with("const v: number = #pattern_200.v; return v }"),
        "{}",
        &body[body.len() - 200..]
    );
    let wide = |count: usize| {
        let names: Vec<String> = (0..count).map(|i| format!("p{i}")).collect();
        let members: Vec<String> = (0..count).map(|i| format!("p{i}: number")).collect();
        format!(
            "interface O {{ {}; q: number }}\nfunction f(o: O): number {{\n  const {{ {}, ...rest }} = o;\n  return p0 + rest.q;\n}}\nfunction main(): number {{ return 0; }}\n",
            members.join("; "),
            names.join(", ")
        )
    };
    let time = |count: usize| {
        let source = wide(count);
        let started = std::time::Instant::now();
        let typed_ast = lowered(&source);
        assert_eq!(
            typed_ast
                .spread_omitted_fields
                .values()
                .next()
                .map(std::collections::BTreeSet::len),
            Some(count)
        );
        started.elapsed()
    };
    let small = time(1_000);
    let large = time(4_000);
    assert!(large < small * 12, "{small:?} {large:?}");
}
