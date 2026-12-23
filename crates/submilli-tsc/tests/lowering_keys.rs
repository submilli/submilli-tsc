//! Run-time keys of structural values through the API (INT-031, D-262):
//! keys that are names or of one literal type run after their receiver,
//! elements by string keys, elements of unions, intersections' parts and
//! type parameters' values. The parity crate runs such trees through
//! upstream's back end (`submilli-tsc-contract-parity/tests/lowering/268_*.ts`
//! and on); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{Intrinsic, TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{BinOp, ExprId, FileId, Member, StmtId, Type, TypedAst, UnOp};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The message's end of row `generic-limits`' error at a tuple's key that
/// is no numeric literal (STC0077, PRF-021, D-935).
const TUPLE_KEY: &str = "this language profile reads a tuple's element only by a numeric literal.";

/// The typed AST of `source`, which writes through a union at each of
/// `writes` (row `union-member-write`'s error, STC0075) and indexes a tuple
/// by a key that is no numeric literal at each of `keys` (row
/// `generic-limits`' error, STC0077; PRF-021, D-935), and must lower with
/// no other diagnostic (D-235).
fn lowered_with(source: &str, writes: &[&str], keys: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_through_unions(source, FILE, writes);
    let (tuple_keys, others): (Vec<_>, Vec<_>) = others
        .into_iter()
        .partition(|diagnostic| diagnostic.message.ends_with(TUPLE_KEY));
    let at: Vec<&str> = tuple_keys
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            &source[start..end]
        })
        .collect();
    assert_eq!(at, keys, "{source}");
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The messages of the diagnostics of `source`.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| expr(typed_ast, ExprId(u32::try_from(index).unwrap())))
        .collect()
}

fn statement(typed_ast: &TypedAst, id: StmtId) -> &TypedStmtKind {
    &typed_ast.try_stmt(id).unwrap().kind
}

/// The name of the temporary a `Const` statement declares.
fn declared(typed_ast: &TypedAst, id: StmtId) -> String {
    match statement(typed_ast, id) {
        TypedStmtKind::Const { name, .. } => name.name.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_key_that_is_a_name_runs_after_its_held_receiver() {
    // `m[K]` of a `Map` (D-260, I-165): the receiver held in `#member_n`,
    // then the key run as a statement, then the member read by name on
    // the held receiver.
    let typed_ast = lowered(
        "const K = \"size\";\nenum E { S = \"size\" }\n\
         function f(m: Map<string, number>): number { return m[K] + m[E.S]; }\n\
         function key(): \"lastIndex\" { return \"lastIndex\"; }\n\
         function g(r: RegExp): number { r[key()] = 2; return r[key()]; }\n\
         function main(): number { return 0; }",
    );
    let mut held = 0;
    for e in expressions(&typed_ast) {
        let TypedExprKind::Sequence { stmts, result } = &e.kind else {
            continue;
        };
        let [first, second] = stmts.as_slice() else {
            panic!("{stmts:?}");
        };
        assert!(declared(&typed_ast, *first).starts_with("#member_"));
        assert!(matches!(
            statement(&typed_ast, *second),
            TypedStmtKind::Expr(_)
        ));
        assert!(matches!(
            expr(&typed_ast, *result).kind,
            TypedExprKind::LocalRef { .. }
        ));
        held += 1;
    }
    // `m[K]`, `m[E.S]`, the write and the read of `r[key()]`.
    assert_eq!(held, 4);
    // (A class's accessor since SUB-489, INT-123: its field's read.)
    assert_eq!(
        expressions(&typed_ast)
            .iter()
            .filter(|e| matches!(
                &e.kind,
                TypedExprKind::FieldAccess { name, .. } if name.name == "size"
            ))
            .count(),
        2
    );
}

#[test]
fn a_key_of_a_number_type_of_strings_reads_the_element_its_name_is() {
    // `xs[k]` with `k: `${number}`` or `"0" | "1"` (D-262): the key held
    // by its name, the element at its number where the name is the
    // number's canonical one, else at `NaN`, which names none. (`h`'s key
    // is row `generic-limits`' error, PRF-021, D-935.)
    let typed_ast = lowered_with(
        "function f(xs: number[], k: `${number}`): number { return xs[k]; }\n\
         function g(s: string, k: \"0\" | \"1\"): string { return s[k]; }\n\
         function h(t: [number, string], k: 0 | \"1\"): number | string { return t[k]; }\n\
         function w(xs: number[], k: `${number}`): void { xs[k] = 1; }\n\
         function main(): number { return 0; }",
        &[],
        &["k"],
    );
    let indexes: Vec<ExprId> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::IndexAccess { index, .. } => Some(*index),
            _ => None,
        })
        .chain((0..typed_ast.stmts_len()).filter_map(|index| {
            match statement(&typed_ast, StmtId(u32::try_from(index).unwrap())) {
                TypedStmtKind::AssignIndex { index, .. } => Some(*index),
                _ => None,
            }
        }))
        .collect();
    assert_eq!(indexes.len(), 4);
    for index in indexes {
        let TypedExprKind::Sequence { stmts, result } = &expr(&typed_ast, index).kind else {
            panic!("{:?}", expr(&typed_ast, index));
        };
        let [held] = stmts.as_slice() else {
            panic!("{stmts:?}");
        };
        assert!(declared(&typed_ast, *held).starts_with("#key_"));
        let TypedExprKind::Ternary { cond, then_, else_ } = &expr(&typed_ast, *result).kind else {
            panic!("{:?}", expr(&typed_ast, *result));
        };
        assert!(matches!(
            expr(&typed_ast, *cond).kind,
            TypedExprKind::Binary { op: BinOp::Eq, .. }
        ));
        assert!(matches!(
            expr(&typed_ast, *then_).kind,
            TypedExprKind::Unary { op: UnOp::Pos, .. }
        ));
        assert!(matches!(expr(&typed_ast, *else_).kind, TypedExprKind::Number(n) if n.is_nan()));
    }
    // A key of a number and a string (`0 | "1"`) is converted by
    // JavaScript's ToString first.
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        e.kind,
        TypedExprKind::IntrinsicCall {
            kind: Intrinsic::ToString,
            ..
        }
    )));
}

#[test]
fn an_element_of_a_union_is_read_as_its_values_read_one() {
    // One group of values that read their elements one way: on the
    // receiver as it is (a union of arrays and tuples by index, of object
    // types by name); several: a dispatch by `typeof`, the key held after
    // the receiver (D-262). (`w`'s write is row `union-member-write`'s
    // error and its key row `generic-limits`', PRF-021, D-935.)
    let direct = lowered_with(
        "function f(x: number[] | string[], i: number): number | string { return x[i]; }\n\
         function g(x: [number, string] | [number]): number { return x[0]; }\n\
         function h(x: { a: number; b: number } | { a: string; b: string }, k: \"a\" | \"b\"): number | string { return x[k]; }\n\
         function w(x: number[] | [number, number], i: number): void { x[i] = 3; }\n\
         function main(): number { return 0; }",
        &["x[i]"],
        &["i"],
    );
    assert!(
        !expressions(&direct)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Sequence { .. }))
    );
    let dispatched = lowered(
        "function f(x: string | string[], i: number): string { return x[i]; }\n\
         function g(x: string | [string]): string { return x[0]; }\n\
         function h(x: string | RegExpMatchArray, i: number): string | undefined { return x[i]; }\n\
         function main(): number { return 0; }",
    );
    let tests = expressions(&dispatched)
        .iter()
        .filter(|e| matches!(e.kind, TypedExprKind::TypeofTag { .. }))
        .count();
    assert_eq!(tests, 3);
    // The key is held after the receiver: `#member_n`, then `#argument_n`
    // (a literal key too, which has no effect).
    for e in expressions(&dispatched) {
        if let TypedExprKind::Sequence { stmts, .. } = &e.kind {
            let names: Vec<String> = stmts.iter().map(|s| declared(&dispatched, *s)).collect();
            assert!(names[0].starts_with("#member_"), "{names:?}");
            assert!(names[1].starts_with("#argument_"), "{names:?}");
        }
    }
    // Objects that read elements in two ways, which `typeof` does not
    // tell apart, are told apart by a run-time test of the value (INT-120):
    // a byte array by `instanceof Uint8Array`, an array by
    // `Array.isArray` (parity scripts 827, 828, 834). (Each write is row
    // `union-member-write`'s error, PRF-021, D-935.)
    for (source, bytes, arrays, writes) in [
        (
            "function f(x: number[] | Uint8Array): void { x[0] = 1; }",
            1,
            0,
            &["x[0]"][..],
        ),
        (
            "function f(x: number[] | Uint8Array): number { return x[0]; }",
            1,
            0,
            &[][..],
        ),
        (
            "function f(x: string[] | { [k: number]: string }): string { return x[0]; }",
            0,
            1,
            &[][..],
        ),
        (
            "interface H { [n: number]: string }\nfunction f(x: H | string[]): string { return x[0]; }",
            0,
            1,
            &[][..],
        ),
        (
            "function f(x: [number] | { 0: number }): void { x[0] = 3; }",
            0,
            1,
            &["x[0]"][..],
        ),
    ] {
        let typed_ast = lowered_with(
            &format!("{source}\nfunction main(): number {{ return 0; }}"),
            writes,
            &[],
        );
        let instance_of = expressions(&typed_ast)
            .iter()
            .filter(|e| {
                matches!(
                    e.kind,
                    TypedExprKind::InstanceOf {
                        class: Type::Uint8Array,
                        ..
                    }
                )
            })
            .count();
        let is_array = expressions(&typed_ast)
            .iter()
            .filter(|e| matches!(&e.kind, TypedExprKind::GenericMethodCall { member: Member::Named(name), .. } if name.name == "isArray"))
            .count();
        assert_eq!((instance_of, is_array), (bytes, arrays), "{source}");
    }
    // A regex match array beside other arrays is one group, read through
    // the match array's view (no test: every array is one).
    let typed_ast = lowered(
        "function f(x: string[] | RegExpMatchArray): string { return x[0]; }\nfunction main(): number { return 0; }",
    );
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::Cast { target_ty, check: None, .. } if target_ty.is_regexp_match_array()
    )));
}

#[test]
fn a_member_of_an_intersections_part_is_read_through_its_view() {
    // `x.length` of a `string[] & { extra: number }` (D-248, D-262): the
    // value viewed as the part (a `Cast` with no check to the refinement
    // of the intersection by the part), then the part's member.
    let typed_ast = lowered(
        "interface I { m(): number; g: () => number }\n\
         function f(x: string[] & { extra?: number }): number { x.push(\"a\"); return x.length + x[\"length\"]; }\n\
         function c(x: string[] & I): number { return x.m() + x.g(); }\n\
         function e(x: number[] & { extra?: number }, i: number): number { x[i] = 1; return x[i]; }\n\
         function main(): number { return 0; }",
    );
    let views = expressions(&typed_ast)
        .iter()
        .filter(|e| {
            matches!(&e.kind, TypedExprKind::Cast { check: None, target_ty: Type::Refined { original, .. }, .. }
                if matches!(**original, Type::Intersection(_)))
        })
        .count();
    // `x.push`, `x.length`, `x["length"]`, `x.m()`, the write and the read
    // of `x[i]`; `x.g()` calls the field's function by name.
    assert_eq!(views, 6);
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(&e.kind, TypedExprKind::CallClosure { .. }))
    );
    // A method of a branded primitive's other part, which the primitive
    // does not have, is `undefined` (row `brand-member`, O-135): its call
    // is an error, and one through `?.` is JavaScript's.
    lowered(
        "interface I { m?(): number }\nfunction f(x: string & I): number | undefined { return x.m?.(); }\nfunction main(): number { return 0; }",
    );
}

#[test]
fn an_element_of_a_type_parameters_value_is_read_by_the_keys_name() {
    // `o[k]` with `K extends keyof O` (D-246, D-262): tsc's `O[K]`, read
    // and written by the key's name on the value as it is, upstream's
    // erased slot; a bound read by index is read through its view.
    let typed_ast = lowered(
        "function get<O, K extends keyof O>(o: O, k: K): O[K] { return o[k]; }\n\
         function set<O, K extends keyof O>(o: O, k: K, v: O[K]): void { o[k] = v; }\n\
         function at<T extends number[]>(t: T, i: number): number { return t[i]; }\n\
         function ch<S extends string>(s: S, i: number): string { return s[i]; }\n\
         function main(): number { return 0; }",
    );
    let generic_reads = expressions(&typed_ast)
        .iter()
        .filter(|e| match &e.kind {
            TypedExprKind::IndexAccess { receiver, .. } => {
                matches!(expr(&typed_ast, *receiver).ty, Type::TypeVar(_))
            }
            _ => false,
        })
        .count();
    assert_eq!(generic_reads, 1);
    assert!((0..typed_ast.stmts_len()).any(|index| matches!(
        statement(&typed_ast, StmtId(u32::try_from(index).unwrap())),
        TypedStmtKind::AssignIndex {
            elem_ty: Type::IndexedAccess { .. },
            ..
        }
    )));
}

#[test]
fn an_object_literals_proto_is_refused_for_the_operators_row() {
    // `__proto__: v` sets the prototype, which the operator's row
    // `prototype-mutation` (O-85) rejects; PRF-009 builds its rule
    // (I-149, D-262). A computed `["__proto__"]` is an own property.
    assert_eq!(
        messages(
            "function main(): number { const p = { __proto__: { a: 1 }, b: 2 }; return p.b; }"
        ),
        [not_lowered("a `__proto__` property")]
    );
    assert_eq!(
        messages("function main(): number { const p = { [\"__proto__\"]: 1, b: 2 }; return p.b; }"),
        Vec::<String>::new()
    );
}

#[test]
fn run_time_keys_of_large_inputs_lower_in_bounded_time() {
    // Each walk INT-031 adds is linear in what it reads: the members of a
    // receiver's union (`element_groups`), of a key's union
    // (`names_elements_only`), the parts of an intersection (`part_of`,
    // `indexed_part`), and each held key once.
    let n = 2_000;
    let tuples: Vec<String> = (0..n).map(|i| format!("[number, {i}]")).collect();
    let names: Vec<String> = (0..n).map(|i| format!("\"{i}\"")).collect();
    let objects: Vec<String> = (0..n)
        .map(|i| format!("{{ a: number; b: number; k{i}?: number }}"))
        .collect();
    let parts: Vec<String> = (0..500).map(|i| format!("{{ p{i}?: number }}")).collect();
    let held: String = (0..n).map(|_| "  s = s + xs[L];\n".to_string()).collect();
    let source = format!(
        "const L = \"length\";\n\
         function t(x: {}, i: number): number {{ return x[0] + x[i]; }}\n\
         function k(xs: number[], key: {}): number {{ return xs[key]; }}\n\
         function o(x: {}, key: \"a\" | \"b\"): number {{ return x[key]; }}\n\
         function p(x: number[] & {}): number {{ return x.length + x[0]; }}\n\
         function h(xs: number[]): number {{\n  let s = 0;\n{held}  return s;\n}}\n\
         function main(): number {{ return 0; }}\n",
        tuples.join(" | "),
        names.join(" | "),
        objects.join(" | "),
        parts.join(" & "),
    );
    let start = std::time::Instant::now();
    // (`t`'s `x[i]` is row `generic-limits`' error, PRF-021, D-935.)
    lowered_with(&source, &[], &["i"]);
    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "lowered in {elapsed:?}"
    );
}

/// Whether `id` is (through `Cast`s) the read of a temporary whose name
/// begins with `prefix`.
fn reads_temporary(typed_ast: &TypedAst, id: ExprId, prefix: &str) -> bool {
    match &expr(typed_ast, id).kind {
        TypedExprKind::LocalRef { ident, .. } => ident.name.starts_with(prefix),
        TypedExprKind::Cast { value, .. } => reads_temporary(typed_ast, *value, prefix),
        _ => false,
    }
}

#[test]
fn each_way_of_a_run_time_key_has_its_form() {
    // Each route of INT-031 in the form its values need (the mutation
    // record of the work item: one program a guard decides). (`w`'s write is
    // row `union-member-write`'s error and `m`'s key row `generic-limits`',
    // PRF-021, D-935.)
    let typed_ast = lowered_with(
        "const L = \"length\";\n\
         function u(x: number[] | string[], k: `${number}`): number | string { return x[k]; }\n\
         function n(x: string | { [n: number]: string }, i: number): string { return x[i]; }\n\
         function m(t: [number, string], k: 0 | \"1\"): number | string { return t[k]; }\n\
         function s(t: [number, string], k: \"0\" | \"1\"): number | string { return t[k]; }\n\
         function c(xs: number[]): void { xs[L] = 1; }\n\
         function w(x: [number] | [number, number]): void { x[0] = 3; }\n\
         function d(x: string | string[]): number { return x[L]; }\n\
         function e(x: (number[] & { extra?: number }) | string): number { return x.length; }\n\
         function b<T extends number[]>(t: T): number { return t[L]; }\n\
         function p(x: [number, string] & { extra?: number }): number { x[0] = 5; return x[0]; }\n\
         function g<T, U>(x: T | U, k: keyof (T | U)): unknown { return x[k]; }\n\
         function f<T, K extends keyof T>(obj: T, key: K): unknown { return obj && obj[key]; }\n\
         function main(): number { return 0; }",
        &["x[0]"],
        &["k"],
    );
    let all = expressions(&typed_ast);
    // `u`: a union of one group by a key of numbers' names, its index the
    // key held by its name (`#key_n`), as is.
    let key_values: Vec<&TypedExprKind> = (0..typed_ast.stmts_len())
        .filter_map(
            |index| match statement(&typed_ast, StmtId(u32::try_from(index).unwrap())) {
                TypedStmtKind::Const { name, value, .. } if name.name.starts_with("#key_") => {
                    Some(&expr(&typed_ast, *value).kind)
                }
                _ => None,
            },
        )
        .collect();
    // `u` and `s` hold their string keys as they are; `m` its key of a
    // number and a string by its name.
    assert_eq!(key_values.len(), 3, "{key_values:?}");
    assert_eq!(
        key_values
            .iter()
            .filter(|kind| matches!(
                kind,
                TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::ToString,
                    ..
                }
            ))
            .count(),
        1
    );
    // `n`: the object's group reads by the held key's name.
    assert!(all.iter().any(|e| matches!(&e.kind,
        TypedExprKind::IntrinsicCall { kind: Intrinsic::ToString, args }
            if args.len() == 1 && reads_temporary(&typed_ast, args[0], "#argument_"))));
    // `c`: the write by a key that is a name holds the receiver; `w`: an
    // element of a union of tuples at an index is written as an element.
    let mut held_writes = 0;
    let mut index_writes = 0;
    for index in 0..typed_ast.stmts_len() {
        match statement(&typed_ast, StmtId(u32::try_from(index).unwrap())) {
            TypedStmtKind::AssignField { receiver, name, .. } => {
                assert_ne!(name.name, "0");
                if matches!(
                    expr(&typed_ast, *receiver).kind,
                    TypedExprKind::Sequence { .. }
                ) {
                    held_writes += 1;
                }
            }
            TypedStmtKind::AssignIndex { .. } => index_writes += 1,
            _ => {}
        }
    }
    assert_eq!(held_writes, 1);
    // `w`'s and `p`'s.
    assert_eq!(index_writes, 2);
    // `d`: a dispatch that holds its receiver, then runs the key.
    assert!(all.iter().any(|e| match &e.kind {
        TypedExprKind::Sequence { stmts, result } => {
            stmts.len() == 2
                && matches!(statement(&typed_ast, stmts[1]), TypedStmtKind::Expr(_))
                && matches!(
                    expr(&typed_ast, *result).kind,
                    TypedExprKind::Ternary { .. }
                )
        }
        _ => false,
    }));
    // `e`: the objects' branch views the held receiver as the part.
    assert!(all.iter().any(|e| matches!(&e.kind,
        TypedExprKind::Cast { value, target_ty: Type::Refined { ty, .. }, .. }
            if matches!(**ty, Type::Array(_)) && reads_temporary(&typed_ast, *value, "#member_"))));
    // `b`: the bound's view is of the held receiver.
    assert!(all.iter().any(|e| matches!(&e.kind,
        TypedExprKind::Cast { value, .. }
            if matches!(expr(&typed_ast, *value).kind, TypedExprKind::Sequence { .. }))));
}

#[test]
fn a_narrowed_read_through_each_run_time_key_is_valid() {
    // The narrowed reads of parity 276: a key held by its name, an
    // element decided by the value, a held receiver, a part's element (an
    // element's read as narrowed is row `stable-predicate-reference`'s
    // error, PRF-028; lowered all the same).
    common::lowered_reading_unnarrowed(
        "const K = \"a\";\n\
         function byName(xs: (number | null)[], k: `${number}`): number { if (xs[k] !== null) return xs[k] + 1; return 0; }\n\
         function byValue(x: string | (string | null)[]): number { if (x[0] !== null) return x[0].length; return 0; }\n\
         function held(o: { a: number | null } | { a: string | null }): number { if (o[K] !== null) return typeof o[K] === \"number\" ? 1 : 2; return 0; }\n\
         function part(x: (number | null)[] & { extra?: number }, i: number): number { if (x[i] !== null) return x[i] + 1; return 0; }\n\
         function main(): number { return 0; }",
        FILE,
        &["xs[k]", "x[0]", "x[i]"],
    );
}

#[test]
fn a_type_parameters_element_of_an_erroneous_receiver_is_its_errors() {
    // `iSpec` may be `undefined` (TS18048 at it, the pin's
    // `controlFlowGenericTypes.ts`): its error covers the element, which
    // has no value to read by name (INT-026); no internal failure.
    let source = "class TableBaseEnum<\n\
         PublicSpec extends Record<keyof InternalSpec, any>,\n\
         InternalSpec extends Record<keyof PublicSpec, any> | undefined = undefined> {\n\
         m() {\n\
         let iSpec = null! as InternalSpec;\n\
         iSpec[null! as keyof InternalSpec];\n\
         }\n\
         }\n\
         function main(): number { return 0; }";
    let found = messages(source);
    assert!(
        found.iter().all(|message| !message.contains("internal")),
        "{found:#?}"
    );
    assert!(
        found
            .iter()
            .any(|message| message.contains("possibly 'undefined'")),
        "{found:#?}"
    );
    // A receiver whose declaration the lowering refused is that refusal's
    // (a placeholder): the element is covered, not read by name.
    let found = messages(
        "function f<S extends Record<string, number>>(k: keyof S): number {\n  const s = null! as S;\n  const v = s[k];\n  return 0;\n}\nfunction main(): number { return 0; }",
    );
    assert!(
        found.iter().all(|message| !message.contains("internal")),
        "{found:#?}"
    );
}

#[test]
fn a_write_by_a_key_that_may_name_a_member_tests_its_name_on_every_route_by_index() {
    // `x[k] = 1`, `k: "0" | "length"`: JavaScript writes `length` by its
    // name, which no index is; a read tests the key's name (I-167,
    // `lowering_member_keys.rs`), and since INT-034 a write does (I-181):
    // on the union and the intersection's part alike (review round 1).
    // (The union's write is row `union-member-write`'s error, PRF-021,
    // D-935.)
    for (receiver, writes) in [
        ("number[] | [number, number]", &["x[k]"][..]),
        ("number[] & { extra?: number }", &[][..]),
    ] {
        let source = format!(
            "function f(x: {receiver}, k: \"0\" | \"length\"): number {{ x[k] = 1; return 0; }}\nfunction main(): number {{ return 0; }}"
        );
        let typed_ast = lowered_with(&source, writes, &[]);
        let chains = (0..typed_ast.stmts_len())
            .filter(|index| {
                matches!(
                    statement(&typed_ast, StmtId(u32::try_from(*index).unwrap())),
                    TypedStmtKind::If { .. }
                )
            })
            .count();
        assert_eq!(chains, 1, "{source}");
    }
    // A string enum whose values are numbers' names reads the elements
    // they name.
    lowered(
        "enum E { A = \"0\", B = \"1\" }\n\
         function at(xs: number[], k: E): number { return xs[k] + xs[E.B]; }\n\
         function u(x: string | number[], k: E): string | number { return x[k]; }\n\
         function main(): number { return 0; }",
    );
    // A member a branded string has of its own is no brand's.
    let found = messages(
        "function f(x: string & { tag: number }): unknown { const v = x.concat; return v; }\nfunction main(): number { return 0; }",
    );
    assert!(
        found.iter().all(|message| !message.contains("brand")),
        "{found:#?}"
    );
}

#[test]
fn a_key_that_is_a_name_holds_a_type_parameters_value_inside_its_bounds_view() {
    // `r[K] = 7` of a `T extends RegExp` (review round 2): the raw value
    // held, then the key, inside the bound's view; a key of a number's
    // name indexes as before, held by nothing.
    let typed_ast = lowered(
        "const K = \"lastIndex\";\nconst L = \"length\";\nconst KN = 1;\n\
         function key(): \"lastIndex\" { return \"lastIndex\"; }\n\
         function w<T extends RegExp>(r: T): void { r[K] = 7; r[key()] = 8; }\n\
         function c<T extends number[]>(xs: T): void { xs[L] = 1; xs[KN] = 5; }\n\
         function x<T extends number[] & { extra?: number }>(v: T): void { v[\"extra\"] = 9; }\n\
         function main(): number { return 0; }",
    );
    let mut viewed_holds = 0;
    for index in 0..typed_ast.stmts_len() {
        if let TypedStmtKind::AssignField { receiver, .. } =
            statement(&typed_ast, StmtId(u32::try_from(index).unwrap()))
            && let TypedExprKind::Cast { value, .. } = &expr(&typed_ast, *receiver).kind
            && matches!(
                expr(&typed_ast, *value).kind,
                TypedExprKind::Sequence { .. }
            )
        {
            viewed_holds += 1;
        }
    }
    // `r[K]`, `r[key()]`, `xs[L]`.
    assert_eq!(viewed_holds, 3);
    // A template key that may name a member of a part that reads names
    // through an index signature, and a number's template there too.
    for key in ["`le${string}`", "`${number}`"] {
        let source = format!(
            "function at(x: number[] & {{ [k: string]: number }}, k: {key}): number {{ return x[k]; }}\nfunction main(): number {{ return 0; }}"
        );
        assert_eq!(
            messages(&source),
            [not_lowered(&format!("an element index of type `{key}`"))],
            "{source}"
        );
    }
}

#[test]
fn an_aliased_part_is_viewed_as_the_intersections_own_member() {
    // `type A = number[]; x: A & { e?: number }`: the view's part keeps the
    // alias's label, as the lowered intersection holds it (review round
    // 4); a generic alias, `readonly`, a tuple, and a union's group alike.
    lowered(
        "type A = number[];\ntype R = readonly number[];\ntype P = [number, number];\ntype L<T> = T[];\n\
         const K = \"length\";\n\
         function a(x: A & { e?: number }, i: number): number { x[i] = 1; return x.length + x[0] + x[K]; }\n\
         function r(x: R & { e?: number }): number { return x.length + x[0]; }\n\
         function p(x: P & { e?: number }): number { return x[0]; }\n\
         function l(x: L<number> & { e?: number }, k: `${number}`, j: \"0\" | \"1\", i: number): number { return x.length + x[0] + x[i] + x[k] + x[j]; }\n\
         function u(x: (A & { e?: number }) | string): number { return x.length; }\n\
         function main(): number { return 0; }",
    );
}

#[test]
fn a_branded_number_key_indexes_on_every_route() {
    // `number & { __brand?: "idx" }` is a number to the element it reads
    // (review round 5): on a union's routes as on an array's. (`t`'s key is
    // row `generic-limits`' error, PRF-021, D-935.)
    lowered_with(
        "type Idx = number & { __brand?: \"idx\" };\n\
         function a(x: number[], i: Idx): number { return x[i]; }\n\
         function u(x: number[] | string, i: Idx): number | string { return x[i]; }\n\
         function t(x: [number, number] | [number], i: Idx): number | undefined { return x[i]; }\n\
         function main(): number { return 0; }",
        &[],
        &["i"],
    );
}

#[test]
fn a_part_of_a_recursive_alias_is_viewed_as_its_bodys_member() {
    // `type R = R[] & { e?: number }`: the part `R[]` is lowered inside the
    // alias's body, its `R` the back-edge the body holds, so the view is a
    // member of the intersection (review round 6); on every route.
    lowered(
        "type R = R[] & { e?: number };\n\
         type O = { a: O }[] & { e?: number };\n\
         type N = (N | number)[] & { e?: number };\n\
         interface Node2 { e?: number }\ntype M = Node2 & M[];\n\
         function a(r: R, i: number): number { return r.length + r.indexOf(r[i]); }\n\
         function o(r: O): number { return r.length; }\n\
         function n(r: N, i: number): N | number { return r[i]; }\n\
         function m(r: M): number { return r.length; }\n\
         function u(r: R | string): number { return r.length; }\n\
         function main(): number { return 0; }",
    );
}

#[test]
fn a_name_holding_a_lone_surrogate_is_written_in_the_contracts_encoding() {
    // I-674 (D-786): `"\ud800"` names its member by upstream's literal
    // encoding (a marker and the code point naming the surrogate) on every
    // route: a literal's key, an object type's member, a read, a pattern
    // and its rest, a class's field, an enum member; never U+FFFD.
    let source = "interface I { \"\\ud800\": number }\nclass C { \"\\udbff\" = 5; }\nenum E { \"\\udc00\" = 3 }\nfunction f(i: I): number {\n  const o = { \"\\ud800\": 7, b: 2 };\n  const { \"\\ud800\": v, ...rest } = o;\n  return i[\"\\ud800\"] + v + rest.b + new C()[\"\\udbff\"] + E[\"\\udc00\"];\n}\n";
    let typed_ast = lowered(source);
    let text = format!("{typed_ast:?}");
    for named in [
        "\u{10FFFE}\u{100000}",
        "\u{10FFFE}\u{1003FF}",
        "\u{10FFFE}\u{100400}",
    ] {
        assert!(text.contains(&format!("{named:?}")), "{named:?}");
    }
    assert!(!text.contains('\u{FFFD}'), "{text}");
}
