//! Generic operators and types left of the full lowering, through the API
//! (INT-088, D-522, D-523): operators on values a type parameter's bound
//! decides (a union that holds one, I-216, I-402; a concatenation of a
//! generic intersection's value, I-217; an arithmetic operator TypeScript
//! types `number` with an operand whose bound holds bigints, refused for
//! row `generic-arithmetic-kind`, I-214), a member of a value of a utility
//! type over a type parameter (I-429), the type `Partial<U> & { … }` of an
//! array-bounded `U` (I-393; `[...U]` is lowered since CD-032, INT-091), and the
//! places of a circular pattern read (I-454; row `circular-pattern-read`).
//! Each runs through upstream's back end in the parity crate
//! (`tests/lowering/773_*` to `775_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind};
use submilli_front_end::{ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    typecheck_to_typed_ast(source, FILE)
        .1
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

/// The typed AST of `source`, which must lower with no diagnostic.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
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

/// Whether the tree views a value as `view` through a bound: an unchecked
/// `Cast` to a refinement whose view is `view`.
fn views_as(typed_ast: &TypedAst, view: &Type) -> bool {
    expressions(typed_ast).iter().any(|expression| {
        matches!(&expression.kind, TypedExprKind::Cast {
            target_ty: Type::Refined { ty, .. },
            check: None,
            ..
        } if ty.peel() == view.peel())
    })
}

/// Row `any-ban`'s error at a read TypeScript makes while `name`'s type is
/// circular, whose place it types `any` from it (PRF-015).
fn circular(name: &str) -> String {
    format!(
        "TypeScript reads '{name}' here as 'any', its type waiting for the pattern's initializer where this default is checked, and types the expression its value reaches 'any' from it; 'any' is excluded from this language profile."
    )
}

/// Row `generic-arithmetic-kind`'s STC0071 of `typed` (`'*' of 'T' and
/// 'T'`), which TypeScript types `number` (PRF-003).
fn generic_kind(typed: &str) -> String {
    format!(
        "TypeScript types {typed} as 'number', though a value may be a bigint; this is excluded from this language profile."
    )
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// An error of the checker's beside the construct: the program then has
/// the checker's diagnostic alone (INT-026).
const UNRELATED_ERROR: &str = "const unrelated: number = \"x\";\n";
const UNRELATED_MESSAGE: &str = "Type 'string' is not assignable to type 'number'.";

/// `source` beside an error of the checker's: that error alone.
fn has_only_the_checkers_error(source: &str) {
    let with_error = format!("{UNRELATED_ERROR}{source}");
    let found = located(&with_error);
    assert_eq!(
        found,
        vec![("unrelated".to_string(), UNRELATED_MESSAGE.to_string())],
        "{with_error}"
    );
}

// ---------------------------------------------------------------------
// Operators on values a type parameter's bound decides
// ---------------------------------------------------------------------

#[test]
fn an_operand_of_a_union_holding_a_type_parameters_value_is_read_through_its_base_constraint() {
    // I-216, I-402: each member through its bound, the union's base
    // constraint (`number`, `string`), a compound assignment's target too.
    for (source, view) in [
        (
            "function f<T extends number>(x: number | T): number { return x * 2; }",
            Type::Number,
        ),
        (
            "function f<T extends number>(t: number | T): number { let n = 1; n += t; return n; }",
            Type::Number,
        ),
        (
            "function f<T extends number>(t: T): number { let x: number | T = t; x += 1; return x; }",
            Type::Number,
        ),
        (
            "function f<T extends number>(t: T): number { return (t || 5) + (t ?? 6); }",
            Type::Number,
        ),
        (
            "interface P { a: number; b: string }\nfunction g<K extends \"a\">(p: P, k: K): number { return (p[k] || 5) + (p[k] ?? 6); }",
            Type::Number,
        ),
        (
            "function f<T extends number>(a: T | 5, b: T): boolean { return a < b; }",
            Type::Number,
        ),
        (
            "function f<T extends string>(a: T | \"x\", b: string): string { return a + b; }",
            Type::String,
        ),
    ] {
        let source = format!("{source}\nfunction main(): void {{}}\n");
        let typed_ast = lowered(&source);
        assert!(views_as(&typed_ast, &view), "{source}");
        has_only_the_checkers_error(&source);
    }
}

#[test]
fn a_union_with_a_member_of_no_bound_is_the_checkers_error() {
    // A member of no bound, which the base constraint would leave out:
    // the pin rejects the operator (TS2362), whose error is the root.
    let source =
        "function f<U>(x: number | U): number { return x * 2; }\nfunction main(): void {}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler cannot lower")),
        "{found:#?}"
    );
    assert!(!found.is_empty(), "{found:#?}");
}

#[test]
fn a_concatenation_of_a_generic_intersections_value_is_a_string_concatenation() {
    // I-217: a value TypeScript reads as a string is one, whatever object
    // type it is intersected with: viewed through its bound, `string`.
    for source in [
        "function f<T extends string>(t: T & { b?: 1 }): string { return t + \"!\"; }",
        "type B<T> = T & { b?: 1 };\nfunction f<T extends string>(t: B<T>): string { return t + \"!\"; }",
        "function f<T extends string | undefined>(t: T): string { return t! + \"x\"; }",
    ] {
        let source = format!("{source}\nfunction main(): void {{}}\n");
        let typed_ast = lowered(&source);
        assert!(views_as(&typed_ast, &Type::String), "{source}");
        has_only_the_checkers_error(&source);
    }
    // A value that may hold an object keeps D-275's addition: no view,
    // no conversion.
    let source = "function f(o: { toString(): string }): string { return o + \"!\"; }\nfunction main(): void {}\n";
    let typed_ast = lowered(source);
    assert!(!views_as(&typed_ast, &Type::String), "{source}");
    assert!(
        !expressions(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::IntrinsicCall { .. })),
        "{source}"
    );
}

#[test]
fn arithmetic_typescript_types_number_with_a_bigint_bound_is_rejected() {
    // I-214, row `generic-arithmetic-kind` (O-175, PRF-003): TypeScript
    // types these `number`, where JavaScript gives a bigint for two
    // bigints; no tree is both. The rule's STC0071 at the operator, which
    // covers the lowering's refusal (the guard of the tree).
    for (source, at, typed) in [
        (
            "function f<T extends number | bigint>(a: T, b: T) { return a * b; }",
            "a * b",
            "'*' of 'T' and 'T'",
        ),
        (
            "function f<T extends bigint>(a: T, b: T) { return a - b; }",
            "a - b",
            "'-' of 'T' and 'T'",
        ),
        (
            "function f<T extends 1n | 2n>(a: T, b: T) { return a % b; }",
            "a % b",
            "'%' of 'T' and 'T'",
        ),
        (
            "function f<T extends number | bigint>(n: number, t: T) { return n * t; }",
            "n * t",
            "'*' of 'number' and 'T'",
        ),
        (
            "function f<T extends number | bigint>(t: T) { let n = 2; n *= t; return n; }",
            "n *= t",
            "'*=' of 'number' and 'T'",
        ),
    ] {
        let source = format!("{source}\nfunction main(): void {{}}\n");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].message, generic_kind(typed), "{source}");
        let start = usize::try_from(diagnostics[0].span.start).unwrap();
        let end = usize::try_from(diagnostics[0].span.end).unwrap();
        assert_eq!(&source[start..end], at, "{source}");
        // A refusal of its own stays beside an error of the checker's
        // (INT-026).
        let with_error = format!("{UNRELATED_ERROR}{source}");
        assert_eq!(located(&with_error).len(), 2, "{with_error}");
    }
    // TypeScript types these `bigint` (an operand of a bigint type, or
    // `+`, which asks assignability): they lower.
    for source in [
        "function f<T extends bigint>(a: T) { return a * 2n; }",
        "function f<T extends 1n | 2n>(a: T, b: bigint) { return a + b; }",
        "function f<T extends bigint>(n: bigint, t: T) { n *= t; return n; }",
        "function f<T extends number>(a: T, b: T) { return a * b; }",
    ] {
        lowered(&format!("{source}\nfunction main(): void {{}}\n"));
    }
}

// ---------------------------------------------------------------------
// A member of a utility type over a type parameter
// ---------------------------------------------------------------------

#[test]
fn a_member_of_a_utility_type_over_a_type_parameter_is_read_through_the_utility_at_its_bound() {
    // I-429: the application at the type parameter's base constraint, a
    // view as a type parameter's value through its bound.
    for source in [
        "class P { v = 1; w = 2; }\nfunction g<T extends P>(t: T): number { const { v, ...rest } = t; return v + rest.w; }",
        "class P { v = 1; w = 2; }\nfunction h<T extends P>(o: Omit<T, \"v\">): number { return o.w; }",
        "interface Q { w?: number; s: string }\nfunction h<T extends Q>(o: Partial<T>): number { return o.w ?? 7; }",
        "interface Q { w: number; s: string }\nfunction h<T extends Q>(o: Pick<T, \"s\">): string { return o.s + \"!\"; }",
        "interface Q { w: number; s: string }\nfunction h<T extends Q>(o: Readonly<T>): number { return o[\"w\"]; }",
        "interface Q { w: number; s: string }\nfunction h<T extends Q>(o: Partial<T> | undefined): number { return o?.w ?? 3; }",
        "interface Q { w: number; f(): number }\nfunction h<T extends Q>(o: Omit<T, \"w\">): number { return o.f(); }",
        "interface Q { w: number; s: string }\nfunction h<T extends Q>(o: Omit<T, \"s\">): number { const { w } = o; return w; }",
        "class P { v = 1; w = 2; }\nfunction h<T extends P>(o: Partial<T>): number { const { w = 5 } = o; return w; }",
        "interface Q { w: number; s: string }\nfunction h<T extends Q>(o: Partial<T>, k: \"w\"): number { return o[k] ?? 0; }",
        "class P { v = 1; w = 2; m(): number { return 3; } }\nfunction h<T extends P>(o: Pick<T, \"m\" | \"w\">): number { return o.m() + o.w; }",
        "function f<U extends [number, string]>(o: Partial<U>): string { return o[1] ?? \"z\"; }",
    ] {
        let source = format!("{source}\nfunction main(): void {{}}\n");
        lowered(&source);
        has_only_the_checkers_error(&source);
    }
}

#[test]
fn a_utility_type_over_a_class_this_keeps_its_instance_and_a_function_member_its_defence() {
    // An application to a class's `this` is the class's instance already
    // (INT-075, I-372): no view of it.
    let source = "class P {\n  v = 1;\n  w = 2;\n  omitted(): number {\n    const o: Omit<this, \"v\"> = this;\n    return o.w;\n  }\n}\nfunction main(): void {}\n";
    let typed_ast = lowered(source);
    assert!(
        !expressions(&typed_ast).iter().any(|e| matches!(
            &e.kind,
            TypedExprKind::Cast { target_ty: Type::Refined { original, .. }, .. }
                if matches!(original.peel(), Type::AliasRef { .. })
        )),
        "{source}"
    );
    // A member a utility's instance may fill with a generic function,
    // flowing into a pattern's name of another type: D-339's defence.
    let source = "class P { v = 1; f: (x: number) => number = (x) => x + 1; }\nfunction h<T extends P>(o: Partial<T>): number { const { f = (x: number) => x } = o; return f(3); }\nfunction main(): void {}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].1.contains("which may hold a generic function"),
        "{found:#?}"
    );
}

// ---------------------------------------------------------------------
// `Partial<U> & { … }` of an array-bounded `U`, and `[...U]`
// ---------------------------------------------------------------------

#[test]
fn a_generic_mapped_array_type_in_an_intersection_is_the_contracts_intersection() {
    // I-393: no object to flatten; its elements read by name as the
    // erased slot, its other part's members by name.
    for source in [
        "function f<U extends number[]>(o: Partial<U> & { t?: 1 }): number { let n = 0; for (const x of o) n++; return n; }",
        "function f<U extends number[]>(o: Partial<U> & { t?: 1 }): number { let n = 0; for (const x of o) { if (x !== undefined) n += x; } return n + (o.t ?? 0) + o.length; }",
        "function f<U extends number[]>(o: Partial<U> & { t?: 1 }): number { const y = o[0]; return (y ?? 0) + (o.t ?? 5); }",
        "function f<U extends [number, string]>(o: Partial<U> & { t?: 1 }): string { return o[1] ?? \"z\"; }",
    ] {
        let source = format!("{source}\nfunction main(): void {{}}\n");
        let typed_ast = lowered(&source);
        assert!(
            expressions(&typed_ast).iter().any(|e| matches!(
                e.ty.peel(),
                Type::Intersection(parts) if parts.iter().any(|part| matches!(part.peel(), Type::AliasRef { .. }))
            )),
            "{source}"
        );
        has_only_the_checkers_error(&source);
    }
    // Of a bound that is no array, its members flatten as before.
    lowered(
        "function f<U extends object>(o: Partial<U> & { t?: 1 }): number { return o.t ?? 1; }\nfunction main(): void {}\n",
    );
}

#[test]
fn a_variadic_tuple_of_a_type_parameter_is_lowered_and_one_the_contract_lacks_is_refused() {
    // (INT-091.) `[...U]` is the contract's variadic tuple (CD-032,
    // `Implemented`), lowered with no diagnostic; two variadic elements
    // or an optional element after one has no form (CD-034, `Proposed`,
    // owner INT-124), and a rest element (`[...number[], boolean]`) is
    // row `tuple-rest`'s (O-65; its contract form EXT-001's): each refused with its
    // note, one refusal at its type.
    let lowered_source = "function f<U extends number[]>(u: U): number {\n  const t: [...U] = [...u];\n  return t.length;\n}\nfunction main(): void {}\n";
    lowered(lowered_source);
    for (source, ty, note) in [
        (
            "function f<T extends number[], U extends number[]>(t: T, u: U): number {\n  const v: [...T, ...U] = [...t, ...u];\n  return v.length;\n}\nfunction main(): void {}\n",
            "[...T, ...U]",
            "CD-034, owner INT-124",
        ),
        (
            "function f<U extends number[]>(u: U): number {\n  const v: [...U, number?] = [...u];\n  return v.length;\n}\nfunction main(): void {}\n",
            "[...U, (number | undefined)?]",
            "CD-034, owner INT-124",
        ),
        (
            "function f(xs: number[]): number {\n  const v: [...number[], boolean] = [...xs, true];\n  return v.length;\n}\nfunction main(): void {}\n",
            "[...number[], boolean]",
            "row `tuple-rest`, the operator's O-65: its contract form is EXT-001's",
        ),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(!diagnostics.is_empty(), "{source}");
        assert!(
            diagnostics.iter().all(|diagnostic| {
                diagnostic.message == not_lowered(&format!("the type `{ty}`"))
                    && diagnostic.notes[0].1.contains(note)
            }),
            "{source}: {diagnostics:#?}"
        );
    }
}

// ---------------------------------------------------------------------
// The places of a circular pattern read (I-454)
// ---------------------------------------------------------------------

const ID: &str = "function id<T>(x: T): T {\n  return x;\n}\n";

const CIRCULAR: &str = "is read in a default of its own pattern, where TypeScript types it `any` while its type is circular, and the value reaches a place of another type";

#[test]
fn a_circular_read_whose_place_takes_its_resolved_type_is_the_read_of_its_slot() {
    // Each place by TypeScript's criterion there, asked of `s`'s resolved
    // type: a cast, an operand, `satisfies`, a property's read, a
    // template, a condition, `typeof`, `!`, the default itself, `in`.
    for default in [
        "id(s as string)",
        "id(<string>s)",
        "id(s + \"!\")",
        "id(s.length)",
        "id(s satisfies string)",
        "id((s satisfies string).length)",
        "s",
        "id(`${s}`)",
        "id(s === \"x\")",
        "id(typeof s)",
        "id(!s)",
        "id(void s)",
        "id(s ? 1 : 2)",
        "id((id(0), s))",
        "id(s! as string)",
    ] {
        let source =
            format!("{ID}const [s, t = {default}] = id([\"x\"]);\nfunction main(): void {{}}\n");
        lowered(&source);
        has_only_the_checkers_error(&source);
    }
    for (pattern, default) in [
        ("[n", "id(n * 2)"),
        ("[n", "id(n < 2)"),
        ("[n", "id(-n)"),
        ("[n", "id(+n)"),
        ("[n", "id(~n)"),
    ] {
        let source =
            format!("{ID}const {pattern}, t = {default}] = id([3]);\nfunction main(): void {{}}\n");
        lowered(&source);
    }
    // A tagged template's substitution is an argument of the tag; a name
    // an index signature reads is of the signature's type (round 1).
    let source = format!(
        "{ID}function tag(s: readonly string[], x: string): string {{\n  return x;\n}}\nconst [s, t = tag`<${{s}}>`] = id([\"x\"]);\nfunction main(): void {{}}\n"
    );
    lowered(&source);
    let source = format!(
        "{ID}const r: Record<string, number> = {{ k: 4 }};\nconst [a, t = id<number>(a.k)] = id([r]);\nfunction main(): void {{}}\n"
    );
    lowered(&source);
    let source = format!(
        "{ID}const [o, t = id(\"length\" in o)] = id([{{ length: 1 }}]);\nfunction main(): void {{}}\n"
    );
    lowered(&source);
    let source = format!(
        "{ID}const {{ a: s, b: t = id(s as string) }} = id({{ a: \"x\", b: undefined as string | undefined }});\nfunction main(): void {{}}\n"
    );
    lowered(&source);
}

#[test]
fn a_circular_read_whose_place_does_not_take_its_resolved_type_is_rejected() {
    // O-171's rule (STC0039), at the read: the place's own check rejects
    // the resolved type there.
    for (pattern, default, items) in [
        ("[s", "id(s * 2)", "[\"x\"]"),
        ("[s", "id(s as number)", "[\"x\"]"),
        ("[s", "id(s satisfies number)", "[\"x\"]"),
        ("[s", "id(s.k)", "[\"x\"]"),
        ("[s", "id(-s)", "[\"x\"]"),
        ("[s", "id(+s)", "[1n]"),
        ("[s", "id(s < 1)", "[\"x\"]"),
        ("[s", "id(s === 1)", "[\"x\"]"),
        ("[s", "id(s in {})", "[true]"),
        ("[s", "id(\"a\" in s)", "[\"x\"]"),
        ("[s", "id(s * 2)", "[1n]"),
        // `checkNonNullType` and `checkTruthinessOfType` (round 1).
        ("[s", "id(+s)", "[undefined as string | undefined]"),
        // (A `void` value from a call of an arrow of no return: `void`
        // outside a return type is STC0064's, PRF-002.)
        ("[s", "id(s ? 1 : 2)", "[(() => {})()]"),
        ("[s", "id(!s)", "[(() => {})()]"),
        ("[s", "id(s < 1)", "[1 as unknown]"),
        ("[s", "id(s.k)", "[{} as Record<number, number>]"),
    ] {
        let source = format!(
            "{ID}const {pattern}, t = {default}] = id({items});\nfunction main(): void {{}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        // (Its last clause names the reason, INT-095: `void` as a
        // condition's own.)
        assert!(
            diagnostics[0].message.starts_with(
                "`s` is read in a default of its own pattern, where TypeScript types it `any` while its type is circular, and the value "
            ),
            "{source}"
        );
    }
}

#[test]
fn a_circular_read_whose_place_no_criterion_decides_is_refused_with_its_owner() {
    // A place TypeScript types `any` from the read: row `any-ban`'s
    // STC0065 at the read, which covers its refusal (PRF-015); a place of another
    // type no criterion decides yet (a logical assignment to an element of
    // another type at the resolved key): I-496 (INT-095 decides I-461's,
    // `instanceof` among them).
    let construct = not_lowered(
        "a read of `s` that TypeScript types `any`, its type circular where the read is checked",
    );
    let w = "const w: { a: 1 | 2; [k: string]: number } = { a: 1 };";
    for default in ["id((s || \"d\") as string)", "id((s.length + 1) as number)"] {
        let source = format!(
            "{ID}{w}\nexport const [s, t = {default}] = id([\"x\"]);\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert!(
            found.contains(&("s".to_string(), circular("s"))),
            "{source}\n{found:#?}"
        );
        assert!(
            found.iter().all(
                |(_, message)| !message.starts_with("this compiler cannot lower")
                    && !message.contains("is read in a default of its own pattern")
            ),
            "{source}\n{found:#?}"
        );
    }
    for (declarations, default, items, owner) in [
        (
            w,
            "id((w[s] ??= 2))",
            "[\"a\" as const]",
            "I-496, owner INT-104",
        ),
        // (INT-095's round 9) An element of a destructuring assignment's
        // target, of an array and of an index signature; a computed key
        // of an object literal that is an assignment's target.
        (
            "let o = [1, 2, 3];",
            "id([o[s]] = [4])",
            "[0]",
            "I-496, owner INT-104",
        ),
        (
            "let o: { [k: string]: number } = {};",
            "id([o[s]] = [4])",
            "[\"a\"]",
            "I-496, owner INT-104",
        ),
        (
            "let q = 0;\nconst src: { [k: string]: number } = { a: 1 };",
            "id(({ [s]: q } = src))",
            "[\"a\"]",
            "I-496, owner INT-104",
        ),
    ] {
        let source = format!(
            "{ID}{declarations}\nexport const [s, t = {default}] = id({items});\nfunction main(): void {{}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let read = diagnostics
            .iter()
            .find(|diagnostic| diagnostic.message == construct);
        let Some(read) = read else {
            panic!("{source}\n{diagnostics:#?}");
        };
        assert!(read.notes[0].1.contains(owner), "{diagnostics:#?}");
        assert!(
            diagnostics.iter().all(|diagnostic| !diagnostic
                .message
                .contains("is read in a default of its own pattern")),
            "{source}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn the_places_of_circular_reads_are_found_in_linear_time() {
    // Many patterns, each with a read in a chain of parentheses and
    // property reads: each node of a chain is stepped once. Four times the
    // source costs about four times the time, not sixteen.
    let source = |count: usize| {
        let mut source = String::from(ID);
        for index in 0..count {
            writeln!(
                source,
                "const [s{index}, t{index} = id(((((s{index}))).length))] = id([\"x\"]);"
            )
            .unwrap();
        }
        source.push_str("function main(): void {}\n");
        source
    };
    let time = |count: usize| {
        let source = source(count);
        let started = Instant::now();
        lowered(&source);
        started.elapsed()
    };
    let small = time(250);
    let large = time(1000);
    assert!(
        large < small.saturating_mul(10).max(Duration::from_millis(500)),
        "{small:?} then {large:?}"
    );
}

#[test]
fn a_circular_read_in_a_tagged_templates_substitution_is_decided_as_an_argument() {
    // (Round 1) The tag's parameter at the substitution's position: one
    // that does not take the resolved type is O-171's rejection.
    for (tag, call) in [
        (
            "function tag(s: readonly string[], x: number): number {\n  return x;\n}\n",
            "tag`${s}`",
        ),
        (
            "function tag<T>(s: readonly string[], x: T): T {\n  return x;\n}\n",
            "tag<number>`${s}`",
        ),
        (
            "function tag(s: readonly string[], y: string, x: number): number {\n  return x;\n}\n",
            "tag`${s}${s}`",
        ),
    ] {
        let source =
            format!("{ID}{tag}const [s, t = {call}] = id([\"x\"]);\nfunction main(): void {{}}\n");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(!diagnostics.is_empty(), "{source}");
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.message == format!("`s` {CIRCULAR}")),
            "{source}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn unary_minus_or_complement_typescript_types_number_with_a_bigint_bound_is_rejected() {
    // (Round 1) `getUnaryResultType` asks `maybeTypeOfKind` of the type
    // parameter itself: row `generic-arithmetic-kind`'s STC0071 (PRF-003),
    // which covers the lowering's refusal.
    for (source, typed) in [
        (
            "function f<T extends bigint>(a: T): number { return -a; }",
            "'-' of 'T'",
        ),
        (
            "function f<T extends number | bigint>(a: T): number { return ~a; }",
            "'~' of 'T'",
        ),
    ] {
        let source = format!("{source}\nfunction main(): void {{}}\n");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].message, generic_kind(typed));
    }
    // Of a bigint's type, or of numbers, TypeScript's result is the value's.
    for source in [
        "function f(a: bigint): bigint { return -a; }",
        "function f(a: number | bigint): number | bigint { return -a; }",
        "function f<T extends number>(a: T): number { return -a + ~a; }",
    ] {
        lowered(&format!("{source}\nfunction main(): void {{}}\n"));
    }
}

#[test]
fn a_utility_view_needs_the_checkers_relation_and_reaches_nested_utilities_and_union_bounds() {
    // (Round 1) Nested utilities and a bound that is a union are viewed.
    for source in [
        "function f<T extends { w: number }>(o: Partial<Readonly<T>>): number { return o.w ?? 0; }",
        "function rq<T extends { v?: number; w: number }>(o: Readonly<T>): number { const { w, ...r } = o; return w + (r.v ?? 10); }",
        "type A = { k: \"a\"; w: number };\ntype B = { k: \"b\"; w: string };\nfunction pw<T extends A | B>(o: Partial<T>): string { const w = o.w; return String(w) + String(o[\"k\"]); }",
    ] {
        let source = format!("{source}\nfunction main(): void {{}}\n");
        lowered(&source);
        has_only_the_checkers_error(&source);
    }
    // `Required<T>` of an optional property's bound, which the checker does
    // not relate to `Required<R>`: viewed as TypeScript reads its members,
    // as `T`'s at the bound, `R` (I-462, INT-095), whose `w` is possibly
    // `undefined` as TypeScript's `T["w"]`.
    let source = "interface R { w?: number; s: string }\nfunction req<T extends R>(o: Required<T>): number | undefined { return o.w; }\nfunction main(): void {}\n";
    let typed_ast = lowered(source);
    assert!(expressions(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::Cast { target_ty: Type::Refined { original, .. }, .. }
            if matches!(original.peel(), Type::AliasRef { .. })
    )));
}

#[test]
fn a_circular_read_beside_an_any_or_in_a_property_read_on_an_operators_left_is_decided() {
    // (Round 2) The pin's comparison takes any operand beside an `any`
    // (another circular read); a property read on an operator's left is no
    // write's target; `!` of a callable is a truthiness test alone.
    for (pattern, default, items) in [
        ("[s, u", "id(s < u)", "[\"a\", \"b\"]"),
        ("[s, u", "id(s >= u)", "[\"b\", \"a\"]"),
        ("[s", "id(s.length < 2)", "[\"x\"]"),
        ("[s", "id(s.length === 1)", "[\"x\"]"),
        ("[s", "id<number>(s.length * 3)", "[\"x\"]"),
        ("[f", "id(!f)", "[() => 1]"),
    ] {
        let source = format!(
            "{ID}const {pattern}, t = {default}] = id({items});\nfunction main(): void {{}}\n"
        );
        lowered(&source);
    }
    // A callable as a condition, whose test TypeScript reports as an
    // uncalled function's at the resolved type where the branch does not
    // use it (TS2774, INT-095): O-171's rule rejects it.
    let source =
        format!("{ID}const [f, t = id(f ? 1 : 2)] = id([() => 1]);\nfunction main(): void {{}}\n");
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        "`f` is read in a default of its own pattern, where TypeScript types it `any` while its type is circular, and the value is a function its condition tests and its branch does not use"
    );
}

#[test]
fn a_member_element_or_method_of_an_undecided_circular_read_is_the_reads_refusal() {
    // (Round 2) A method, an element: TypeScript types the member or the
    // element `any` from the read, row `any-ban`'s STC0065 at the read
    // (PRF-015), which covers its refusal (`refuse_circular_receiver`).
    for (pattern, items, place) in [
        ("[s, t = s.push(\"s\")]", "[[1, 2]]", "s.push"),
        ("[s, t = (s).at(0)]", "[\"x\"]", "(s).at"),
        ("[s, t = id(s[0])]", "[\"xy\"]", "s[0]"),
    ] {
        let source =
            format!("{ID}export const {pattern} = id({items});\nfunction main(): void {{}}\n");
        let found = located(&source);
        assert_eq!(
            found,
            [("s".to_string(), circular("s"))],
            "{source} ({place})"
        );
    }
    // An optional chain's step, which TypeScript types `any` from the read
    // (`s?.length`): row `any-ban`'s error at the read, never an internal
    // failure.
    let source = format!(
        "{ID}export const [s, t = id(s?.length)] = id([\"x\"]);\nfunction main(): void {{}}\n"
    );
    assert_eq!(
        located(&source),
        [("s".to_string(), circular("s"))],
        "{source}"
    );
}

#[test]
fn a_utility_view_of_mixed_union_bounds_or_past_eight_aliases_is_read_by_its_values() {
    // (Round 2) A bound mixing an object with a string or an array: the
    // view is the union, whose values a dispatch reads (I-462, INT-095).
    for source in [
        "function f<T extends { length: number } | number[]>(o: Readonly<T>): number { return o.length; }",
        "function f<T extends string | { length: number }>(o: Readonly<T>): number { return o[\"length\"]; }",
        "function f<T extends { length: number } | number[]>(o: Partial<T>): number { return o.length ?? 0; }",
    ] {
        lowered(&format!("{source}\nfunction main(): void {{}}\n"));
    }
    // Objects alone, arrays alone: viewed.
    lowered(
        "function f<T extends { length: number } | { length: number; k: 1 }>(o: Readonly<T>): number { return o.length; }\nfunction main(): void {}\n",
    );
    lowered(
        "function f<T extends number[] | string[]>(o: Readonly<T>): number { return o.length; }\nfunction main(): void {}\n",
    );
    // Nested utilities are viewed past eight aliases too (the walk has no
    // bound of its own; I-462, INT-095).
    let nested = |depth: usize| {
        let mut ty = String::from("T");
        for _ in 0..depth {
            ty = format!("Readonly<{ty}>");
        }
        format!(
            "function f<T extends {{ w: number }}>(o: Partial<{ty}>): number {{ return o.w ?? 0; }}\nfunction main(): void {{}}\n"
        )
    };
    lowered(&nested(8));
    lowered(&nested(12));
}

#[test]
fn unary_minus_typescript_types_bigint_of_a_number_bound_is_rejected() {
    // (Round 2) `-x` of a `bigint | T`, `T extends number`: TypeScript
    // types it `bigint`, where JavaScript gives the number (STC0071,
    // PRF-003).
    let source = "function f<T extends number>(x: bigint | T): bigint { return -x; }\nfunction main(): void {}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        "TypeScript types '-' of 'bigint | T' as 'bigint', though a value may be a number; this is excluded from this language profile."
    );
}

#[test]
fn a_utility_view_looks_through_any_alias_the_checker_relates() {
    // (Round 3) An alias that is no utility inside a utility (`Exclude`,
    // `Extract`, a script's alias): the application is a generic value
    // whatever its arguments, and the checker's relation decides the view
    // (INT-095; run by the parity crate's `797_utility_views.ts`); never an
    // internal failure.
    for source in [
        "function h<T extends { w: number } | string>(o: Partial<Exclude<T, string>>): number { return o.w ?? 0; }",
        "function h<T extends { w: number }>(o: Readonly<Extract<T, object>>): number { return o.w; }",
        "function h<T extends { w: number } | string>(o: Partial<Exclude<T, string>>): number { const { w = 1, ...r } = o; return w; }",
        "type Foo<T> = T extends string ? never : T;\nfunction h<T extends { w: number }>(o: Partial<Foo<T>>): number { return o.w ?? 0; }",
        "type M<T> = { [K in keyof T]: T[K] };\nfunction h<T extends { w: number }>(o: Partial<M<T>>): number { return o.w ?? 0; }",
    ] {
        lowered(&format!("{source}\nfunction main(): void {{}}\n"));
    }
    for source in [
        "function h<T extends number[]>(o: Readonly<Exclude<T, string>>): number { return o.length + o[0]; }",
        "function h<T extends { w: number } | undefined>(o: Partial<NonNullable<T>>): number { return o.w ?? 0; }",
    ] {
        lowered(&format!("{source}\nfunction main(): void {{}}\n"));
    }
}

#[test]
fn a_sound_circular_read_of_a_classs_this_is_read_as_the_class() {
    // (Round 3) The read's retyped `this` is the class, as a recorded one
    // is: a member, an operand, a template, a cast.
    for default in [
        "id(o.k)",
        "id(o.k as number)",
        "id(o.k * 2)",
        "id((o).k)",
        "id(`${o.k}`)",
        "id(o)",
    ] {
        let source = format!(
            "{ID}class C {{\n  k = 1;\n  m(): number {{\n    const [o, t = {default}] = id([this]);\n    return 0;\n  }}\n}}\nfunction main(): void {{}}\n"
        );
        lowered(&source);
    }
}

#[test]
fn the_place_of_a_circular_read_in_a_tagged_template_is_found_in_linear_time() {
    // (Round 3) A template of many substitutions: each span found by its
    // position. Four times the substitutions cost about four times the
    // time, not sixteen.
    let source = |count: usize| {
        let mut parts = String::new();
        for _ in 0..count {
            parts.push_str("${s}-");
        }
        format!(
            "{ID}function tag(s: readonly string[], ...x: string[]): string {{\n  return s[0] ?? \"\";\n}}\nconst [s, t = tag`{parts}`] = id([\"x\"]);\nfunction main(): void {{}}\n"
        )
    };
    let time = |count: usize| {
        let source = source(count);
        let started = Instant::now();
        let _ = typecheck_to_typed_ast(&source, FILE);
        started.elapsed()
    };
    let small = time(2_000);
    let large = time(8_000);
    assert!(
        large < small.saturating_mul(10).max(Duration::from_millis(500)),
        "{small:?} then {large:?}"
    );
}

#[test]
fn a_variadic_tuple_in_an_alias_pair_is_left_to_the_alias_that_holds_it() {
    // (Round 4) A variadic tuple's failure met while one alias of a cycle
    // is built is left to the alias not built yet, as an unexpressed type's
    // is (`leave_to_alias`): one refusal, with its note, not one more at
    // `ChildPaths`. The pin's `mappedTypeAsClauseIntersectionConstraint
    // IndexedAccess` itself (one variadic element) is lowered since CD-032
    // (INT-091); two variadic elements have no form (CD-034).
    let pair = |tuple: &str| {
        format!(
            "type ChildPaths<T> = [PathTuples<T>] extends [never] ? [] : PathTuples<T>;\ntype PathTuples<T> = T extends object\n  ? {{\n      [K in keyof T & string as K extends '_key' ? never : K]: [PathTuples<T[K]>] extends [never]\n        ? never\n        : {tuple};\n    }}[Exclude<keyof T & string, '_key'>]\n  : [];\nfunction main(): void {{}}\n"
        )
    };
    lowered(&pair("readonly [K, ...ChildPaths<T[K]>]"));
    let source = pair("readonly [K, ...ChildPaths<T[K]>, ...ChildPaths<T[K]>]");
    let found = located(&source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].1,
        not_lowered("the type `PathTuples<T>`"),
        "{found:#?}"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        diagnostics[0].notes[0].1.contains("CD-034, owner INT-124"),
        "{diagnostics:#?}"
    );
    // A rest element (`...ChildPaths<T[K]>[]`) left to the alias too, with
    // row `tuple-rest`'s note.
    let source = pair("readonly [K, ...ChildPaths<T[K]>[]]");
    let found = located(&source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].1,
        not_lowered("the type `PathTuples<T>`"),
        "{found:#?}"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        diagnostics[0].notes[0].1.contains("row `tuple-rest`"),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_member_of_a_utility_the_first_view_did_not_reach_is_read() {
    // (Round 5) I-462, read by INT-095: `Required<T>` of an optional
    // property's bound, a union of utilities, utilities nested past eight
    // aliases.
    let deep = {
        let mut ty = String::from("T");
        for _ in 0..12 {
            ty = format!("Readonly<{ty}>");
        }
        format!(
            "function f<T extends {{ w: number }}>(o: Partial<{ty}>): number {{ return o.w ?? 0; }}"
        )
    };
    for source in [
        "function f<T extends { w?: number }>(o: Required<T>): unknown { return o.w; }".to_string(),
        "class P { v = 1; w = 2; }\nfunction f<T extends P, U extends { w: number }>(o: Omit<T, \"v\"> | Partial<U>): number { return o.w ?? 0; }".to_string(),
        deep,
    ] {
        lowered(&format!("{source}\nfunction main(): void {{}}\n"));
    }
}

#[test]
fn a_circular_reads_property_as_a_writes_target_is_refused() {
    // (Round 5) A write's target is no place decided here: TypeScript
    // types the property `any` from the read, row `any-ban`'s STC0065 at
    // the read (PRF-015), which covers its refusal: never lowered nor an
    // internal failure; its plain read is sound.
    for default in ["id(o.a = 1)", "id(o.a += 1)"] {
        let source = format!(
            "{ID}export const [o, t = {default}] = id([{{ a: 0 }}]);\nfunction main(): void {{}}\n"
        );
        let found = located(&source);
        assert_eq!(found, [("o".to_string(), circular("o"))], "{source}");
    }
    lowered(&format!(
        "{ID}const [o, t = id(o.a)] = id([{{ a: 0 }}]);\nfunction main(): void {{}}\n"
    ));
}

#[test]
fn the_generic_arithmetic_refusals_repair_lowers() {
    // (Round 5) The note's repair: the value read at its primitive type,
    // then its kind tested.
    for source in [
        "function f<T extends number | bigint>(a: T): number | bigint { const x: number | bigint = a; if (typeof x === \"bigint\") { return x * 2n; } return x * 2; }",
        "function f<T extends bigint>(a: T, b: T): bigint { const x: bigint = a; const y: bigint = b; return x * y - x; }",
    ] {
        lowered(&format!("{source}\nfunction main(): void {{}}\n"));
    }
}

#[test]
fn an_element_of_a_utility_the_first_view_did_not_reach_is_read() {
    // (Round 5's fix check) As a member by name: by a literal key and by
    // a key of one literal type (read by INT-095, I-462); a member the
    // checker did not resolve (TS2339 under a directive) is no view's; a
    // viewed one lowers.
    for source in [
        "function f<T extends { w?: number }>(o: Required<T>): unknown { return o[\"w\"]; }",
        "function f<T extends { w?: number }>(o: Required<T>, k: \"w\"): unknown { return o[k]; }",
    ] {
        lowered(&format!("{source}\nfunction main(): void {{}}\n"));
    }
    let source = "function f<T extends { w?: number }>(o: Required<T>): unknown {\n  // @ts-ignore\n  return o.nope;\n}\nfunction main(): void {}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(
        diagnostics.iter().all(|diagnostic| !diagnostic
            .message
            .contains("of a utility type over a type parameter")),
        "{diagnostics:#?}"
    );
    lowered(
        "interface Q { w: number; s: string }\nfunction h<T extends Q>(o: Readonly<T>): number { return o[\"w\"]; }\nfunction main(): void {}\n",
    );
}
