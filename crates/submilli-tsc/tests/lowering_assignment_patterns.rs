//! Assignment patterns (INT-059, D-377, D-378): the statements that take
//! an assignment's value apart and write each element to its target (a
//! name, a property, an element, a nested pattern), as a statement, as a
//! value and as a `for…of`'s head; a property or an element as a loop's
//! head; what stays refused, with its owner (INT-061); patterns
//! in programs with errors; and their bounds. The parity crate runs them
//! through upstream's back end (`tests/lowering/527_*.ts` to `529_*.ts`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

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

/// The statements of the top level, rendered.
fn top_level(typed_ast: &TypedAst) -> Vec<String> {
    typed_ast
        .top_level_statements
        .iter()
        .map(|id| statement(typed_ast, *id))
        .collect()
}

fn joined(typed_ast: &TypedAst, statements: &[StmtId]) -> String {
    statements
        .iter()
        .map(|id| statement(typed_ast, *id))
        .collect::<Vec<_>>()
        .join("; ")
}

fn statement(typed_ast: &TypedAst, id: StmtId) -> String {
    let child = |id: StmtId| statement(typed_ast, id);
    let value = |id: ExprId| expression(typed_ast, id);
    match &typed_ast.try_stmt(id).unwrap().kind {
        TypedStmtKind::Block(statements) => format!("{{ {} }}", joined(typed_ast, statements)),
        TypedStmtKind::Let {
            name, ty, value: v, ..
        } => format!("let {}: {ty} = {}", name.name, value(*v)),
        TypedStmtKind::Const {
            name, ty, value: v, ..
        } => format!("const {}: {ty} = {}", name.name, value(*v)),
        TypedStmtKind::Expr(v) => value(*v),
        TypedStmtKind::AssignLocal {
            ident,
            target_ty,
            value: v,
            ..
        } => format!("{}: {target_ty} = {}", ident.name, value(*v)),
        TypedStmtKind::AssignGlobal {
            ident,
            target_ty,
            value: v,
            ..
        } => format!("global {}: {target_ty} = {}", ident.name, value(*v)),
        TypedStmtKind::AssignField {
            receiver,
            name,
            value: v,
            ..
        } => format!("{}.{} = {}", value(*receiver), name.name, value(*v)),
        TypedStmtKind::AssignIndex {
            receiver,
            index,
            value: v,
            ..
        } => format!("{}[{}] = {}", value(*receiver), value(*index), value(*v)),
        TypedStmtKind::If {
            condition,
            then_block,
            else_block,
        } => format!(
            "if ({}) {}{}",
            value(*condition),
            child(*then_block),
            else_block
                .map(|otherwise| format!(" else {}", child(otherwise)))
                .unwrap_or_default()
        ),
        TypedStmtKind::Return(v) => match v {
            Some(v) => format!("return {}", value(*v)),
            None => "return".to_string(),
        },
        TypedStmtKind::ForOf {
            binding_kind,
            name,
            element_ty,
            iter,
            body,
            ..
        } => format!(
            "for ({} {}: {element_ty} of {}) {}",
            match binding_kind {
                BindingKind::Let => "let",
                BindingKind::Const => "const",
            },
            name.name,
            value(*iter),
            child(*body)
        ),
        other => format!("<{other:?}>"),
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
        TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
        TypedExprKind::GlobalRef { name, .. } => name.name.clone(),
        TypedExprKind::Binary { op, lhs, rhs } => {
            format!("({} {op:?} {})", child(*lhs), child(*rhs))
        }
        TypedExprKind::Narrowed { source, .. } => {
            format!("({} viewed {})", child(*source), typed.ty)
        }
        TypedExprKind::Ternary { cond, then_, else_ } => {
            format!("({} ? {} : {})", child(*cond), child(*then_), child(*else_))
        }
        TypedExprKind::FieldAccess { receiver, name, .. }
        | TypedExprKind::InterfacePropertyAccess { receiver, name, .. } => {
            format!("{}.{}", child(*receiver), name.name)
        }
        TypedExprKind::IndexAccess { receiver, index } => {
            format!("{}[{}]", child(*receiver), child(*index))
        }
        TypedExprKind::ArrayLiteral { elements, .. } => format!(
            "[{}]",
            elements
                .iter()
                .map(|element| child(element.expr_id()))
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
        TypedExprKind::ObjectLiteral { members, .. } => format!(
            "{{ {} }}: {}",
            members
                .iter()
                .map(|member| match member {
                    TypedObjectMember::Value(value) => child(*value),
                    TypedObjectMember::Spread { source, by_name } => format!(
                        "...{}{}",
                        child(*source),
                        if *by_name { " by name" } else { "" }
                    ),
                    computed @ TypedObjectMember::Computed { .. } => format!("{computed:?}"),
                })
                .collect::<Vec<_>>()
                .join(", "),
            typed.ty
        ),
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
        TypedExprKind::Sequence { stmts, result } => format!(
            "seq({}; {}): {}",
            joined(typed_ast, stmts),
            child(*result),
            typed.ty
        ),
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
fn an_assignment_pattern_as_a_statement_is_a_block_that_takes_its_value_apart() {
    // The value held once, then each element in order, written to its
    // name at the name's declared type: the swap reads both before it
    // writes either.
    let source = "function swap(): number {\n  let a = 1, b = 2;\n  [a, b] = [b, a];\n  return a - b;\n}\nfunction main(): number { return swap(); }\n";
    assert_eq!(
        body_of(&lowered(source), "swap"),
        "{ let a: number = 1; let b: number = 2; \
         { const #pattern_0: [number, number] = [b, a]; a: number = #pattern_0[0]; b: number = #pattern_0[1] }; \
         return (a Sub b) }"
    );
    // An object pattern in parentheses: shorthand and renamed targets, a
    // default where the read is `undefined`, a nested pattern, an object
    // rest copied by name; a global's write at the top level.
    let source = "let g = 0;\nfunction f(o: { a: number; b?: string; c: { d: boolean }; e: number; h: number }): string {\n  let a = 0, x = \"\", d = false;\n  let r: { h: number } = { h: 0 };\n  ({ a, b: x = \"dflt\", c: { d }, e: g, ...r } = o);\n  return `${a}${x}${d}${r.h}`;\n}\nfunction main(): number { return f({ a: 1, c: { d: true }, e: 2, h: 3 }).length; }\n";
    assert_eq!(
        body_of(&lowered(source), "f"),
        "{ let a: number = 0; let x: string = \"\"; let d: boolean = false; let r: { h: number } = { 0 }: { h: number }; \
         { const #pattern_0: { a: number; b?: string; c: { d: boolean }; e: number; h: number } = o; \
         a: number = #pattern_0.a; \
         const #pattern_1: string | undefined = #pattern_0.b; \
         x: string = ((#pattern_1 Eq undefined) ? \"dflt\" : (#pattern_1 viewed string)); \
         const #pattern_2: { d: boolean } = #pattern_0.c; d: boolean = #pattern_2.d; \
         global g: number = #pattern_0.e; \
         r: { h: number } = { ...#pattern_0 by name }: { h: number } }; \
         return ((\"\" Add <IntrinsicCall>) Add (<Cast> Add (<IntrinsicCall> Add <IntrinsicCall>))) }"
    );
}

#[test]
fn an_assignment_pattern_at_the_top_level_writes_globals_from_locals() {
    // The statements are a block of the top level's: its temporaries are
    // locals of the block, its targets globals.
    let source = "let ta = 0;\nlet tb = \"\";\n[ta, tb] = [1, \"s\"];\nfunction main(): number { return ta; }\n";
    assert_eq!(
        top_level(&lowered(source)),
        [
            "global ta: number = 0",
            "global tb: string = \"\"",
            "{ const #pattern_0: [number, string] = [1, \"s\"]; global ta: number = #pattern_0[0]; global tb: string = #pattern_0[1] }"
        ]
    );
}

#[test]
fn an_assignment_pattern_as_a_value_is_a_sequence_of_its_value() {
    // JavaScript's value of the assignment is its right operand, held:
    // `Sequence { const #pattern_n = value; { the writes } } #pattern_n`.
    let source = "function v(xs: number[]): number {\n  let a = 0, b = 0;\n  const n = ([a, b] = xs).length;\n  return n + a + b;\n}\nfunction main(): number { return v([1, 2]); }\n";
    assert_eq!(
        body_of(&lowered(source), "v"),
        "{ let a: number = 0; let b: number = 0; \
         const n: number = seq(const #pattern_0: number[] = xs; \
         { a: number = #pattern_0[0]; b: number = #pattern_0[1] }; #pattern_0): number[].length; \
         return ((n Add a) Add b) }"
    );
    // Chained: the inner assignment's value is the outer's right operand.
    let source = "function c(): number {\n  let d = 0, e = 0;\n  [d] = [e] = [11];\n  return d + e;\n}\nfunction main(): number { return c(); }\n";
    assert_eq!(
        body_of(&lowered(source), "c"),
        "{ let d: number = 0; let e: number = 0; \
         { const #pattern_1: [number] = seq(const #pattern_0: [number] = [11]; { e: number = #pattern_0[0] }; #pattern_0): [number]; \
         d: number = #pattern_1[0] }; return (d Add e) }"
    );
}

#[test]
fn a_property_or_an_element_target_holds_its_receiver_and_key_before_the_read() {
    // JavaScript evaluates the target's reference (its receiver, then its
    // key) before it takes the element: both held first, then the read,
    // held, written as `=` writes it.
    let source = "function m(o: { x: number }, arr: number[], k: number, src: [number, number]): number {\n  [o.x, arr[k]] = src;\n  return o.x + arr[k];\n}\nfunction main(): number { return m({ x: 0 }, [0], 0, [1, 2]); }\n";
    assert_eq!(
        body_of(&lowered(source), "m"),
        "{ { const #pattern_0: [number, number] = src; \
         const #object_1: { x: number } = o; const #pattern_2: number = #pattern_0[0]; #object_1.x = #pattern_2; \
         const #object_3: number[] = arr; const #property_4: number = k; const #pattern_5: number = #pattern_0[1]; \
         #object_3[#property_4] = #pattern_5 }; \
         return (o.x Add arr[k]) }"
    );
}

#[test]
fn a_nested_pattern_with_a_default_holds_the_read_or_the_default() {
    // The value the nested pattern takes apart is the read less
    // `undefined`, or the default: of the union of their types.
    let source = "function n(src: { p?: [number, number] }): number {\n  let a = 0, b = 0;\n  ({ p: [a, b] = [1, 2] } = src);\n  return a + b;\n}\nfunction main(): number { return n({}); }\n";
    assert_eq!(
        body_of(&lowered(source), "n"),
        "{ let a: number = 0; let b: number = 0; \
         { const #pattern_0: { p?: [number, number] } = src; \
         const #pattern_1: [number, number] | undefined = #pattern_0.p; \
         const #pattern_2: [number, number] = ((#pattern_1 Eq undefined) ? [1, 2] : (#pattern_1 viewed [number, number])); \
         a: number = #pattern_2[0]; b: number = #pattern_2[1] }; return (a Add b) }"
    );
}

#[test]
fn a_read_the_flow_walk_narrowed_is_viewed_as_its_flow_type() {
    // `getFlowTypeOfDestructuring`: the element's type is the read's
    // narrowed by the flow walk, a view of the held read, which is a
    // value of the target.
    let source = "function h(t: { v: string | number }): number {\n  let n = 0;\n  if (typeof t.v === \"number\") {\n    ({ v: n } = t);\n  }\n  return n;\n}\nfunction main(): number { return h({ v: 1 }); }\n";
    let body = body_of(&lowered(source), "h");
    assert!(
        body.contains(
            "const #pattern_1: number | string = #pattern_0.v; n: number = (#pattern_1 viewed number)"
        ),
        "{body}"
    );
}

#[test]
fn a_loop_head_that_is_a_pattern_a_property_or_an_element_is_written_each_pass() {
    // A pattern: the fresh `const` of the iterated type, taken apart
    // before the body each pass. A property or an element: its receiver
    // and key held after the value is taken, each pass, then the write.
    let source = "function l(pairs: [string, number][], o: { p: number }, arr: number[], keys: { s: string }): number {\n  let k = \"\", v = 0;\n  for ([k, v] of pairs) {}\n  for (o.p of [1]) {}\n  for (arr[v] of [2]) {}\n  for (keys.s in o) {}\n  return v;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "l");
    for expected in [
        "for (const #element_0: [string, number] of pairs) { k: string = #element_0[0]; v: number = #element_0[1]; {  } }",
        "for (const #element_1: number of [1]) { { const #object_2: { p: number } = o; #object_2.p = #element_1 }; {  } }",
        "for (const #element_3: number of [2]) { { const #object_4: number[] = arr; const #property_5: number = v; #object_4[#property_5] = #element_3 }; {  } }",
        "const #object_8: { s: string } = keys; #object_8.s = #element_7",
    ] {
        assert!(body.contains(expected), "{expected}\n{body}");
    }
}

#[test]
fn what_of_an_assignment_pattern_stays_refused_is_refused_with_its_owner() {
    // A computed key's construct (an object literal's accessor, row
    // `object-literal-accessors`, PRF-001; a cast lowers since INT-023; computed keys and
    // reads the value decides lower since INT-060,
    // `lowering_pattern_reads`; a default in an array pattern of another
    // iterable, a rest of a tuple with optional elements and an object
    // rest of a union, and beside a computed key of no literal type, since
    // INT-061, `lowering_pattern_rests`). Each one error; a refused
    // element's siblings are lowered, so each refusal is reported.
    let source = "function f<T extends { a: number }>(t: T, s: Set<number>, u: [number, string?], o: { a: number } | { a: number; b: string }, k: string, r: { a: number; [key: string]: number }, q: { a: number; [n: number]: number }, n: number): number {\n  let a = 0, x = 0, h = 0;\n  let tail: [string?] = [];\n  let rest: {} = {};\n  let others: { a: number; [n: number]: number } = { a: 0 };\n  ({ [({ get v() { return k; } }).v]: a, a: x } = r);\n  ({ a } = t);\n  [x = 1] = s;\n  [h, ...tail] = u;\n  ({ a, ...rest } = o);\n  ({ [({ get v() { return n; } }).v]: a, ...others } = q);\n  return a + x + h;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [
            (
                "get v() { return k; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            (
                "get v() { return n; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
        ]
    );
}

#[test]
fn a_target_that_runs_between_an_iterators_steps_runs_before_its_step() {
    // A property's or an element's target runs its receiver and key before
    // its step (INT-061, D-387): the value is iterated a step at a time,
    // at any depth of an element that takes a step, and for the rest's own
    // target; a name, or a target inside the rest's pattern (which takes
    // the steps left first), lowers from the collected value.
    for statement in [
        "[o.p, x] = s;",
        "[x, ...o.r] = s;",
        "[[o.p], [x]] = ss;",
        "[{ q: o.p }] = os;",
    ] {
        let source = format!(
            "function f(s: Set<number>, ss: Set<number[]>, os: Set<{{ q: number }}>): number {{\n  const o = {{ p: 0, r: [0] }};\n  let x = 0;\n  {statement}\n  return x;\n}}\nfunction main(): number {{ return 0; }}\n"
        );
        let body = body_of(&lowered(&source), "f");
        assert!(body.contains(".iterator()"), "{statement}\n{body}");
    }
    // The receiver is held before the step's `next()`.
    let source = "function f(s: Set<number>): number {\n  const o = { p: 0 };\n  [o.p] = s;\n  return o.p;\n}\nfunction main(): number { return 0; }\n";
    let body = body_of(&lowered(source), "f");
    let held = body.find("const #object_").expect(&body);
    let step = body.find(": IteratorResult<number> =").expect(&body);
    assert!(held < step, "{body}");
    let source = "function f(s: Set<number>): number {\n  const o = { r: [0] };\n  let x = 0;\n  [x, ...[o.r[0]]] = s;\n  return x;\n}\nfunction main(): number { return 0; }\n";
    assert!(
        body_of(&lowered(source), "f").contains("Array.from"),
        "a target in a rest's pattern lowers"
    );
}

#[test]
fn a_generic_function_written_through_a_pattern_to_a_slot_of_another_type_is_refused() {
    // The write converts no generic function at the target's type (D-339's
    // fail-safe, I-293): refused where the read and the target are of two
    // types, as a binding pattern's name is; a value of the target's own
    // type is written.
    let source = "function main(): number {\n  const id = <T,>(x: T): T => x;\n  const gs: (<T>(x: T) => T)[] = [id];\n  let h: (x: number) => number = (x) => x;\n  [h] = gs;\n  return h(1);\n}\n";
    assert_eq!(
        located(source),
        [(
            "h".to_string(),
            not_lowered(
                "a value of the type `<T>(x: T) => T`, which may hold a generic function, flowing into a pattern's target"
            )
        )]
    );
    // Past a default too: the read, of the generic type, is written at the
    // target's plain type (a default of a plain function converts a
    // generic one at its slot, `generic_values`).
    let source = "function main(): number {\n  const id = <T,>(x: T): T => x;\n  const gs: (<T>(x: T) => T)[] = [id];\n  let h: ((x: number) => number) | undefined = undefined;\n  [h = (x: number) => x + 1] = gs;\n  return h(2);\n}\n";
    assert_eq!(
        located(source),
        [(
            "h = (x: number) => x + 1".to_string(),
            not_lowered(
                "a value of the type `<T>(x: T) => T`, which may hold a generic function, flowing into a pattern's target"
            )
        )]
    );
    let source = "function main(): number {\n  const id = <T,>(x: T): T => x;\n  const o: { f?: (x: number) => number } = {};\n  let h: (x: number) => number = (x) => x;\n  ({ f: h = id } = o);\n  return h(2);\n}\n";
    assert_eq!(lowered(source).functions.len(), 1);
    let source = "function main(): number {\n  const fs: ((x: number) => number)[] = [(x) => x];\n  let h: (x: number) => number = (x) => x;\n  [h] = fs;\n  return h(1);\n}\n";
    let body = body_of(&lowered(source), "main");
    assert!(
        body.contains("h: (arg0: number) => number = #pattern_0[0]"),
        "{body}"
    );
}

#[test]
fn assignment_patterns_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // The checker's errors alone where they are in a pattern (a target of
    // another type, a constant, a property no type has, a name that
    // resolves to nothing, a value of one), in a loop's head too
    // (INT-026); what the walk refuses for its syntax is reported beside
    // them (a computed key, a default's construct).
    let source = "function f(o: { p: number }, k: string): number {\n  let a = 0;\n  const c = 1;\n  [a] = [\"s\"];\n  [c] = [2];\n  ({ nope: a } = o);\n  ({ p: a } = nowhere);\n  [a, b] = [1, 2];\n  ({ [({ get v() { return k; } }).v]: a, p: a = (({ get v() { return a; } }).v) } = ({ get v() { return o; } }).v);\n  for ([a] of [[\"t\"]]) {}\n  for (o.q of [1]) {}\n  return a;\n}\nfunction main(): number { return 0; }\n";
    let found = located(source);
    let lowerings: Vec<&(String, String)> = found
        .iter()
        .filter(|(_, message)| message.starts_with("this compiler"))
        .collect();
    assert_eq!(
        lowerings,
        [
            &(
                "get v() { return k; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            &(
                "get v() { return a; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
            &(
                "get v() { return o; }".to_string(),
                not_lowered("a `GetAccessor`")
            ),
        ],
        "{found:#?}"
    );
    // The checker's: one each.
    assert_eq!(found.len() - lowerings.len(), 8, "{found:#?}");
    // A pattern no error is in lowers in a program with errors.
    let source = "function g(o: { p: number }): number {\n  let a = 0;\n  ({ p: a } = o);\n  return a;\n}\nfunction h(): number { return nowhere; }\nfunction main(): number { return 0; }\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        body_of(&typed_ast, "g"),
        "{ let a: number = 0; { const #pattern_0: { p: number } = o; a: number = #pattern_0.p }; return a }"
    );
}

#[test]
fn a_statement_left_out_searches_its_assignment_patterns() {
    // A covered statement (an error in it): its pattern's syntax refusals
    // and its defaults' and targets' operands, searched, as the walk would
    // lower them; no error of the lowering's for the pattern itself.
    let source = "function f(o: { p: number }, k: string): number {\n  let a = 0;\n  const arr = [0];\n  if (nowhere) {\n    ({ [({ get v() { return k; } }).v]: a, p: arr[(({ get v() { return 0; } }).v)] = (({ get v() { return a; } }).v) } = o);\n  }\n  return a;\n}\nfunction main(): number { return 0; }\n";
    let found = located(source);
    let lowerings: Vec<String> = found
        .iter()
        .filter(|(_, message)| message.starts_with("this compiler"))
        .map(|(at, _)| at.clone())
        .collect();
    assert_eq!(
        lowerings,
        [
            "get v() { return k; }",
            "get v() { return 0; }",
            "get v() { return a; }"
        ],
        "{found:#?}"
    );
}

#[test]
fn a_refused_assignment_pattern_takes_back_its_object_rests_side_tables() {
    // A statement, or a value, refused for a later element, leaves out its
    // statements with what their walk kept (`Kept`): a nested pattern's
    // object rest's mask and left-out names.
    for statement in [
        "({ b: { ...r }, [({ get v() { return k; } }).v]: c } = o);",
        "const v = ({ b: { ...r }, [({ get v() { return k; } }).v]: c } = o);",
    ] {
        let source = format!(
            "function f(o: {{ b: {{ q: number }}; [key: string]: unknown }}, k: string): number {{\n  let r: {{ q: number }} = {{ q: 0 }};\n  let c: unknown = 0;\n  {statement}\n  return r.q;\n}}\nfunction main(): number {{ return 0; }}\n"
        );
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{statement}\n{diagnostics:#?}");
        assert!(typed_ast.spread_omitted_fields.is_empty(), "{statement}");
        assert!(typed_ast.spread_mask_fields.is_empty(), "{statement}");
    }
}

/// The fewest blocks around the statement `statement` of a function at
/// which the lowering reports the tree's height limit (the scan of
/// `lowering_patterns.rs`): a count below it lowers with no diagnostic,
/// so the tree the validator measures is within the limit there.
fn height_threshold(statement: &str) -> usize {
    let height = "lowered expression nesting exceeds the compiler limit";
    let mut first = None;
    for count in 1_000..1_024 {
        let source = format!(
            "function main(k: number, xs: number[], o: {{ a?: number; b: {{ c: string }} }}, h: {{ p: number }}): number {{ let a: number | undefined = 0; let c = \"\"; {}{statement}{} return 1; }}",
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
fn each_assignment_pattern_is_as_deep_as_its_tree() {
    // A statement's pattern is a block of its statements, each a level
    // below it, and its walk enters the pattern (`enter`): a read's
    // receiver three below the statement, a default's test's operands
    // five; as a value, the sequence's block a level below the sequence's
    // statements; a property's target's write that of its held receiver's
    // read. Below each threshold the tree lowers with no diagnostic, so
    // the validator's measure of it is within the limit there.
    // A nested pattern's statements are no deeper, but its recursion
    // takes a level of the bound at each pattern (`enter`).
    let plain = height_threshold(" const v = 1; ");
    let below: Vec<usize> = [
        " ({ a } = o); ",
        " [a = 1] = xs; ",
        " const r = ([a] = xs); ",
        " [h.p] = xs; ",
        " ({ b: { c } } = o); ",
    ]
    .iter()
    .map(|statement| plain - height_threshold(statement))
    .collect();
    assert_eq!(below, [3, 5, 5, 3, 4]);
}

#[test]
fn deep_and_wide_assignment_patterns_lower_in_bounded_work() {
    // A pattern nested 200 deep (the check's own work grows with the
    // square of the depth, I-291), and one of many targets, with a rest:
    // the lowering's work grows with the pattern. (Each pattern in a
    // function of its own: the check's flow walk of an element goes back
    // over every write before it, so a second pattern's check grows with
    // the square of the first's names.)
    let deep = |depth: usize| {
        let pattern = (0..depth).fold("{ v }".to_string(), |inner, _| format!("{{ a: {inner} }}"));
        format!(
            "interface R {{ a: R; v: number }}\nfunction f(r: R): number {{\n  let v = 0;\n  ({pattern} = r);\n  return v;\n}}\nfunction main(): number {{ return 0; }}\n"
        )
    };
    let body = body_of(&lowered(&deep(200)), "f");
    assert!(
        body.ends_with("v: number = #pattern_200.v }; return v }"),
        "{}",
        &body[body.len() - 200..]
    );
    let wide = |count: usize| {
        let names: Vec<String> = (0..count).map(|i| format!("p{i}")).collect();
        let members: Vec<String> = (0..count).map(|i| format!("p{i}: number")).collect();
        format!(
            "interface O {{ {members}; q: number }}\nfunction f(o: O, {parameters}, rest: {{ q: number }}): number {{\n  ({{ {names}, ...rest }} = o);\n  return p0 + rest.q;\n}}\nfunction g(t: number[], {parameters}): number {{\n  [{names}] = t;\n  return p0;\n}}\nfunction main(): number {{ return 0; }}\n",
            members = members.join("; "),
            parameters = members.join(", "),
            names = names.join(", "),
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

#[test]
fn an_invalid_target_is_the_checkers_error_alone() {
    // A target no write takes (TS2364), in a pattern, in parentheses, of a
    // plain assignment or a loop's head: the pin's error covers it (review
    // round 1; the base reported a plain assignment's too), under a
    // directive too, which hides no error (row `suppression-directives`).
    for (source, at) in [
        ("let a = 0; [a + 1] = [2];", "a + 1"),
        ("let a = 0; ({ a: a + 1 } = { a: 1 });", "a + 1"),
        ("let a = 0; ([a]) = [1];", "([a])"),
        ("let a = 0; (a + 1) = 2;", "(a + 1)"),
        ("let a = 0; const v = ((a + 1) = 2);", "(a + 1)"),
        ("let a = 0; for ((a + 1) of [1]) {}", "(a + 1)"),
    ] {
        let source = format!("function main(): number {{ {source} return 0; }}");
        let statement = if source.contains("for (") {
            "a 'for...of' statement"
        } else {
            "an assignment expression"
        };
        assert_eq!(
            located(&source),
            [(
                at.to_string(),
                format!(
                    "The left-hand side of {statement} must be a variable or a property access."
                )
            )],
            "{source}"
        );
    }
    let source = "function main(): number {\n  let a = 0;\n  // @ts-ignore\n  [a + 1] = [2];\n  return a;\n}\n";
    assert_eq!(
        located(source),
        [
            (
                "a + 1".to_string(),
                "The left-hand side of an assignment expression must be a variable or a property access.".to_string()
            ),
            ignore_warning(),
        ]
    );
    // A target TypeScript takes through its non-null assertion writes
    // what it asserts (I-195, INT-023): beside an error inside it, the
    // checker's error alone (review round 2 of INT-059).
    for source in [
        "function main(): void {\n  nowhere! = 1;\n}\n",
        "function main(): void {\n  [nowhere!] = [1];\n}\n",
        "function main(): void {\n  const v = (nowhere! = 1);\n}\n",
    ] {
        assert_eq!(
            located(source),
            [(
                "nowhere".to_string(),
                "Cannot find name 'nowhere'.".to_string()
            )],
            "{source}"
        );
    }
    // Through a cast: row `cast-write-target`'s error (O-150).
    let source = "function main(): number {\n  let a = 0;\n  [(a as number)] = [4];\n  for (a! of [1]) {}\n  return a;\n}\n";
    assert_eq!(
        located(source),
        [(
            "a as number".to_string(),
            "`a as number` writes `a` through a cast: the value is checked against the cast's type, not against what `a` holds".to_string()
        )]
    );
    // A method or an accessor in a pattern: the pin's error at its name,
    // which a directive does not hide and which covers the member's
    // refusal; beside an object rest, whose left-out names it has none of,
    // the same.
    let property = "Property assignment expected.".to_string();
    for (member, name) in [("m() { return 1; }", "m"), ("get g() { return 1; }", "g")] {
        let source = format!(
            "function f(o: {{ g: number }}): number {{\n  let g = 0;\n  // @ts-ignore\n  ({{ {member} }} = o);\n  return g;\n}}\nfunction main(): number {{ return 0; }}\n"
        );
        assert_eq!(
            located(&source),
            [(name.to_string(), property.clone()), ignore_warning()],
            "{member}"
        );
    }
    let source = "function f(o: { g: number }): number {\n  let r = {};\n  // @ts-ignore\n  ({ m() { return 1; }, ...r } = o);\n  return 0;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [("m".to_string(), property), ignore_warning()]
    );
}

#[test]
fn a_pattern_as_an_object_rests_target_is_typescripts_meaning() {
    // TypeScript accepts it (its TS2501 only where the right operand's
    // contextual type is asked), JavaScript has an early error, which
    // `submilli` mode reports (O-183, PRF-013, STC0060): the statement it
    // is in is a placeholder, as one of any error inside (INT-026).
    let source = "function f(o: { g: number; m: number }): number {\n  let g = 0;\n  ({ ...{ g } } = o);\n  return g;\n}\nfunction main(): number { return 0; }\n";
    assert_eq!(
        located(source),
        [(
            "{ g }".to_string(),
            "An object rest whose target is a pattern is a syntax error in JavaScript and is excluded from this language profile.".to_string()
        )]
    );
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(common::placeholders(&typed_ast).len(), 1);
    let body = body_of(&typed_ast, "f");
    assert_eq!(body, "{ let g: number = 0; <Null>; return g }");
}

#[test]
fn a_strings_array_pattern_takes_its_code_points_first() {
    // A string's steps observe nothing: a default or a target between
    // them lowers (D-380), its code points collected first.
    let source = "function f(s: string): string {\n  const o = { p: \"\", q: \"\" };\n  let a = \"\";\n  [o.p, o.q, a = \"z\"] = s;\n  const [b, c = \"y\"] = s;\n  return o.p + o.q + a + b + c;\n}\nfunction main(): number { return f(\"hé\").length; }\n";
    let body = body_of(&lowered(source), "f");
    assert_eq!(body.matches("Array.from").count(), 2, "{body}");
}
