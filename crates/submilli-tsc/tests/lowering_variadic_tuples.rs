//! Variadic tuples of a type parameter through the API (INT-091, CD-032,
//! D-690): the type `[A, ...U, B]` (the contract's `Variadic`), its values
//! (reads by index past the fixed prefix, patterns, spreads), calls of a
//! rest parameter of its type (the arity TypeScript counts, the packed
//! tuple of the written arguments, a rest of a union with a variadic
//! member, of one member or viewed as the union), each in a program with
//! an error too (INT-026), and the forms the contract cannot write (CD-034,
//! row `tuple-rest`), refused with their notes. Each runs through
//! upstream's back end in the parity crate (`tests/lowering/861_*`,
//! `862_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind};
use submilli_front_end::types::{TupleType, Variadic};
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

/// `source` lowers alone and beside an error of the checker's.
fn lowers_with_and_without_an_error(source: &str) -> TypedAst {
    has_only_the_checkers_error(source);
    lowered(source)
}

/// The variadic tuple `[elements…]` of `U` at `at`.
fn variadic(elements: Vec<Type>, at: usize) -> Type {
    Type::Tuple(TupleType {
        variadic: Some(Variadic {
            at,
            ty: Box::new(Type::TypeVar("U".to_string())),
        }),
        elements,
        optional: 0,
    })
}

/// Whether some expression of `typed_ast` is of the type `ty`.
fn has_type(typed_ast: &TypedAst, ty: &Type) -> bool {
    expressions(typed_ast).iter().any(|e| e.ty.peel() == ty)
}

// ---------------------------------------------------------------------
// The type and its values
// ---------------------------------------------------------------------

#[test]
fn a_variadic_tuple_is_the_contracts_with_its_element_at_its_position() {
    for (annotation, ty) in [
        ("[...U]", variadic(Vec::new(), 0)),
        ("[number, ...U]", variadic(vec![Type::Number], 1)),
        ("[...U, number]", variadic(vec![Type::Number], 0)),
        (
            "[string, ...U, boolean]",
            variadic(vec![Type::String, Type::Boolean], 1),
        ),
    ] {
        let source = format!(
            "function f<U extends number[]>(u: U, t: {annotation}): number {{ return t.length; }}\nfunction main(): void {{}}\n"
        );
        let typed_ast = lowers_with_and_without_an_error(&source);
        assert!(has_type(&typed_ast, &ty), "{annotation}");
    }
    // An optional element before the variadic one (`[A?, ...U]`) holds
    // `undefined` and counts as optional.
    let typed_ast = lowered(
        "function f<U extends number[]>(t: [string?, ...U]): number { return t.length; }\nfunction main(): void {}\n",
    );
    let optional = variadic(vec![Type::union(vec![Type::String, Type::Undefined])], 1);
    let Type::Tuple(mut optional) = optional else {
        return;
    };
    optional.optional = 1;
    assert!(
        has_type(&typed_ast, &Type::Tuple(optional)),
        "[string?, ...U]"
    );
}

#[test]
fn an_element_past_the_prefix_is_read_by_index() {
    // (A tuple is read by index even where it is generic, as an array.)
    let typed_ast = lowers_with_and_without_an_error(
        "function f<U extends string[]>(u: U): string { const t: [number, ...U] = [7, ...u]; const i = 1; return String(t[0]) + t[1] + t[i]; }\nfunction main(): void {}\n",
    );
    let index_reads = expressions(&typed_ast)
        .iter()
        .filter(|e| matches!(e.kind, TypedExprKind::IndexAccess { .. }))
        .count();
    assert_eq!(index_reads, 3);
}

#[test]
fn a_pattern_of_a_variadic_tuple_reads_past_its_prefix_as_an_array() {
    // A default past the prefix may meet a missing element; the rest is a
    // copy of the tail (`slice`), the variadic part of unknown length.
    let typed_ast = lowers_with_and_without_an_error(
        "function p<U extends string[]>(u: U): string { const t: [number, ...U] = [1, ...u]; const [a, ...rest] = t; const [, , third = \"z\"] = t; return a + rest.join(\"\") + third; }\nfunction main(): void {}\n",
    );
    assert!(
        expressions(&typed_ast).iter().any(|e| matches!(&e.kind,
            TypedExprKind::MethodCall { member, .. } if format!("{member:?}").contains("slice"))),
        "the rest's copy"
    );
}

// ---------------------------------------------------------------------
// Calls of a rest parameter of a variadic tuple's type
// ---------------------------------------------------------------------

const REST: &str = "function f<U extends readonly unknown[]>(...args: [string, ...U, boolean]): number { return args.length; }\n";

#[test]
fn a_call_passes_the_fixed_elements_and_any_number_between() {
    for call in [
        "f(\"a\", true)",
        "f(\"a\", 1, true)",
        "f(\"a\", 1, \"x\", null, true)",
        "f<[number]>(\"a\", 1, true)",
    ] {
        let source = format!("{REST}function main(): number {{ return {call}; }}\n");
        let typed_ast = lowers_with_and_without_an_error(&source);
        // The written arguments packed as a tuple of them.
        assert!(
            expressions(&typed_ast)
                .iter()
                .any(|e| matches!(e.kind, TypedExprKind::TupleLiteral { .. })),
            "{call}"
        );
    }
}

#[test]
fn a_spread_of_no_tuple_may_fill_the_suffix() {
    // (The pin's `getMinArgumentCount`: the required elements before the
    // variadic one.)
    let source = "function g<U extends readonly unknown[]>(...args: [...U, number]): number { return args.length; }\nfunction main(xs: string[], ns: number[]): number { return g(...xs, 7) + g(...ns, 1); }\n";
    lowers_with_and_without_an_error(source);
    let prefix = "function h<U extends readonly unknown[]>(...args: [string, ...U]): number { return args.length; }\nfunction main(xs: string[]): number { return h(\"a\", ...xs); }\n";
    lowers_with_and_without_an_error(prefix);
}

#[test]
fn a_call_of_too_few_arguments_is_the_checkers_error_alone() {
    // The pin's errors (an argument of `[]` for the rest, TS2555, TS2556):
    // covered, no refusal of the lowering's.
    for (call, at, message) in [
        (
            "f(\"a\")",
            "f(\"a\")",
            "Argument of type '[]' is not assignable to parameter of type '[...unknown[], boolean]'.",
        ),
        ("f()", "f", "Expected at least 1 arguments, but got 0."),
    ] {
        let source = format!("{REST}function main(): number {{ return {call}; }}\n");
        let found = located(&source);
        assert_eq!(found, vec![(at.to_string(), message.to_string())], "{call}");
    }
    let spread = "function h<U extends readonly unknown[]>(...args: [string, ...U]): number { return args.length; }\nfunction main(xs: string[]): number { return h(...xs); }\n";
    let found = located(spread);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].1.contains("spread argument"), "{found:#?}");
}

#[test]
fn a_rest_of_a_union_with_a_variadic_member_is_of_one_member_or_viewed() {
    // Of one member at the instance (`[string, ...U]` at `U = [number,
    // number]` is `[string, number, number]`, the declared member's
    // normalized instance): packed with no view.
    let one = "function u<U extends readonly unknown[]>(...args: [string, ...U] | [number]): number { return args.length; }\nfunction main(): number { return u(\"a\", 1, 2) + u(3); }\n";
    let typed_ast = lowers_with_and_without_an_error(one);
    assert!(
        !expressions(&typed_ast).iter().any(|e| matches!(
            &e.kind,
            TypedExprKind::Cast {
                check: None,
                target_ty: Type::Union(_),
                ..
            }
        )),
        "no view"
    );
    // Of no one member: viewed as the union.
    let viewed = "function t<U extends readonly unknown[]>(...args: [\"a\", ...U] | [\"b\", number]): number { return args.length; }\nfunction pick(): \"a\" | \"b\" { return \"b\"; }\nfunction main(): number { const k = pick(); return t(k, 1); }\n";
    let typed_ast = lowers_with_and_without_an_error(viewed);
    assert!(
        expressions(&typed_ast).iter().any(|e| matches!(
            &e.kind,
            TypedExprKind::Cast {
                check: None,
                target_ty: Type::Union(_),
                ..
            }
        )),
        "the union's view"
    );
}

#[test]
fn a_union_rests_instances_are_normalized_in_bounded_time() {
    // `U` instantiated with a union of many tuples: each declared member's
    // instance is normalized once per call, linear in the union (and past
    // the type's limits a limit, not unbounded work).
    let source = |count: usize| {
        let members: Vec<String> = (0..count).map(|n| format!("[{n}]")).collect();
        format!(
            "type Many = {};\nfunction u<U extends readonly unknown[]>(...args: [string, ...U] | [boolean]): number {{ return args.length; }}\nfunction main(m: Many): number {{ return u<Many>(\"a\", ...m); }}\n",
            members.join(" | ")
        )
    };
    let time = |count: usize| {
        let source = source(count);
        let started = Instant::now();
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let elapsed = started.elapsed();
        assert!(diagnostics.is_empty(), "{count}: {diagnostics:#?}");
        elapsed
    };
    let small = time(200);
    let large = time(1_600);
    assert!(
        large < small.saturating_mul(40).max(Duration::from_millis(500)),
        "{small:?} then {large:?}"
    );
}

// ---------------------------------------------------------------------
// The forms the contract cannot write
// ---------------------------------------------------------------------

#[test]
fn two_variadic_elements_and_a_rest_element_are_refused_with_their_notes() {
    for (source, ty, note) in [
        (
            "function f<T extends readonly unknown[], U extends readonly unknown[]>(t: T, u: U): number { const v: [...T, ...U] = [...t, ...u]; return v.length; }\nfunction main(): void {}\n",
            "[...T, ...U]",
            "CD-034, owner EXT-001",
        ),
        (
            "function f<U extends readonly unknown[]>(u: U): number { const v: [...U, number?] = [...u]; return v.length; }\nfunction main(): void {}\n",
            "[...U, (number | undefined)?]",
            "CD-034, owner EXT-001",
        ),
        (
            "function f<U extends readonly unknown[]>(...args: [...U, ...number[]]): number { return args.length; }\nfunction main(): void {}\n",
            "[...U, ...number[]]",
            "row `tuple-rest`, the operator's O-65: its contract form is EXT-001's",
        ),
        (
            "function f(xs: number[]): number { const v: [...number[], boolean] = [...xs, true]; return v.length; }\nfunction main(): void {}\n",
            "[...number[], boolean]",
            "row `tuple-rest`, the operator's O-65: its contract form is EXT-001's",
        ),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert!(!diagnostics.is_empty(), "{source}");
        assert!(
            diagnostics.iter().any(|diagnostic| {
                diagnostic.message == not_lowered(&format!("the type `{ty}`"))
                    && diagnostic
                        .notes
                        .first()
                        .is_some_and(|(_, text)| text.contains(note))
            }),
            "{source}: {diagnostics:#?}"
        );
        // Beside an error of the checker's, the refusal stays (a shape of
        // no lowering whatever its parts are, I-528).
        let with_error = format!("{UNRELATED_ERROR}{source}");
        let found = located(&with_error);
        assert!(
            found
                .iter()
                .any(|(_, message)| *message == not_lowered(&format!("the type `{ty}`"))),
            "{with_error}: {found:#?}"
        );
    }
}

#[test]
fn the_repair_of_a_refused_variadic_tuple_is_lowered() {
    // What the note of CD-034's refusal says to write: the array type the
    // elements are of, or one variadic element.
    for source in [
        "function f<T extends readonly unknown[], U extends readonly unknown[]>(t: T, u: U): unknown[] { return [...t, ...u]; }\nfunction main(): void { f([1], [\"a\"]); }\n",
        "function f<T extends readonly unknown[], U extends readonly unknown[]>(t: T, u: U): (T[number] | U[number])[] { return [...t, ...u]; }\nfunction main(): void { f([1], [\"a\"]); }\n",
        "function f<U extends readonly unknown[]>(u: U, n: number): [...U, number] { return [...u, n]; }\nfunction main(): void { f<[number]>([1], 2); }\n",
    ] {
        assert_eq!(located(source), [], "{source}");
    }
}

#[test]
fn a_union_rests_instance_counts_what_its_normalization_adds_against_the_limit() {
    // A union of `count` tuples of `width` numbers as `U` of `[string ×
    // prefix, ...U] | [boolean]`: the instance the substitution
    // normalizes (TypeScript's `createNormalizedTupleType`, the prefix
    // copied into each member) counts once, the bindings it splices
    // included; past the contract's limit it is a limit, in bounded time.
    let source = |count: usize, width: usize, prefix: usize| {
        let members: Vec<String> = (0..count)
            .map(|n| format!("[{}]", vec![n.to_string(); width].join(", ")))
            .collect();
        let strings = vec!["string"; prefix].join(", ");
        let arguments = vec!["\"a\""; prefix].join(", ");
        format!(
            "type Many = {};\nfunction u<U extends readonly unknown[]>(...args: [{strings}, ...U] | [boolean]): number {{ return args.length; }}\nfunction main(m: Many): number {{ return u<Many>({arguments}, ...m); }}\n",
            members.join(" | ")
        )
    };
    // About 61,500 nodes bound, an instance of about 63,000: lowered.
    lowered(&source(1_500, 40, 1));
    // About 37,500 bound, an instance of about 73,500 by its prefixes: the
    // limit.
    let started = Instant::now();
    let found = located(&source(1_500, 24, 24));
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].1.contains("larger than the compiler limit"),
        "{found:#?}"
    );
    // About 31,500 bound, an instance of about 58,500: within it.
    lowered(&source(1_500, 20, 18));
}

#[test]
fn a_default_inside_the_prefix_is_read_and_one_past_it_may_miss() {
    // A default at an element of the prefix reads it (it is there); one
    // past it reads the array's `length` first, as an array's does.
    let read_length = |typed_ast: &TypedAst| {
        expressions(typed_ast).iter().any(|e| {
            matches!(&e.kind, TypedExprKind::InterfacePropertyAccess { name, .. } if name.name == "length")
        })
    };
    let inside = lowers_with_and_without_an_error(
        "function p<U extends readonly string[]>(t: [number, ...U]): number { const [a = 9] = t; return a; }\nfunction main(): number { return p<[]>([1]); }\n",
    );
    assert!(!read_length(&inside));
    let past = lowers_with_and_without_an_error(
        "function p<U extends readonly string[]>(t: [number, ...U]): string { const [, b = \"z\"] = t; return b; }\nfunction main(): string { return p<[]>([1]); }\n",
    );
    assert!(read_length(&past));
}

#[test]
fn a_generic_function_slot_of_a_viewed_union_rest_is_refused_as_without_a_variadic_member() {
    // I-412's refusal (row `generic-value-conversions`, owner INT-047) for
    // a union rest with a variadic member too: the view's tuple holds the
    // declared slots, no converted instance.
    let source = "function id<T>(x: T): T { return x; }\nfunction tv<U extends readonly unknown[]>(...args: [\"a\", <T>(x: T) => T, ...U] | [\"b\", <T>(x: T) => T]): number { return args.length; }\nfunction pick(): \"a\" | \"b\" { return \"b\"; }\nfunction main(): number { const k = pick(); return tv(k, id); }\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(
        diagnostics[0]
            .message
            .contains("cannot lower a call that packs its arguments into"),
        "{diagnostics:#?}"
    );
    assert!(
        diagnostics[0].notes[0].1.contains("owner INT-047"),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_union_rest_with_variadic_members_is_viewed_from_a_spread_or_past_the_fixed_ones() {
    // Of a spread of no fixed positions, viewed as the union (an array).
    let spread = lowers_with_and_without_an_error(
        "function tagged<U extends readonly unknown[]>(...args: [\"a\", ...U] | [\"b\", number]): number { return args.length; }\nfunction main(v: [\"a\", 1] | [\"b\", 2]): number { return tagged(...v); }\n",
    );
    assert!(
        expressions(&spread).iter().any(|e| matches!(
            &e.kind,
            TypedExprKind::Cast {
                check: None,
                target_ty: Type::Union(_),
                ..
            }
        )),
        "the union's view"
    );
    // Three arguments, which only a variadic member fits.
    let past = lowers_with_and_without_an_error(
        "function t2<U extends readonly unknown[]>(...args: [\"a\", ...U] | [\"b\", ...U]): number { return args.length; }\nfunction pick(): \"a\" | \"b\" { return \"b\"; }\nfunction main(): number { const k = pick(); return t2(k, 1, 2); }\n",
    );
    assert!(
        expressions(&past).iter().any(|e| matches!(
            &e.kind,
            TypedExprKind::Cast { check: None, target_ty: Type::Union(_), value }
                if matches!(&expressions(&past)[usize::try_from(value.0).unwrap()].kind,
                    TypedExprKind::TupleLiteral { elements, .. } if elements.len() == 3)
        )),
        "the three arguments' view"
    );
}

#[test]
fn a_function_types_rest_of_a_variadic_and_a_rest_element_is_refused_with_the_rows_note() {
    let source = "function g<A extends readonly unknown[]>(x: (...rest: [...A, ...number[]]) => void): void {}\nfunction main(): void {}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        not_lowered("the type `(...rest: [...A, ...number[]]) => void`")
    );
    assert!(
        diagnostics[0].notes[0].1.contains("row `tuple-rest`"),
        "{diagnostics:#?}"
    );
}

// ---------------------------------------------------------------------
// Instances of a variadic rest at an array (INT-091's review, round 1)
// ---------------------------------------------------------------------

/// Whether `source` is refused with row `tuple-rest`'s note somewhere.
fn refused_as_a_rest_tuple(source: &str) -> bool {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics.iter().any(|diagnostic| {
        diagnostic
            .notes
            .iter()
            .any(|(_, note)| note.contains("row `tuple-rest`, the operator's O-65"))
    })
}

#[test]
fn an_instance_of_a_variadic_tuple_at_an_array_is_refused_where_a_value_holds_it() {
    // `[string, ...A]` at `A = number[]` is a tuple of a rest element
    // (upstream's substitution packs it), which a function of the
    // parameters TypeScript reads it as (`(s, ...xs: number[])`) is not
    // called as: row `tuple-rest`'s, wherever the instance is a value's
    // type (D-693).
    let f = "function f<U extends readonly unknown[]>(...args: [string, ...U]): number { return args.length; }\n";
    let ap = "function ap<A extends readonly unknown[]>(g: (...a: [string, ...A]) => number, ...a: A): number { return g(\"t\", ...a); }\n";
    for source in [
        // A call's type argument for a parameter's function type, and
        // for its result's.
        format!("{ap}function main(): string {{ return String(ap<number[]>((...a: (string | number)[]) => a.length, 1, 2)); }}\n"),
        "function mk<A extends readonly unknown[]>(): (...a: [string, ...A]) => number { return (...all) => all.length; }\nfunction main(): string { const g = mk<number[]>(); return String(g(\"t\", 1)); }\n".to_string(),
        // Through an object type, an interface, a class and an alias.
        "function run<A extends readonly unknown[]>(o: { f: (...a: [string, ...A]) => number }, ...a: A): number { return o.f(\"t\", ...a); }\nfunction main(): string { return String(run<number[]>({ f: (...a: (string | number)[]) => a.length }, 1)); }\n".to_string(),
        "interface Box<A extends readonly unknown[]> { f: (...a: [string, ...A]) => number }\nfunction main(): string { const b: Box<number[]> = { f: (...a: (string | number)[]) => a.length }; return String(b.f(\"t\", 1)); }\n".to_string(),
        "class Box<A extends readonly unknown[]> { f: (...a: [string, ...A]) => number; constructor(f: (...a: [string, ...A]) => number) { this.f = f; } }\nfunction main(): string { const b = new Box<number[]>((...a: (string | number)[]) => a.length); return String(b.f(\"t\", 1)); }\n".to_string(),
        "type Fn<A extends readonly unknown[]> = (...a: [string, ...A]) => number;\nfunction ap<A extends readonly unknown[]>(g: Fn<A>, ...a: A): number { return g(\"t\", ...a); }\nfunction main(): string { return String(ap<number[]>((...a: (string | number)[]) => a.length, 1)); }\n".to_string(),
        // A conditional over the parameter whose branch holds a variadic
        // element (an `infer` it gives may be one: fail-safe).
        "type C<A extends readonly unknown[]> = A extends [...infer R] ? (...a: [string, ...R]) => number : never;\nfunction ap<A extends readonly unknown[]>(g: C<A>, ...a: A): number { return 1; }\nfunction main(): string { return String(ap<number[]>((...a: (string | number)[]) => a.length, 1)); }\n".to_string(),
        // The instance's type written by a type query of an
        // instantiation expression (no type argument of the tree's).
        format!("{f}function main(): string {{ let h: typeof f<number[]> | undefined = undefined; return String(h); }}\n"),
    ] {
        assert!(refused_as_a_rest_tuple(&source), "{source}");
    }
    // A function of other declared parameters than the type's (`f`'s one
    // rest at a written `(s, ...n)`, as an argument, and a split closure
    // at a union holding an array) is row `rest-and-overrides`' error
    // (O-35, D-918), which covers the instance's refusal.
    for (source, head) in [
        (
            format!(
                "{f}function main(): string {{ const h: (s: string, ...n: number[]) => number = f; return String(h(\"a\", 1, 2)); }}\n"
            ),
            "Type '<U extends readonly unknown[]>(args_0: string, ...args: U) => number'",
        ),
        (
            format!(
                "{f}function call(g: (s: string, ...n: number[]) => number): number {{ return g(\"a\", 1); }}\nfunction main(): string {{ return String(call(f)); }}\n"
            ),
            "Argument of type '<U extends readonly unknown[]>(args_0: string, ...args: U) => number'",
        ),
        (
            format!(
                "{ap}function main(): string {{ return String(ap<number[] | [boolean]>((s: string, ...xs: (number | boolean)[]) => xs.length, true)); }}\n"
            ),
            "Argument of type '(s: string, ...xs: (number | boolean)[]) => number'",
        ),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(
            diagnostics.iter().any(|d| d.message.starts_with(head)),
            "{source}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn a_call_of_a_variadic_rest_at_an_array_and_instances_at_tuples_are_lowered() {
    let f = "function f<U extends readonly unknown[]>(...args: [string, ...U]): number { return args.length; }\n";
    let ap = "function ap<A extends readonly unknown[]>(g: (...a: [string, ...A]) => number, ...a: A): number { return g(\"t\", ...a); }\n";
    for source in [
        // A call packs its own rest's tuple as the instance does.
        format!("{f}function main(): string {{ const xs: number[] = [1, 2]; return String(f<number[]>(\"a\", ...xs)) + String(f<number[]>(\"a\", 1, 2)); }}\n"),
        // A tuple of fixed elements is spliced in: no rest element.
        format!("{ap}function main(): string {{ return String(ap((...a: [string, number, number]) => a.length, 1, 2)); }}\n"),
        format!("{f}function main(): string {{ const h: (...a: [string, number]) => number = f; return String(h(\"a\", 1)); }}\n"),
        // A type variable stays variadic.
        format!("{ap}function outer<B extends readonly unknown[]>(...b: B): number {{ return ap((...a: [string, ...B]) => a.length, ...b); }}\nfunction main(): string {{ return String(outer(1, 2)); }}\n"),
        // An array at a type parameter that is no variadic element beside
        // fixed ones, alone (`[...A]` is `A`) or not variadic at all.
        "function g<A extends readonly unknown[]>(h: (...a: [...A]) => number, ...a: A): number { return h(...a); }\nfunction main(): string { return String(g<number[]>((...xs: number[]) => xs.length, 1, 2)); }\n".to_string(),
        "interface Box<A extends readonly unknown[]> { items: A }\nfunction main(): string { const b: Box<number[]> = { items: [1, 2] }; return String(b.items.length); }\n".to_string(),
    ] {
        lowers_with_and_without_an_error(&source);
    }
}

#[test]
fn a_type_parameter_passed_through_declarations_is_read_in_bounded_time() {
    // A chain of `count` aliases, each passing its parameter to the one
    // before; the first a variadic element beside a fixed one or not.
    let source = |count: usize, variadic: bool| {
        let first = if variadic {
            "type A0<X extends readonly unknown[]> = (...a: [string, ...X]) => number;\n"
        } else {
            "type A0<X extends readonly unknown[]> = (...a: X) => number;\n"
        };
        let mut text = first.to_string();
        for n in 1..=count {
            writeln!(
                text,
                "type A{n}<X extends readonly unknown[]> = A{}<X>;",
                n - 1
            )
            .unwrap();
        }
        let argument = if variadic {
            "(...a: (string | number)[]) => a.length"
        } else {
            "(...xs: number[]) => xs.length"
        };
        write!(
            text,
            "function ap<X extends readonly unknown[]>(g: A{count}<X>, ...x: X): number {{ return 1; }}\nfunction main(): string {{ return String(ap<number[]>({argument}, 1)); }}\n"
        )
        .unwrap();
        text
    };
    // Found where the first is variadic, else lowered.
    assert!(refused_as_a_rest_tuple(&source(8, true)));
    lowered(&source(8, false));
    // A long chain is read whole, each declaration once: in bounded time.
    let started = Instant::now();
    assert!(refused_as_a_rest_tuple(&source(200, true)));
    lowered(&source(200, false));
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn many_type_parameters_of_one_declaration_are_read_in_bounded_time() {
    // A declaration of `count` type parameters, each bound to an array
    // (so each is read) and none a variadic element beside a fixed one:
    // the declaration is read once for all of them.
    let source = |count: usize| {
        let parameters: Vec<String> = (0..count)
            .map(|n| format!("X{n} extends readonly unknown[]"))
            .collect();
        let fields: Vec<String> = (0..count)
            .map(|n| format!("f{n}: (...a: X{n}) => number; g{n}: [number, X{n}];"))
            .collect();
        let arguments: Vec<&str> = (0..count).map(|_| "number[]").collect();
        format!(
            "interface Box<{}> {{ {} }}\nfunction main(b: Box<{}>): number {{ return b.f0(1, 2); }}\n",
            parameters.join(", "),
            fields.join(" "),
            arguments.join(", ")
        )
    };
    let time = |count: usize| {
        let source = source(count);
        let started = Instant::now();
        lowered(&source);
        started.elapsed()
    };
    let small = time(100);
    let large = time(1_000);
    assert!(
        large < small.saturating_mul(200).max(Duration::from_secs(5)),
        "{small:?} then {large:?}"
    );
}

// ---------------------------------------------------------------------
// Receivers generic through their tuples alone; spreads into literals
// ---------------------------------------------------------------------

#[test]
fn an_intersection_or_a_union_generic_through_its_tuples_is_read_by_index() {
    for source in [
        "function f<U extends readonly string[]>(t: [number, ...U] & { tag?: string }, i: number): string { return String(t[i]) + String(t[0]) + t.length; }\nfunction main(): string { return f<[\"a\"]>([1, \"a\"], 1); }\n",
        "type Tagged<U extends readonly string[]> = [number, ...U] & { tag?: string };\nfunction f<U extends readonly string[]>(t: Tagged<U>): number { return t[0] + 1; }\nfunction main(): string { return String(f<[\"a\"]>([1, \"a\"])); }\n",
        "function f<U extends readonly string[]>(t: [...U] & { tag?: string }): string { return String(t[0]); }\nfunction main(): string { return f<[\"a\"]>([\"a\"]); }\n",
        "function f<U extends readonly string[], V extends readonly number[]>(t: [number, ...U] | [string, ...V]): string { return String(t[1]); }\nfunction main(): string { return f<[\"a\"], [2]>([1, \"a\"]); }\n",
    ] {
        let typed_ast = lowers_with_and_without_an_error(source);
        // Every element read is by a number index.
        let reads: Vec<&TypedExpr> = expressions(&typed_ast)
            .into_iter()
            .filter(|expr| matches!(expr.kind, TypedExprKind::IndexAccess { .. }))
            .collect();
        assert!(!reads.is_empty(), "{source}");
        for read in reads {
            let TypedExprKind::IndexAccess { index, .. } = &read.kind else {
                continue;
            };
            let index = typed_ast.try_expr(*index).unwrap();
            assert!(
                matches!(index.ty, Type::Number | Type::NumberLiteral(_)),
                "{source}: {:?}",
                index.ty
            );
        }
    }
    // A part of a type parameter keeps the generic route, by name.
    let by_name = "function f<U extends readonly string[]>(t: U & { tag?: string }): string { return String(t[0]); }\nfunction main(): string { return f<[\"a\"]>([\"a\"]); }\n";
    let typed_ast = lowered(by_name);
    assert!(
        expressions(&typed_ast).iter().any(|expr| match &expr.kind {
            TypedExprKind::IndexAccess { index, .. } =>
                typed_ast.try_expr(*index).unwrap().ty == Type::String,
            _ => false,
        }),
        "{by_name}"
    );
}

#[test]
fn a_spread_of_a_variadic_tuple_into_an_array_literal_is_its_elements() {
    // The rule of row `generic-value-conversions` reads such a spread as
    // the checker writes it into the literal (`t[number]`), not as the
    // tuple's methods against the array's (INT-091's review, round 1).
    for source in [
        "function f<V extends number[]>(a: [string, ...V]): number { const c = [...a, 0]; return c.length; }\nfunction main(): string { return String(f([\"a\", 1])); }\n",
        "function f<V extends string[]>(t: [number, ...V]): number { const c = [0, ...t]; const d = [...t, true]; return c.length + d.length; }\nfunction main(): string { return String(f([1, \"a\"])); }\n",
        "function f<V extends string[]>(t: [number, ...V]): number { const c = [...t, 0] as const; return c.length; }\nfunction main(): string { return String(f([1, \"a\"])); }\n",
    ] {
        lowers_with_and_without_an_error(source);
    }
    // A generic function among a spread tuple's elements still reaches the
    // rule (G1, STC0036).
    let generic = "function id<T>(x: T): T { return x; }\nfunction f(t: [typeof id, number]): number { const c: (((x: string) => string) | number)[] = [...t]; return c.length; }\nfunction main(): string { return String(f([id, 1])); }\n";
    let found = located(generic);
    assert!(
        found.iter().any(
            |(_, message)| message.contains("holds the generic function type `<T>(x: T) => T`")
        ),
        "{found:#?}"
    );
}

#[test]
fn a_cycle_of_declarations_is_read_whole() {
    // `B`'s `U` reaches `A`'s `T` and back: the use of `T` in a variadic
    // element is found from either side, wherever the read starts.
    let with_use = "interface A<T extends readonly unknown[]> { x: (...a: [string, ...T]) => number; b?: B<T> }\ninterface B<U extends readonly unknown[]> { a: A<U> }\n";
    let without_use = "interface A<T extends readonly unknown[]> { x: (...a: T) => number; b?: B<T> }\ninterface B<U extends readonly unknown[]> { a: A<U> }\n";
    for (declarations, refused) in [(with_use, true), (without_use, false)] {
        for main in [
            "function run<U extends readonly unknown[]>(o: B<U>): number { return 1; }\nfunction main(): string { return String(run<number[]>({ a: { x: (...a: (string | number)[]) => a.length } })); }\n",
            "function run<U extends readonly unknown[]>(o: A<U>): number { return 1; }\nfunction main(): string { return String(run<number[]>({ x: (...a: (string | number)[]) => a.length })); }\n",
        ] {
            let main = if refused {
                main.to_string()
            } else {
                main.replace(
                    "(...a: (string | number)[]) => a.length",
                    "(...xs: number[]) => xs.length",
                )
            };
            let source = format!("{declarations}{main}");
            if refused {
                assert!(refused_as_a_rest_tuple(&source), "{source}");
            } else {
                lowers_with_and_without_an_error(&source);
            }
        }
    }
    // A declaration passing its parameter to itself.
    lowered(
        "interface L<T extends readonly unknown[]> { next?: L<T>; f: (...a: T) => number }\nfunction main(l: L<number[]>): number { return l.f(1, 2); }\n",
    );
    assert!(refused_as_a_rest_tuple(
        "interface L<T extends readonly unknown[]> { next?: L<T>; f: (...a: [string, ...T]) => number }\nfunction main(l: L<number[]>): number { return l.f(\"t\", 2); }\n"
    ));
}

#[test]
fn a_bodys_variadic_tuples_are_its_instances() {
    // A body's types are of the instance it runs as: no use of the
    // signature's type parameter, in a block or an expression body.
    for source in [
        "function f<T extends readonly unknown[]>(x: T): number { const y: [string, ...T] = [\"a\", ...x]; return y.length; }\nfunction main(): string { return String(f<number[]>([1, 2])); }\n",
        "const f = <T extends readonly unknown[]>(x: T): number => ([\"a\", ...x] as [string, ...T]).length;\nfunction main(): string { return String(f<number[]>([1, 2])); }\n",
    ] {
        lowers_with_and_without_an_error(source);
    }
}

#[test]
fn a_reads_work_past_its_allowance_refuses_in_bounded_time() {
    // The variadic element is read again for each type reference it nests
    // (`W<W<…W<T>…>>`): within the allowance, the identity alias's
    // parameter has no use and the call is lowered; past it the read stops
    // and counts the parameter as used (fail-safe), in bounded time.
    let source = |depth: usize| {
        let mut nested = "T".to_string();
        for _ in 0..depth {
            nested = format!("W<{nested}>");
        }
        format!(
            "type W<X> = X;\ntype F<T extends readonly unknown[]> = (...a: {nested}) => number;\nfunction ap<T extends readonly unknown[]>(g: F<T>, ...x: T): number {{ return 1; }}\nfunction main(): string {{ return String(ap<number[]>((...xs: number[]) => xs.length, 1)); }}\n"
        )
    };
    lowered(&source(40));
    let started = Instant::now();
    assert!(refused_as_a_rest_tuple(&source(600)));
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

/// `source` beside an error of the checker's keeps both that error and the
/// refusal of `construct` (a refusal no error covers, I-528).
fn stays_beside_an_error(source: &str, construct: &str) {
    keeps_beside_an_error(source, &not_lowered(construct));
}

/// `source` beside an error of the checker's keeps both that error and the
/// error `wanted`.
fn keeps_beside_an_error(source: &str, wanted: &str) {
    let with_error = format!("{UNRELATED_ERROR}{source}");
    let found = located(&with_error);
    assert!(
        found
            .iter()
            .any(|(_, message)| message == UNRELATED_MESSAGE)
            && found.iter().any(|(_, message)| message == wanted),
        "{with_error}: {found:#?}"
    );
}

/// The diagnostics of `source`: each message with its help and notes.
fn diagnostics_text(source: &str) -> Vec<String> {
    typecheck_to_typed_ast(source, FILE)
        .1
        .iter()
        .map(|diagnostic| format!("{diagnostic:?}"))
        .collect()
}

#[test]
fn the_refusal_of_a_rest_element_instance_names_its_argument_and_parameter() {
    // A call's or an instantiation's type argument: the argument, its
    // parameter and the repair at the site (D-695).
    let call = "function ap<A extends readonly unknown[]>(g: (...a: [string, ...A]) => number, ...a: A): number { return g(\"t\", ...a); }\nfunction main(): string { return String(ap<number[]>((...a: (string | number)[]) => a.length, 1, 2)); }\n";
    let found = located(call);
    assert!(
        found
            .iter()
            .any(|(_, message)| message == &not_lowered("the type argument `number[]` for `A`")),
        "{found:#?}"
    );
    let text = diagnostics_text(call).join("\n");
    assert!(
        text.contains("give `A` a tuple of fixed elements as its type argument"),
        "{text}"
    );
    // A generic reference: the instance, with its own note.
    let reference = "interface Box<A extends readonly unknown[]> { f: (...a: [string, ...A]) => number }\nfunction main(): string { const b: Box<number[]> = { f: (...a: (string | number)[]) => a.length }; return String(b.f(\"t\", 1)); }\n";
    let found = located(reference);
    assert!(
        found
            .iter()
            .any(|(_, message)| message == &not_lowered("the type `Box<number[]>`")),
        "{found:#?}"
    );
    let text = diagnostics_text(reference).join("\n");
    assert!(
        text.contains("`Box<number[]>` binds a type parameter that its declaration writes as a variadic element"),
        "{text}"
    );
    stays_beside_an_error(call, "the type argument `number[]` for `A`");
    stays_beside_an_error(reference, "the type `Box<number[]>`");
}

#[test]
fn a_cast_to_a_variadic_tuple_of_a_type_variable_is_refused_as_erased() {
    // The back end admits the variadic element of a type variable
    // untested (row `cast-erased`, D-697); a cast the checker relates as
    // its operand's own type is lowered.
    for (source, target) in [
        (
            "function c<U extends readonly number[]>(x: unknown): number { const y = x as [string, ...U]; return y.length; }\nfunction main(): string { return String(c<[2]>([\"s\", 2])); }\n",
            "[string, ...U]",
        ),
        (
            "function c<U extends readonly number[]>(x: unknown): number { const y = x as [...U]; return y.length; }\nfunction main(): string { return String(c<[2]>([2])); }\n",
            "[...U]",
        ),
        (
            "function c<U extends readonly number[]>(x: unknown): number { const y = x as [string, ...U, boolean]; return y.length; }\nfunction main(): string { return String(c<[2]>([\"s\", 2, true])); }\n",
            "[string, ...U, boolean]",
        ),
    ] {
        let found = located(source);
        assert!(
            found
                .iter()
                .any(|(_, message)| message == &common::untested_cast(target)),
            "{source}: {found:#?}"
        );
        let text = diagnostics_text(source).join("\n");
        assert!(text.contains("row `cast-erased`"), "{text}");
        keeps_beside_an_error(source, &common::untested_cast(target));
    }
    lowers_with_and_without_an_error(
        "function c<U extends readonly number[]>(u: U): number { const t = [1, ...u] as [number, ...U]; return t.length; }\nfunction main(): string { return String(c<[2]>([2])); }\n",
    );
}

/// Whether `source` is refused with row `tuple-rest`'s note whose text
/// holds `how` too.
fn refused_with(source: &str, how: &str) -> bool {
    diagnostics_text(source)
        .iter()
        .any(|text| text.contains("row `tuple-rest`, the operator's O-65") && text.contains(how))
}

const DECIDED: &str = "is a variadic element beside fixed ones in a tuple of its declaration";
const PART: &str = "is named in a variadic element beside fixed ones in its declaration";
const UNDECIDED: &str = "this compiler could not decide whether";

#[test]
fn each_way_a_declaration_passes_a_type_parameter_is_read() {
    let base =
        "class Base<A extends readonly unknown[]> { f?: (...a: [string, ...A]) => number }\n";
    let plain = "class Base<A extends readonly unknown[]> { f?: (...a: A) => number }\n";
    let use_ = |declaration: &str| {
        format!(
            "{declaration}function run<T extends readonly unknown[]>(d: Derived<T>): number {{ return 1; }}\nfunction main(): string {{ return String(run<number[]>(new Derived<number[]>())); }}\n"
        )
    };
    // A class's heritage (`extends Base<T>`), an interface's.
    let derived = "class Derived<T extends readonly unknown[]> extends Base<T> {}\n";
    assert!(refused_with(&use_(&format!("{base}{derived}")), DECIDED));
    lowers_with_and_without_an_error(&use_(&format!("{plain}{derived}")));
    let interfaces = |body: &str| {
        format!(
            "interface Box<A extends readonly unknown[]> {{ f?: {body} }}\ninterface Sub<T extends readonly unknown[]> extends Box<T> {{}}\nfunction main(s: Sub<number[]>): number {{ return 1; }}\n"
        )
    };
    assert!(refused_with(
        &interfaces("(...a: [string, ...A]) => number"),
        "binds a type parameter"
    ));
    lowers_with_and_without_an_error(&interfaces("(...a: A) => number"));
    // A named variadic element (`...rest: A`), refused at an array and
    // lowered at a tuple of fixed elements.
    let named = |argument: &str, written: &str| {
        format!(
            "function ap<A extends readonly unknown[]>(g: (...a: [s: string, ...rest: A]) => number, ...a: A): number {{ return g(\"t\", ...a); }}\nfunction main(): string {{ return String(ap<{argument}>((...all: {written}) => all.length, 1, 2)); }}\n"
        )
    };
    assert!(refused_with(
        &named("number[]", "(string | number)[]"),
        DECIDED
    ));
    lowers_with_and_without_an_error(&named("[number, number]", "[string, number, number]"));
    // A conditional over the parameter whose branch names an `infer` of
    // it (no tuple of the parameter itself): refused where a branch, true
    // or false, holds a variadic element beside fixed ones, lowered where
    // none does (a lone `[...R]` is all variadic).
    let conditional = |branch: &str, other: &str, written: &str| {
        format!(
            "type C<A extends readonly unknown[]> = A extends [...infer R] ? {branch} : {other};\nfunction ap<A extends readonly unknown[]>(g: C<A>, ...a: A): number {{ return 1; }}\nfunction main(): string {{ return String(ap<number[]>(({written}) => xs.length, 1)); }}\n"
        )
    };
    // (A closure of a rest parameter alone: a fixed one before it is row
    // `rest-and-overrides`' error at the one-rest target, O-35(b).)
    let split = "...xs: (string | number)[]";
    assert!(refused_with(
        &conditional("(...a: [string, ...R]) => number", "never", split),
        DECIDED
    ));
    assert!(refused_with(
        &conditional(
            "(...a: number[]) => number",
            "(...a: [string, ...number[]]) => number",
            "...xs: number[]"
        ),
        DECIDED
    ));
    lowers_with_and_without_an_error(&conditional(
        "(...a: R) => number",
        "never",
        "...xs: number[]",
    ));
    lowers_with_and_without_an_error(&conditional(
        "(...a: [...R]) => number",
        "never",
        "...xs: number[]",
    ));
    lowers_with_and_without_an_error(&conditional(
        "(a: [string, number]) => number",
        "never",
        "a: [string, number], ...xs: number[]",
    ));
    // (An imported name of a package's declaration: in
    // `lowering_generic_calls.rs`.)
}

#[test]
fn a_parameter_passed_where_no_declaration_is_read_is_undecided() {
    // A type query of an instantiation (`typeof f<T>`), an instantiation
    // expression (`f<T>` of a field's initializer): the instance is not
    // read, so an array argument is refused as undecided (fail-safe),
    // and a parameter they do not name is lowered.
    let f = "function f<U extends readonly unknown[]>(...args: [string, ...U]): number { return args.length; }\n";
    let query = format!(
        "{f}function run<T extends readonly unknown[]>(g: typeof f<T>, ...xs: T): number {{ return g(\"t\", ...xs); }}\nfunction main(): string {{ return String(run<number[]>((...a: (string | number)[]) => a.length, 1, 2)); }}\n"
    );
    assert!(refused_with(&query, UNDECIDED), "{query}");
    let fixed_query = format!(
        "{f}function run<T extends readonly unknown[]>(g: typeof f<[number]>, ...xs: T): number {{ return g(\"t\", 1) + xs.length; }}\nfunction main(): string {{ return String(run<number[]>(f, 1, 2)); }}\n"
    );
    lowers_with_and_without_an_error(&fixed_query);
    let g =
        "function g<U extends readonly unknown[]>(...args: U): number { return args.length; }\n";
    let instantiation = format!(
        "{g}class Box<T extends readonly unknown[]> {{ h = g<T>; }}\nfunction main(): string {{ return String(new Box<number[]>().h(1, 2)); }}\n"
    );
    assert!(refused_with(&instantiation, UNDECIDED), "{instantiation}");
    let unnamed = format!(
        "{g}class Box<T extends readonly unknown[]> {{ h = g<[number]>; items?: T }}\nfunction main(): string {{ return String(new Box<number[]>().h(1)); }}\n"
    );
    lowers_with_and_without_an_error(&unnamed);
}

#[test]
fn a_parameter_named_in_a_part_of_a_variadic_element_counts_whatever_its_argument() {
    // `...P["a"]`: no shape of `P`'s argument tells the instance, refused
    // (fail-safe) where `P` is not the whole element; lowered where it is
    // named outside a variadic element.
    let part = "function run<P extends { readonly a: readonly unknown[] }>(g: (...a: [string, ...P[\"a\"]]) => number, ...xs: P[\"a\"]): number { return g(\"t\", ...xs); }\nfunction main(): string { return String(run<{ a: number[] }>((...a: (string | number)[]) => a.length, 1, 2)); }\n";
    assert!(refused_with(part, PART), "{part}");
    let indexed = "function run<P extends readonly (readonly unknown[])[]>(g: (...a: [string, ...P[0]]) => number, ...xs: P[0]): number { return g(\"t\", ...xs); }\nfunction main(): string { return String(run<[number[]]>((...a: (string | number)[]) => a.length, 1, 2)); }\n";
    assert!(refused_with(indexed, PART), "{indexed}");
    lowers_with_and_without_an_error(
        "function run<P extends { readonly a: unknown }>(t: [string, P[\"a\"]]): number { return t.length; }\nfunction main(): string { return String(run<{ a: number[] }>([\"t\", [1]])); }\n",
    );
}

#[test]
fn a_call_of_each_signature_form_packs_its_own_variadic_rest() {
    // The own rest of an arrow, a function expression and a function
    // type's value: a call packs it as the instance does (D-693).
    for source in [
        "const f = <A extends readonly unknown[]>(...a: [string, ...A]): number => a.length;\nfunction main(): string { const xs: number[] = [1, 2]; return String(f<number[]>(\"a\", ...xs)); }\n",
        "const f = function <A extends readonly unknown[]>(...a: [string, ...A]): number { return a.length; };\nfunction main(): string { const xs: number[] = [1, 2]; return String(f<number[]>(\"a\", ...xs)); }\n",
        "function h<A extends readonly unknown[]>(...a: [string, ...A]): number { return a.length; }\nfunction main(): string { const g: <A extends readonly unknown[]>(...a: [string, ...A]) => number = h; const xs: number[] = [1, 2]; return String(g<number[]>(\"a\", ...xs)); }\n",
    ] {
        lowers_with_and_without_an_error(source);
    }
}

#[test]
fn a_read_past_its_allowance_is_undecided_for_its_own_declaration_alone() {
    // The deep nest's declaration is undecided; a later declaration's
    // parameter is read as usual.
    let mut nested = "T".to_string();
    for _ in 0..600 {
        nested = format!("W<{nested}>");
    }
    let source = format!(
        "type W<X> = X;\ntype F<T extends readonly unknown[]> = (...a: {nested}) => number;\nfunction ap<T extends readonly unknown[]>(g: F<T>, ...x: T): number {{ return 1; }}\nfunction g<A extends readonly unknown[]>(...a: A): number {{ return a.length; }}\nfunction later(): string {{ const xs: number[] = [1, 2]; return String(g<number[]>(...xs)); }}\nfunction main(): string {{ return String(ap<number[]>((...xs: number[]) => xs.length, 1)) + later(); }}\n"
    );
    let found = located(&source);
    assert!(
        found.iter().any(|(at, _)| at.starts_with("ap<number[]>")),
        "{found:#?}"
    );
    assert!(
        !found.iter().any(|(at, _)| at.starts_with("g<number[]>")),
        "{found:#?}"
    );
    assert!(refused_with(&source, UNDECIDED));
}

#[test]
fn a_rest_tuples_note_gives_its_own_elements_array() {
    let source = "function main(t: [string, ...number[]]): number { return t.length; }\n";
    let text = diagnostics_text(source).join("\n");
    assert!(text.contains("`(string | number)[]`"), "{text}");
    assert!(text.contains("`[string, ...number[]]`"), "{text}");
}

#[test]
fn an_argument_and_a_pass_are_read_by_what_they_are() {
    let ap = "function ap<A extends readonly unknown[]>(g: (...a: [string, ...A]) => number, ...a: A): number { return g(\"t\", ...a); }\n";
    // A read-only array makes a rest element too.
    let source = format!(
        "{ap}function main(): string {{ return String(ap<readonly number[]>((...a: readonly (string | number)[]) => a.length, 1, 2)); }}\n"
    );
    assert!(refused_with(&source, DECIDED), "{source}");
    // So does a tuple of a rest element: a generic reference's instance is
    // read before its arguments are lowered (a call lowers them first, and
    // the tuple is refused for itself there).
    let reference = "interface Box<A extends readonly unknown[]> { f?: (...a: [string, ...A]) => number }\nfunction main(b: Box<[number, ...number[]]>): number { return 1; }\n";
    assert!(refused_with(reference, "binds a type parameter"));
    lowers_with_and_without_an_error(
        "interface Box<A extends readonly unknown[]> { f?: (...a: [string, ...A]) => number }\nfunction main(b: Box<[number, number]>): number { return 1; }\n",
    );
    // Passed on whole (`Inner<A>`), the argument's shape decides: a tuple
    // of fixed elements is lowered, through an alias that is its parameter
    // too (INT-126). Passed as a part (`Inner<P["a"]>`), no shape does:
    // refused at that tuple too.
    let inner = "type Inner<X extends readonly unknown[]> = (...a: [string, ...X]) => number;\ntype Same<Y> = Y;\n";
    let pass = |ty: &str| {
        format!(
            "{inner}function ap<A extends readonly unknown[]>(g: {ty}, ...a: A): number {{ return 1; }}\nfunction main(): string {{ return String(ap<[number]>((...a) => a[1], 1)); }}\n"
        )
    };
    lowers_with_and_without_an_error(&pass("Inner<A>"));
    lowers_with_and_without_an_error(&pass("Inner<Same<A>>"));
    let part = format!(
        "{inner}function ap<P extends {{ readonly a: readonly unknown[] }}>(g: Inner<P[\"a\"]>, ...a: P[\"a\"]): number {{ return 1; }}\nfunction main(): string {{ return String(ap<{{ a: [number] }}>((...a) => a[1], 1)); }}\n"
    );
    assert!(refused_with(&part, PART), "{part}");
    // An alias's instance held as a value's type: refused at an array,
    // lowered at a tuple of fixed elements.
    let alias = |argument: &str, value: &str| {
        format!(
            "type Fn<A extends readonly unknown[]> = (...a: [string, ...A]) => number;\nfunction main(): string {{ const h: Fn<{argument}> = {value}; return String(h(\"t\", 1)); }}\n"
        )
    };
    assert!(refused_with(
        &alias("number[]", "(...a: (string | number)[]) => a.length"),
        "binds a type parameter"
    ));
    lowers_with_and_without_an_error(&alias("[number]", "(...a) => a[1]"));
}

#[test]
fn a_type_variable_argument_keeps_a_part_use_generic() {
    // `...P["a"]` at a `Q` of the caller's own: the instance stays
    // generic, so `run<Q>` is lowered; the caller's own call at an object
    // type is refused (a part use counts whatever such an argument is,
    // D-698).
    let source = "function run<P extends { readonly a: readonly unknown[] }>(g: (...a: [string, ...P[\"a\"]]) => number, ...xs: P[\"a\"]): number { return g(\"t\", ...xs); }\nfunction outer<Q extends { readonly a: readonly unknown[] }>(g: (...a: [string, ...Q[\"a\"]]) => number, ...xs: Q[\"a\"]): number { return run<Q>(g, ...xs); }\nfunction main(): string { return String(outer<{ a: [number] }>((...a) => a[1], 1)); }\n";
    let found = located(source);
    assert!(
        !found.iter().any(|(at, _)| at.starts_with("run<Q>")),
        "{found:#?}"
    );
    assert!(
        found
            .iter()
            .any(|(at, _)| at.starts_with("outer<{ a: [number] }>")),
        "{found:#?}"
    );
    assert!(refused_with(source, PART));
}

#[test]
fn an_undecided_parameter_counts_a_part_use_whatever_its_argument() {
    // Past its declaration's allowance, a parameter is read as undecided:
    // a part use too (`...P["a"]`), so an object argument is refused as a
    // decided part use is.
    let mut nested = "number".to_string();
    for _ in 0..600 {
        nested = format!("W<{nested}>");
    }
    let run = |pad: &str| {
        format!(
            "type W<X> = X;\nfunction run<P extends {{ readonly a: readonly unknown[] }}>(g: (...a: [string, ...P[\"a\"]]) => number, pad: {pad}, ...xs: P[\"a\"]): number {{ return g(\"t\", ...xs) + pad; }}\nfunction main(): string {{ return String(run<{{ a: number[] }}>((...a: (string | number)[]) => a.length, 1, 1, 2)); }}\n"
        )
    };
    assert!(refused_with(&run("number"), PART));
    let past = run(&nested);
    assert!(refused_with(&past, UNDECIDED), "{:#?}", located(&past));
}

#[test]
fn a_reference_the_checker_gives_the_error_type_passes_nothing() {
    // An unknown name and too many type arguments: the checker's error
    // alone, no refusal of the lowering's beside it.
    for (declaration, error) in [
        (
            "type F<T extends readonly unknown[]> = Missing<T>;\n",
            "Cannot find name 'Missing'.",
        ),
        (
            "interface Box<A> { a?: A }\ntype F<T extends readonly unknown[]> = Box<T, T>;\n",
            "Generic type 'Box<A>' requires 1 type argument(s).",
        ),
    ] {
        let source = format!(
            "{declaration}function ap<T extends readonly unknown[]>(g: F<T>, ...x: T): number {{ return 1; }}\nfunction main(): string {{ return String(ap<number[]>(1, 1)); }}\n"
        );
        let found = located(&source);
        assert!(
            found.iter().all(|(_, message)| message == error),
            "{source}{found:#?}"
        );
        assert!(!found.is_empty(), "{source}");
    }
}

#[test]
fn a_rest_tuple_held_by_another_type_is_named_in_its_note() {
    for source in [
        "function main(f: (x: [string, ...number[]]) => void): number { return 1; }\n",
        "function main(f: { a: [string, ...number[]] }): number { return 1; }\n",
    ] {
        let text = diagnostics_text(source).join("\n");
        assert!(text.contains("holds a tuple of a rest element"), "{text}");
        assert!(!text.contains("`unknown[]`"), "{text}");
    }
}

#[test]
fn a_tuple_that_spreads_a_parameter_whole_passes_it_by_shape() {
    // `T1<[boolean, ...A]>`: the instance makes a rest element where `A`'s
    // argument does, as `T1<A>` would; a part (`[boolean, ...Wrap<A>]`)
    // passes it as a part. (A second variadic element, which also passes
    // it as one, makes a tuple refused for itself, CD-034.)
    let chain = |pass: &str| {
        format!(
            "type Wrap<Y> = {{ [K in keyof Y]: Y[K] }};\ntype T1<A extends readonly unknown[]> = [string, ...A];\ntype T2<A extends readonly unknown[]> = T1<{pass}>;\nfunction f<A extends readonly unknown[]>(t: T2<A>): number {{ return t.length; }}\nfunction main(): string {{ return String(f<[number]>([\"a\", true, 1])); }}\n"
        )
    };
    lowers_with_and_without_an_error(&chain("[boolean, ...A]"));
    lowers_with_and_without_an_error(&chain("[boolean, ...rest: A]"));
    assert!(refused_with(&chain("[boolean, ...Wrap<A>]"), PART));
    let array = chain("[boolean, ...A]").replace(
        "f<[number]>([\"a\", true, 1])",
        "f<number[]>([\"a\", true, 1])",
    );
    assert!(refused_with(&array, DECIDED), "{array}");
    // An interface passing its own parameter so to itself.
    let own = |argument: &str| {
        format!(
            "interface I<T extends readonly unknown[]> {{ f?: (...a: [string, ...T]) => number; next?: I<[number, ...T]> }}\nfunction main(i: I<{argument}>): number {{ return 1; }}\n"
        )
    };
    lowers_with_and_without_an_error(&own("[]"));
    assert!(refused_with(&own("number[]"), "binds a type parameter"));
}

/// A ring of `count` interfaces, each passing its parameter to the next
/// (`pass` of it), the first holding it as a variadic element beside a
/// fixed one; a value of the middle one's instance at `argument`.
fn ring(count: usize, pass: &str, argument: &str) -> String {
    let mut text = "type Wrap<Y> = { [K in keyof Y]: Y[K] };\n".to_string();
    for n in 0..count {
        let own = if n == 0 {
            "f?: (...a: [string, ...U]) => number; "
        } else {
            ""
        };
        let next = (n + 1) % count;
        writeln!(
            text,
            "interface I{n}<U extends readonly unknown[]> {{ {own}n?: I{next}<{pass}> }}"
        )
        .unwrap();
    }
    writeln!(
        text,
        "function main(): string {{ const x: I{}<{argument}> = {{}}; return \"ok\"; }}",
        count / 2
    )
    .unwrap();
    text
}

/// A generic reference's refusal (`Outside::RestElementInstance`).
const INSTANCE: &str = "binds a type parameter";

#[test]
fn a_ring_of_declarations_is_read_by_each_pass() {
    // Passed whole all round: the use counts by the argument's shape.
    lowers_with_and_without_an_error(&ring(4, "U", "[number]"));
    assert!(refused_with(&ring(4, "U", "number[]"), INSTANCE));
    // Passed as a part once on the way: whatever the argument.
    assert!(refused_with(&ring(4, "Wrap<U>", "[number]"), INSTANCE));
}

#[test]
fn a_ring_of_declarations_is_read_in_linear_time() {
    // Each parameter of a ring reaches every other: read once per ring,
    // not once per parameter (whose sum is the square of the ring).
    let started = Instant::now();
    lowered(&ring(20_000, "U", "[number]"));
    assert!(refused_with(&ring(20_000, "U", "number[]"), INSTANCE));
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_large_declarations_allowance_is_of_all_its_nodes() {
    // An argument of 18,000 members met first in its declaration's read:
    // the allowance is the whole declaration's, so the read is decided
    // (lowered at a tuple of fixed elements, refused at an array).
    let members = (0..18_000)
        .map(|n| format!("\"a{n}\""))
        .collect::<Vec<_>>()
        .join(" | ");
    let source = |argument: &str| {
        format!(
            "type Wrap<Y> = Y;\ninterface B<X> {{ x?: X }}\ninterface I<T extends readonly unknown[]> {{ f?: B<Wrap<T | {members}>>; g?: (...a: [string, ...T]) => number }}\nfunction main(i: I<{argument}>): string {{ return \"ok\"; }}\n"
        )
    };
    lowered(&source("[number]"));
    let array = source("number[]");
    assert!(refused_with(&array, INSTANCE));
    assert!(!refused_with(&array, UNDECIDED));
}

// ---------------------------------------------------------------------
// The remaining call forms (INT-126, D-1348 to D-1351)
// ---------------------------------------------------------------------

/// The tuple `[string, ...number[]]` a call packs for a variadic rest at an
/// array.
fn packed_at_numbers() -> Type {
    Type::Tuple(TupleType {
        elements: vec![Type::String],
        optional: 0,
        variadic: Some(Variadic {
            at: 1,
            ty: Box::new(Type::Array(Box::new(Type::Number))),
        }),
    })
}

#[test]
fn a_call_bound_at_its_signature_packs_a_variadic_rest_at_an_array() {
    // I-586: a method, an interface's method and call signature, and a
    // class's constructor (and `super(...)`), whose rest parameter
    // TypeScript types `[string, ...number[]]` at the call.
    let xs = "const xs: number[] = [1, 2];";
    let class = "class C { m<A extends readonly unknown[]>(...a: [string, ...A]): number { return a.length; } }\n";
    let box_ = "class K<U extends readonly unknown[]> { n: number; constructor(...a: [string, ...U]) { this.n = a.length; } }\n";
    for (declarations, call) in [
        (class, "new C().m(\"b\", ...xs)"),
        (
            "interface I { m<A extends readonly unknown[]>(...a: [string, ...A]): number }\nconst i: I = { m: (...a) => a.length };\n",
            "i.m(\"b\", ...xs)",
        ),
        (
            "interface F { <A extends readonly unknown[]>(...a: [string, ...A]): number }\nconst f: F = (...a) => a.length;\n",
            "f(\"b\", ...xs)",
        ),
        (box_, "new K(\"b\", ...xs).n"),
    ] {
        let source =
            format!("{declarations}function main(): string {{ {xs} return String({call}); }}\n");
        let typed_ast = lowers_with_and_without_an_error(&source);
        assert!(has_type(&typed_ast, &packed_at_numbers()), "{source}");
        // Written arguments are the tuple of them.
        let written = source.replace("(\"b\", ...xs)", "<number[]>(\"b\", 1)");
        let typed_ast = lowers_with_and_without_an_error(&written);
        assert!(!has_type(&typed_ast, &packed_at_numbers()), "{written}");
        assert!(
            expressions(&typed_ast).iter().any(|e| matches!(
                &e.kind,
                TypedExprKind::TupleLiteral { element_types, .. }
                    if element_types.len() == 2 && element_types[0] == Type::String
            )),
            "{written}"
        );
    }
    let subclass = format!(
        "{box_}class L extends K<number[]> {{ constructor(ys: number[]) {{ super(\"l\", ...ys); }} }}\nclass M extends K<number[]> {{}}\nfunction main(): string {{ {xs} return String(new L(xs).n + new M(\"m\", ...xs).n); }}\n"
    );
    let typed_ast = lowers_with_and_without_an_error(&subclass);
    assert!(has_type(&typed_ast, &packed_at_numbers()), "{subclass}");
}

#[test]
fn a_variadic_rest_at_an_array_keeps_the_elements_around_it() {
    // An optional prefix, a suffix, and a spread that fills a fixed
    // parameter too (the tail of the arguments' array).
    let numbers = || Box::new(Type::Array(Box::new(Type::Number)));
    for (declaration, call, elements, optional, at) in [
        (
            "class C { m<A extends readonly unknown[]>(...a: [string, boolean?, ...A]): number { return a.length; } }\n",
            "new C().m(\"b\", true, ...xs)",
            vec![
                Type::String,
                Type::union(vec![Type::Boolean, Type::Undefined]),
            ],
            1,
            2,
        ),
        (
            "class C { m<A extends readonly unknown[]>(...a: [...A, string]): number { return a.length; } }\n",
            "new C().m(...xs, \"z\")",
            vec![Type::String],
            0,
            0,
        ),
        (
            "class C { m<A extends readonly unknown[]>(k: number, ...a: [string, ...A]): number { return a.length + k; } }\n",
            "new C().m(...t, ...xs)",
            vec![Type::String],
            0,
            1,
        ),
    ] {
        let source = format!(
            "{declaration}function main(xs: number[], t: [number, string]): number {{ return {call}; }}\n"
        );
        let typed_ast = lowers_with_and_without_an_error(&source);
        let packed = Type::Tuple(TupleType {
            elements,
            optional,
            variadic: Some(Variadic { at, ty: numbers() }),
        });
        assert!(has_type(&typed_ast, &packed), "{source}");
    }
    // Too few arguments are the checker's error alone.
    let few = "class C { m<A extends readonly unknown[]>(...a: [string, ...A]): number { return a.length; } }\nfunction main(): number { return new C().m<number[]>(); }\n";
    let found = located(few);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].1.starts_with("Expected at least 1 argument"),
        "{found:#?}"
    );
}

#[test]
fn a_variadic_rest_at_a_union_of_arrays_packs_the_tuple_each_is_of() {
    // `A` at `number[] | string[]`: a union of two tuples of a rest
    // element, no one of which a spread of the union's value is of.
    let source = "class C { m<A extends readonly unknown[]>(...a: [boolean, ...A]): number { return a.length; } }\nfunction main(u: number[] | string[]): number { return new C().m<number[] | string[]>(true, ...u) + new C().m<number[] | [string, string]>(true, 1); }\n";
    let typed_ast = lowers_with_and_without_an_error(source);
    let packed = Type::Tuple(TupleType {
        elements: vec![Type::Boolean],
        optional: 0,
        variadic: Some(Variadic {
            at: 1,
            ty: Box::new(Type::Array(Box::new(Type::union(vec![
                Type::Number,
                Type::String,
            ])))),
        }),
    });
    assert!(has_type(&typed_ast, &packed));
}

#[test]
fn a_variadic_rest_at_a_union_with_the_callers_parameter_packs_its_bounds_elements() {
    // `A` at `B | number[]` of the caller's own `B`: a tuple of a rest
    // element beside one that spreads `B`.
    for (bound, element) in [
        ("readonly unknown[]", Type::Unknown),
        (
            "readonly [number, string]",
            Type::union(vec![Type::Number, Type::String]),
        ),
    ] {
        for call in [
            "new C().m<B | number[]>(true, ...b)",
            "new K<B | number[]>(true, ...b).n",
        ] {
            let source = format!(
                "class C {{ m<A extends readonly unknown[]>(...a: [boolean, ...A]): number {{ return a.length; }} }}\nclass K<A extends readonly unknown[]> {{ n: number; constructor(...a: [boolean, ...A]) {{ this.n = a.length; }} }}\nfunction g<B extends {bound}>(...b: B): number {{ return {call}; }}\nfunction main(): number {{ return g(1, \"x\"); }}\n"
            );
            let typed_ast = lowers_with_and_without_an_error(&source);
            let packed = Type::Tuple(TupleType {
                elements: vec![Type::Boolean],
                optional: 0,
                variadic: Some(Variadic {
                    at: 1,
                    ty: Box::new(Type::Array(Box::new(element.clone()))),
                }),
            });
            assert!(has_type(&typed_ast, &packed), "{source}");
        }
    }
}

#[test]
fn a_value_of_a_rest_element_instance_stays_refused_beside_the_calls() {
    // The packed array is the call's alone: a value TypeScript types by the
    // instance has no form still (row `tuple-rest`, D-693).
    for source in [
        // The result, a field and another parameter of the instance's type.
        "class C { m<A extends readonly unknown[]>(...a: [string, ...A]): [string, ...A] { return a; } }\nfunction main(xs: number[]): number { return new C().m(\"b\", ...xs).length; }\n",
        "class K<U extends readonly unknown[]> { a: [string, ...U]; constructor(...a: [string, ...U]) { this.a = a; } }\nfunction main(xs: number[]): number { return new K(\"b\", ...xs).a.length; }\n",
        "class K<U extends readonly unknown[]> { n: number; constructor(t: [string, ...U]) { this.n = t.length; } }\nfunction main(xs: number[]): number { return new K<number[]>([\"a\", 1]).n; }\n",
        // A method whose rest names the class's parameter, not its own.
        "class C<A extends readonly unknown[]> { m(...a: [string, ...A]): number { return a.length; } }\nfunction main(xs: number[]): number { return new C<number[]>().m(\"b\", ...xs); }\n",
        // A constructor's callback of the instance's parameters.
        "class K<U extends readonly unknown[]> { n: number; constructor(f: (...a: [string, ...U]) => number, ...a: [string, ...U]) { this.n = f(...a); } }\nfunction main(xs: number[]): number { return new K<number[]>((...a: (string | number)[]) => a.length, \"b\", ...xs).n; }\n",
    ] {
        assert!(refused_as_a_rest_tuple(source), "{source}");
    }
}

#[test]
fn a_rest_written_through_an_alias_or_readonly_is_the_signatures_own() {
    let main = "function main(xs: number[]): number { return ";
    let alias = "type W<A extends readonly unknown[]> = [string, ...A];\n";
    let c = |rest: &str| {
        format!(
            "class C {{ m<A extends readonly unknown[]>(...a: {rest}): number {{ return a.length; }} }}\n"
        )
    };
    let k = |rest: &str| {
        format!(
            "class K<A extends readonly unknown[]> {{ n: number; constructor(...a: {rest}) {{ this.n = a.length; }} }}\ninterface H<T extends readonly unknown[]> {{ k: K<T> }}\n"
        )
    };
    for rest in [
        "W<A>",
        "readonly [string, ...A]",
        "(readonly [string, ...A])",
    ] {
        lowers_with_and_without_an_error(&format!(
            "{alias}{}{main}new C().m(\"b\", ...xs); }}\n",
            c(rest)
        ));
        // (The class held by another declaration's instance too.)
        lowers_with_and_without_an_error(&format!(
            "{alias}{}{main}{{ const h: H<number[]> = {{ k: new K(\"b\", ...xs) }}; return h.k.n; }} }}\n",
            k(rest)
        )
        .replace("return { const", "const")
        .replace("return h.k.n; } }", "return h.k.n; }"));
        lowers_with_and_without_an_error(&format!(
            "{alias}function f<A extends readonly unknown[]>(...a: {rest}): number {{ return a.length; }}\n{main}f(\"b\", ...xs); }}\n"
        ));
    }
    // An alias whose elements hold the parameter elsewhere too, and one of
    // another alias, are read as any pass.
    for alias in [
        "type W<A extends readonly unknown[]> = [string, (...a: [string, ...A]) => number, ...A];\n",
        "type V<A extends readonly unknown[]> = [string, ...A];\ntype W<A extends readonly unknown[]> = V<A>;\n",
    ] {
        let function =
            "function f<A extends readonly unknown[]>(...a: W<A>): number { return a.length; }\n";
        let source = format!(
            "{alias}{function}function main(w: W<[number]>): number {{ return f(...w); }}\n"
        );
        lowers_with_and_without_an_error(&source);
        let first = if alias.contains("=>") {
            "(...a: (string | number)[]) => a.length, "
        } else {
            ""
        };
        // (Written at an array, the alias of another is the tuple it names; one
        // that holds the parameter elsewhere is refused.)
        let array = format!("{alias}{function}{main}f<number[]>(\"b\", {first}...xs); }}\n");
        if first.is_empty() {
            lowers_with_and_without_an_error(&array);
        } else {
            assert!(refused_as_a_rest_tuple(&array), "{array}");
        }
    }
}

#[test]
fn a_spread_of_a_variadic_tuple_fills_fixed_parameters_and_the_rest() {
    // I-587: the fixed elements are the fixed parameters' reads of the
    // arguments' array, the variadic one's its `slice`.
    let main = "function main(): string { return apply((s: string, ...rest: [number]) => s + rest[0], \"a\", 1); }\n";
    let apply = |parameters: &str, call: &str| {
        format!(
            "function apply<A extends readonly unknown[]>({parameters}): string {{ return {call}; }}\n"
        )
    };
    let source = format!(
        "{}{main}",
        apply(
            "fn: (s: string, ...rest: A) => string, ...args: [string, ...A]",
            "fn(...args)"
        )
    );
    let typed_ast = lowers_with_and_without_an_error(&source);
    let slices = expressions(&typed_ast)
        .iter()
        .filter(|e| {
            matches!(&e.kind, TypedExprKind::MethodCall { .. })
                && e.ty == Type::TypeVar("A".to_string())
        })
        .count();
    assert_eq!(slices, 1, "{source}");
    // Beside other arguments and spreads of fixed tuples, at a method, a
    // constructor and `super(...)`, and of the rest's own `[...A]`.
    for source in [
        "function f<A extends readonly unknown[]>(fn: (n: number, s: string, ...rest: A) => number, t: [string, ...A], e: []): number { return fn(...e, 1, ...e, ...t, ...e); }\nfunction main(): number { return f((n: number, s: string, ...r: [boolean]) => n + r.length, [\"a\", true], []); }\n",
        "function f<A extends readonly unknown[]>(fn: (...rest: A) => number, t: [...A]): number { return fn(...t); }\nfunction main(): number { return f((...r: [boolean]) => r.length, [true]); }\n",
        "class C { m<A extends readonly unknown[]>(s: string, ...rest: A): number { return rest.length; } }\nfunction f<A extends readonly unknown[]>(...t: [string, ...A]): number { return new C().m<A>(...t); }\nfunction main(): number { return f(\"a\", true); }\n",
        "class B<A extends readonly unknown[]> { n: number; constructor(s: string, ...rest: A) { this.n = rest.length; } }\nclass D<A extends readonly unknown[]> extends B<A> { constructor(...t: [string, ...A]) { super(...t); } }\nfunction f<A extends readonly unknown[]>(...t: [string, ...A]): number { return new B<A>(...t).n + new D<A>(...t).n; }\nfunction main(): number { return f(\"a\", true); }\n",
    ] {
        lowers_with_and_without_an_error(source);
    }
    // What TypeScript rejects is its error alone: a fixed element that does
    // not fit, an element after the variadic one, another parameter's.
    for (tuple, error) in [
        ("[number, ...A]", "Argument of type 'number'"),
        (
            "[string, ...A, number]",
            "Argument of type '[...A, number]'",
        ),
        ("[string, ...B]", "Argument of type '[...B]'"),
        ("[string, ...B, ...A]", "Argument of type '[...B, ...A]'"),
    ] {
        let source = format!(
            "function f<A extends readonly unknown[], B extends readonly unknown[]>(fn: (s: string, ...rest: A) => string, t: {tuple}): string {{ return fn(...t); }}\nfunction main(): string {{ return \"\"; }}\n"
        );
        let found = located(&source);
        assert!(
            found.iter().any(|(_, message)| message.starts_with(error)),
            "{source}: {found:#?}"
        );
        assert!(
            !found
                .iter()
                .any(|(_, message)| message.contains("packs its arguments")),
            "{source}: {found:#?}"
        );
    }
}

#[test]
fn an_argument_the_checker_rejects_within_its_wrappers_is_its_error_alone() {
    // TypeScript reports a failed argument at what its parentheses and
    // `satisfies` hold (`getEffectiveCheckNode`): the call matched no
    // signature, as where the argument has neither.
    for argument in ["o", "(o)", "o satisfies unknown", "((o)) satisfies unknown"] {
        let found = located(&format!(
            "function f<T extends readonly {{ a: true }}[]>(g: (...args: T) => void): void {{ const o = {{ a: true as const }}; g({argument}); }}\nfunction main(): string {{ return \"\"; }}\n"
        ));
        assert_eq!(found.len(), 1, "{argument}: {found:#?}");
        assert!(
            found[0].1.starts_with("Argument of type '[{ a: true; }]'"),
            "{argument}: {found:#?}"
        );
    }
}

#[test]
fn a_nested_instance_of_a_variadic_alias_is_read_by_its_parameters_shape() {
    // I-589: lowered at a tuple of fixed elements, refused at an array.
    let read = |aliases: &str, nested: &str, argument: &str| {
        format!(
            "{aliases}function f<U extends readonly unknown[]>(t: {nested}): number {{ return t.length; }}\nfunction g(t: {}): number {{ return f<{argument}>(t); }}\nfunction main(): string {{ return \"\"; }}\n",
            nested.replace('U', argument)
        )
    };
    let w = "type W<U extends readonly unknown[]> = [0, ...U];\n";
    let pair = "type P<T, U extends readonly unknown[]> = [T, ...U];\n";
    let through = "type W<U extends readonly unknown[]> = [0, ...U];\ntype V<U extends readonly unknown[]> = W<U>;\ntype X<U extends readonly unknown[]> = readonly [1, ...V<U>];\n";
    let same = "type W<U extends readonly unknown[]> = [0, ...U];\ntype Same<U extends readonly unknown[]> = (U);\n";
    for (aliases, nested) in [
        (w, "W<W<U>>"),
        (w, "W<W<W<U>>>"),
        (w, "[string, ...W<U>]"),
        (pair, "P<string, P<number, U>>"),
        (through, "X<U>"),
        (through, "W<X<U>>"),
        (same, "W<Same<W<U>>>"),
    ] {
        lowers_with_and_without_an_error(&read(aliases, nested, "[boolean]"));
        lowers_with_and_without_an_error(&read(aliases, nested, "[]"));
        let array = format!(
            "{aliases}function f<U extends readonly unknown[]>(t: {nested}): number {{ return t.length; }}\nfunction main(): string {{ return String(f<number[]>([] as never)); }}\n"
        );
        assert!(refused_with(&array, DECIDED), "{array}");
    }
    // Decided by no one parameter's shape: whatever the argument.
    for aliases in [
        "type W<U extends readonly unknown[]> = [0, ...U];\ntype Q<U extends readonly unknown[]> = U extends readonly [] ? [] : [0, ...U];\n",
        "type W<U extends readonly unknown[]> = [0, ...U];\ntype Q<U extends readonly unknown[]> = { [K in keyof U]: U[K] };\n",
    ] {
        let source = format!(
            "{aliases}function f<U extends readonly unknown[]>(t: W<Q<U>>): number {{ return 1; }}\nfunction main(): string {{ return String(f<[number]>([] as never)); }}\n"
        );
        assert!(refused_with(&source, PART), "{source}");
    }
    // Aliases through each other are the checker's error, read once.
    let circular = "type A1<U extends readonly unknown[]> = B1<U>;\ntype B1<U extends readonly unknown[]> = A1<U>;\ntype W<U extends readonly unknown[]> = [0, ...U];\nfunction f<U extends readonly unknown[]>(t: W<A1<U>>): number { return 1; }\nfunction main(): string { return \"\"; }\n";
    let found = located(circular);
    assert!(
        found
            .iter()
            .any(|(_, message)| message.contains("circularly references itself")),
        "{found:#?}"
    );
}

#[test]
fn a_long_chain_of_aliases_is_read_by_shape_in_bounded_time() {
    let source = |count: usize, argument: &str| {
        let mut text = "type A0<U extends readonly unknown[]> = [0, ...U];\n".to_string();
        for n in 1..=count {
            writeln!(
                text,
                "type A{n}<U extends readonly unknown[]> = A{}<U>;",
                n - 1
            )
            .unwrap();
        }
        writeln!(
            text,
            "interface H<U extends readonly unknown[]> {{ t?: A0<A{count}<U>> }}\nfunction main(h: H<{argument}>): string {{ return \"\"; }}"
        )
        .unwrap();
        text
    };
    let started = Instant::now();
    lowered(&source(2_000, "[number]"));
    assert!(refused_with(&source(2_000, "number[]"), INSTANCE));
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn an_aliass_shape_is_the_same_whichever_declaration_asks_first() {
    // A chain longer than a declaration's allowance of steps, asked for at
    // its end alone and after its middle: the read is the program's.
    let mut aliases = "type A0<U extends readonly unknown[]> = [0, ...U];\n".to_string();
    for n in 1..25_000 {
        writeln!(
            aliases,
            "type A{n}<U extends readonly unknown[]> = A{}<U>;",
            n - 1
        )
        .unwrap();
    }
    let function = |name: &str, alias: usize| {
        format!(
            "function {name}<A extends readonly unknown[]>(t: A0<A{alias}<A>>): number {{ return t.length; }}\n"
        )
    };
    let (f, h) = (function("f", 24_999), function("h", 12_000));
    let started = Instant::now();
    for calls in ["f<[]>([0, 0])", "h<[]>([0, 0]) + f<[]>([0, 0])"] {
        lowered(&format!(
            "{aliases}{f}{h}function main(): number {{ return {calls}; }}\n"
        ));
    }
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_deeply_nested_instance_leaves_the_other_parameters_of_its_declaration_decided() {
    // 200 levels, each read for the parameter it passes: the shape's read
    // takes nothing of the allowance the declaration's other reads have.
    let nested = |parameter: &str| format!("{}{parameter}{}", "W<".repeat(200), ">".repeat(200));
    lowered(&format!(
        "type W<U extends readonly unknown[]> = [0, ...U];\nfunction f<A extends readonly unknown[], T>(t: {}, x: T, ...r: A): number {{ return r.length; }}\nfunction g<B extends readonly unknown[]>(t: {}, ...r: B): number {{ return f<B, number>(t, 7, ...r); }}\nfunction main(): string {{ return \"\"; }}\n",
        nested("A"),
        nested("B")
    ));
}

#[test]
fn a_wide_unions_packed_tuple_is_within_the_types_limit() {
    // An element before the variadic one, named by each of a thousand
    // tuples of the instance, is lowered once; a packed tuple past the
    // limit of a type is that limit's failure.
    let source = |digits: &str, rest: &str| {
        format!(
            "type D = \"0\" | \"1\" | \"2\" | \"3\" | \"4\" | \"5\" | \"6\" | \"7\" | \"8\" | \"9\";\ntype X = (k: `${{\"a\" | \"b\" | \"c\" | \"d\"}}{digits}`) => void;\ntype Each<T> = T extends unknown ? T[] : never;\nclass C {{ m<A extends readonly unknown[]>(...a: [X, ...A]): number {{ return a.length; }} }}\nfunction main(x: X): string {{ return String(new C().m<{rest}>(x)); }}\n"
        )
    };
    let started = Instant::now();
    lowered(&source("${D}${D}${D}", "Each<`${D}${D}${D}`>"));
    let found = located(&source(
        "${D}${D}${D}${D}",
        "((k: `${\"a\" | \"b\" | \"c\" | \"d\"}${D}${D}${D}${D}`) => number)[]",
    ));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].1.contains("larger than the compiler limit"),
        "{found:#?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_wide_union_of_large_arrays_is_the_limits_failure_at_the_first_past_it() {
    // A thousand arrays of distinct functions, each of ten thousand parts:
    // the seventh passes the limit, and no other is lowered (all of them
    // took gigabytes, and seconds of any machine).
    let source = "type D = \"0\" | \"1\" | \"2\" | \"3\" | \"4\" | \"5\" | \"6\" | \"7\" | \"8\" | \"9\";\ntype X = `${D}${D}${D}${D}`;\ntype F<T> = T extends unknown ? ((k: X, t: T) => void)[] : never;\nclass C { m<A extends readonly unknown[]>(...a: [string, ...A]): number { return a.length; } }\nfunction main(): string { return String(new C().m<F<`${D}${D}${D}`>>(\"a\")); }\n";
    let started = Instant::now();
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].1.contains("larger than the compiler limit"),
        "{found:#?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_class_instance_at_a_tuple_spreading_a_type_parameter_is_itself() {
    // I-590: the generic-value rule compared the variadic tuple's members
    // through the class's instance.
    lowers_with_and_without_an_error(
        "class Box<U extends readonly unknown[]> { m(...a: [string, ...U]): number { return a.length; } }\nfunction g<V extends readonly unknown[]>(b: Box<[number, ...V]>, ...v: V): number { return b.m(\"a\", 1, ...v); }\nfunction main(): string { return String(g<[boolean]>(new Box<[number, boolean]>(), true)); }\n",
    );
}

#[test]
fn a_union_of_tuples_spread_into_a_type_parameters_rest_is_viewed_as_it() {
    // I-591: the copy of the union's value, viewed as the union the call
    // instantiates the type parameter with.
    let declarations = "type U = [0] | [1, string];\nfunction ap<A extends readonly unknown[]>(...a: A): number { return a.length; }\nfunction at<A extends readonly unknown[]>(n: number, ...a: A): number { return a.length + n; }\n";
    for call in [
        "ap<U>(...x)",
        "ap(...x)",
        "at<U>(1, ...x)",
        "at(...one, ...x)",
        "ap<[\"a\", number] | [\"b\", number]>(k, 1)",
    ] {
        let source = format!(
            "{declarations}function main(x: U, one: [number], k: \"a\" | \"b\"): number {{ return {call}; }}\n"
        );
        let typed_ast = lowers_with_and_without_an_error(&source);
        assert!(
            expressions(&typed_ast).iter().any(|e| matches!(
                &e.kind,
                TypedExprKind::Cast { check: None, target_ty, .. }
                    if matches!(target_ty.peel(), Type::Union(_))
            )),
            "{source}"
        );
    }
}
