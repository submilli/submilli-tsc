//! Utility views and instantiation forms left of the full lowering
//! (INT-100, D-587, D-591), through the API: a member of a generic mapped
//! type of the script, an alias's or written in place, alone or beside a
//! utility, and one required by `-?` (I-497); a member of a utility over a
//! type parameter of a primitive's bound (I-500); a getter's read of a
//! generic type (I-500, I-503); a member of a utility the checker relates
//! to no view as a whole (I-504); a member of an indexed access under an
//! alias's label (I-509); and the instantiation expressions of an
//! interface's generic call signature, of a bound that may be `void`, of
//! `F & {}` and of an indexed access (I-470): each new condition's positive
//! and negative program, the forms in programs with errors (INT-026) and
//! bounds. The parity crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/801_*`, `802_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind};
use submilli_front_end::{Diagnostic, ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

fn diagnostics(source: &str) -> Vec<Diagnostic> {
    typecheck_to_typed_ast(source, FILE).1
}

fn exprs(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .collect()
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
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

/// The type of the tree's read of the field or property `name`.
fn read_types(typed_ast: &TypedAst, name: &str) -> Vec<Type> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::FieldAccess { name: read, .. }
            | TypedExprKind::InterfacePropertyAccess { name: read, .. }
                if read.name == name =>
            {
                Some(e.ty.clone())
            }
            _ => None,
        })
        .collect()
}

/// The fields of an object type the tree writes, by name, through
/// aliases' labels.
fn fields(ty: &Type) -> Vec<(String, Type, bool)> {
    match ty {
        Type::Alias { ty, .. } => fields(ty),
        Type::Object { fields, .. } => fields
            .iter()
            .map(|(name, field)| (name.clone(), field.ty.clone(), field.optional))
            .collect(),
        _ => Vec::new(),
    }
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

/// The values the tree instantiates, each `InstantiateFunction`'s value.
fn instantiated_values(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::InstantiateFunction { value, .. } => Some(expr(typed_ast, *value)),
            _ => None,
        })
        .collect()
}

const MAIN: &str = "function main(): void {}\n";

#[test]
fn a_generic_mapped_type_of_the_script_is_read_through_its_instance_at_the_bound() {
    // (I-497.) An alias's, alone, beside a utility, beside a type
    // parameter's value, and one written in place: viewed as its instance
    // at the bound, `{ w: number }`.
    for parameter in [
        "o: M<T>",
        "o: Partial<T> | M<T>",
        "o: T | M<T>",
        "o: { [K in keyof T]: T[K] }",
    ] {
        let source = format!(
            "type M<T> = {{ [K in keyof T]: T[K] }};\nfunction f<T extends {{ w: number }}>({parameter}): number {{\n  return o.w ?? 0;\n}}\n{MAIN}"
        );
        let typed_ast = lowered(&source);
        let viewed = views(&typed_ast);
        assert_eq!(viewed.len(), 1, "{source}\n{viewed:#?}");
        let text = format!("{:?}", viewed[0]);
        assert!(text.contains("\"w\""), "{source}\n{text}");
    }
    // Its member called, written and in a pattern.
    for body in [
        "function f<T extends { m(): number }>(o: M<T>): number {\n  return o.m();\n}\n",
        "function f<T extends { w: number }>(o: M<T>, d: T[\"w\"]): number {\n  o.w = d;\n  return o.w;\n}\n",
        "function f<T extends { w: number }>(o: M<T>): number {\n  const { w } = o;\n  return w;\n}\n",
        "function f<T extends { w: number }>(o: M<T>): number {\n  return o[\"w\"];\n}\n",
    ] {
        let source = format!("type M<T> = {{ [K in keyof T]: T[K] }};\n{body}{MAIN}");
        lowered(&source);
    }
    // A mapped type whose template is no `T[K]` (`{ [K in keyof T]: string
    // }`): its instance's own members, `w: string`.
    let source = format!(
        "type S<T> = {{ [K in keyof T]: string }};\nfunction f<T extends {{ w: number }}>(o: S<T>): number {{\n  return o.w.length;\n}}\n{MAIN}"
    );
    let typed_ast = lowered(&source);
    assert_eq!(read_types(&typed_ast, "w"), [Type::String], "{source}");
}

#[test]
fn a_mapped_type_of_the_script_that_requires_each_member_is_read_as_its_modifiers_type() {
    // (I-497.) `{ [K in keyof T]-?: T[K] }`, which the checker relates to
    // no instance at the bound (its `w` is `T["w"]`, possibly
    // `undefined`): read as `T` is, its view `{ w?: number }`, as
    // `Required<T>` is.
    let source = format!(
        "type Q<T> = {{ [K in keyof T]-?: T[K] }};\nfunction f<T extends {{ w?: number }}>(o: Q<T>): number {{\n  return o.w ?? 5;\n}}\n{MAIN}"
    );
    let typed_ast = lowered(&source);
    let viewed = views(&typed_ast);
    assert_eq!(
        viewed.iter().map(fields).collect::<Vec<_>>(),
        [vec![("w".to_string(), Type::Number, true)]],
        "{source}"
    );
    // Of a template that is no `T[K]` (`-?: string`), of an `as` clause, or
    // of no `keyof` constraint: no such reading; the instance at the bound
    // where the checker relates it (`w: string`, required).
    let source = format!(
        "type S<T> = {{ [K in keyof T]-?: string }};\nfunction f<T extends {{ w?: number }}>(o: S<T>): number {{\n  return o.w.length;\n}}\n{MAIN}"
    );
    let typed_ast = lowered(&source);
    let viewed = views(&typed_ast);
    assert_eq!(
        viewed.iter().map(fields).collect::<Vec<_>>(),
        [vec![("w".to_string(), Type::String, false)]],
        "{source}"
    );
    let source = format!(
        "type G<T> = {{ [K in keyof T as `get_${{K & string}}`]-?: () => T[K] }};\nfunction f<T extends {{ w?: number }}>(o: G<T>): number {{\n  return o.get_w() ?? 1;\n}}\n{MAIN}"
    );
    lowered(&source);
    let source = format!(
        "type R<K extends string, V> = {{ [P in K]-?: V }};\nfunction f<K extends \"w\", V extends number>(o: R<K, V>): number {{\n  return 0;\n}}\n{MAIN}"
    );
    lowered(&source);
}

#[test]
fn a_utility_over_a_primitive_bound_is_read_through_the_primitive() {
    // (I-500.) `Readonly<string>` is `string`: the type parameter's own
    // value, viewed as its bound; the read of a getter of a generic type
    // (`T["length"]`) is of the getter's type.
    let source = format!(
        "function f<T extends string>(o: Readonly<T>): number {{\n  return o.length;\n}}\n{MAIN}"
    );
    let typed_ast = lowered(&source);
    assert_eq!(views(&typed_ast), [Type::String], "{source}");
    assert_eq!(read_types(&typed_ast, "length"), [Type::Number], "{source}");
    for (bound, utility, read) in [
        ("number", "Readonly", "o.toFixed()"),
        ("string", "Required", "o.toUpperCase()"),
        ("string", "Required<Readonly", "String(o.length)"),
        ("string | number", "Readonly", "o.toString()"),
        // (`Readonly<boolean>` is `true | false`, identical to the bound.)
        ("boolean", "Readonly", "o.toString()"),
    ] {
        let closing = if utility.contains('<') { ">>" } else { ">" };
        let source = format!(
            "function f<T extends {bound}>(o: {utility}<T{closing}): string {{\n  return {read};\n}}\n{MAIN}"
        );
        lowered(&source);
    }
    // Through a mapped type of the script that maps each property to its
    // own type (`T[K]`, as `Readonly` does), alone or under a utility: the
    // primitive.
    for parameter in ["o: M<T>", "o: Readonly<M<T>>", "o: Q<T>"] {
        let source = format!(
            "type M<T> = {{ [K in keyof T]: T[K] }};\ntype Q<T> = {{ readonly [K in keyof T]-?: T[K] }};\nfunction f<T extends string>({parameter}): number {{\n  return o.length ?? 0;\n}}\n{MAIN}"
        );
        let typed_ast = lowered(&source);
        assert_eq!(views(&typed_ast), [Type::String], "{source}");
    }
    // Of a mapped type of another template (`() => string`), whose values
    // may be objects of its keys (a `Record<keyof T, () => string>`, which
    // the checker relates by keys and template), or of one that makes its
    // members optional (`Partial<T>`, `{ [K in keyof T]?: T[K] }`), which an
    // empty object is a value of (the checker relates `{}` to any such
    // mapped type): no view, refused naming its owner (I-518).
    for parameter in [
        "o: S<T>",
        "o: Partial<S<T>>",
        "o: { [K in keyof T as K]: T[K] }",
        "o: Partial<T>",
        "o: Readonly<Partial<T>>",
        "o: { [K in keyof T]?: T[K] }",
    ] {
        let source = format!(
            "type S<T> = {{ [K in keyof T]: () => string }};\nfunction f<T extends number>({parameter}): unknown {{\n  return o.toFixed;\n}}\n{MAIN}"
        );
        let found = diagnostics(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0].notes[0].1.contains("I-518, owner INT-101"),
            "{source}\n{found:#?}"
        );
    }
    // Of a bound that is no primitive's (a primitive beside an object
    // type): the utility at the bound, `string | Partial<{ length: number
    // }>`, which the checker relates it to, its values told apart by the
    // value (a branch's view each).
    let source = format!(
        "function f<T extends string | {{ length: number }}>(o: Partial<T>): number {{\n  return o.length ?? 0;\n}}\n{MAIN}"
    );
    let typed_ast = lowered(&source);
    let viewed = views(&typed_ast);
    assert_eq!(viewed.len(), 2, "{source}\n{viewed:#?}");
    assert_eq!(viewed[0], Type::String, "{source}");
    assert_eq!(
        fields(&viewed[1]),
        [("length".to_string(), Type::Number, true)],
        "{source}"
    );
}

#[test]
fn a_getter_of_a_narrowed_utility_is_read_at_its_declared_type() {
    // (I-503.) `Readonly<T> & any[]`'s `length` is `T["length"]` to the
    // checker; the getter's read is of its declared `number`, in both
    // branches.
    for branch in ["0", "o.length"] {
        let source = format!(
            "function f<T extends {{ length: number }} | number[]>(o: Readonly<T>): number {{\n  return Array.isArray(o) ? o.length : {branch};\n}}\n{MAIN}"
        );
        let typed_ast = lowered(&source);
        let reads = read_types(&typed_ast, "length");
        assert!(reads.contains(&Type::Number), "{source}\n{reads:#?}");
        assert!(
            reads
                .iter()
                .all(|ty| !matches!(ty, Type::IndexedAccess { .. })),
            "{source}\n{reads:#?}"
        );
    }
    // A pattern's read of the getter, of the narrowed value too (its
    // dispatch's one group), and a dispatched one beside an array's.
    for body in [
        "function f<T extends { length: number } | number[]>(o: Readonly<T>): number {\n  if (Array.isArray(o)) {\n    const { length } = o;\n    return length;\n  }\n  return 0;\n}\n",
        "function f<T extends string>(o: Readonly<T>): number {\n  const { length } = o;\n  return length;\n}\n",
        "function f<T extends string>(o: Readonly<T> | string[]): number {\n  return o.length;\n}\n",
    ] {
        let source = format!("{body}{MAIN}");
        let typed_ast = lowered(&source);
        assert!(
            read_types(&typed_ast, "length")
                .iter()
                .all(|ty| !matches!(ty, Type::Union(_) | Type::IndexedAccess { .. })),
            "{source}"
        );
    }
}

#[test]
fn a_utility_the_checker_relates_to_no_view_is_read_by_its_members() {
    // (I-504.) `Partial<T & { a: (x: T) => void }>`: `w` at the bound,
    // `a` (of a function of `T`, which fits no function of the bound) as
    // the application's own member.
    let source = format!(
        "function f<T extends {{ w?: number }}>(o: Partial<T & {{ a: (x: T) => void }}>): number {{\n  const a = o.a;\n  return o.w ?? (a === undefined ? 1 : 2);\n}}\n{MAIN}"
    );
    let typed_ast = lowered(&source);
    for view in views(&typed_ast) {
        let members = fields(&view);
        let names: Vec<&str> = members.iter().map(|(name, _, _)| name.as_str()).collect();
        assert_eq!(names, ["a", "w"], "{source}\n{view:#?}");
        let w = members.iter().find(|(name, _, _)| name == "w").unwrap();
        assert_eq!((&w.1, w.2), (&Type::Number, true), "{source}");
        let a = members.iter().find(|(name, _, _)| name == "a").unwrap();
        assert!(
            matches!(a.1, Type::IndexedAccess { .. }),
            "{source}\n{a:#?}"
        );
    }
    // Through `Required`, read as its argument, which the checker relates
    // to no view either: its members.
    let source = format!(
        "function f<T extends {{ w?: number }}>(o: Required<T & {{ a: (x: T) => void }}>): number {{\n  return o.w ?? 4;\n}}\n{MAIN}"
    );
    lowered(&source);
    // Every member unrelated: the application's own members alone.
    let source = format!(
        "function f<T extends object>(o: Partial<{{ a: (x: T) => void; b: (x: T) => void }} & T>): number {{\n  return o.a === undefined ? 1 : 2;\n}}\n{MAIN}"
    );
    let typed_ast = lowered(&source);
    for view in views(&typed_ast) {
        assert!(
            fields(&view)
                .iter()
                .all(|(_, ty, _)| matches!(ty, Type::IndexedAccess { .. })),
            "{source}\n{view:#?}"
        );
    }
}

#[test]
fn a_utility_of_no_view_nor_members_is_refused_naming_its_owner() {
    // (I-518.) A key of a type parameter beside a utility the checker
    // relates to no view: its instance at the bounds is deferred.
    let source = format!(
        "function f<T extends {{ w?: number }}, K extends \"w\">(o: Pick<Partial<T & {{ a: (x: T) => void }}>, K | \"a\">): number {{\n  return o.a === undefined ? 1 : 2;\n}}\n{MAIN}"
    );
    let found = diagnostics(&source);
    assert_eq!(found.len(), 1, "{source}\n{found:#?}");
    assert!(
        found[0]
            .message
            .contains("the member `o.a` of a utility type over a type parameter")
            && found[0].notes[0].1.contains("I-518, owner INT-101"),
        "{source}\n{found:#?}"
    );
}

#[test]
fn a_member_of_an_aliased_indexed_access_of_a_mapped_type_is_read_through_its_constraint() {
    // (I-509.) `U<K>`, which the tree holds as an alias of the indexed
    // access: viewed through its base constraint, the union of the mapped
    // type's instances, as a receiver's indexed access is.
    let source = format!(
        "type V = {{ a: number; b: string }};\ntype U<K extends keyof V> = {{ [P in K]: {{ v: V[P]; f: (v: V[P]) => number }} }}[K];\nfunction r<K extends keyof V>(rec: U<K>): number {{\n  return rec.f(rec.v);\n}}\n{MAIN}"
    );
    let typed_ast = lowered(&source);
    assert_eq!(views(&typed_ast).len(), 2, "{source}");
    // Its member read as a value, and an unaliased one (as before).
    for body in [
        "function r<K extends keyof V>(rec: U<K>): K {\n  return rec.t;\n}\n",
        "function r<K extends keyof V>(rec: { [P in K]: { v: V[P]; t: P } }[K]): K {\n  return rec.t;\n}\n",
    ] {
        let source = format!(
            "type V = {{ a: number; b: string }};\ntype U<K extends keyof V> = {{ [P in K]: {{ v: V[P]; t: P }} }}[K];\n{body}{MAIN}"
        );
        lowered(&source);
    }
}

const GENERICS: &str =
    "function id<T>(x: T): T {\n  return x;\n}\ninterface Gen {\n  <T>(x: T): T;\n}\n";

#[test]
fn an_instantiation_of_an_interfaces_generic_call_signature_views_the_value_as_its_function() {
    // (I-470.) `h<string>` of an `h: Gen`, of an `F extends Gen`, of a
    // `Gen | undefined`, of an `F extends Gen | undefined` narrowed: the
    // value viewed as the signature's generic function type (a `Cast`),
    // instantiated at `string`.
    for (parameters, body) in [
        ("(h: Gen)", "const k = h<string>;\n  return k(\"a\");"),
        (
            "<F extends Gen>(h: F)",
            "const k = h<string>;\n  return k(\"a\");",
        ),
        (
            "(h: Gen | undefined)",
            "const k = h<string>;\n  return k === undefined ? \"u\" : k(\"a\");",
        ),
        (
            "<F extends Gen | undefined>(h: F)",
            "if (h) {\n    const k = h<string>;\n    return k(\"a\");\n  }\n  return \"u\";",
        ),
    ] {
        let source = format!("{GENERICS}function f{parameters}: string {{\n  {body}\n}}\n{MAIN}");
        let typed_ast = lowered(&source);
        assert_eq!(instantiations(&typed_ast), [vec![Type::String]], "{source}");
        let values = instantiated_values(&typed_ast);
        assert!(
            values.iter().all(|value| matches!(
                (&value.kind, &value.ty),
                (TypedExprKind::Cast { check: None, .. }, Type::Function { generics, .. })
                    if !generics.is_empty()
            )),
            "{source}\n{values:#?}"
        );
    }
    // Of an interface whose generic call signature is beside other
    // members: TypeScript's instance is an object of no type of the
    // lowering, refused with its owner (I-517); beside O-46's error at the
    // interface (PRF-013).
    let source = format!(
        "interface Tagged {{\n  <T>(x: T): T;\n  tag: number;\n}}\nfunction f(h: Tagged): unknown {{\n  const k = h<string>;\n  return k;\n}}\n{MAIN}"
    );
    let mut found = diagnostics(&source);
    let callable = found
        .iter()
        .position(|diagnostic| diagnostic.message == "Interfaces with a call signature and fields are excluded from this language profile.");
    found.remove(callable.expect("O-46's error"));
    assert_eq!(found.len(), 1, "{source}\n{found:#?}");
    assert!(
        found[0].notes[0].1.contains("beside other members")
            && found[0].notes[0].1.contains("owner INT-101, I-517"),
        "{source}\n{found:#?}"
    );
}

#[test]
fn an_instantiation_of_a_bound_that_may_be_void_is_refused_naming_its_owner() {
    // (I-470, I-520.) `F extends typeof id | void`: a `void` value may be
    // any value (a `void` function's result), which TypeScript's instance
    // (`((x: number) => number) | (void & {})`) keeps as it is, which needs
    // a run-time test of its kind (owner INT-101; row `void-position`, O-07,
    // rejects a union written with `void` in `submilli` mode, STC0064 at
    // it, PRF-022). Narrowed, written made non-nullable, asserted, plain,
    // beside `undefined` and through an indexed access: refused, beside
    // the row's error.
    for (parameters, body) in [
        (
            "<F extends typeof id | void>(h: F)",
            "if (h) {\n    const k = h<number>;\n    return typeof k === \"function\" ? 1 : 2;\n  }\n  return 0;",
        ),
        (
            "<F extends typeof id | void>(h: NonNullable<F>)",
            "const k = h<number>;\n  return typeof k === \"function\" ? 1 : 2;",
        ),
        (
            "<F extends typeof id | void>(h: F)",
            "const k = h!<number>;\n  return typeof k === \"function\" ? 1 : 2;",
        ),
        (
            "<F extends typeof id | void>(h: F)",
            "const k = h<number>;\n  return typeof k === \"function\" ? 1 : 2;",
        ),
        (
            "<F extends typeof id | void>(h: NonNullable<F> | undefined)",
            "const k = h<number>;\n  return typeof k === \"function\" ? 1 : 2;",
        ),
        (
            "<F extends typeof id | void, K extends \"a\">(o: { a: NonNullable<F> }, k: K)",
            "const n = o[k]<number>;\n  return typeof n === \"function\" ? 1 : 2;",
        ),
    ] {
        let source = format!("{GENERICS}function f{parameters}: number {{\n  {body}\n}}\n{MAIN}");
        let found = diagnostics(&source);
        assert_eq!(found.len(), 2, "{source}\n{found:#?}");
        assert_eq!(
            found[0].message,
            "A union with 'void' outside a return type is excluded from this language profile.",
            "{source}"
        );
        assert!(
            found[1].notes[0].1.contains("may be `void`")
                && found[1].notes[0].1.contains("owner INT-101, I-520"),
            "{source}\n{found:#?}"
        );
    }
    // Of a bound that may be `null` (narrowed, written made non-nullable,
    // beside `undefined`): the function, instantiated.
    for (parameters, body) in [
        (
            "<F extends typeof id | null>(h: F)",
            "if (h) {\n    const k = h<number>;\n    return k(3);\n  }\n  return 0;",
        ),
        (
            "<F extends typeof id | null>(h: NonNullable<F>)",
            "const k = h<number>;\n  return k(3);",
        ),
        (
            "<F extends typeof id | null>(h: NonNullable<F> | undefined)",
            "const k = h<number>;\n  return k === undefined ? 0 : k(3);",
        ),
    ] {
        let source = format!("{GENERICS}function f{parameters}: number {{\n  {body}\n}}\n{MAIN}");
        let typed_ast = lowered(&source);
        assert_eq!(instantiations(&typed_ast), [vec![Type::Number]], "{source}");
    }
}

#[test]
fn an_instantiation_of_a_generic_intersection_or_an_indexed_access_is_through_its_bound() {
    // (I-470.) `F & {}` written (of a bound that may be `null` or not),
    // `o[k]` of a generic key of one name, of a value that may be `null` or
    // not, of a type parameter's object, of a value made non-nullable, and
    // an indexed access made non-nullable (`{ a: F }[K] & {}`, which the
    // tree writes as the intersection of the access and `{}`): viewed
    // through the bound, a generic function type.
    for (parameters, body) in [
        (
            "<F extends typeof id>(h: F & {})",
            "const k = h<number>;\n  return k(5);",
        ),
        (
            "<F extends typeof id | null>(h: F & {})",
            "const k = h<number>;\n  return k(5);",
        ),
        (
            "<F extends typeof id, K extends \"a\">(o: { a: F }, k: K)",
            "const n = o[k]<number>;\n  return n(5);",
        ),
        (
            "<F extends typeof id, K extends \"a\">(o: { a: F | null }, k: K)",
            "const n = o[k]<number>;\n  return n === null ? 0 : n(5);",
        ),
        (
            "<P extends { a: typeof id }, K extends \"a\">(o: P, k: K)",
            "const n = o[k]<number>;\n  return n(5);",
        ),
        (
            "<F extends typeof id | null, K extends \"a\">(o: { a: NonNullable<F> }, k: K)",
            "const n = o[k]<number>;\n  return n(5);",
        ),
        (
            "<F extends typeof id, K extends \"a\">(h: { a: F }[K] & {})",
            "const n = h<number>;\n  return n(5);",
        ),
    ] {
        let source = format!("{GENERICS}function f{parameters}: number {{\n  {body}\n}}\n{MAIN}");
        let typed_ast = lowered(&source);
        assert_eq!(instantiations(&typed_ast), [vec![Type::Number]], "{source}");
    }
    // Of a bound holding a generic function type beside values of other
    // types: TypeScript instantiates it member by member, refused with its
    // owner (I-517); so is `NonNullable` of a value made non-nullable.
    for (parameters, note) in [
        ("<F extends typeof id | number>(h: F)", "member by member"),
        (
            "<F extends typeof id, K extends \"a\" | \"b\">(h: { a: F | null; b: number }[K])",
            "member by member",
        ),
        (
            "<F extends typeof id, K extends \"a\" | \"b\">(h: { a: F; b: number }[K])",
            "member by member",
        ),
        (
            "<F extends typeof id | null>(h: NonNullable<NonNullable<F>>)",
            "made non-nullable twice",
        ),
    ] {
        let source = format!(
            "{GENERICS}function f{parameters}: unknown {{\n  return h<number>;\n}}\n{MAIN}"
        );
        let found = diagnostics(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0].notes[0].1.contains(note)
                && found[0].notes[0].1.contains("owner INT-101, I-517"),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn the_refusals_left_name_their_owners() {
    // (INT-100, round 2.) An instantiation of a generic intersection beside
    // an object type (TypeScript instantiates it part by part, I-517); and
    // a member of a narrowed utility over a bound of an array beside a
    // primitive (I-518). (One whose type arguments' error a directive
    // suppresses is its value, I-521: `lowering_roots_outside_the_walk`.)
    for (body, note) in [
        (
            "function f<F extends typeof id>(h: F & Gen): number {\n  const k = h<number>;\n  return k(3);\n}\n",
            "owner INT-101, I-517",
        ),
        (
            "type Or<T> = typeof id | T;\nfunction f<F extends Or<void>>(h: F): number {\n  if (h) {\n    const k = h<number>;\n    return typeof k === \"function\" ? k(3) : 2;\n  }\n  return 0;\n}\n",
            "owner INT-101, I-520",
        ),
        (
            "function f<T extends string[] | string>(o: Readonly<T>): number {\n  return Array.isArray(o) ? o.length : 1;\n}\n",
            "I-518, owner INT-101",
        ),
    ] {
        let source = format!("{GENERICS}{body}{MAIN}");
        let found = diagnostics(&source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(found[0].notes[0].1.contains(note), "{source}\n{found:#?}");
    }
}

#[test]
fn the_forms_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // (INT-026.) Each form beside an error of the checker: the checker's
    // diagnostic alone.
    for body in [
        "type M<T> = { [K in keyof T]: T[K] };\nfunction f<T extends { w: number }>(o: Partial<T> | M<T>): number {\n  return o.w ?? 0;\n}\n",
        "function f<T extends string>(o: Readonly<T>): number {\n  return o.length;\n}\n",
        "function f<T extends { w?: number }>(o: Partial<T & { a: (x: T) => void }>): number {\n  return o.w ?? 0;\n}\n",
        "function f(h: Gen): string {\n  return h<string>(\"a\");\n}\n",
        "function f<F extends typeof id | null>(h: NonNullable<F>): unknown {\n  return h<number>;\n}\n",
        "function f<F extends typeof id, K extends \"a\">(o: { a: F }, k: K): number {\n  const n = o[k]<number>;\n  return n(5);\n}\n",
    ] {
        let source =
            format!("{GENERICS}{body}function main(): void {{\n  const z: number = \"x\";\n}}\n");
        let messages: Vec<String> = diagnostics(&source)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect();
        assert_eq!(
            messages,
            ["Type 'string' is not assignable to type 'number'."],
            "{source}"
        );
    }
}

#[test]
fn the_members_view_asks_the_checker_in_bounded_time() {
    // (I-504.) A utility of many members, each of a function of the type
    // parameter, read by its members: one question per member. (The view
    // writes each member's type as the application's indexed access, the
    // application written out at each, D-204: past about a hundred
    // members the tree's type limit, a `Limit`, HRD-002's.)
    let timed = |count: usize| {
        let mut members = String::new();
        for index in 0..count {
            write!(members, "m{index}: (x: T) => void; ").unwrap();
        }
        let source = format!(
            "function f<T extends {{ w?: number }}>(o: Partial<T & {{ {members}}}>): number {{\n  return o.w ?? 0;\n}}\n{MAIN}"
        );
        let started = Instant::now();
        let found: Vec<String> = diagnostics(&source)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect();
        (started.elapsed(), found)
    };
    timed(10);
    for count in [20, 80] {
        let (_, found) = timed(count);
        assert!(found.is_empty(), "{count}: {found:#?}");
    }
    let (small, _) = timed(20);
    let (large, _) = timed(80);
    assert!(large < Duration::from_secs(5), "{large:?}");
    let (past, found) = timed(1000);
    assert!(past < Duration::from_secs(10), "{past:?}");
    assert!(
        found
            .iter()
            .all(|message| message.contains("compiler limit")),
        "{found:#?}"
    );
    assert!(
        large < small.saturating_mul(32).max(Duration::from_millis(300)),
        "{small:?} {large:?}"
    );
}
