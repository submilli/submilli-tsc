//! `Object`'s members, keys and generic function values left of the full
//! lowering, through the API (INT-089, D-529, D-530): `Object`'s members of
//! a primitive as the prelude declares them (I-163, O-112), an optional
//! field named after one read off a plain object (I-397), a copy of a union
//! of tuples' value (I-420), a built-in's member by a key of a type
//! parameter of one name (I-442), a member of a union of classes'
//! instances by a key of numbers (I-445). Calls of `Object`'s members a
//! union's objects hold two ways are `lowering_call_forms`' (I-453), an
//! instantiation expression of a value that may be absent
//! `lowering_calls_and_chains`' (I-414), calls by keys of a bound of
//! classes `lowering_keyed_class_values`' (I-443). Each runs through
//! upstream's back end in the parity crate (`tests/lowering/776_*` to
//! `783_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedArrayElement, TypedExpr, TypedExprKind};
use submilli_front_end::{ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(5);

/// The messages of `source`'s diagnostics.
fn messages(source: &str) -> Vec<String> {
    typecheck_to_typed_ast(source, FILE)
        .1
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// The typed AST of `source`, which must lower with no diagnostic.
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

fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

const UNRELATED_ERROR: &str = "const unrelated: number = \"x\";\n";
const UNRELATED_MESSAGE: &str = "Type 'string' is not assignable to type 'number'.";

/// `source` beside an error of the checker's: that error alone (INT-026).
fn has_only_the_checkers_error(source: &str) {
    let with_error = format!("{UNRELATED_ERROR}{source}");
    assert_eq!(messages(&with_error), [UNRELATED_MESSAGE], "{with_error}");
}

// ---------------------------------------------------------------------
// `Object`'s members (I-163, I-397)
// ---------------------------------------------------------------------

#[test]
fn objects_members_of_a_primitive_are_the_preludes() {
    // (I-163, O-112.) The checker reads `Object`'s members through a
    // primitive's apparent type, as TypeScript does; the prelude's `Object`
    // declares `toString` and `toJson`, and no primitive's interface a
    // locale method: TypeScript's TS2339 against the runtime's library.
    assert_eq!(
        messages("function f(x: string | number): string {\n  return x.toLocaleString();\n}\n"),
        ["Property 'toLocaleString' does not exist on type 'string | number'."]
    );
    assert_eq!(
        messages("function f(x: number | { n: number }): unknown {\n  return x.valueOf;\n}\n"),
        ["Property 'valueOf' does not exist on type 'number | { n: number; }'."]
    );
    // What the prelude declares lowers: `toString` of each, `valueOf` of a
    // primitive, `toJson` of an object through `Object`.
    for body in [
        "return x.toString();",
        "return String(x.valueOf());",
        "return y.toJson();",
    ] {
        lowered(&format!(
            "function f(x: string | number, y: {{ n: number }}): string {{\n  {body}\n}}\n"
        ));
    }
}

#[test]
fn an_optional_field_named_after_an_objects_member_is_read_by_name() {
    // (I-397.) The field's read by name, which JavaScript gives the
    // inherited member where the object has no own property (the pinned
    // back end gives `undefined`: SUB-2526, row
    // `optional-inherited-member-read`, parity 782 in the ledger). A name
    // the checker's `Object` does not declare is the error of row
    // `optional-inherited-member-type` (O-176, PRF-007).
    for (body, rejected) in [
        ("return h.toString?.() ?? \"\";", false),
        ("return typeof h.valueOf;", true),
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(
            &format!(
                "function t(h: {{ toString?: () => string; valueOf?: () => unknown }}): string {{\n  {body}\n}}\n"
            ),
            FILE,
        );
        let messages: Vec<&str> = diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        let expected: &[&str] = if rejected {
            &[
                "`valueOf` of a value that may have no own property of the name, which JavaScript reads from `Object.prototype`",
            ]
        } else {
            &[]
        };
        assert_eq!(messages, expected, "{body}");
        assert!(
            rejected
                || expressions(&typed_ast)
                    .iter()
                    .any(|expression| matches!(expression.kind, TypedExprKind::FieldAccess { .. })),
            "{body}"
        );
    }
}

// ---------------------------------------------------------------------
// A copy of a union of tuples' value (I-420)
// ---------------------------------------------------------------------

/// Whether `typed_ast` views an array of `unknown` elements with a spread
/// as the union `view`, with no check.
fn views_copy_as(typed_ast: &TypedAst, view: &str) -> bool {
    expressions(typed_ast).iter().any(|expression| {
        let TypedExprKind::Cast {
            value,
            target_ty,
            check: None,
        } = &expression.kind
        else {
            return false;
        };
        let copied = typed_ast.try_expr(*value).unwrap();
        matches!(target_ty, Type::Union(_))
            && target_ty.to_string() == view
            && matches!(&copied.kind, TypedExprKind::ArrayLiteral { elements, element_ty: Type::Unknown }
                if elements.iter().any(|element| matches!(element, TypedArrayElement::Spread(_))))
    })
}

#[test]
fn a_copy_of_a_union_of_tuples_is_viewed_as_the_union() {
    // (I-420.) TypeScript types the literal as the union of each member's
    // copy; it holds the value's elements.
    for (body, view) in [
        ("return u(...[...v]);", "[number] | [string, string]"),
        (
            "const c: [number] | [string, string] = [...v];\n  return c.length;",
            "[number] | [string, string]",
        ),
        (
            "const c: [number, number] | [number, string, string] = [7, ...v];\n  return c.length;",
            "[number, number] | [number, string, string]",
        ),
    ] {
        let source = format!(
            "function u(...xs: [number] | [string, string]): number {{\n  return xs.length;\n}}\nfunction w(v: [number] | [string, string]): number {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(views_copy_as(&typed_ast, view), "{source}");
    }
    // A copy of one tuple, or of an array, is no union's: the literal's own
    // type, as before.
    let typed_ast = lowered(
        "function w(v: [number, string]): number {\n  const c = [...v];\n  return c.length;\n}\n",
    );
    assert!(
        !expressions(&typed_ast)
            .iter()
            .any(|expression| matches!(expression.kind, TypedExprKind::Cast { .. })),
        "a tuple's copy"
    );
    has_only_the_checkers_error(
        "function w(v: [number] | [string, string]): number {\n  const c: [number] | [string, string] = [...v];\n  return c.length;\n}\n",
    );
}

// ---------------------------------------------------------------------
// A built-in's member by a key of a type parameter of one name (I-442)
// ---------------------------------------------------------------------

#[test]
fn a_built_ins_member_by_a_key_of_one_name_is_read_at_its_constraint() {
    // (I-442.) The member of the key's one name, of the type of that
    // member (the access's base constraint), which a value of the access is
    // read through; through `?.` the chain is of the constraint too.
    for (signature, body, ty) in [
        (
            "<K extends \"get\">(t: Map<string, number>, k: K)",
            "return typeof t[k];",
            None,
        ),
        // (`Map` is a class since SUB-489, INT-123: its member by such a
        // key is a class's, read by the key's name and cast to the
        // constraint's type, as a script class's is: below.)
        (
            "<K extends \"size\">(t: Map<string, number>, k: K)",
            "return t[k] * 2;",
            None,
        ),
        (
            "<K extends \"length\">(xs: number[], k: K)",
            "return xs[k];",
            Some(Type::Number),
        ),
        (
            "<K extends \"length\">(s: string, k: K)",
            "return s[k];",
            Some(Type::Number),
        ),
        (
            "<K extends \"get\">(t: Map<string, number>, k: K)",
            "return t[k](\"a\") ?? -1;",
            None,
        ),
        (
            "<K extends \"size\">(t: Map<string, number> | undefined, k: K)",
            "return t?.[k];",
            None,
        ),
        // (Round 4.) Of a type parameter's value, through `?.`, the read at
        // the member's own type, not the chain's.
        (
            "<T extends number[], K extends \"length\">(t: T | undefined, k: K)",
            "t = t;\n  return t?.[k] ?? -1;",
            Some(Type::union(vec![Type::Number, Type::Undefined])),
        ),
        // The same, `t` read again (never assigned, D-816).
        (
            "<T extends number[], K extends \"length\">(t: T | undefined, k: K)",
            "return t?.[k] ?? -1;",
            Some(Type::union(vec![Type::Number, Type::Undefined])),
        ),
    ] {
        let source = format!("function m{signature}: unknown {{\n  {body}\n}}\n");
        let typed_ast = lowered(&source);
        if signature.contains("Map") && body.contains("t[k] *") {
            assert!(
                expressions(&typed_ast).iter().any(|expression| matches!(
                    &expression.kind,
                    TypedExprKind::Cast { target_ty: Type::Refined { ty, .. }, .. }
                        if **ty == Type::Number
                )),
                "{source}"
            );
        }
        // (The chain: its held form's sequence, or the conditional of a
        // variable read again.)
        if let Some(ty) = ty {
            assert!(
                expressions(&typed_ast).iter().any(|expression| matches!(
                    expression.kind,
                    TypedExprKind::Sequence { .. } | TypedExprKind::Ternary { .. }
                ) && expression.ty == ty),
                "{source}"
            );
        }
        has_only_the_checkers_error(&source);
    }
    // A method read as a value is refused as by its name (D-353; a class's
    // since SUB-489, INT-123); a write by such a key is the write of its
    // one member (I-470, INT-096; `lowering_members_and_keys.rs`).
    assert_eq!(
        messages(
            "function m<K extends \"get\">(t: Map<string, number>, k: K): unknown {\n  const g = t[k];\n  return g;\n}\n"
        ),
        [not_lowered(
            "the method `get` of the class `Map` read as a value"
        )]
    );
    assert!(
        messages(
            "function m<K extends \"length\">(xs: number[], k: K): number {\n  xs[k] = 1;\n  return xs.length;\n}\n"
        )
        .is_empty()
    );
}

// ---------------------------------------------------------------------
// A member of a union of classes' instances by a key of numbers (I-445)
// ---------------------------------------------------------------------

const NUMBERED: &str = "class A {\n  0 = \"a0\";\n  1 = \"a1\";\n  x = 1;\n}\nclass B {\n  0 = \"b0\";\n  1 = \"b1\";\n  x = 2;\n}\n";

/// Whether `typed_ast` tests a value's class (`instanceof`).
fn tests_class(typed_ast: &TypedAst) -> bool {
    expressions(typed_ast)
        .iter()
        .any(|expression| matches!(expression.kind, TypedExprKind::InstanceOf { .. }))
}

#[test]
fn a_member_of_classes_by_a_key_of_numbers_is_read_by_class() {
    // (I-445.) Each number names the member of its canonical text, read by
    // class, beside names; of a type parameter's key, written too.
    // (PRF-021, D-935: the write `u[k] = "z"` writes through the union
    // `A | B`, row `union-member-write`'s error, beside the checker's.)
    for (signature, body, writes) in [
        ("<K extends 0>(u: A | B, k: K)", "return u[k];", &[][..]),
        ("(u: A | B, k: 0 | 1)", "return u[k];", &[][..]),
        ("(u: A | B, k: 0 | \"x\")", "return String(u[k]);", &[][..]),
        ("(u: A | B, k: 0 | \"0\")", "return u[k];", &[][..]),
        (
            "<K extends 0>(u: A | B, k: K)",
            "u[k] = \"z\";\n  return u[k];",
            &["u[k]"][..],
        ),
        (
            "<K extends 0>(u: A | B | undefined, k: K)",
            "return u?.[k] ?? \"\";",
            &[][..],
        ),
    ] {
        let source = format!("{NUMBERED}function r{signature}: string {{\n  {body}\n}}\n");
        let typed_ast = lowered_writing(&source, writes);
        assert!(tests_class(&typed_ast), "{source}");
        let with_error = format!("{UNRELATED_ERROR}{source}");
        let (_, others) = common::typecheck_writing_through_unions(&with_error, FILE, writes);
        let others: Vec<String> = others.into_iter().map(|d| d.message).collect();
        assert_eq!(others, [UNRELATED_MESSAGE], "{with_error}");
    }
    // (Round 1.) A call by such a key of the classes' methods and fields.
    for (signature, body) in [
        ("(u: C | D, k: 0 | 1)", "return u[k]();"),
        ("<K extends 0>(u: C | D, k: K)", "return u[k]();"),
    ] {
        let source = format!(
            "class C {{\n  0(): string {{\n    return \"c0\";\n  }}\n  1 = (): string => \"c1\";\n}}\nclass D {{\n  0(): string {{\n    return \"d0\";\n  }}\n  1 = (): string => \"d1\";\n}}\nfunction r{signature}: string {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(tests_class(&typed_ast), "{source}");
    }
    // A key of `number`, which names no one member, and a union that holds
    // an array, whose numbers are its elements: the routes' refusals.
    assert_eq!(
        messages(&format!(
            "{NUMBERED}function r(u: A | B, k: 0 | 1 | 2): unknown {{\n  return u[k as 0 | 1];\n}}\nfunction s<K extends 0>(u: A | string[], k: K): string {{\n  return u[k];\n}}\n"
        )),
        [not_lowered("the element `u[k]` of a union of types")]
    );
}

/// `A | B` of `count` numbered members each, read by a key of the numbers.
fn many_numbers(count: usize) -> String {
    let mut classes = String::new();
    for class in ["A", "B"] {
        let _ = writeln!(classes, "class {class} {{");
        for index in 0..count {
            let _ = writeln!(classes, "  {index} = {index};");
        }
        classes.push_str("}\n");
    }
    let key = (0..count)
        .map(|index| index.to_string())
        .collect::<Vec<_>>()
        .join(" | ");
    format!("{classes}function r(u: A | B, k: {key}): number {{\n  return u[k];\n}}\n")
}

#[test]
fn the_names_of_a_key_of_many_numbers_are_found_in_linear_time() {
    // (I-445.) One lookup per name of the key: a key of 400 numbers on
    // classes of 400 numbered members lowers in bounded time; one of 2,000,
    // whose chain of tests is deeper than the tree's height, stops at the
    // limit, as soon.
    let started = Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&many_numbers(400), FILE);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let started_deep = Instant::now();
    let deep = messages(&many_numbers(2_000));
    let elapsed = started.elapsed();
    assert_eq!(
        deep,
        ["lowered expression nesting exceeds the compiler limit of 1024 levels"]
    );
    assert!(
        elapsed < Duration::from_secs(60),
        "keys of many numbers took {elapsed:?} ({:?} the deeper)",
        started_deep.elapsed()
    );
}

#[test]
fn the_other_forms_lower_in_programs_with_errors_with_the_checkers_alone() {
    // (INT-026.) The forms other files test (I-414, I-443, I-453) beside an
    // error of the checker's: that error alone.
    for source in [
        "function id<T>(x: T): T {\n  return x;\n}\nfunction f(h: typeof id | null | undefined): unknown {\n  return h<number>;\n}\n",
        "function id<T>(x: T): T {\n  return x;\n}\nfunction f<F extends typeof id>(h: F | undefined): unknown {\n  return h<number>;\n}\n",
        "function id<T>(x: T): T {\n  return x;\n}\nfunction f<F extends typeof id | null>(h: F): unknown {\n  return h<number>;\n}\n",
        "function id<T>(x: T): T {\n  return x;\n}\nfunction f<G extends typeof id, F extends G | null>(h: F): unknown {\n  return h<number>;\n}\nfunction e<A extends typeof id | null, B extends A | undefined>(h: B): unknown {\n  return h<number>;\n}\n",
        "interface T {\n  toString(): string;\n  k?: number;\n}\nclass C {\n  toString(): string {\n    return \"c\";\n  }\n}\nclass D {\n  v = 1;\n}\nfunction f(u: T | C | D): string {\n  return u.toString();\n}\n",
        "class A {\n  m(): number {\n    return 1;\n  }\n  n(): number {\n    return 2;\n  }\n}\nclass B {\n  m(): number {\n    return 3;\n  }\n  n(): number {\n    return 4;\n  }\n}\nfunction h<T extends A | B, K extends \"m\" | \"n\">(c: T, k: K): number {\n  return c[k]();\n}\n",
        "interface T {\n  toString(): string;\n}\ntype B = { toString: () => string };\nfunction f(u: T | B | number): string {\n  return u.toString();\n}\n",
    ] {
        lowered(source);
        has_only_the_checkers_error(source);
    }
}
