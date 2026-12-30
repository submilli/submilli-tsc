//! The instantiation expressions and utility views INT-101 lowers (D-1706,
//! D-1707), through the API: an instantiation of a value told apart from
//! values of other types by its kind (I-517), `void` ones among them
//! (I-520), of one made non-nullable twice, of an intersection, of an
//! interface with members beside its generic call signature and of a
//! conditional type; and a member of a utility over a type parameter of a
//! primitive's bound told apart from an object, one read by the members
//! TypeScript knows, and one of an array `Array.isArray` narrows (I-518):
//! each condition's positive and negative program, the forms in programs
//! with errors (INT-026) and bounds. The parity crate runs such trees
//! (`submilli-tsc-contract-parity/tests/lowering/1393_*` to `1396_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypeofTagKind};
use submilli_front_end::{Diagnostic, ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);

const GENERICS: &str = "function id<T>(x: T): T {\n  return x;\n}\ninterface Gen {\n  <T>(x: T): T;\n}\ntype Or<T> = typeof id | T;\n";

const MAIN: &str = "function main(): void {}\n";

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    typecheck_to_typed_ast(source, FILE).1
}

fn messages(source: &str) -> Vec<String> {
    diagnostics(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn exprs(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| expr(typed_ast, ExprId(u32::try_from(index).unwrap())))
        .collect()
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

/// The type arguments of each `InstantiateFunction` of the tree.
fn instantiations(typed_ast: &TypedAst) -> Vec<Vec<Type>> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::InstantiateFunction { type_args, .. } => Some(type_args.clone()),
            _ => None,
        })
        .collect()
}

/// Each value the tree tells apart by whether it is a function: the kinds
/// of the instance's and the kept value's branches.
fn told_apart(typed_ast: &TypedAst) -> Vec<(&TypedExpr, &TypedExpr)> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Ternary { cond, then_, else_ } => match &expr(typed_ast, *cond).kind {
                TypedExprKind::TypeofTag {
                    value,
                    tag: TypeofTagKind::Function,
                } => match &expr(typed_ast, *value).kind {
                    TypedExprKind::LocalRef { ident, .. }
                        if ident.name.starts_with("#generic_") =>
                    {
                        Some((expr(typed_ast, *then_), expr(typed_ast, *else_)))
                    }
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The types the tree views values as (each `Cast`'s refinement's view).
fn views(typed_ast: &TypedAst) -> Vec<Type> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                target_ty: Type::Refined { ty, .. },
                ..
            } => Some(ty.as_ref().clone()),
            _ => None,
        })
        .collect()
}

/// The names of the fields of an object type the tree writes, through
/// aliases' labels.
fn names(ty: &Type) -> Vec<String> {
    match ty.peel() {
        Type::Object { fields, .. } => fields.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

/// The fields of the object types the tree views values as, a union's
/// members among them.
fn object_fields(typed_ast: &TypedAst) -> BTreeSet<String> {
    let mut fields = BTreeSet::new();
    for view in views(typed_ast) {
        match view.peel() {
            Type::Union(members) => fields.extend(members.iter().flat_map(names)),
            other => fields.extend(names(other)),
        }
    }
    fields
}

#[test]
fn an_instantiation_of_a_value_beside_values_of_other_types_is_told_apart_by_its_kind() {
    // (I-517.) A type parameter's, a union's, an indexed access's, beside
    // `null` and `undefined`, an array, an object, an intersection's: the
    // held value's function instantiated, any other viewed as it is.
    for parameters in [
        "<F extends typeof id | number>(h: F)",
        "(h: typeof id | number)",
        "<F extends typeof id>(h: F | number)",
        "<F extends Gen | number>(h: F)",
        "<F extends typeof id, K extends \"a\" | \"b\">(h: { a: F | null; b: number }[K])",
        "<F extends typeof id, K extends \"a\" | \"b\">(h: { a: F; b: number }[K])",
        "<F extends typeof id | number | undefined>(h: F)",
        "<F extends typeof id | number[]>(h: F)",
        "<F extends typeof id>(h: F | object)",
        "<F extends typeof id>(h: (F & Gen) | string)",
        "<F extends typeof id, S extends string>(h: F | S)",
    ] {
        let source = format!(
            "{GENERICS}function f{parameters}: unknown {{\n  return h<number>;\n}}\n{MAIN}"
        );
        let typed_ast = lowered(&source);
        assert_eq!(instantiations(&typed_ast), [vec![Type::Number]], "{source}");
        let apart = told_apart(&typed_ast);
        assert_eq!(apart.len(), 1, "{source}");
        let (instance, kept) = apart[0];
        assert!(
            matches!(
                instance.kind,
                TypedExprKind::InstantiateFunction { .. } | TypedExprKind::Cast { .. }
            ),
            "{source}\n{instance:#?}"
        );
        // (Of the held value's own type, or of `unknown` where another value
        // may be a function too.)
        let TypedExprKind::Cast {
            value,
            ref target_ty,
            check: None,
        } = kept.kind
        else {
            panic!("{source}\n{kept:#?}")
        };
        let of_unknown = expr(&typed_ast, value).ty == Type::Unknown;
        assert_eq!(of_unknown, source.contains("object"), "{source}");
        assert_ne!(
            matches!(target_ty, Type::Refined { .. }),
            of_unknown,
            "{source}"
        );
    }
    // Of a function alone, or beside absent values: nothing to tell apart.
    for parameters in [
        "<F extends typeof id>(h: F)",
        "<F extends typeof id | null>(h: F)",
        "(h: typeof id | undefined)",
        "(h: Gen)",
    ] {
        let source = format!(
            "{GENERICS}function f{parameters}: unknown {{\n  return h<number>;\n}}\n{MAIN}"
        );
        let typed_ast = lowered(&source);
        assert_eq!(instantiations(&typed_ast), [vec![Type::Number]], "{source}");
        assert!(told_apart(&typed_ast).is_empty(), "{source}");
    }
}

#[test]
fn a_value_that_may_be_void_is_held_as_unknown() {
    // (I-520.) A `void` value may be any value: held as `unknown`.
    for (parameters, value) in [
        ("(h: Or<void>)", "h"),
        ("<F extends Or<void>>(h: F)", "h"),
        ("<F extends Or<void>>(h: NonNullable<F>)", "h"),
        ("<F extends Or<void>>(h: F)", "h!"),
        ("<F extends Or<void>>(h: NonNullable<F> | undefined)", "h"),
        ("<F extends Or<void>>(h: F | null)", "h"),
        ("<F extends Or<void>, G extends string>(h: F | G)", "h"),
        (
            "<F extends Or<void>, K extends \"a\">(o: { a: NonNullable<F> }, k: K)",
            "o[k]",
        ),
    ] {
        let source = format!(
            "{GENERICS}function f{parameters}: unknown {{\n  return {value}<number>;\n}}\n{MAIN}"
        );
        let typed_ast = lowered(&source);
        assert_eq!(instantiations(&typed_ast), [vec![Type::Number]], "{source}");
        let apart = told_apart(&typed_ast);
        assert_eq!(apart.len(), 1, "{source}");
        let TypedExprKind::Cast {
            value,
            check: None,
            ref target_ty,
        } = apart[0].1.kind
        else {
            panic!("{source}\n{:#?}", apart[0].1)
        };
        assert!(!matches!(target_ty, Type::Refined { .. }), "{source}");
        assert_eq!(expr(&typed_ast, value).ty, Type::Unknown, "{source}");
    }
    // Narrowed by its truth, which leaves the `void` one (its value may be
    // any).
    let source = format!(
        "{GENERICS}function f<F extends Or<void>>(h: F): number {{\n  if (h) {{\n    const k = h<number>;\n    return typeof k === \"function\" ? k(3) : 2;\n  }}\n  return 0;\n}}\n{MAIN}"
    );
    assert_eq!(told_apart(&lowered(&source)).len(), 1, "{source}");
    // Written in the bound, `void`'s own row rejects it (STC0064, O-07), and
    // the lowering adds nothing.
    let source = format!(
        "{GENERICS}function f<F extends typeof id | void>(h: F): unknown {{\n  return h<number>;\n}}\n{MAIN}"
    );
    assert_eq!(
        messages(&source),
        ["A union with 'void' outside a return type is excluded from this language profile."],
        "{source}"
    );
}

#[test]
fn an_instantiation_of_a_part_keeps_the_other_parts_and_members() {
    // (I-517.) Made non-nullable twice; an intersection with an interface,
    // or with an object; an interface with a method beside its signature; a
    // conditional type's: the function instantiated, viewed above as
    // TypeScript's instance where that has more (an intersection of two
    // functions of one instance is that function).
    let tagged = "interface Tagged {\n  <T>(x: T): T;\n  twice(n: number): number;\n}\n";
    let conditional = "type Fn<F> = F extends typeof id ? F : never;\n";
    for (declarations, parameters, more) in [
        (
            "",
            "<F extends typeof id | null>(h: NonNullable<NonNullable<F>>)",
            false,
        ),
        ("", "<F extends typeof id>(h: F & Gen)", false),
        ("", "<F extends typeof id>(h: Gen & F)", false),
        ("", "(h: typeof id & { tag: number })", true),
        ("", "<F extends typeof id & { tag: number }>(h: F)", true),
        (tagged, "(h: Tagged)", true),
        (
            conditional,
            "<F extends typeof id | string>(h: Fn<F>)",
            false,
        ),
        (
            "",
            "<F extends typeof id | string>(h: Extract<F, typeof id>)",
            false,
        ),
        (
            "",
            "<F extends typeof id | string>(h: Exclude<F, string>)",
            false,
        ),
        (
            "",
            "<F extends typeof id | string>(h: NonNullable<Extract<F, typeof id>>)",
            false,
        ),
    ] {
        let source = format!(
            "{GENERICS}{declarations}function f{parameters}: unknown {{\n  return h<number>;\n}}\n{MAIN}"
        );
        let typed_ast = lowered(&source);
        assert_eq!(instantiations(&typed_ast), [vec![Type::Number]], "{source}");
        assert!(told_apart(&typed_ast).is_empty(), "{source}");
        let viewed_above = exprs(&typed_ast).into_iter().any(|e| {
            matches!(&e.kind, TypedExprKind::Cast { value, target_ty, .. }
                if matches!(expr(&typed_ast, *value).kind, TypedExprKind::InstantiateFunction { .. })
                    && matches!(target_ty.peel(), Type::Intersection(_)))
        });
        assert_eq!(viewed_above, more, "{source}");
    }
    // The instance's own members, read and called.
    let source = format!(
        "{GENERICS}{tagged}function f(h: Tagged): number {{\n  const k = h<number>;\n  return k(3) + k.twice(4);\n}}\nfunction g<F extends Tagged | number>(h: F): number {{\n  const k = h<number>;\n  return typeof k === \"number\" ? k : k(3) + k.twice(4);\n}}\n{MAIN}"
    );
    lowered(&source);
    // An interface with a field beside it: O-84's error alone.
    let source = format!(
        "{GENERICS}interface Field {{\n  <T>(x: T): T;\n  tag: number;\n}}\nfunction f(h: Field): number {{\n  const k = h<number>;\n  return k.tag;\n}}\n{MAIN}"
    );
    assert_eq!(
        messages(&source),
        ["Interfaces with a call signature and fields are excluded from this language profile."],
        "{source}"
    );
}

#[test]
fn an_instantiation_of_several_generic_functions_is_refused_naming_its_owner() {
    // (CD-033.) A union of two generic function types, alone and beside
    // another value.
    for bound in [
        "typeof id | typeof wrap",
        "typeof id | typeof wrap | number",
    ] {
        let source = format!(
            "{GENERICS}function wrap<T>(x: T): T[] {{\n  return [x];\n}}\nfunction f<F extends {bound}>(h: F): unknown {{\n  return h<number>;\n}}\n{MAIN}"
        );
        let found = diagnostics(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0].notes[0].1.contains("CD-033") && found[0].notes[0].1.contains("EXT-001"),
            "{source}\n{found:#?}"
        );
    }
    // A class's value beside the function (row `class-values`): refused at
    // its type.
    let source = format!(
        "{GENERICS}class Box<T> {{\n  v: T;\n  constructor(v: T) {{\n    this.v = v;\n  }}\n}}\nfunction f(h: typeof id | typeof Box): unknown {{\n  return h<number>;\n}}\n{MAIN}"
    );
    let found = messages(&source);
    assert!(
        !found.is_empty() && found.iter().all(|message| message.contains("cannot lower")),
        "{source}\n{found:#?}"
    );
}

#[test]
fn a_member_of_a_utility_over_a_primitives_bound_is_told_apart_from_an_objects() {
    // (I-518.) A mapped type of another template and one that makes its
    // members optional, by a chain of utilities too: the primitive's member, or an object's by its field.
    for parameter in [
        "o: S<T>",
        "o: Partial<S<T>>",
        "o: Partial<T>",
        "o: Readonly<Partial<T>>",
        "o: { [K in keyof T]?: T[K] }",
    ] {
        for (bound, member) in [
            ("number", "toFixed"),
            ("string", "charAt"),
            ("3 | 4", "toFixed"),
        ] {
            let source = format!(
                "type S<T> = {{ [K in keyof T]: () => string }};\nfunction f<T extends {bound}>({parameter}): boolean {{\n  return o.{member} === undefined;\n}}\n{MAIN}"
            );
            let typed_ast = lowered(&source);
            let fields = object_fields(&typed_ast);
            assert!(fields.contains(member), "{source}\n{fields:?}");
        }
    }
    // One that keeps every value as it is (an `as` clause renames members
    // alone): the primitive, and no member it has as an object's own.
    for parameter in [
        "o: Readonly<T>",
        "o: Required<T>",
        "o: Readonly<Required<T>>",
        "o: { [K in keyof T as K]: T[K] }",
    ] {
        for bound in ["string", "string | number"] {
            let source = format!(
                "function f<T extends {bound}>({parameter}): string {{\n  return o.toString();\n}}\n{MAIN}"
            );
            let typed_ast = lowered(&source);
            assert!(!object_fields(&typed_ast).contains("toString"), "{source}");
        }
    }
    // In a pattern, by an element, and in a chain.
    let source = format!(
        "function f<T extends string>(o: Partial<T>): string {{\n  const {{ length, charAt }} = o;\n  return \"\" + length + (charAt === undefined) + o[\"length\"] + o[0] + o.charAt?.(1);\n}}\n{MAIN}"
    );
    lowered(&source);
}

#[test]
fn a_method_of_a_primitive_is_called_and_tested_through_its_interface() {
    // A member an object may have of its own, one named after a member of
    // `Object` among them (`{ toString: undefined }` is a `Partial<T>`), is
    // tested where it is called, on a receiver an earlier `?.` tests too.
    for call in [
        "o.toString?.()",
        "o[\"toString\"]?.()",
        "p?.toString?.()",
        "o.charAt?.(1)",
        "p?.charAt?.(1)",
    ] {
        let source = format!(
            "function f<T extends string>(o: Partial<T>, p: Partial<T> | undefined): string {{\n  return {call} ?? \"none\";\n}}\n{MAIN}"
        );
        lowered(&source);
    }
    // Beside an interface's own method, whose parameters the call gives.
    lowered(&format!(
        "interface Hex {{\n  toString(radix?: number): string;\n  id: number;\n}}\nfunction f<T extends number | Hex>(o: Partial<T>): string {{\n  return o.toString?.(16) ?? \"none\";\n}}\n{MAIN}"
    ));
    // Of two primitives' methods the test finds no one value (I-2942): a
    // refusal, and no call without the test.
    let found = messages(&format!(
        "function f<T extends string | number>(o: Partial<T>): string {{\n  return o.toString?.() ?? \"none\";\n}}\n{MAIN}"
    ));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("`o.toString` of a union"), "{found:#?}");
    // Tested, then called or read again.
    for body in [
        "o.toString ? o.toString() : \"none\"",
        "o.toString === undefined ? \"u\" : typeof o.toString",
    ] {
        for bound in ["string", "string | number", "string | { w: number }"] {
            lowered(&format!(
                "function f<T extends {bound}>(o: Partial<T>): string {{\n  return {body};\n}}\n{MAIN}"
            ));
        }
    }
    // (A field's is the place's.)
    let source = format!(
        "function f<T extends string>(o: Partial<T>): string {{\n  return o.length === undefined ? \"u\" : typeof o.length;\n}}\n{MAIN}"
    );
    let typed_ast = lowered(&source);
    assert!(
        exprs(&typed_ast).into_iter().any(|e| matches!(
            &e.kind,
            TypedExprKind::Narrowed { path, .. } if path.chain.len() == 1
        )),
        "{source}"
    );
}

#[test]
fn an_element_by_a_generic_key_is_read_of_the_value_as_it_is() {
    // The view of a value that is a primitive or an object names members: a
    // key of the type parameter's reads by its own name, in a chain and a
    // pattern too, of a utility, a mapped type of another template, a union
    // and an intersection.
    for (parameter, body) in [
        ("o: Partial<T>, k: keyof T", "typeof o[k]"),
        ("o: Partial<T> | null, k: keyof T", "typeof o?.[k]"),
        ("o: Partial<Readonly<T>>, k: keyof T", "typeof o[k]"),
        ("o: S<T>, k: keyof T", "typeof o[k]"),
        ("o: Same<T>, k: keyof Same<T>", "typeof o[k]"),
        ("o: Partial<T> & { q?: number }, k: keyof T", "typeof o[k]"),
        (
            "o: Partial<T>, k: keyof T",
            "(({ [k]: z }: Partial<T>): string => typeof z)(o)",
        ),
    ] {
        let source = format!(
            "type S<T> = {{ [K in keyof T]: () => string }};\ntype Same<T> = {{ [K in keyof T as K]: T[K] }};\nfunction f<T extends string>({parameter}): string {{\n  return {body};\n}}\n{MAIN}"
        );
        assert!(object_fields(&lowered(&source)).is_empty(), "{source}");
    }
}

#[test]
fn an_array_narrowed_of_a_utility_is_read_and_written_as_one() {
    // What `Array.isArray` leaves of a value that is an array or a
    // primitive, and one written as such an intersection.
    for declared in [
        "Partial<T>",
        "Readonly<Partial<T>>",
        "Omit<Nullable<T>, \"w\">",
        "Same<T>",
        "Optional<T>",
        "Readonly<T>",
        "Required<T>",
    ] {
        for body in [
            "o.join(\"-\")",
            "\"\" + o.map((x) => x)",
            "\"\" + o[0]",
            "\"\" + o.length",
        ] {
            let source = format!(
                "type Same<T> = {{ [K in keyof T as K]: T[K] }};\ntype Nullable<T> = {{ [K in keyof T]: T[K] | null }};\ntype Optional<T> = {{ [K in keyof T]?: T[K] }};\nfunction f<T extends string[] | string>(o: {declared}): string {{\n  return Array.isArray(o) ? {body} : \"s\";\n}}\n{MAIN}"
            );
            lowered(&source);
        }
    }
    for (bound, parameter) in [
        ("string | string[]", "o: Partial<T>"),
        ("string | { n: number }", "o: Partial<T> & string[]"),
    ] {
        let source = format!(
            "function f<T extends {bound}>({parameter}): string {{\n  if (Array.isArray(o)) {{\n    o[0] = \"z\";\n    o.push(\"y\");\n    return \"\" + o[0] + o.pop();\n  }}\n  return \"n\";\n}}\n{MAIN}"
        );
        lowered(&source);
    }
}

#[test]
fn a_function_beside_others_that_may_be_one_is_instantiated_as_any_function() {
    // (I-517, I-520.) Beside a `void`, an object or a type parameter of no
    // bound the function the test finds may be another one: instantiated as
    // a function of the signature and as any function. Beside a primitive
    // or an array it is the generic one.
    for (parameters, any) in [
        ("(h: typeof id | object)", true),
        ("(h: typeof id | {})", true),
        ("(h: Or<void>)", true),
        ("<T>(h: Or<T>)", true),
        ("<F extends Or<void>>(h: F)", true),
        ("(h: typeof id | number | null)", false),
        ("(h: typeof id | number[])", false),
        ("<F extends typeof id>(h: Or<F & undefined>)", false),
        ("<S extends string>(h: Or<S | \"a\">)", false),
    ] {
        let source = format!(
            "{GENERICS}function f{parameters}: unknown {{\n  return h<number>;\n}}\n{MAIN}"
        );
        let typed_ast = lowered(&source);
        let of_any = exprs(&typed_ast).into_iter().any(|e| {
            matches!(e.kind, TypedExprKind::InstantiateFunction { .. })
                && matches!(e.ty, Type::Intersection(_))
        });
        assert_eq!(of_any, any, "{source}");
    }
}

#[test]
fn a_function_beside_another_generic_one_is_instantiated_by_the_arguments_count() {
    // The signature of as many type parameters as there are arguments; of
    // two such, the first (no value of the type is told apart).
    for (parameters, arguments, count) in [
        ("(h: typeof id & typeof pair)", "number, string", 2),
        ("(h: typeof id & typeof pair)", "number", 1),
        ("(h: typeof id & typeof wrap)", "number", 1),
        (
            "<F extends typeof id | string>(h: Extract<F, typeof id> & Gen)",
            "number",
            1,
        ),
        (
            "<F extends typeof id | string>(h: Fn<F> & { tag: number })",
            "number",
            1,
        ),
        ("<F extends typeof id | number>(h: F & Gen)", "number", 1),
        ("<F>(h: F & Gen)", "number", 1),
        (
            "<F extends typeof id, G extends F & { tag: number }>(h: G)",
            "number",
            1,
        ),
        ("<F extends Or<void>>(h: Exclude<F, string>)", "number", 1),
        ("<U extends typeof id>(h: Or<U>)", "number", 1),
        (
            "<U, F extends typeof id | (U & undefined)>(h: NonNullable<F>)",
            "number",
            1,
        ),
    ] {
        let source = format!(
            "{GENERICS}function pair<A, B>(a: A, b: B): [A, B] {{\n  return [a, b];\n}}\nfunction wrap<T>(x: T): T[] {{\n  return [x];\n}}\ntype Fn<F> = F extends typeof id ? F : never;\nfunction f{parameters}: unknown {{\n  return h<{arguments}>;\n}}\n{MAIN}"
        );
        let found = instantiations(&lowered(&source));
        assert_eq!(found.len(), 1, "{source}");
        assert_eq!(found[0].len(), count, "{source}");
    }
    // A primitive whose brand has the signature is no function: refused,
    // naming its owner.
    for parameters in [
        "(h: string & Gen)",
        "<F extends string>(h: Extract<F, typeof id>)",
    ] {
        let source = format!(
            "{GENERICS}function f{parameters}: unknown {{\n  return h<number>;\n}}\n{MAIN}"
        );
        let found = diagnostics(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0].notes[0].1.contains("INT-430"),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn a_utility_that_keeps_its_members_values_is_read_at_its_bound() {
    // Of a bound with an object, the instance at the bound: no member of the
    // primitive is a field of the object's.
    for (parameter, bound) in [
        (
            "o: { [K in keyof T as K]: T[K] }",
            "{ w: number } | { v: 1 }",
        ),
        ("o: A<T>", "number | { w: number }"),
        ("o: S<T>", "number | { w: number }"),
        (
            "o: Pick<T, \"toString\">",
            "string | { toString(): string }",
        ),
    ] {
        let source = format!(
            "type A<T> = {{ [K in keyof T as K]: T[K] }};\ntype S<T> = {{ [K in keyof T]: () => string }};\nfunction f<T extends {bound}>({parameter}): string {{\n  return o.toString();\n}}\n{MAIN}"
        );
        let fields = object_fields(&lowered(&source));
        assert!(
            !fields.contains("toFixed") && !fields.contains("charAt"),
            "{source}\n{fields:?}"
        );
    }
}

#[test]
fn a_mapped_type_is_read_by_the_members_typescript_knows() {
    // (I-518.) The prelude's `Record` of a key of a type parameter beside
    // known names, or of `keyof T`; a `Pick` whose instance at the bounds
    // is deferred: viewed as an object of these members alone.
    for (declaration, expected) in [
        (
            "function f<T extends { a: number; b: number }>(o: Record<Exclude<keyof T, \"b\"> | \"c\", string>): string {\n  return o.a + o.c;\n}\n",
            vec!["a", "c"],
        ),
        (
            "function f<T extends { a: number }>(o: Record<keyof T, string>): string {\n  return o.a;\n}\n",
            vec!["a"],
        ),
        (
            "function f<K extends string>(o: Record<K | \"c\", string>): string {\n  return o.c;\n}\n",
            vec!["c"],
        ),
        (
            "function f<T extends { w?: number }, K extends \"w\">(o: Pick<Partial<T & { a: (x: T) => void }>, K | \"a\">): boolean {\n  return o.a === undefined;\n}\n",
            vec!["a"],
        ),
    ] {
        let source = format!("{declaration}{MAIN}");
        let typed_ast = lowered(&source);
        let viewed = views(&typed_ast);
        assert!(!viewed.is_empty(), "{source}");
        for view in viewed {
            assert_eq!(names(&view), expected, "{source}\n{view:#?}");
        }
    }
    // By an index signature of the keys.
    let source = format!(
        "function f<K extends string>(o: Record<string | K, number>): number {{\n  return o.foo ?? 0;\n}}\n{MAIN}"
    );
    lowered(&source);
    // A name it does not know: TypeScript's error, and none of the
    // lowering's.
    let source = format!(
        "function f<K extends string>(o: Record<K | \"c\", string>): string {{\n  return o.d;\n}}\n{MAIN}"
    );
    let found = messages(&source);
    assert_eq!(found.len(), 1, "{source}\n{found:#?}");
    assert!(
        found[0].starts_with("Property 'd' does not exist"),
        "{found:#?}"
    );
}

#[test]
fn a_union_and_an_intersection_are_read_through_the_utilities_in_them() {
    // (I-518.) A union's generic member whose bound is itself a utility the
    // checker left generic; and `Readonly<T> & any[]`, a primitive no value
    // is beside the array.
    for source in [
        "function f<U extends { w: number }, K extends \"a\">(o: Partial<U> | { a: Partial<U> }[K]): number {\n  return o.w ?? 0;\n}\n",
        "function f<U extends { w: number }, T extends Partial<U>>(o: T | Partial<U>): number {\n  return o.w ?? 0;\n}\n",
        "function f<T extends string[] | string>(o: Readonly<T>): number {\n  return Array.isArray(o) ? o.length : 1;\n}\n",
        "function f<T extends string[] | string>(o: Readonly<T>): string {\n  if (Array.isArray(o)) {\n    let s = \"\";\n    for (const x of o) s += x;\n    return s + o[0];\n  }\n  return \"s\" + o.length;\n}\n",
    ] {
        lowered(&format!("{source}{MAIN}"));
    }
    // A tuple with a method beside it, or a string, by the tuple's part.
    lowered(&format!(
        "function f<T extends [number, string] | string>(o: Required<T & {{ toString(): string }}>): number {{\n  return o.length;\n}}\n{MAIN}"
    ));
    // An intersection of no such pair reads its parts as before.
    lowered(&format!(
        "function f<T extends {{ w: number }}>(o: Partial<T> & {{ z: number }}): number {{\n  return (o.w ?? 0) + o.z;\n}}\n{MAIN}"
    ));
}

#[test]
fn the_forms_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // (INT-026.) Each form beside an error of the checker, and with one in
    // it: the checker's diagnostics alone.
    for body in [
        "function f<F extends Or<number>>(h: F): unknown {\n  return h<number>;\n}\n",
        "function f<F extends Or<void>>(h: F): unknown {\n  return h<number>;\n}\n",
        "function f<F extends typeof id>(h: F & Gen): unknown {\n  return h<number>;\n}\n",
        "function f<T extends string>(o: Partial<T>): number {\n  return o.length ?? 0;\n}\n",
        "function f<K extends string>(o: Record<K | \"c\", string>): string {\n  return o.c;\n}\n",
        "function f<T extends string[] | string>(o: Readonly<T>): number {\n  return Array.isArray(o) ? o.length : 1;\n}\n",
    ] {
        let source =
            format!("{GENERICS}{body}function main(): void {{\n  const z: number = \"x\";\n}}\n");
        assert_eq!(
            messages(&source),
            ["Type 'string' is not assignable to type 'number'."],
            "{source}"
        );
    }
    for (body, error) in [
        (
            "function f<F extends Or<number>>(h: F): unknown {\n  return h<Missing>;\n}\n",
            "Cannot find name 'Missing'.",
        ),
        (
            "function f<F extends Or<number>>(h: F): unknown {\n  return (missing as F)<number>;\n}\n",
            "Cannot find name 'missing'.",
        ),
        (
            "function f<K extends string>(o: Record<K | \"c\", Missing>): unknown {\n  return o.c;\n}\n",
            "Cannot find name 'Missing'.",
        ),
    ] {
        let source = format!("{GENERICS}{body}{MAIN}");
        assert_eq!(messages(&source), [error], "{source}");
    }
}

/// The time `source`, which must check with no error but a compiler limit's,
/// takes.
fn timed(source: &str) -> Duration {
    let started = Instant::now();
    let found = messages(source);
    assert!(
        found
            .iter()
            .all(|message| message.contains("compiler limit")),
        "{found:#?}"
    );
    started.elapsed()
}

/// Whether `large`, of four times the size of `small`, took no more than
/// time linear in it would, with room for a loaded machine.
fn is_linear(small: Duration, large: Duration) -> bool {
    large < small.saturating_mul(12).max(Duration::from_millis(400))
}

/// `K` and `count` names beside it.
fn known_names(count: usize) -> String {
    let mut names = "K".to_string();
    for index in 0..count {
        write!(names, " | \"m{index}\"").unwrap();
    }
    names
}

#[test]
fn a_long_chain_of_utilities_is_read_at_its_bound() {
    // Each utility of a chain writes the members of `String` again: past
    // 1,024 parts the value is read by the utility at the bound alone, a
    // view the checker relates it to.
    for (pairs, object) in [(1, true), (2, true), (3, false), (12, false), (24, false)] {
        let chain = "Partial<Readonly<".repeat(pairs);
        let source = format!(
            "function f<T extends string | {{ length: number }}>(o: {chain}T{}): unknown {{\n  return o.length;\n}}\n{MAIN}",
            ">>".repeat(pairs)
        );
        let typed_ast = lowered(&source);
        assert_eq!(
            object_fields(&typed_ast).contains("charAt"),
            object,
            "{source}"
        );
    }
}

#[test]
fn a_mapped_type_of_too_many_known_members_is_refused_naming_its_owner() {
    // Each read writes the view of every name (I-2937): at most 64 of them.
    let source = |count: usize| {
        format!(
            "function f<K extends string>(o: Record<{}, number>): number {{\n  return o.m1;\n}}\n{MAIN}",
            known_names(count)
        )
    };
    lowered(&source(64));
    let found = diagnostics(&source(65));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].notes[0].1.contains("I-2937") && found[0].notes[0].1.contains("INT-430"),
        "{found:#?}"
    );
}

#[test]
fn many_members_are_told_apart_and_read_in_linear_time() {
    // An instantiation of a union of many other values; many in one
    // program; many reads of a `Record` of as many known names as a view
    // names; many of a utility over a primitive's bound.
    let of_members = |count: usize| {
        let mut bound = String::new();
        for index in 0..count {
            write!(bound, " | {{ m{index}: number }}").unwrap();
        }
        format!(
            "{GENERICS}function f<F extends typeof id{bound}>(h: F): unknown {{\n  return h<number>;\n}}\n{MAIN}"
        )
    };
    let of_expressions = |count: usize| {
        let body = "  k = h<number>;\n".repeat(count);
        format!(
            "{GENERICS}function f<F extends Or<number>>(h: F): unknown {{\n  let k: unknown = 0;\n{body}  return k;\n}}\n{MAIN}"
        )
    };
    let of_names = |count: usize| {
        let body = "  n += o.m1;\n".repeat(count);
        format!(
            "function f<K extends string>(o: Record<{}, number>): number {{\n  let n = 0;\n{body}  return n;\n}}\n{MAIN}",
            known_names(63)
        )
    };
    let of_reads = |count: usize| {
        let body = "  n += o.length ?? 1;\n".repeat(count);
        format!(
            "function f<T extends string>(o: Partial<T>): number {{\n  let n = 0;\n{body}  return n;\n}}\n{MAIN}"
        )
    };
    timed(&of_members(4));
    for (form, small, large) in [
        ("members", of_members(200), of_members(800)),
        ("expressions", of_expressions(200), of_expressions(800)),
        ("names", of_names(100), of_names(400)),
        ("reads", of_reads(100), of_reads(400)),
    ] {
        let (small, large) = (timed(&small), timed(&large));
        assert!(is_linear(small, large), "{form}: {small:?} {large:?}");
    }
}
