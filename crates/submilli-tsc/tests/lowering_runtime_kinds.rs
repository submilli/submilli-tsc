//! Run-time tests of built-in classes and casts to a class (INT-120,
//! D-666 to D-668).
//!
//! `x instanceof Uint8Array` is the contract's `InstanceOf` of the byte
//! array type, and `x instanceof Array` the prelude's `Array.isArray(x)`;
//! a checked cast to a class is tested by the class's `instanceof` (D-662);
//! and the elements of a union whose objects read elements in two ways
//! that `typeof` does not tell apart are read and written after those
//! tests (`keyed`, `dispatch`'s `Test`). The parity crate runs such
//! programs through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/822_*.ts` to `835`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, Member, Type, TypedAst};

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

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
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

/// How many `instanceof Uint8Array` tests and `Array.isArray` calls the
/// tree holds.
fn kind_tests(typed_ast: &TypedAst) -> (usize, usize) {
    let exprs = expressions(typed_ast);
    let bytes = exprs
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
    let arrays = exprs
        .iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::GenericMethodCall { member: Member::Named(name), .. } if name.name == "isArray"))
        .count();
    (bytes, arrays)
}

/// The targets of the checked casts of the tree.
fn checked_casts(typed_ast: &TypedAst) -> Vec<Type> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                check: Some(check), ..
            } => Some((**check).clone()),
            _ => None,
        })
        .collect()
}

fn class_name(ty: &Type) -> Option<&str> {
    match ty.peel() {
        Type::ClassRef { name, .. } => Some(name),
        _ => None,
    }
}

// ---------------------------------------------------------------------
// `instanceof` of a built-in class
// ---------------------------------------------------------------------

#[test]
fn instanceof_uint8array_is_the_contracts_instance_of_the_byte_array() {
    let typed_ast = lowered(
        "function f(x: unknown): boolean {\n  return x instanceof Uint8Array;\n}\nfunction g(x: number[] | Uint8Array): number {\n  return x instanceof Uint8Array ? x.byteLength : x.length;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(kind_tests(&typed_ast), (2, 0));
    // A value of the constructor's interface that is no name of the
    // prelude's constructor (a local holding it, a parameter): another
    // object of its shape may be there, so no such test (refused, as at
    // the base: it needs the run-time test of a value's interface,
    // INT-071).
    for (source, right) in [
        (
            "function f(x: unknown): boolean {\n  const U = Uint8Array;\n  return x instanceof U;\n}\n",
            "U",
        ),
        (
            "function f(x: unknown, c: Uint8ArrayConstructor): boolean {\n  return x instanceof c;\n}\n",
            "c",
        ),
    ] {
        assert_eq!(
            messages(source),
            [not_lowered(&format!(
                "`instanceof` of the value `{right}` that is no class"
            ))],
            "{source}"
        );
    }
    // A left operand of primitives alone (the pin's TS2358 under a
    // directive) stays refused.
    assert_eq!(
        messages(
            "function f(x: string): boolean {\n  // @ts-ignore\n  return x instanceof Uint8Array;\n}\n"
        ),
        [not_lowered("`instanceof` of a primitive value")]
    );
}

#[test]
fn instanceof_array_is_the_preludes_is_array_and_its_error_the_checkers_alone() {
    // The prelude's `ArrayConstructor` has no construct signature: the
    // pin's TS2359 (I-560). The program lowers with that error alone, the
    // test the host's `Array.isArray` (INT-026).
    let source = "function f(x: unknown): boolean {\n  return x instanceof Array;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "The right-hand side of an 'instanceof' expression must be either of type 'any', a class, function, or other type assignable to the 'Function' interface type, or an object type with a 'Symbol.hasInstance' method."
        ]
    );
    assert_eq!(kind_tests(&typed_ast), (0, 1));
}

// ---------------------------------------------------------------------
// Checked casts to a class
// ---------------------------------------------------------------------

const CLASSES: &str = "class Shape {\n  constructor(readonly sides: number) {}\n  area(): number {\n    return 0;\n  }\n}\nclass Box<T> {\n  constructor(readonly value: T) {}\n}\nclass Lazy<T> {\n  constructor(readonly get: () => T) {}\n}\nclass Sub<T> extends Lazy<T> {}\nclass Plain extends Lazy<number> {}\nclass Y {\n  y = 1;\n}\n";

#[test]
fn a_checked_cast_to_a_class_is_tested_by_the_classs_instanceof() {
    let source = format!(
        "{CLASSES}function f(u: unknown, run: () => void): number {{\n  try {{\n    run();\n  }} catch (e) {{\n    return (e as Error).message.length;\n  }}\n  const s = u as Shape;\n  const b = u as Box<number>;\n  const p = u as Plain;\n  const n = u as Shape | null;\n  return s.sides + b.value + p.get() + (n === null ? 0 : 1);\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    );
    let typed_ast = lowered(&source);
    let mut classes: Vec<String> = checked_casts(&typed_ast)
        .iter()
        .map(|check| match check.peel() {
            Type::Union(members) => members
                .iter()
                .filter_map(class_name)
                .collect::<Vec<_>>()
                .join("|"),
            other => class_name(other).unwrap_or("?").to_string(),
        })
        .collect();
    classes.sort();
    assert_eq!(classes, ["Box", "Error", "Plain", "Shape", "Shape"]);
    // The generic class's check holds its type arguments: the back end's
    // validator of its instance tests its fields at them.
    assert!(checked_casts(&typed_ast).iter().any(|check| matches!(
        check.peel(),
        Type::ClassRef { name, args, .. } if name == "Box" && args.as_slice() == [Type::Number]
    )));
}

#[test]
fn a_class_tested_only_in_part_stays_refused_with_the_rows_help() {
    // At type arguments, a field of a type parameter of a function type
    // (its own, or its base's), or a type argument of one; a class beside
    // a primitive (the back end tests the primitive alone) or another
    // class (I-332, INT-071).
    for (cast, target) in [
        ("u as Lazy<number>", "Lazy<number>"),
        ("u as Sub<number>", "Sub<number>"),
        ("u as Box<() => number>", "Box<() => number>"),
        ("u as number & Y", "number & Y"),
        ("u as Shape & Y", "Shape & Y"),
    ] {
        let source = format!(
            "{CLASSES}function f(u: unknown): number {{\n  const x = {cast};\n  return 0;\n}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            found,
            [not_lowered(&format!("a cast to `{target}`"))],
            "{cast}"
        );
        // A class beside a primitive has the class's help; a function
        // part the function's (`Shape & Y` is lowered as one object of
        // fields, whose method `area` is tested by its name, I-332).
        let expected = if target == "number & Y" {
            "tests a class by its `instanceof`"
        } else {
            "how many arguments it takes"
        };
        assert!(
            diagnostics[0]
                .help
                .iter()
                .any(|help| help.contains(expected) && help.contains("row `cast-targets`")),
            "{diagnostics:#?}"
        );
    }
}

// ---------------------------------------------------------------------
// Elements of values that read them two ways
// ---------------------------------------------------------------------

#[test]
fn elements_of_arrays_and_byte_arrays_are_read_and_written_after_their_test() {
    // The reads and the writes (`=`, compound, updates, as a value) of a
    // `number[] | Uint8Array`: one `instanceof Uint8Array` each, the byte
    // arrays' view and the arrays' (parity scripts 827, 828).
    for (body, tests) in [
        ("return x[i];", 1),
        ("x[i] = 1;\n  return 0;", 1),
        ("x[0] = 1;\n  return 0;", 1),
        ("x[i] += 1;\n  return 0;", 2),
        ("return x[i]++;", 2),
        ("return ++x[i];", 2),
        ("return (x[i] = 4);", 1),
    ] {
        let source = format!(
            "function f(x: number[] | Uint8Array, i: number): number {{\n  {body}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(kind_tests(&typed_ast), (tests, 0), "{body}");
    }
    // A write's chain: an `if` of the test, each block one store.
    let typed_ast = lowered(
        "function f(x: number[] | Uint8Array, i: number): void {\n  x[i] = 1;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    let stores = typed_ast
        .stmt_ids()
        .unwrap()
        .filter(|id| {
            matches!(
                typed_ast.try_stmt(*id).unwrap().kind,
                TypedStmtKind::AssignIndex { .. }
            )
        })
        .count();
    assert_eq!(stores, 2);
}

#[test]
fn an_array_held_at_an_object_type_is_told_from_the_object_by_is_array() {
    // `{ [k: number]: string }`, which an array is a value of (I-299),
    // beside an array or a string: the arrays' group holds it too, read by
    // index after `Array.isArray`; the objects' by name; a string beside
    // them, which the object type admits, is written by a `TypeError`.
    let typed_ast = lowered(
        "function r(x: string[] | { [k: number]: string }, i: number): string {\n  return x[i];\n}\nfunction p(o: string | { [n: number]: string }, i: number): string {\n  return o[i];\n}\nfunction w(x: string[] | { [k: number]: string }, i: number): void {\n  x[i] = \"a\";\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(kind_tests(&typed_ast), (0, 3));
    let throws = typed_ast
        .stmt_ids()
        .unwrap()
        .filter(|id| {
            matches!(
                typed_ast.try_stmt(*id).unwrap().kind,
                TypedStmtKind::Throw { .. }
            )
        })
        .count();
    assert_eq!(throws, 1);
    // A record a byte array is a value of: after `instanceof Uint8Array`.
    let typed_ast = lowered(
        "function b(x: Uint8Array | { [k: number]: number } | number[], i: number): number {\n  return x[i];\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(kind_tests(&typed_ast), (1, 1));
}

#[test]
fn a_match_array_beside_other_arrays_is_read_through_its_view() {
    // Every array is one at run time: no test, the match array's view.
    let typed_ast = lowered(
        "function f(x: string[] | RegExpMatchArray, i: number): string {\n  return x[i];\n}\nfunction g(x: string[] | RegExpMatchArray, i: number): void {\n  x[i] = \"w\";\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(kind_tests(&typed_ast), (0, 0));
    let views = expressions(&typed_ast)
        .into_iter()
        .filter(|e| {
            matches!(&e.kind, TypedExprKind::Cast { target_ty, check: None, .. } if target_ty.is_regexp_match_array())
        })
        .count();
    assert_eq!(views, 2);
}

#[test]
fn an_element_an_object_literal_lacks_is_undefined() {
    // `(t || {})[0]` (I-557): TypeScript normalizes the literal, whose
    // element is `undefined`; the tuple's is read by index. A literal that
    // has the element reads it by name.
    for (source, undefined_reads) in [
        (
            "function f(t?: [number, string]): number | undefined {\n  return (t || {})[0];\n}\n",
            1,
        ),
        (
            "function f(t?: [number, string]): string | undefined {\n  return (t || {})[\"1\"];\n}\n",
            1,
        ),
        (
            "function f(t?: [number, string]): number | undefined {\n  return (t || { 0: 5 })[0];\n}\n",
            0,
        ),
    ] {
        let typed_ast = lowered(&format!(
            "{source}function main(): number {{\n  return 0;\n}}\n"
        ));
        assert_eq!(kind_tests(&typed_ast), (0, 1), "{source}");
        let undefined = expressions(&typed_ast)
            .into_iter()
            .filter(|e| matches!(e.kind, TypedExprKind::Undefined))
            .count();
        assert!(undefined >= undefined_reads, "{source}");
    }
    // Of an array, TypeScript's TS7053 (`number[] | {}` has no element
    // `0` it reads): the checker's error alone.
    assert_eq!(
        messages("function f(xs?: number[]): number | undefined {\n  return (xs || {})[0];\n}\n"),
        [
            "Element implicitly has an 'any' type because expression of type '0' can't be used to index type 'number[] | {}'."
        ]
    );
}

// ---------------------------------------------------------------------
// Programs with errors and bounds
// ---------------------------------------------------------------------

#[test]
fn the_constructs_lower_in_programs_with_errors_with_the_checkers_diagnostics_alone() {
    let constructs = [
        "  const a = u instanceof Uint8Array;\n",
        "  const b = (u as Error).message;\n",
        "  const c = (x as number[] | Uint8Array)[0];\n",
        "  (x as number[] | Uint8Array)[1] = 2;\n",
        "  const d = (x as string[] | { [k: number]: string })[0];\n",
        "  const e = (t || {})[0];\n",
    ];
    for construct in constructs {
        let source = format!(
            "function f(u: unknown, x: unknown, t?: [number]): number {{\n  const bad: string = 1;\n{construct}  return 0;\n}}\n"
        );
        assert_eq!(
            messages(&source),
            ["Type 'number' is not assignable to type 'string'."],
            "{construct}"
        );
    }
}

#[test]
fn many_element_reads_writes_and_kinds_lower_within_a_bound() {
    // 2,000 reads and writes of a union told apart by kind, and a union of
    // 200 object types that arrays and byte arrays may be.
    let mut source = String::from("function f(x: number[] | Uint8Array, i: number): number {\n");
    for _ in 0..1_000 {
        source.push_str("  x[i] = x[i] + 1;\n");
    }
    source.push_str("  return x[0];\n}\n");
    let mut members = Vec::new();
    for index in 0..200 {
        writeln!(source, "interface R{index} {{ [k: number]: number }}").unwrap();
        members.push(format!("R{index}"));
    }
    writeln!(
        source,
        "function g(x: {} | number[] | Uint8Array, i: number): number {{\n  x[i] = 1;\n  return x[i];\n}}",
        members.join(" | ")
    )
    .unwrap();
    source.push_str("function main(): number {\n  return 0;\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = started.elapsed();
    assert!(kind_tests(&typed_ast).0 >= 2_000);
    assert!(elapsed.as_secs() < 10, "{elapsed:?}");
}

#[test]
fn the_trees_are_the_same_in_any_order_of_the_functions() {
    let functions = [
        "function a(x: unknown): boolean {\n  return x instanceof Uint8Array;\n}\n",
        "function b(u: unknown): string {\n  return (u as Error).message;\n}\n",
        "function c(x: number[] | Uint8Array, i: number): number {\n  x[i] = 1;\n  return x[i];\n}\n",
        "function d(x: string[] | { [k: number]: string }, i: number): string {\n  return x[i];\n}\n",
        "function e(t?: [number, string]): number | undefined {\n  return (t || {})[0];\n}\n",
    ];
    let summary = |typed_ast: &TypedAst| {
        let mut casts: Vec<String> = checked_casts(typed_ast)
            .iter()
            .map(|check| class_name(check).unwrap_or("?").to_string())
            .collect();
        casts.sort();
        let mut returns: Vec<(String, Type)> = typed_ast
            .functions
            .iter()
            .map(|function| (function.name.name.clone(), function.return_type.clone()))
            .collect();
        returns.sort_by(|left, right| left.0.cmp(&right.0));
        (kind_tests(typed_ast), casts, returns)
    };
    let trees: Vec<_> = [[0, 1, 2, 3, 4], [4, 3, 2, 1, 0], [2, 0, 4, 1, 3]]
        .iter()
        .map(|order| {
            let source: String = order.iter().map(|index| functions[*index]).collect();
            summary(&lowered(&source))
        })
        .collect();
    assert_eq!(trees[0].0, (3, 2));
    for tree in &trees[1..] {
        assert_eq!(tree, &trees[0]);
    }
}

#[test]
fn every_route_to_an_element_told_apart_by_kind_lowers() {
    // Each route that reaches the reads and writes of such a union (parity
    // 836, 837), with the tests it makes: (`instanceof Uint8Array`,
    // `Array.isArray`).
    for (function, tests) in [
        // Targets of patterns and of `for…of`, logical assignments.
        (
            "function p(x: number[] | Uint8Array, i: number): number {\n  [x[i]] = [5];\n  return 0;\n}\n",
            (1, 0),
        ),
        (
            "function o(x: string[] | { [k: number]: string }, i: number): void {\n  ({ a: x[i] } = { a: \"z\" });\n}\n",
            (0, 1),
        ),
        (
            "function f(x: number[] | Uint8Array): void {\n  for (x[0] of [1, 2]) {}\n}\n",
            (1, 0),
        ),
        (
            "function l(x: number[] | Uint8Array, i: number): void {\n  x[i] ||= 7;\n}\n",
            (2, 0),
        ),
        // A key that may name a member, defaulted and named pattern keys.
        (
            "function k(x: number[] | Uint8Array, key: \"length\" | 0): number {\n  return x[key];\n}\n",
            (1, 0),
        ),
        (
            "function d(x: number[] | Uint8Array, i: number): number {\n  const { [i]: c = 5 } = x;\n  return c;\n}\n",
            (1, 0),
        ),
        (
            "function n(x: number[] | Uint8Array, key: \"length\" | 0): number {\n  const { [key]: c } = x;\n  return c;\n}\n",
            (1, 0),
        ),
        (
            "function m(w: string[] | Record<number, string>): string {\n  const { \"1\": c = \"d\" } = w;\n  return c;\n}\n",
            (0, 1),
        ),
        // Match arrays alone, beside a string, beside a record.
        (
            "function a(x: RegExpMatchArray | RegExpExecArray, i: number): string {\n  x[i] = \"w\";\n  return x[i];\n}\n",
            (0, 0),
        ),
        (
            "function s(x: string | RegExpMatchArray, i: number): string {\n  return x[i];\n}\n",
            (0, 0),
        ),
        (
            "function r(x: RegExpMatchArray | { [k: number]: string }, i: number): string {\n  return x[i];\n}\n",
            (0, 1),
        ),
        // Intersections, a generic one beside a string.
        (
            "function b(x: (Uint8Array & { e?: number }) | number[], i: number): number {\n  return x[i];\n}\n",
            (1, 0),
        ),
        (
            "function c(x: (number[] & { e?: number }) | Uint8Array, i: number): number {\n  return x[i];\n}\n",
            (1, 0),
        ),
        (
            "function g<T extends number[]>(x: (T & { e?: number }) | string, i: number): number | string {\n  return x[i];\n}\n",
            (0, 0),
        ),
        // A literal that lacks the element beside one that has it, both
        // read by name; records an array may be, told from one.
        (
            "function t(c: boolean, t?: [number, string]): number | undefined {\n  return (t || (c ? {} : { 0: 9 }))[0];\n}\n",
            (0, 1),
        ),
        (
            "function q(x: { [k: number]: string } | { [k: number]: string; n?: number }, i: number): string {\n  return x[i];\n}\n",
            (0, 1),
        ),
    ] {
        let typed_ast = lowered(&format!(
            "{function}function main(): number {{\n  return 0;\n}}\n"
        ));
        assert_eq!(kind_tests(&typed_ast), tests, "{function}");
    }
}

#[test]
fn an_instanceof_of_no_constructor_named_as_itself_stays_refused() {
    for (source, construct) in [
        (
            "function pick(): Uint8ArrayConstructor {\n  return Uint8Array;\n}\nfunction f(x: unknown): boolean {\n  return x instanceof pick();\n}\n",
            "`instanceof` of the value `pick()` that is no class",
        ),
        (
            "function f(x: unknown): boolean {\n  return x instanceof Number;\n}\n",
            "`instanceof` of the value `Number` that is no class",
        ),
        // `Map` is a class since SUB-489 (INT-123), whose objects the
        // runtime makes: INT-071's, a planned refusal until then.
        (
            "function f(x: unknown): boolean {\n  return x instanceof Map;\n}\n",
            "`instanceof` of the class `Map` of the global scope",
        ),
        // In parentheses, a namespace's member, an alias of one, and the
        // classes of no internal slot that a constructor value stands
        // beside (`TextEncoder`, `TextDecoder`, SUB-2582).
        (
            "function f(x: unknown): boolean {\n  return x instanceof (Set);\n}\n",
            "`instanceof` of the class `Set` of the global scope",
        ),
        (
            "function f(x: unknown): boolean {\n  return x instanceof Temporal.PlainDate;\n}\n",
            "`instanceof` of the class `Temporal.PlainDate` of the global scope",
        ),
        (
            "function f(x: unknown): boolean {\n  return x instanceof TextEncoder;\n}\n",
            "`instanceof` of the class `TextEncoder` of the global scope",
        ),
        (
            "function f(x: unknown): boolean {\n  return x instanceof TextDecoder;\n}\n",
            "`instanceof` of the class `TextDecoder` of the global scope",
        ),
        (
            "function f(x: string): boolean {\n  // @ts-ignore\n  return x instanceof Array;\n}\n",
            "`instanceof` of a primitive value",
        ),
    ] {
        assert_eq!(messages(source), [not_lowered(construct)], "{source}");
    }
    // Through an alias (the import is refused on its own).
    let source = "import D = Temporal.Duration;\nfunction f(x: unknown): boolean {\n  return x instanceof D;\n}\n";
    assert_eq!(
        messages(source),
        [
            not_lowered("an `ImportEqualsDeclaration`"),
            not_lowered("`instanceof` of the class `Temporal.Duration` of the global scope")
        ]
    );
}

#[test]
fn a_class_inside_a_target_or_at_data_arguments_is_tested() {
    // Parity 838, 839: the class in an object, an array, a tuple; a field
    // of no type parameter; a base at concrete arguments; a class twice;
    // a refinement of no class.
    let typed_ast = lowered(&format!(
        "{CLASSES}class M<T> {{\n  constructor(readonly f: () => number, readonly v: T) {{}}\n}}\nclass W<T> extends Lazy<number> {{\n  constructor(readonly v: T) {{\n    super(() => 1);\n  }}\n}}\nfunction f<T>(u: unknown): number {{\n  const a = u as {{ s: Shape }};\n  const b = u as Shape[];\n  const c = u as [Shape, number];\n  const d = u as M<number>;\n  const e = u as W<string>;\n  const g = u as [Box<number>, Box<string>];\n  const h = u as T & {{ a: number }};\n  return 0;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    ));
    assert_eq!(checked_casts(&typed_ast).len(), 7);
}

#[test]
fn a_byte_array_held_at_a_record_of_wider_values_stores_the_number_of_the_value() {
    // Parity 840: a value of a type wider than `number` written to the
    // byte arrays' branch is converted as `+` converts it; a number is
    // stored as it is; the branch reads a number.
    let pos = |typed_ast: &TypedAst| {
        expressions(typed_ast)
            .into_iter()
            .filter(|e| {
                matches!(
                    e.kind,
                    TypedExprKind::Unary {
                        op: submilli_front_end::UnOp::Pos,
                        ..
                    }
                )
            })
            .count()
    };
    for (value, converted) in [("\"a\"", 1), ("v", 1), ("300", 0), ("n", 0)] {
        let typed_ast = lowered(&format!(
            "function put(x: Uint8Array | {{ [k: number]: string | number }}, i: number, v: string | number, n: number): void {{\n  x[i] = {value};\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        ));
        assert_eq!(pos(&typed_ast), converted, "{value}");
        // (Arrays may be held there too: `Array.isArray`, then the record.)
        assert_eq!(kind_tests(&typed_ast), (1, 1), "{value}");
    }
    let typed_ast = lowered(
        "function rd(x: Uint8Array | { [k: number]: string | number }, i: number): string | number {\n  return x[i];\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert!(
        expressions(&typed_ast).iter().any(|e| {
            matches!(e.kind, TypedExprKind::IndexAccess { .. }) && e.ty == Type::Number
        })
    );
}

#[test]
fn the_elements_absent_from_a_literal_by_a_key_of_several_names_are_undefined() {
    // `(t || {})[k]`, `k: 0 | 1`: each name absent from the literal
    // (parity 840). A pattern's read of it stays refused, as at the base
    // (I-561).
    let typed_ast = lowered(
        "function f(t: [number, string] | undefined, k: 0 | 1): number | string | undefined {\n  return (t || {})[k];\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(kind_tests(&typed_ast), (0, 1));
    assert_eq!(
        messages(
            "function f(t?: [number, string]): number | undefined {\n  const { 0: a } = t || {};\n  return a;\n}\n"
        ),
        [not_lowered(
            "the read of `0` in a pattern, of a value of the type `{} | [number, string]`"
        )]
    );
}

#[test]
fn a_write_by_a_key_that_may_name_a_member_of_match_arrays_stays_refused() {
    // A union of match arrays is read through a view (D-668 (6)); its
    // write by a key that may name `length` (of a value of type `never`,
    // which TypeScript lets it write) is refused, as at the base (I-561).
    for receiver in [
        "string[] | RegExpMatchArray",
        "RegExpMatchArray | RegExpExecArray",
    ] {
        let source = format!(
            "function w(x: {receiver}, k: \"length\" | 0): void {{\n  x[k] = 0 as never;\n}}\n"
        );
        assert_eq!(
            messages(&source),
            [not_lowered("the element `x[k]` of a union of types")],
            "{receiver}"
        );
    }
}

#[test]
fn a_base_at_a_function_type_argument_is_tested_only_in_part() {
    let source = format!(
        "{CLASSES}class B<U> {{\n  constructor(public f: U) {{}}\n}}\nclass W<T> extends B<() => T> {{\n  constructor(f: () => T) {{\n    super(f);\n  }}\n}}\nfunction f(u: unknown): number {{\n  return (u as W<number>).f();\n}}\n"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].message, not_lowered("a cast to `W<number>`"));
    assert!(
        diagnostics[0]
            .help
            .iter()
            .any(|help| help.contains("row `cast-targets`"))
    );
}

#[test]
fn values_beside_a_match_array_not_of_its_elements_stay_refused() {
    // A match array's view holds strings: a tuple of other elements or an
    // array of wider ones beside it is no value of the view (review
    // round 2), refused as at the base; arrays of strings are viewed (an
    // exec array's form, round 4, below).
    for (receiver, access) in [
        ("[number, boolean] | RegExpMatchArray", "return x[i];"),
        (
            "(string | number)[] | RegExpMatchArray",
            "x[i] = \"w\";\n  return 0;",
        ),
    ] {
        let source = format!("function f(x: {receiver}, i: number): unknown {{\n  {access}\n}}\n");
        assert_eq!(
            messages(&source),
            [not_lowered("the element `x[i]` of a union of types")],
            "{receiver}"
        );
    }
    for receiver in [
        "string[] | RegExpMatchArray",
        "readonly string[] | RegExpMatchArray",
    ] {
        lowered(&format!(
            "function f(x: {receiver}, i: number): unknown {{\n  return x[i];\n}}\n"
        ));
    }
}

#[test]
fn a_class_at_type_arguments_no_field_names_stays_refused_with_the_rows_help() {
    // `T` is named by no field (only a method's result), so the run time
    // cannot tell a `G<string>` from a `G<number>` (review round 2); the
    // classes whose fields name every parameter still lower.
    let source = format!(
        "{CLASSES}class G<T> {{\n  constructor(private readonly v: unknown) {{}}\n  get(): T {{\n    return this.v as T;\n  }}\n}}\nclass H<T, U> {{\n  constructor(readonly t: T) {{}}\n  other(): U | undefined {{\n    return undefined;\n  }}\n}}\nfunction f(u: unknown): number {{\n  const g = u as G<number>;\n  const h = u as H<number, string>;\n  return 0;\n}}\n"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        found,
        [
            not_lowered("a cast to `G<number>`"),
            not_lowered("a cast to `H<number, string>`")
        ]
    );
    for diagnostic in &diagnostics {
        assert!(
            diagnostic
                .help
                .iter()
                .any(|help| help.contains("tests a class by its `instanceof`")
                    && help.contains("row `cast-targets`")),
            "{diagnostic:#?}"
        );
    }
    let typed_ast = lowered(&format!(
        "{CLASSES}function f(u: unknown): number {{\n  const b = u as Box<number>;\n  const s = u as Shape;\n  return b.value + s.sides;\n}}\n"
    ));
    assert_eq!(checked_casts(&typed_ast).len(), 2);
}

#[test]
fn a_record_of_a_tuples_elements_beside_byte_arrays_is_told_from_them_by_is_array() {
    // A tuple is a value of `{ 0: number }` (TypeScript's assignability of
    // a tuple of its length): its write joins the arrays' group, told
    // from the objects by `Array.isArray` (review round 2). The read of
    // the name `0` is one for every value (the base's, parity 841).
    let typed_ast = lowered(
        "function w(x: Uint8Array | { 0: number }): void {\n  x[0] = 7;\n}\nfunction r(x: Uint8Array | { 0: number }): number {\n  return x[0];\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(kind_tests(&typed_ast), (1, 1));
}

#[test]
fn a_record_naming_an_element_past_the_tuples_asked_of_stays_refused() {
    // The tuple asked of is no longer than 64 elements, whatever numeral
    // the source writes (the rust fix check, round 2): a record of an
    // element's name past it stays refused beside byte arrays, as at the
    // base; at it, it joins the arrays.
    lowered("function w(x: Uint8Array | { 0: number; 63: number }): void {\n  x[0] = 7;\n}\n");
    assert_eq!(
        messages("function w(x: Uint8Array | { 0: number; 64: number }): void {\n  x[0] = 7;\n}\n"),
        [not_lowered("the element `x[0]` of a union of types")]
    );
    // Beside no other kind of object, such a record is read by name, as
    // at the base (the behavior fix check, round 2).
    lowered(
        "function a(x: string | { 0: string; 64: string }, k: 0 | 64): string | undefined {\n  return x[k];\n}\n",
    );
    // Many records of distinct long names: refused at once, in bounded
    // time and memory.
    let mut source = String::new();
    let mut union = String::from("Uint8Array");
    for i in 0..2_000 {
        writeln!(
            source,
            "interface R{i} {{\n  0: number;\n  {}: number;\n}}",
            9_998 - i
        )
        .unwrap();
        write!(union, " | R{i}").unwrap();
    }
    writeln!(source, "function w(x: {union}): void {{\n  x[0] = 7;\n}}").unwrap();
    let start = std::time::Instant::now();
    assert_eq!(
        messages(&source),
        [not_lowered("the element `x[0]` of a union of types")]
    );
    assert!(start.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn a_base_argument_is_compared_where_the_base_compares_its_parameter() {
    // `E<U> extends Box<U>`: `Box` compares `T` by its field, so `U` is
    // compared; `F<U> extends G<U>`: `G` names `T` in no field, so `U`
    // is not, and the cast stays refused (the rust fix check, round 2).
    let classes = format!(
        "{CLASSES}class E<U> extends Box<U> {{}}\nclass G<T> {{\n  constructor(private readonly v: unknown) {{}}\n  get(): T {{\n    return this.v as T;\n  }}\n}}\nclass F<U> extends G<U> {{}}\n"
    );
    let typed_ast = lowered(&format!(
        "{classes}function f(u: unknown): number {{\n  return (u as E<number>).value;\n}}\n"
    ));
    assert!(
        checked_casts(&typed_ast)
            .iter()
            .any(|check| class_name(check) == Some("E"))
    );
    let (_, diagnostics) = typecheck_to_typed_ast(
        &format!(
            "{classes}function f(u: unknown): number {{\n  const g = u as F<number>;\n  return 0;\n}}\n"
        ),
        FILE,
    );
    let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found, [not_lowered("a cast to `F<number>`")]);
    assert!(
        diagnostics[0]
            .help
            .iter()
            .any(|help| help.contains("tests a class by its `instanceof`")),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_byte_array_beside_a_string_stores_the_number_of_the_value_untested() {
    // The byte arrays are the last group of objects, so no test tells
    // them: the tags the string's test leaves prove them, and their
    // store of a wider value is its `+` (the rust review, round 3: an
    // internal failure). Every form of the write.
    for write in [
        "x[i] = \"a\";",
        "x[i] += 1;",
        "x[i] ??= 1;",
        "x[0] = 1;",
        "const r = (x[i] = 2);",
    ] {
        let source = format!(
            "function w(x: string | Uint8Array, i: number): void {{\n  // @ts-ignore\n  {write}\n}}\n"
        );
        // (A compound write whose error `@ts-ignore` hides reads `any`,
        // refused for it; no form fails inside.)
        let found = messages(&source);
        assert!(
            found.iter().all(|message| !message.contains("internal")),
            "{write}: {found:?}"
        );
        if write.contains(" = ") {
            lowered(&source);
        }
    }
    lowered(
        "function w<T extends string | Uint8Array>(x: T, i: number): void {\n  // @ts-ignore\n  x[i] = \"a\";\n}\n",
    );
}

#[test]
fn a_record_past_the_tuples_asked_of_leaves_every_record_read_by_name() {
    // `B` would make the arrays' group, reading `A`'s tuples at `B`'s
    // element (the rust review, round 3): nothing is joined, every
    // record read by name, as at the base.
    let typed_ast = lowered(
        "type A = { 0: string; 64: string };\ntype B = { [k: number]: number };\nfunction read(x: string | A | B, k: 0 | 64): unknown {\n  return x[k];\n}\n",
    );
    assert_eq!(kind_tests(&typed_ast), (0, 0));
}

#[test]
fn exec_arrays_beside_other_arrays_stay_refused_and_match_arrays_view_them() {
    // The run time tests an exec array's `index` and `input`: beside no
    // `RegExpMatchArray`, a plain array is no value of its view (the rust
    // review, round 4), refused as at the base; beside one, the view is
    // the `RegExpMatchArray`, which every array of the group is.
    assert_eq!(
        messages(
            "function f(x: RegExpExecArray | string[], i: number): string {\n  return x[i];\n}\n"
        ),
        [not_lowered("the element `x[i]` of a union of types")]
    );
    for receiver in [
        "RegExpMatchArray | RegExpExecArray",
        "RegExpExecArray | RegExpMatchArray",
        "RegExpExecArray | RegExpMatchArray | string[]",
    ] {
        let typed_ast = lowered(&format!(
            "function f(x: {receiver}, i: number): string | undefined {{\n  return x[i];\n}}\n"
        ));
        let views: Vec<bool> = expressions(&typed_ast)
            .into_iter()
            .filter_map(|e| match &e.kind {
                TypedExprKind::Cast { target_ty, check: None, .. }
                    if target_ty.is_regexp_match_array() =>
                {
                    Some(matches!(target_ty, Type::InterfaceRef { name, .. } if name == "RegExpMatchArray"))
                }
                _ => None,
            })
            .collect();
        assert!(
            !views.is_empty() && views.iter().all(|is| *is),
            "{receiver}"
        );
    }
}
