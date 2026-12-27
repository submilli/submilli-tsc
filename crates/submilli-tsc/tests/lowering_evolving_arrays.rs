//! Evolving arrays and normalized literal unions (INT-119, D-665).
//!
//! An array declared empty (`const out = []`, `let xs = []`), whose
//! declared type is TypeScript's evolving marker `autoArrayType`, lowers in
//! an `unknown[]` slot, upstream's own evolving storage: the reads
//! TypeScript types at the marker (`xs.push(…)`, `xs.unshift(…)`,
//! `xs.length`, `xs[i] = v`) are plain reads of the slot, and every other
//! read is the contract's `Narrowed` at the type the flow analysis evolved
//! (`autoType`, of `let x;`, lowers as `unknown`, as before). A member read
//! of a union with an object literal of no such property
//! (`(options || {}).a`) reads it as `undefined`, as TypeScript normalizes
//! the literal (`createUnionOrIntersectionProperty`). And a value
//! TypeScript types `never`, which may hold any value at run time, keeps
//! both operands of `&&`, `||` and `??` and is converted by `ToString` in a
//! template. The parity crate runs such programs through upstream's back
//! end (`submilli-tsc-contract-parity/tests/lowering/814_*.ts` to `817`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{Intrinsic, TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{BinOp, ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower with no diagnostic.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The messages of the diagnostics of `source`.
fn messages(source: &str) -> Vec<String> {
    typecheck_to_typed_ast(source, FILE)
        .1
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .collect()
}

/// The types of the locals (`Let` and `Const`) named `name`.
fn local_types(typed_ast: &TypedAst, name: &str) -> Vec<Type> {
    typed_ast
        .stmt_ids()
        .unwrap()
        .filter_map(|id| match &typed_ast.try_stmt(id).unwrap().kind {
            TypedStmtKind::Let {
                name: ident, ty, ..
            }
            | TypedStmtKind::Const {
                name: ident, ty, ..
            } if ident.name == name => Some(ty.clone()),
            _ => None,
        })
        .collect()
}

/// The types of the plain reads of the local `name` (each read's own, a
/// `Narrowed` read's source included), in the tree's order.
fn read_types(typed_ast: &TypedAst, name: &str) -> Vec<Type> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::LocalRef { ident, .. } if ident.name == name => Some(expr.ty.clone()),
            _ => None,
        })
        .collect()
}

/// The types of the `Narrowed` reads of the local `name`, in the tree's
/// order.
fn narrowed_types(typed_ast: &TypedAst, name: &str) -> Vec<Type> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::Narrowed { source, .. } => {
                match &typed_ast.try_expr(*source).unwrap().kind {
                    TypedExprKind::LocalRef { ident, .. } if ident.name == name => {
                        Some(expr.ty.clone())
                    }
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

fn array(element: Type) -> Type {
    Type::Array(Box::new(element))
}

// ---------------------------------------------------------------------
// Evolving arrays
// ---------------------------------------------------------------------

#[test]
fn an_array_declared_empty_is_held_in_an_unknown_array_and_read_at_its_evolved_type() {
    // The slot is `unknown[]`; `xs.push(1)`'s receiver and `xs.length`
    // are the plain read (TypeScript types them at the marker); `xs[0]`
    // is read at the evolved `number[]`.
    let source = "function f(): number {\n  const xs = [];\n  xs.push(1);\n  const n = xs.length;\n  return xs[0] + n;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(local_types(&typed_ast, "xs"), [array(Type::Unknown)]);
    assert_eq!(read_types(&typed_ast, "xs"), vec![array(Type::Unknown); 3]);
    assert_eq!(narrowed_types(&typed_ast, "xs"), [array(Type::Number)]);
    // `push` is the `unknown[]`'s own: its argument is held at `unknown`.
    let push = expressions(&typed_ast)
        .into_iter()
        .find_map(|expr| match &expr.kind {
            TypedExprKind::MethodCall { args, .. } => Some(args.clone()),
            _ => None,
        })
        .expect("the push");
    assert_eq!(
        typed_ast.try_expr(push[0]).unwrap().ty,
        array(Type::Unknown),
        "the rest of `push`"
    );
}

#[test]
fn each_form_typescript_evolves_lowers() {
    // `let`, `unshift`, an element write at a number, a reassignment to
    // `[]`, a union of elements, a branch each pushes in, a loop, the
    // array returned and passed on, at the top level of a script and in
    // a class's method.
    for (source, name, evolved) in [
        (
            "function f(): string {\n  let xs = [];\n  xs.unshift(\"a\");\n  return xs[0];\n}\n",
            "xs",
            vec![array(Type::String)],
        ),
        (
            "function f(): number {\n  const xs = [];\n  for (let i = 0; i < 3; i++) {\n    xs[i] = i;\n  }\n  return xs[2];\n}\n",
            "xs",
            vec![array(Type::Number)],
        ),
        (
            "function f(): number {\n  let xs = [];\n  xs.push(\"a\");\n  xs = [];\n  xs.push(1);\n  return xs[0];\n}\n",
            "xs",
            vec![array(Type::Number)],
        ),
        (
            "function f(c: boolean): number | string {\n  const xs = [];\n  if (c) {\n    xs.push(1);\n  } else {\n    xs.push(\"s\");\n  }\n  return xs[0];\n}\n",
            "xs",
            vec![array(Type::union(vec![Type::Number, Type::String]))],
        ),
        (
            "function g(a: number[]): number {\n  return a.length;\n}\nfunction f(): number[] {\n  const xs = [];\n  xs.push(1);\n  g(xs);\n  return xs;\n}\n",
            "xs",
            vec![array(Type::Number), array(Type::Number)],
        ),
        (
            "class C {\n  n = 4;\n  items(): number[] {\n    const out = [];\n    out.push(this.n);\n    return out;\n  }\n}\n",
            "out",
            vec![array(Type::Number)],
        ),
    ] {
        let typed_ast = lowered(source);
        assert_eq!(
            local_types(&typed_ast, name),
            [array(Type::Unknown)],
            "{source}"
        );
        assert_eq!(narrowed_types(&typed_ast, name), evolved, "{source}");
    }
    // A global of the script declared empty is held the same way.
    let source = "const gs = [];\ngs.push(\"g\");\nconst first: string = gs[0];\n";
    let typed_ast = lowered(source);
    let global = typed_ast
        .globals
        .iter()
        .find(|global| global.name.name == "gs")
        .expect("the global");
    assert_eq!(global.ty, array(Type::Unknown));
}

#[test]
fn an_array_a_closure_writes_or_an_alias_holds_is_declared_unknown() {
    // The declaring function's flow walk does not see a closure's push or
    // element write, nor a write after an alias took the array at the type
    // it had then, where TypeScript would read the `number[]` evolved by
    // the function's own push though the array holds a string: row
    // `no-evolving-any` (O-177, PRF-015, D-881) declares such an array
    // `unknown[]`, read as it is declared, whose `unknown` element does not
    // fit a `number`.
    let unknown_to_number = "Type 'unknown' is not assignable to type 'number'.";
    for write in ["xs.push(\"s\")", "xs[1] = \"s\""] {
        let source = format!(
            "function f(): number {{\n  const xs = [];\n  const add = () => {{\n    {write};\n  }};\n  xs.push(2);\n  add();\n  return xs[1];\n}}\n"
        );
        assert_eq!(messages(&source), [unknown_to_number], "{source}");
        let source = source.replace("f(): number", "f(): unknown");
        let typed_ast = lowered(&source);
        assert_eq!(
            local_types(&typed_ast, "xs"),
            [array(Type::Unknown)],
            "{source}"
        );
        assert!(narrowed_types(&typed_ast, "xs").is_empty(), "{source}");
    }
    let source = "function f(): number {\n  const xs = [];\n  xs.push(1);\n  const ys: number[] = xs;\n  xs.push(\"s\");\n  return ys[1];\n}\n";
    assert_eq!(
        messages(source),
        ["Type 'unknown[]' is not assignable to type 'number[]'."]
    );
    let source = "function f(): unknown {\n  const xs = [];\n  xs.push(1);\n  const ys: unknown[] = xs;\n  xs.push(\"s\");\n  return ys[1];\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(local_types(&typed_ast, "xs"), [array(Type::Unknown)]);
    assert!(narrowed_types(&typed_ast, "xs").is_empty());
    assert_eq!(local_types(&typed_ast, "ys"), [array(Type::Unknown)]);
}

#[test]
fn a_literal_an_evolving_array_holds_is_normalized_as_typescript_normalizes_it() {
    // An evolving array's element is the literal as written, which
    // TypeScript normalizes in a union though a callee pushed a wider
    // object: `j` is `string | undefined`, TypeScript's type, and the error
    // of row `literal-normalized-member` (O-178, PRF-007).
    let source = "function add(list: { k: number }[], x: { k: number }): void {\n  list.push(x);\n}\nfunction f(o?: { j: string }): string | undefined {\n  const e = [];\n  e.push({ k: 1 });\n  add(e, { k: 2 });\n  const j = (o || e[1]).j;\n  return j;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>(),
        [
            "TypeScript types `j` of `(o || e[1])` as `undefined` where it is an object literal written without the property, but the object may have been given a `j` since"
        ]
    );
    assert_eq!(
        local_types(&typed_ast, "j"),
        [Type::union(vec![Type::String, Type::Undefined])]
    );
}

#[test]
fn an_array_typescript_does_not_evolve_keeps_its_type() {
    // An annotation, an array of elements and an array with no
    // `noImplicitAny` reading (a destructured default) are no evolving
    // array: no `unknown[]` slot.
    for (source, name, ty) in [
        (
            "function f(): number {\n  const xs: number[] = [];\n  xs.push(1);\n  return xs[0];\n}\n",
            "xs",
            array(Type::Number),
        ),
        (
            "function f(): number {\n  const xs = [1];\n  xs.push(2);\n  return xs[0];\n}\n",
            "xs",
            array(Type::Number),
        ),
    ] {
        let typed_ast = lowered(source);
        assert_eq!(local_types(&typed_ast, name), [ty], "{source}");
        assert!(narrowed_types(&typed_ast, name).is_empty(), "{source}");
    }
    // `let x;` is held at `unknown` and read at its narrowed type.
    let source = "function f(): number {\n  let x;\n  x = 1;\n  return x;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(local_types(&typed_ast, "x"), [Type::Unknown]);
    assert_eq!(narrowed_types(&typed_ast, "x"), [Type::Number]);
}

#[test]
fn an_evolving_array_in_a_program_with_errors_gives_the_checkers_diagnostics_alone() {
    // A read where TypeScript cannot determine the type (in another
    // function, before any write), where the pin gives TS7034 and TS7005,
    // is of `unknown[]` (row `no-evolving-any`, PRF-015, D-881), whose
    // element does not fit a `number`; and an error beside an evolving
    // array: the checker's error alone, no diagnostic of the lowering's.
    for (source, expected) in [
        (
            "const gs = [];\ngs.push(1);\nfunction f(): number {\n  return gs[0];\n}\n",
            vec!["Type 'unknown' is not assignable to type 'number'."],
        ),
        (
            "function f(): number {\n  const xs = [];\n  const n = xs[0];\n  xs.push(1);\n  return n;\n}\n",
            vec!["Type 'unknown' is not assignable to type 'number'."],
        ),
        (
            "function f(): string {\n  const xs = [];\n  xs.push(1);\n  return xs[0];\n}\n",
            vec!["Type 'number' is not assignable to type 'string'."],
        ),
    ] {
        assert_eq!(messages(source), expected, "{source}");
    }
}

// ---------------------------------------------------------------------
// Normalized literal unions
// ---------------------------------------------------------------------

#[test]
fn a_member_of_a_union_with_an_object_literal_is_read_as_typescript_normalizes_it() {
    // The literal has no `a`: TypeScript gives the read `number |
    // undefined`, which JavaScript gives too; by name, by a literal key,
    // through `??`, beside a conditional's literals, by a pattern (with
    // and without a default), off a primitive, a class's instance and an
    // array beside the literal.
    let optional = Type::union(vec![Type::Number, Type::Undefined]);
    for source in [
        "function f(o?: { a: number }): number | undefined {\n  return (o || {}).a;\n}\n",
        "function f(o?: { a: number }): number | undefined {\n  return (o ?? {})[\"a\"];\n}\n",
        "function f(o: { a: number } | undefined, key: \"a\"): number | undefined {\n  return (o || {})[key];\n}\n",
        "function f(flag: boolean, o?: { a: number }): number | undefined {\n  return (o || (flag ? {} : { b: 1 })).a;\n}\n",
        "function f(o?: { a: number }): number | undefined {\n  const { a } = o || {};\n  return a;\n}\n",
        "function f(o?: { a: number }): number {\n  const { a = 3 } = o || {};\n  return a;\n}\n",
        "class C {\n  a = 1;\n}\nfunction f(c?: C): number | undefined {\n  return (c || {}).a;\n}\n",
        "function f(arr?: number[]): number | undefined {\n  return (arr || {}).length;\n}\n",
        "function f(s?: string): number | undefined {\n  return (s || {}).length;\n}\n",
    ] {
        lowered(source);
    }
    let source = "function f(o?: { a: number }): number | undefined {\n  const v = (o || {}).a;\n  return v;\n}\n";
    assert_eq!(local_types(&lowered(source), "v"), [optional]);
}

#[test]
fn a_literal_typescript_does_not_normalize_is_not_read_as_undefined() {
    // A literal with a spread and a literal on its own: TypeScript's own
    // errors, and the lowering's none.
    assert_eq!(
        messages(
            "function f(p: { b: number }, o?: { a: number }): number | undefined {\n  return (o || { ...p }).a;\n}\n"
        ),
        ["Property 'a' does not exist on type '{ a: number; } | { b: number; }'."]
    );
    assert_eq!(
        messages("function f(): number | undefined {\n  return ({}).a;\n}\n"),
        ["Property 'a' does not exist on type '{}'."]
    );
    // A name every object inherits from `Object.prototype` that the
    // prelude's `Object` does not declare: JavaScript reads the inherited
    // member, not `undefined`: the error of row
    // `optional-inherited-member-type` (O-176, PRF-007), which covers the
    // lowering's refusal.
    for name in ["hasOwnProperty", "__proto__", "valueOf"] {
        let source = format!(
            "function f(o?: {{ {name}: number }}): number | undefined {{\n  return (o || {{}}).{name};\n}}\n"
        );
        assert_eq!(
            messages(&source),
            [format!(
                "`{name}` of a value that may have no own property of the name, which JavaScript reads from `Object.prototype`"
            )],
            "{source}"
        );
    }
    // The literal's own property and an index signature's are read as
    // before.
    lowered(
        "function f(o?: { a: number }): number | undefined {\n  return (o || { a: 2 }).a;\n}\n",
    );
    lowered(
        "function f(o?: Record<string, number>): number | undefined {\n  return (o || {}).a;\n}\n",
    );
    lowered(
        "function f(k: string, o?: { a: number }): number | undefined {\n  return (o || { [k]: 1 }).a;\n}\n",
    );
    // A type `{}` the program declares is no literal's: TypeScript's
    // error alone.
    assert_eq!(
        messages("function f(o: { a: number } | {}): number | undefined {\n  return o.a;\n}\n"),
        ["Property 'a' does not exist on type '{ a: number; } | {}'."]
    );
    // A literal on its own is no union's member: a pattern's default
    // reads it as before.
    lowered("function f(): number {\n  const { b = 2 } = {};\n  return b;\n}\n");
}

// ---------------------------------------------------------------------
// Values TypeScript types `never`
// ---------------------------------------------------------------------

/// A `never[]` filled by a `number[]` parameter (`empty_array_never`).
const NEVER_VALUES: &str = "function f(xs: number[]): never[] {\n  return xs as never[];\n}\nfunction g(): string {\n  const ys: never[] = f([8, 2]);\n  const a = ys[0];\n  const b = ys[1];\n";

#[test]
fn a_template_converts_a_never_value_to_a_string() {
    // `${a}${b}`: each substitution is converted by ToString, so the
    // halves concatenate as strings.
    let source = format!("{NEVER_VALUES}  return `${{a}}${{b}}`;\n}}\n");
    let typed_ast = lowered(&source);
    let conversions = expressions(&typed_ast)
        .into_iter()
        .filter(|expr| {
            matches!(
                &expr.kind,
                TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::ToString,
                    ..
                }
            )
        })
        .count();
    assert_eq!(conversions, 2, "{source}");
    // A string substitution beside a text needs none.
    let source = "function g(a: string, b: string): string {\n  return `${a}-${b}`;\n}\n";
    let typed_ast = lowered(source);
    assert!(!expressions(&typed_ast).into_iter().any(|expr| matches!(
        &expr.kind,
        TypedExprKind::IntrinsicCall {
            kind: Intrinsic::ToString,
            ..
        }
    )));
}

#[test]
fn a_never_left_operand_keeps_both_operands() {
    // TypeScript gives a `never` left operand no facts; the lowering keeps
    // the operator, which JavaScript evaluates.
    for (operator, op) in [("&&", BinOp::And), ("||", BinOp::Or)] {
        let source = format!("{NEVER_VALUES}  const c = a {operator} 5;\n  return \"\" + c;\n}}\n");
        let typed_ast = lowered(&source);
        assert!(
            expressions(&typed_ast).into_iter().any(
                |expr| matches!(&expr.kind, TypedExprKind::Binary { op: found, .. } if *found == op)
            ),
            "{source}"
        );
    }
    let source = format!("{NEVER_VALUES}  const c = a ?? 5;\n  return \"\" + c;\n}}\n");
    let typed_ast = lowered(&source);
    assert!(
        expressions(&typed_ast)
            .into_iter()
            .any(|expr| matches!(&expr.kind, TypedExprKind::NullishCoalesce { .. })),
        "{source}"
    );
    // So does a parameter of a type with no truthy value (`null`), as the
    // argument may be a read whose narrowing no longer holds (D-1021).
    let source = "function g(n: null): string {\n  const c = n && 5;\n  return \"\" + c;\n}\n";
    let typed_ast = lowered(source);
    assert!(
        expressions(&typed_ast)
            .into_iter()
            .any(|expr| matches!(&expr.kind, TypedExprKind::Binary { op: BinOp::And, .. }))
    );
}

// ---------------------------------------------------------------------
// Bounds and order
// ---------------------------------------------------------------------

#[test]
fn many_pushes_and_union_reads_lower_within_a_bound() {
    // An array evolved by 1,000 pushes (within the pin's limit of the
    // flow analysis of one body) and read after them, and
    // 3,000 union reads.
    let mut source = String::from("function f(): number {\n  const xs = [];\n");
    for index in 0..1_000 {
        writeln!(source, "  xs.push({index});").unwrap();
    }
    source.push_str("  return xs[0];\n}\n");
    for index in 0..3_000 {
        writeln!(
            source,
            "function g{index}(o?: {{ a: number }}): number | undefined {{\n  return (o || {{}}).a;\n}}"
        )
        .unwrap();
    }
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = started.elapsed();
    assert_eq!(narrowed_types(&typed_ast, "xs"), [array(Type::Number)]);
    assert!(elapsed.as_secs() < 10, "{elapsed:?}");
}

#[test]
fn the_trees_are_the_same_in_any_order_of_the_functions() {
    let functions = [
        "function a(): number {\n  const xs = [];\n  xs.push(1);\n  return xs[0];\n}\n",
        "function b(o?: { a: number }): number | undefined {\n  return (o || {}).a;\n}\n",
        "function c(): string {\n  let ys = [];\n  ys.unshift(\"s\");\n  return `${ys[0]}`;\n}\n",
    ];
    let trees: Vec<Vec<(String, Vec<Type>)>> = [[0, 1, 2], [2, 1, 0], [1, 0, 2], [2, 0, 1]]
        .iter()
        .map(|order| {
            let source: String = order.iter().map(|index| functions[*index]).collect();
            let typed_ast = lowered(&source);
            let mut found: Vec<(String, Vec<Type>)> = ["xs", "ys"]
                .iter()
                .map(|name| ((*name).to_string(), narrowed_types(&typed_ast, name)))
                .collect();
            let mut functions: Vec<(String, Vec<Type>)> = typed_ast
                .functions
                .iter()
                .map(|function| {
                    (
                        function.name.name.clone(),
                        vec![function.return_type.clone()],
                    )
                })
                .collect();
            functions.sort_by(|left, right| left.0.cmp(&right.0));
            found.extend(functions);
            found
        })
        .collect();
    for tree in &trees[1..] {
        assert_eq!(tree, &trees[0]);
    }
}
