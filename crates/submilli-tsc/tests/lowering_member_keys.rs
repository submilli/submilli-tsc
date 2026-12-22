//! Keys and elements INT-031 leaves, through the API (INT-033, D-270): a
//! key whose values may name a member as well as an element (the key's
//! name tested), an element of a union whose member is an intersection
//! (viewed as its indexed part), a member of a branded primitive's other
//! part (read as JavaScript reads it), a tuple part's own `length`, and a
//! member or a field of a generic intersection (through its base
//! constraint's view). The parity crate runs such trees through upstream's
//! back end (`submilli-tsc-contract-parity/tests/lowering/292_*.ts` and
//! on); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{BinOp, ExprId, FileId, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The typed AST of `source`, which writes through a union at each of
/// `writes` (row `union-member-write`'s error, STC0075, PRF-021, D-935)
/// and must lower with no other diagnostic (D-235).
fn lowered_writing(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_through_unions(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The typed AST of `source`, whose diagnostics are exactly `expected`:
/// each one's source text and message, in order (D-235).
fn lowered_reporting(source: &str, expected: &[(&str, String)]) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let found: Vec<(&str, String)> = diagnostics
        .iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (&source[start..end], diagnostic.message.clone())
        })
        .collect();
    assert_eq!(found, expected, "{source}");
    typed_ast
}

/// Row `generic-limits`' error at a tuple's key that is no numeric
/// literal (STC0077, O-34, PRF-021, D-935).
fn tuple_key(tuple: &str) -> String {
    format!(
        "A tuple of type '{tuple}' is indexed by a key that is no numeric literal; this language profile reads a tuple's element only by a numeric literal."
    )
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

/// The key tests of the tree: `#key_n === "<name>"`, by name.
fn key_tests(typed_ast: &TypedAst) -> Vec<String> {
    expressions(typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Binary {
                op: BinOp::Eq,
                lhs,
                rhs,
            } => match (&expr(typed_ast, *lhs).kind, &expr(typed_ast, *rhs).kind) {
                (TypedExprKind::LocalRef { ident, .. }, TypedExprKind::String(name))
                    if ident.name.starts_with("#key_") =>
                {
                    Some(name.clone())
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The sequences that hold a receiver then a key by its name.
fn keyed_sequences(typed_ast: &TypedAst) -> usize {
    expressions(typed_ast)
        .iter()
        .filter(|e| match &e.kind {
            TypedExprKind::Sequence { stmts, .. } => match stmts.as_slice() {
                [receiver, key] => {
                    declared(typed_ast, *receiver).starts_with("#member_")
                        && declared(typed_ast, *key).starts_with("#key_")
                }
                _ => false,
            },
            _ => false,
        })
        .count()
}

#[test]
fn a_key_that_may_name_a_member_tests_its_name() {
    // `xs[k]`, `k: "length" | 0` (I-167): the receiver held, then the key
    // by its name, then `#key_n === "length" ? <the member> : <the
    // element>`, on every route by index: an array, a tuple, a string, a
    // type parameter's value through its bound, a union (one group, and
    // decided by the tag), an intersection's indexed part; a string enum
    // of both, a `keyof`, and a key of members only. (PRF-021, D-935: the
    // tuple's `x[k]` is row `generic-limits`' STC0077 at its key, which
    // may be the number 0.)
    let typed_ast = lowered_reporting(
        "enum L { N = \"length\", Z = \"0\" }\n\
         type KK = keyof { length: number; 0: number };\n\
         function a(xs: number[], k: \"length\" | 0): number { return xs[k]; }\n\
         function t(x: [number, string], k: \"length\" | 0): number { return x[k]; }\n\
         function s(x: string, k: \"length\" | 0): number | string { return x[k]; }\n\
         function g<T extends number[]>(x: T, k: \"length\" | 0): number { return x[k]; }\n\
         function o(x: number[] | string[], k: \"length\" | 0): number | string { return x[k]; }\n\
         function d(x: number[] | string, k: \"length\" | 0): number | string { return x[k]; }\n\
         function p(x: number[] & { extra?: number }, k: \"length\" | 0): number { return x[k]; }\n\
         function e(xs: number[], k: L): number { return xs[k]; }\n\
         function y(xs: number[], k: KK): number { return xs[k]; }\n\
         function m(x: RegExpMatchArray, k: \"index\" | \"input\"): number | string | undefined { return x[k]; }\n\
         function n(x: string | { length: number; 0: string }, k: \"length\" | 0): number | string { return x[k]; }\n\
         function main(): number { return 0; }",
        &[("k", tuple_key("[number, string]"))],
    );
    assert_eq!(keyed_sequences(&typed_ast), 11);
    let tests = key_tests(&typed_ast);
    // One test each, but the members-only key's one (its last member is
    // read with no test) and the dispatched union's, inside no branch.
    assert_eq!(
        tests.iter().filter(|name| *name == "length").count(),
        10,
        "{tests:?}"
    );
    // An object's element by the key's name, a string's by its number.
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::IndexAccess { index, .. }
            if matches!(&expr(&typed_ast, *index).kind, TypedExprKind::LocalRef { ident, .. } if ident.name.starts_with("#key_"))
    )));
    assert_eq!(tests.iter().filter(|name| *name == "index").count(), 1);
    assert!(!tests.iter().any(|name| name == "input"));
    // The dispatched union tests the value's tag inside each key branch.
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::TypeofTag { .. }))
    );
}

#[test]
fn a_member_named_twice_by_a_key_is_tested_once() {
    // `L.N | "length" | 0`: two values of one name, one test.
    let typed_ast = lowered(
        "enum L { N = \"length\" }\n\
         function f(xs: number[], k: L.N | \"length\" | 0): number { return xs[k]; }\n\
         function main(): number { return 0; }",
    );
    assert_eq!(key_tests(&typed_ast), ["length"]);
}

#[test]
fn a_key_of_a_method_is_refused_where_the_method_read_as_a_value_is_more_than_tested() {
    // `xs[k]`, `k: "length" | "push"`: a method read off a value is lowered
    // where the read is only tested (INT-052, `lowering_function_values`);
    // elsewhere the refusal names it.
    assert_eq!(
        messages(
            "function f(xs: number[], k: \"length\" | \"push\"): unknown { return xs[k]; }\nfunction main(): number { return 0; }"
        ),
        [not_lowered("the method `xs[k]` read as a value")]
    );
}

#[test]
fn an_element_of_a_union_with_an_intersection_member_views_its_part() {
    // `x[0]` of a `(number[] & { extra?: number }) | string` and of a
    // `(number[] & { extra?: number }) | number[]` (I-169): the group that
    // holds the intersection viewed as its indexed part, decided by the
    // tag, or the one group's receiver viewed as the union of its parts;
    // a write too. (PRF-021, D-935: `w`'s `x[i] = 1` writes through the
    // union, row `union-member-write`'s STC0075.)
    let typed_ast = lowered_writing(
        "function a(x: (number[] & { extra?: number }) | string): number | string { return x[0]; }\n\
         function b(x: (number[] & { extra?: number }) | number[], i: number): number { return x[i]; }\n\
         function w(x: (number[] & { extra?: number }) | number[], i: number): void { x[i] = 1; }\n\
         function c(x: (number[] & { e?: number }) | (string[] & { f?: string }), i: number): number | string { return x[i]; }\n\
         function main(): number { return 0; }",
        &["x[i]"],
    );
    let part_views: Vec<&Type> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                target_ty: Type::Refined { ty, .. },
                check: None,
                ..
            } => Some(&**ty),
            _ => None,
        })
        .collect();
    // `a`'s group of objects as `number[]`; `b`'s and `w`'s receivers as
    // `number[]`; `c`'s as `number[] | string[]`.
    assert_eq!(
        part_views
            .iter()
            .filter(|ty| matches!(ty, Type::Array(element) if **element == Type::Number))
            .count(),
        3,
        "{part_views:?}"
    );
    assert!(part_views.iter().any(|ty| matches!(ty, Type::Union(_))));
    // A branded string is its primitive: no part's view.
    let branded = lowered(
        "function f(x: (string & { b?: \"x\" }) | string, i: number): string { return x[i]; }\n\
         function main(): number { return 0; }",
    );
    assert!(
        !expressions(&branded)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Cast { .. }))
    );
}

#[test]
fn a_member_of_a_branded_primitives_other_part_is_read_as_javascript_reads_it() {
    // `x.a` of a `string & I`, `b.__brand` (I-170), where TypeScript's type
    // of the read holds `undefined`: JavaScript reads the primitive's
    // property, `undefined`: the receiver held for its effect, then
    // `undefined`, of that type.
    let typed_ast = lowered(
        "interface I { a?: number }\n\
         type Id = string & { __brand?: \"id\" };\n\
         function f(x: string & I): number | undefined { return x.a; }\n\
         function g(b: Id): \"id\" | undefined { return b.__brand; }\n\
         function h(b: Id): \"id\" | undefined { return b[\"__brand\"]; }\n\
         function main(): number { return 0; }",
    );
    let brands: Vec<&TypedExpr> = expressions(&typed_ast)
        .into_iter()
        .filter(|e| match &e.kind {
            TypedExprKind::Sequence { stmts, result } => {
                matches!(stmts.as_slice(), [held] if declared(&typed_ast, *held).starts_with("#member_"))
                    && matches!(expr(&typed_ast, *result).kind, TypedExprKind::Undefined)
            }
            _ => false,
        })
        .collect();
    assert_eq!(brands.len(), 3);
    // Of TypeScript's types, which hold `undefined`.
    assert!(
        brands
            .iter()
            .all(|e| matches!(&e.ty, Type::Union(members) if members.contains(&Type::Undefined)))
    );
    // A required brand's read is of the type `undefined` (row
    // `brand-member`, O-135): the same value, of a type parameter, by a key
    // and by a pattern too.
    let typed_ast = lowered(
        "interface I { a: number }\n\
         type Id = string & { __brand: \"id\" };\n\
         function f(x: string & I): undefined { return x.a; }\n\
         function g(b: Id): undefined { return b[\"__brand\"]; }\n\
         function h<T extends Id>(x: T): undefined { return x.__brand; }\n\
         function i(b: Id): string { const { __brand } = b; return String(__brand); }\n\
         function main(): number { return 0; }",
    );
    let phantoms = expressions(&typed_ast)
        .into_iter()
        .filter(|e| match &e.kind {
            TypedExprKind::Sequence { result, .. } => {
                e.ty == Type::Undefined
                    && matches!(expr(&typed_ast, *result).kind, TypedExprKind::Undefined)
            }
            _ => false,
        })
        .count();
    assert_eq!(phantoms, 4);
    for (source, message) in [
        (
            "interface I { a: number }\nfunction f(x: string & I): number { return x.a; }",
            "Type 'undefined' is not assignable to type 'number'.",
        ),
        (
            "type Id = string & { __brand: \"id\" };\nfunction f(b: Id): string { return b[\"__brand\"]; }",
            "Type 'undefined' is not assignable to type 'string'.",
        ),
        (
            "type Id = string & { __brand: \"id\" };\nfunction f<T extends Id>(x: T): \"id\" { return x.__brand; }",
            "Type 'undefined' is not assignable to type '\"id\"'.",
        ),
    ] {
        let source = format!("{source}\nfunction main(): number {{ return 0; }}");
        assert_eq!(messages(&source), [message], "{source}");
    }
    // An array's part is no brand (`Array.isArray`'s narrowing of a
    // `number`, I-848): its member keeps TypeScript's type, which no tree
    // gives with a number's `undefined`: refused. A call of its method
    // lowers, the number's a call of `undefined`.
    let source = "function f(x: number & string[]): number { return x.length; }\nfunction main(): number { return 0; }";
    assert_eq!(
        messages(source),
        [not_lowered(
            "the member `x.length` of a branded primitive's brand"
        )]
    );
    lowered(
        "function f(x: string | readonly string[]): number { return Array.isArray(x) ? x.push(\"q\") : 0; }\nfunction main(): number { return 0; }",
    );
}

#[test]
fn a_tuple_parts_own_length_is_arrays_through_the_parts_view() {
    // `t.length`, `t["length"]` of a `[number, string] & { extra?: number
    // }` (I-172, D-264): `Array`'s `length` of the value viewed as the
    // tuple part, as a plain tuple's is read; of a type parameter whose
    // bound is such an intersection too.
    let typed_ast = lowered(
        "const L = \"length\";\n\
         function n(t: [number, string] & { extra?: number }): number { return t.length + t[\"length\"] + t[L]; }\n\
         function g<T extends [number, string] & { extra?: number }>(t: T): number { return t.length; }\n\
         function main(): number { return 0; }",
    );
    let reads: Vec<&Type> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::InterfacePropertyAccess { receiver, name, .. }
                if name.name == "length" =>
            {
                Some(&expr(&typed_ast, *receiver).ty)
            }
            _ => None,
        })
        .collect();
    assert_eq!(reads.len(), 4, "{reads:?}");
    assert!(reads.iter().all(|ty| matches!(
        ty,
        Type::Refined { ty, .. } if matches!(**ty, Type::Tuple(_))
    )));
}

#[test]
fn a_member_of_a_generic_intersection_is_read_through_its_constraint() {
    // `x.length`, `x.push(1)`, `x["length"]` of a `T & { extra?: number }`
    // with `T extends number[]` (I-173): one view of the value's own type
    // as the part of its base constraint; `x.a` of a `T & { extra?: number
    // }` with `T extends { a: number }` (I-174), and of `const o = { ...t,
    // b: 1 }`: a field of the value viewed as its constraint.
    let typed_ast = lowered(
        "interface I { a: number }\n\
         function f<T extends number[]>(x: T & { extra?: number }): number { x.push(1); return x.length + x[\"length\"]; }\n\
         function u<T extends number[]>(x: (T & { extra?: number }) | string): number { return x.length; }\n\
         function a<T extends { a: number }>(x: T & { extra?: number }): number { return x.a; }\n\
         function s<T extends { a: number }>(t: T): number { const o = { ...t, b: 1 }; return o.a + o.b; }\n\
         function i<T extends I>(x: T & { extra?: number }): number { return x.a; }\n\
         function b<T extends number[] & { extra?: number }>(x: T | string): number { return x.length; }\n\
         function main(): number { return 0; }",
    );
    let views: Vec<(&Type, &Type)> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                target_ty: Type::Refined { original, ty },
                check: None,
                ..
            } => Some((&**original, &**ty)),
            _ => None,
        })
        .collect();
    // The generic value refined: by the array part (`push`, `length`,
    // `["length"]`, the union's group, and the group of a type parameter
    // whose bound is the intersection, refined as itself, not as its
    // bound's view), by the object constraint (`x.a`,
    // `o.a`, and `x.a` of `T extends I`, whose constraint `I & { extra?:
    // number }` is one object type, O-50).
    let of_generic = |original: &Type| {
        matches!(original, Type::TypeVar(_))
            || matches!(original, Type::Refined { original, .. } if matches!(**original, Type::TypeVar(_)))
    };
    assert_eq!(
        views
            .iter()
            .filter(|(original, ty)| of_generic(original)
                && matches!(ty, Type::Array(element) if **element == Type::Number))
            .count(),
        5,
        "{views:?}"
    );
    assert_eq!(
        views
            .iter()
            .filter(|(original, ty)| of_generic(original)
                && matches!(ty, Type::Object { fields, .. } if fields.contains_key("a")))
            .count(),
        3,
        "{views:?}"
    );
}

#[test]
fn a_generic_intersection_of_a_primitive_or_an_index_signature_reads_through_its_constraint() {
    // `x.length`, `x.charAt(1)` of a `T & { e?: number }` with `T extends
    // string`: its values are strings, read through the view of the value
    // as its constraint, as a type parameter's through its bound; `x.k` of
    // one with `T extends Record<string, number>`: the constraint's index
    // signature reads the field.
    let typed_ast = lowered(
        "function f<T extends string>(x: T & { e?: number }): number { return x.length; }\n\
         function c<T extends string>(x: T & { e?: number }): string { return x.charAt(1); }\n\
         function r<T extends Record<string, number>>(x: T & { e?: number }): number { return x.k; }\n\
         function main(): number { return 0; }",
    );
    let views: Vec<&Type> = expressions(&typed_ast)
        .iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                target_ty: Type::Refined { original, ty },
                check: None,
                ..
            } if matches!(**original, Type::Refined { .. }) => Some(&**ty),
            _ => None,
        })
        .collect();
    assert_eq!(
        views
            .iter()
            .filter(|ty| matches!(ty.peel(), Type::String))
            .count(),
        2,
        "{views:?}"
    );
    assert!(
        views
            .iter()
            .any(|ty| matches!(ty, Type::Object { index: Some(_), .. })),
        "{views:?}"
    );
    // A field the value's own lowering holds is read on it, with no view:
    // `x.a` of a `T & I`, the refinement of `T` by the script's interface,
    // `x.k` of a `T & { [k: string]: number }`, and `x.a` of a `T & I` whose
    // `T` has a bound.
    let own = lowered(
        "interface I { a: number }\n\
         function f<T>(x: T & I): number { return x.a; }\n\
         function g<T>(x: T & { [k: string]: number }): number { return x.k; }\n\
         function h<T extends { b: number }>(x: T & I): number { return x.a; }\n\
         function main(): number { return 0; }",
    );
    assert!(
        !expressions(&own)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::Cast { .. })),
        "{:#?}",
        expressions(&own)
    );
    // A call of the function a constraint's field holds reads the field
    // through the value's view as its constraint, then calls it (INT-042,
    // `lowering_value_calls.rs`).
    let typed_ast = lowered(
        "function f<T extends { a: () => number }>(x: T & { e?: number }): number { return x.a(); }\nfunction main(): number { return 0; }",
    );
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::CallClosure { callee, .. }
            if matches!(&expr(&typed_ast, *callee).kind, TypedExprKind::FieldAccess { name, .. } if name.name == "a")
    )));
}

#[test]
fn a_brand_of_a_generic_value_and_a_key_of_a_type_parameter_lower() {
    // Review round 1: a member a primitive lacks of a generic intersection
    // whose values are a primitive's, and of a type parameter whose bound
    // is a branded primitive (`undefined`, as JavaScript reads it); a key of
    // a type parameter whose constraint may name a member (its values'
    // names tested).
    let typed_ast = lowered(
        "type Id = string & { __brand?: \"id\" };\n\
         function f<T extends string>(x: T & { e?: number }): number | undefined { return x.e; }\n\
         function g<T extends number>(x: T & { b?: \"id\" }): string { return String(x.b); }\n\
         function u<T extends string>(x: (T & { e?: number }) | number[]): number { return x.length; }\n\
         function p<T extends Id>(x: T): string { return String(x.__brand); }\n\
         function q<T extends Id>(x: T): number { return x.length; }\n\
         function k<K extends \"length\" | 0>(xs: number[], key: K): number { return xs[key]; }\n\
         function h<T extends string & { e?: number }>(x: T & { f?: number }): number | undefined { return x.e; }\n\
         function j<T extends string>(x: T & { e?: number }): number | undefined { return x[\"e\"]; }\n\
         function main(): number { return 0; }",
    );
    let brands = expressions(&typed_ast)
        .iter()
        .filter(|e| match &e.kind {
            TypedExprKind::Sequence { result, .. } => {
                matches!(expr(&typed_ast, *result).kind, TypedExprKind::Undefined)
            }
            _ => false,
        })
        .count();
    assert_eq!(brands, 5);
    assert_eq!(key_tests(&typed_ast), ["length"]);
    // A key of a type parameter of numbers indexes as a number's (review
    // round 3).
    lowered(
        "function k<K extends 0 | 1>(xs: number[], key: K): number { return xs[key]; }\nfunction main(): number { return 0; }",
    );
    // A brand's member named by an array index beside an array is the
    // union's element, refused where the base refused it (review round 3).
    assert_eq!(
        messages(
            "function f(x: (number & { 1?: string }) | string[]): string | undefined { return x[1]; }\nfunction main(): number { return 0; }"
        ),
        [not_lowered("the element `x[1]` of a union of types")]
    );
    // A method of a generic intersection's script interface constraint is
    // its field's function through the same view (INT-042, I-186,
    // `lowering_value_calls.rs`).
    lowered(
        "interface M { m(): number }\nfunction f<T extends M>(x: T & { e?: number }): number { return x.m(); }\nfunction main(): number { return 0; }",
    );
}

#[test]
fn a_generic_intersections_element_and_parts_through_its_bound_lower() {
    // Review round 1: an element at a tuple index of a generic
    // intersection whose bound is a tuple (by the key's name, as a type
    // parameter's element), and the programs of the base's refusal test
    // that INT-033 replaced: a key that is a name, two type parameters,
    // an element by a number.
    let typed_ast = lowered(
        "const L = \"length\";\n\
         function t<T extends [number, string]>(x: T & { f?: number }): number { return x[0]; }\n\
         function a<T extends string[]>(x: T & { extra?: number }): number { return x[L]; }\n\
         function b<T extends number[], U extends { extra?: number }>(x: T & U): number { return x.length; }\n\
         function c<T extends number[]>(x: T & { extra?: number }, i: number): number { return x[i]; }\n\
         function main(): number { return 0; }",
    );
    // `x[0]` and `x[i]` by the key's name on the value as it is.
    let by_name = expressions(&typed_ast)
        .iter()
        .filter(|e| match &e.kind {
            TypedExprKind::IndexAccess { index, .. } => expr(&typed_ast, *index).ty == Type::String,
            _ => false,
        })
        .count();
    assert_eq!(by_name, 2);
    // A union whose member is a generic intersection, read by index (review
    // round 2): its group, alone, through the view of the value as its
    // constraint's indexed part, or as its constraint; by a number and by a
    // key that may name a member.
    lowered(
        "function a<T extends number[]>(x: (T & { e?: number }) | string, k: \"length\" | 0): number | string { return x[k]; }\n\
         function b<T extends string>(x: (T & { e?: number }) | number[], i: number): number | string { return x[i]; }\n\
         function c<T extends number[]>(x: (T & { e?: number }) | string, i: number): number | string { return x[i]; }\n\
         function d<T extends [number, string]>(x: (T & { e?: number }) | string): number | string { return x[0]; }\n\
         function e<T extends string>(x: (T & { e?: number }) | number[], k: \"length\" | 0): number | string { return x[k]; }\n\
         function g<T extends Uint8Array>(x: (T & { e?: number }) | string, i: number): number | string { return x[i]; }\n\
         function main(): number { return 0; }",
    );
    // A field of a type parameter's value whose bound is an array
    // intersection, through the bound's view (review round 4).
    lowered(
        "function s<T extends number[] & { e?: number }>(x: T): number | undefined { return x.e; }\nfunction main(): number { return 0; }",
    );
    // Beside other values of its group, refused as the base did (I-187).
    assert_eq!(
        messages(
            "function u<T extends number[]>(x: (T & { e?: number }) | number[], i: number): number { return x[i]; }\nfunction main(): number { return 0; }"
        ),
        [not_lowered("the element `x[i]` of a union of types")]
    );
}

#[test]
fn keys_and_parts_of_large_inputs_lower_in_bounded_time() {
    // Each walk INT-033 adds is linear in what it reads: a key's union
    // (`key_names`, its member names looked up in a set), the members of a
    // receiver's union and their parts (`indexed_view`, the validator's
    // `views_parts`), and each key test once; a key of 500 member names
    // decides each member once.
    let n = 2_000;
    let names: Vec<String> = (0..n).map(|i| format!("\"{i}\"")).collect();
    let members: Vec<String> = (0..n)
        .map(|i| format!("(number[] & {{ e{i}?: number }})"))
        .collect();
    let reads: String = (0..n).map(|_| "  s = s + xs[k];\n".to_string()).collect();
    let fields: Vec<String> = (0..500).map(|i| format!("m{i}?: number")).collect();
    let field_names: Vec<String> = (0..500).map(|i| format!("\"m{i}\"")).collect();
    let source = format!(
        "function k(xs: number[], key: {} | \"length\"): number {{ return xs[key]; }}\n\
         function u(x: {} | string, i: number): number | string {{ return x[i]; }}\n\
         function w(x: {}, i: number): number {{ return x[i]; }}\n\
         function h(xs: number[], k: \"length\" | 0): number {{\n  let s = 0;\n{reads}  return s;\n}}\n\
         function m(x: number[] & {{ {} }}, k: {} | 0): number | undefined {{ return x[k]; }}\n\
         function main(): number {{ return 0; }}\n",
        names.join(" | "),
        members.join(" | "),
        members.join(" | "),
        fields.join("; "),
        field_names.join(" | "),
    );
    let start = std::time::Instant::now();
    lowered(&source);
    let elapsed = start.elapsed();
    // A debug build runs about thirty times slower (I-166).
    let bound = if cfg!(debug_assertions) { 120 } else { 10 };
    assert!(
        elapsed < std::time::Duration::from_secs(bound),
        "{elapsed:?}"
    );
}
