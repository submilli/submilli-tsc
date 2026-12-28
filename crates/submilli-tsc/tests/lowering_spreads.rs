//! Spreads of structural values through the API (INT-032, D-269): the
//! spread of a value whose spread type alone is an object type (an
//! interface's, a host-backed interface's, `object`'s, a union's partial
//! form) copies that type's fields; an object literal of no object type
//! (a union's, a type parameter's) is built by name as `{}` and viewed as
//! the checker's type. The parity crate runs such trees through upstream's
//! back end (`submilli-tsc-contract-parity/tests/lowering/283_*.ts` to
//! `288_*.ts`); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{
    TypedExpr, TypedExprKind, TypedObjectFieldOrigin, TypedObjectFieldSource, TypedObjectMember,
};
use submilli_front_end::{ExprId, FileId, ObjectField, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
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

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| expr(typed_ast, ExprId(u32::try_from(index).unwrap())))
        .collect()
}

/// The object literals with a spread of a value that is no literal of
/// its own, as (members, fields, type), in the tree's order.
fn spread_literals(
    typed_ast: &TypedAst,
) -> Vec<(&[TypedObjectMember], &[TypedObjectFieldOrigin], &Type)> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::ObjectLiteral { members, fields }
                if members.iter().any(|member| {
                    matches!(member, TypedObjectMember::Spread { source, .. }
                        if !matches!(expr(typed_ast, *source).kind, TypedExprKind::ObjectLiteral { .. }))
                }) =>
            {
                Some((members.as_slice(), fields.as_slice(), &e.ty))
            }
            _ => None,
        })
        .collect()
}

/// The layout of the spread a field's origin names.
fn source_layout(origin: &TypedObjectFieldOrigin) -> &Type {
    match &origin.source {
        TypedObjectFieldSource::Spread { source_ty, .. } => source_ty,
        other => panic!("{other:?}"),
    }
}

fn fields_of(ty: &Type) -> Vec<(String, bool)> {
    match ty {
        Type::Object { fields, .. } => fields
            .iter()
            .map(|(name, field): (&String, &ObjectField)| (name.clone(), field.optional))
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn is_empty_object(ty: &Type) -> bool {
    matches!(ty, Type::Object { fields, index: None, more_indexes } if fields.is_empty() && more_indexes.is_empty())
}

#[test]
fn a_spread_of_an_interface_copies_its_spread_types_fields() {
    // `Ext`'s whole form (its base's `a`, its own optional `b`), and the
    // earlier `b` the fallback of the optional field.
    let typed_ast = lowered(
        "interface Base { a: number }\ninterface Ext extends Base { b?: string }\n\
         function f(e: Ext): string { const o = { b: \"kept\", ...e }; return o.b; }\n\
         function main(): number { return 0; }",
    );
    let [(members, fields, ty)] = spread_literals(&typed_ast)[..] else {
        panic!("{:?}", spread_literals(&typed_ast));
    };
    assert_eq!(members.len(), 2);
    assert!(matches!(ty, Type::Object { .. }));
    let names: Vec<&str> = fields.iter().map(|f| f.name.name.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    for field in fields {
        assert_eq!(
            fields_of(source_layout(field)),
            [("a".to_string(), false), ("b".to_string(), true)]
        );
    }
    assert!(matches!(
        &fields[1].source,
        TypedObjectFieldSource::Spread { fallback: Some(fallback), .. }
            if matches!(**fallback, TypedObjectFieldSource::Literal(_))
    ));
}

#[test]
fn a_spread_of_a_host_backed_interface_copies_its_properties() {
    // Row `spread-host-backed`: `Stat`'s properties, as declared.
    let typed_ast = lowered(
        "import { stat } from \"submilli:fs\";\n\
         function main(): number { const c = { ...stat(\"d.txt\") }; return c.size; }",
    );
    let [(_, fields, _)] = spread_literals(&typed_ast)[..] else {
        panic!("{:?}", spread_literals(&typed_ast));
    };
    let names: Vec<&str> = fields.iter().map(|f| f.name.name.as_str()).collect();
    assert_eq!(names, ["kind", "modifiedAt", "size"]);
}

#[test]
fn a_spread_of_object_or_an_empty_object_type_names_no_field() {
    // TypeScript's spread type of `object` and of `{}` names no field: the
    // literal's fields are its written ones, and the spread copies every
    // field at run time.
    let typed_ast = lowered(
        "function f(o: object, e: {}, m: object | undefined): number {\n\
           const a = { z: 1, ...o }; const b = { ...e }; const c = { ...m };\n\
           return a.z;\n}\n\
         function main(): number { return 0; }",
    );
    let literals = spread_literals(&typed_ast);
    assert_eq!(literals.len(), 3, "{literals:?}");
    let names: Vec<Vec<&str>> = literals
        .iter()
        .map(|(_, fields, _)| fields.iter().map(|f| f.name.name.as_str()).collect())
        .collect();
    assert_eq!(names, [vec!["z"], vec![], vec![]]);
}

#[test]
fn a_union_of_one_object_type_and_values_that_copy_nothing_spreads_as_its_partial_form() {
    // `c ? { a: 1 } : {}` spreads as `{ a?: number }` (`getSpreadType`'s
    // merge): a literal of an object type, `a` optional.
    let typed_ast = lowered(
        "function f(c: boolean): number { const o = { ...(c ? { a: 1 } : {}) }; return o.a ?? 0; }\n\
         function main(): number { return 0; }",
    );
    let [(_, fields, ty)] = spread_literals(&typed_ast)[..] else {
        panic!("{:?}", spread_literals(&typed_ast));
    };
    assert_eq!(fields_of(ty), [("a".to_string(), true)]);
    assert_eq!(
        fields_of(source_layout(&fields[0])),
        [("a".to_string(), true)]
    );
}

/// The casts of the tree whose value is an object literal, as (the
/// literal's members, its type, its fields' count, the cast's type).
fn views(typed_ast: &TypedAst) -> Vec<(Vec<TypedObjectMember>, Type, usize, Type)> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                value,
                target_ty,
                check: None,
            } => match &expr(typed_ast, *value).kind {
                TypedExprKind::ObjectLiteral { members, fields } => {
                    assert_eq!(*target_ty, e.ty);
                    Some((
                        members.clone(),
                        expr(typed_ast, *value).ty.clone(),
                        fields.len(),
                        e.ty.clone(),
                    ))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn a_literal_of_a_union_type_is_built_by_name_and_viewed_as_the_union() {
    // `{ z: 0, ...v }` of `{ z: number; kind: "a"; a: number } | …`: the
    // literal `{}` of a computed `z` and the spread, viewed as the union.
    let typed_ast = lowered(
        "type A = { kind: \"a\"; a: number };\ntype B = { kind: \"b\"; b: string };\n\
         function f(v: A | B): number { const o = { z: 0, ...v }; const p = { ...v }; return o.z; }\n\
         function main(): number { return 0; }",
    );
    let found = views(&typed_ast);
    assert_eq!(found.len(), 2, "{found:?}");
    let (members, literal_ty, fields, ty) = &found[0];
    assert!(is_empty_object(literal_ty));
    assert_eq!(*fields, 0);
    assert!(
        matches!(ty, Type::Union(members) if members.len() == 2),
        "{ty:?}"
    );
    assert!(matches!(
        members.as_slice(),
        [
            TypedObjectMember::Computed { key, .. },
            TypedObjectMember::Spread { by_name: false, .. }
        ] if matches!(&expr(&typed_ast, *key).kind, TypedExprKind::String(name) if name == "z")
    ));
    // A literal of spreads alone.
    assert!(matches!(
        found[1].0.as_slice(),
        [TypedObjectMember::Spread { by_name: false, .. }]
    ));
}

#[test]
fn a_spread_of_a_type_parameters_value_keeps_the_checkers_type() {
    // `{ ...t }` is `T` and `{ ...t, x: 1 }` TypeScript's `T & { x: number }`
    // (the parameter's refinement, O-50), of a bound of named fields (any
    // other is row `generic-spread`'s error, O-133, `copy_rules`).
    let typed_ast = lowered(
        "function clone<T extends { y: string }>(t: T): T { return { ...t }; }\n\
         function withX<T extends { y: string }>(t: T) { return { ...t, x: 1 }; }\n\
         function main(): number { return 0; }",
    );
    let found = views(&typed_ast);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].3, Type::TypeVar("T".to_string()));
    assert!(
        matches!(&found[1].3, Type::Refined { original, .. } if **original == Type::TypeVar("T".to_string())),
        "{:?}",
        found[1].3
    );
    assert!(
        found
            .iter()
            .all(|(_, literal_ty, fields, _)| is_empty_object(literal_ty) && *fields == 0)
    );
}

#[test]
fn a_spread_a_rule_rejects_has_no_refusal_beside_the_rules_error() {
    // The copy's type, which holds `Array`'s methods (CD-012) or is the
    // class's `this`, is one no tree has: the rule's error alone
    // (`copy_rules`). The literal's other members are lowered no further.
    for source in [
        "function f(xs: number[]): number { const o = { ...xs }; return o[0]; }\nfunction main(): number { return 0; }",
        "function f(xs: number[] | { a: number }): void { const o = { b: 1, ...xs }; }\nfunction main(): number { return 0; }",
        "class P { x = 1; m(): number { return 1; } c(): void { const o = { y: 1, ...this }; } }\nfunction main(): number { return 0; }",
        "class P { x = 1; }\nfunction f<T extends P>(v: T): void { const o = { ...v }; }\nfunction main(): number { return 0; }",
    ] {
        let found = messages(source);
        assert!(
            matches!(found.as_slice(), [one] if !one.starts_with("this compiler cannot lower")),
            "{source}\n{found:?}"
        );
    }
}

#[test]
fn spreads_of_large_inputs_lower_in_bounded_time() {
    // Each walk INT-032 adds is linear in what it reads: the spread type
    // of a wide interface (`spread_contribution`, once per spread), the
    // members of a literal built by name, and a union's spread, whose
    // literal is of a union as wide as the source's.
    let n = 2_000;
    let fields: String = (0..n)
        .map(|i| format!("  f{i}?: number;"))
        .collect::<Vec<_>>()
        .join("\n");
    let objects: Vec<String> = (0..200)
        .map(|i| format!("{{ k: {i}; v{i}: number }}"))
        .collect();
    let spreads: String = (0..n).map(|_| "...v, ").collect();
    let source = format!(
        "interface Wide {{\n{fields}\n}}\n\
         function w(p: Wide): number {{ const o = {{ ...p, ...p, z: 1 }}; return o.z; }}\n\
         function s(v: {{}}): number {{ const o = {{ {spreads}z: 1 }}; return o.z; }}\n\
         function u(v: {}): number {{ const o = {{ ...v, z: 1 }}; return o.z; }}\n\
         function main(): number {{ return 0; }}\n",
        objects.join(" | "),
    );
    let start = std::time::Instant::now();
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let elapsed = start.elapsed();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(views(&typed_ast).len(), 1);
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "lowered in {elapsed:?}"
    );
}

#[test]
fn a_spread_copies_the_fields_of_its_values_reduced_type() {
    // `checkObjectLiteral` spreads `getReducedType(t)`: `B & C` of
    // conflicting discriminants is `never`, so `A | (B & C)` spreads as
    // `A`, an interface whose spread type is an object type.
    let typed_ast = lowered(
        "interface A { a: number }\ntype B = { k: \"b\"; b: number };\ntype C = { k: \"c\" };\n\
         function f(v: A | (B & C)): number { const o = { ...v }; return o.a; }\n\
         function main(): number { return f({ a: 0 }); }",
    );
    let [(_, fields, ty)] = spread_literals(&typed_ast)[..] else {
        panic!("{:?}", spread_literals(&typed_ast));
    };
    assert_eq!(fields_of(ty), [("a".to_string(), false)]);
    assert_eq!(
        fields_of(source_layout(&fields[0])),
        [("a".to_string(), false)]
    );
}

#[test]
fn a_spread_of_a_generic_mapped_types_value_is_built_by_name() {
    // `Partial<T> & { x: number }` and `Pick<T, K> & { x: number }` are
    // generic (`isGenericObjectType`): their fields are found at run time, so
    // the literal is built by name as `{}`, viewed as the intersection
    // (I-613).
    let typed_ast = lowered(
        "function f<T>(p: Partial<T>) { const o = { ...p, x: 1 }; return o.x; }\n\
         function g<T, K extends keyof T>(p: Pick<T, K>) { const o = { x: 2, ...p }; return o.x; }\n\
         function main(): number { return 0; }",
    );
    let literals = spread_literals(&typed_ast);
    assert_eq!(literals.len(), 2, "{literals:?}");
    for (members, fields, _) in literals {
        assert!(fields.is_empty(), "{fields:?}");
        assert!(
            members
                .iter()
                .any(|m| matches!(m, TypedObjectMember::Computed { .. }))
        );
    }
    let views = views(&typed_ast);
    let types: Vec<String> = views.iter().map(|(_, _, _, ty)| ty.to_string()).collect();
    assert_eq!(
        types,
        ["Partial<T> & { x: number }", "{ x: number } & Pick<T, K>"]
    );
}
