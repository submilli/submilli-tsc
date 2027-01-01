//! Casts and assertions, through the API (INT-023, D-399): a cast is the
//! contract's `Cast` of the checker's type of the cast, with no check where
//! TypeScript's assignability proves it and the cast's type as its check
//! otherwise (rows `checked-as`, O-40); a cast to the operand's own type is
//! the operand, and so is `satisfies` (O-67); a target the run time cannot
//! test is refused (row `cast-erased`), as is a target whose interface test
//! does not know its type arguments (I-116); a write through a non-null
//! assertion writes what it asserts and reads through it (I-195), one
//! through a cast is an error (row `cast-write-target`). The
//! parity crate runs such programs through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/541_*.ts` to `551_*.ts`);
//! these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::time_limits::time_limit;
use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{InterfaceCarrier, TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{
    Diagnostic, ExprId, FieldNarrowingTest, FileId, PackageDeclaration, ScriptRequest, StmtId,
    Type, TypedAst,
};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The text of `source` from `start` to `end`.
fn text_at(source: &str, start: u32, end: u32) -> &str {
    &source[usize::try_from(start).unwrap()..usize::try_from(end).unwrap()]
}

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    at_texts(source, &diagnostics)
}

fn at_texts(source: &str, diagnostics: &[Diagnostic]) -> Vec<(String, String)> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            (
                text_at(source, diagnostic.span.start, diagnostic.span.end).to_string(),
                diagnostic.message.clone(),
            )
        })
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

fn ids(typed_ast: &TypedAst) -> Vec<ExprId> {
    (0..typed_ast.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .collect()
}

/// The `Cast`s of `source`, which must lower, in the order of their
/// spans: the cast's text, its target, and its check (`-` for none).
fn casts(source: &str) -> Vec<(String, String, String)> {
    let typed_ast = lowered(source);
    let mut found: Vec<(u32, (String, String, String))> = ids(&typed_ast)
        .into_iter()
        .filter_map(|id| {
            let typed = expr(&typed_ast, id);
            let TypedExprKind::Cast {
                target_ty, check, ..
            } = &typed.kind
            else {
                return None;
            };
            let check = check
                .as_deref()
                .map_or_else(|| "-".to_string(), ToString::to_string);
            Some((
                typed.span.start,
                (
                    text_at(source, typed.span.start, typed.span.end).to_string(),
                    target_ty.to_string(),
                    check,
                ),
            ))
        })
        .collect();
    found.sort_by_key(|(start, _)| *start);
    found.into_iter().map(|(_, cast)| cast).collect()
}

fn cast(text: &str, target: &str, check: &str) -> (String, String, String) {
    (text.to_string(), target.to_string(), check.to_string())
}

/// The expression `id` as a text of its form.
fn render(typed_ast: &TypedAst, id: ExprId) -> String {
    let typed = expr(typed_ast, id);
    let child = |id: ExprId| render(typed_ast, id);
    match &typed.kind {
        TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
        TypedExprKind::GlobalRef { name, .. } => name.name.clone(),
        TypedExprKind::Number(value) => value.to_string(),
        TypedExprKind::String(value) => format!("{value:?}"),
        TypedExprKind::FieldAccess { receiver, name, .. } => {
            format!("{}.{}", child(*receiver), name.name)
        }
        TypedExprKind::IndexAccess { receiver, index } => {
            format!("{}[{}]", child(*receiver), child(*index))
        }
        TypedExprKind::NonNullAssert { value } => format!("{}!", child(*value)),
        TypedExprKind::Binary { op, lhs, rhs } => {
            format!("({} {op:?} {})", child(*lhs), child(*rhs))
        }
        TypedExprKind::Cast {
            value,
            target_ty,
            check,
        } => match check {
            Some(_) => format!("({} as {target_ty}!)", child(*value)),
            None => format!("({} as {target_ty})", child(*value)),
        },
        TypedExprKind::Narrowed { inner, .. } => format!("narrowed {}", child(*inner)),
        TypedExprKind::Sequence { stmts, result } => {
            let stmts = stmts
                .iter()
                .map(|stmt| statement(typed_ast, *stmt))
                .collect::<Vec<_>>()
                .join("; ");
            format!("{{ {stmts}; }} {}", child(*result))
        }
        TypedExprKind::PostfixUnary { target, op } => match target {
            submilli_front_end::typed_ast::PostfixTarget::Local { ident, .. } => {
                format!("{}{op:?}", ident.name)
            }
            other => format!("{other:?} {op:?}"),
        },
        TypedExprKind::EffectThen { effect, result } => {
            format!("({}, {})", child(*effect), child(*result))
        }
        TypedExprKind::ArrayLiteral { elements, .. } => {
            let elements = elements
                .iter()
                .map(|element| match element {
                    submilli_front_end::typed_ast::TypedArrayElement::Value(value) => child(*value),
                    submilli_front_end::typed_ast::TypedArrayElement::Spread(value) => {
                        format!("...{}", child(*value))
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("[{elements}]")
        }
        TypedExprKind::TemplateObject { .. } => "template".to_string(),
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

fn statement(typed_ast: &TypedAst, id: StmtId) -> String {
    let value = |id: ExprId| render(typed_ast, id);
    match &typed_ast.try_stmt(id).unwrap().kind {
        TypedStmtKind::Const { name, value: v, .. } | TypedStmtKind::Let { name, value: v, .. } => {
            format!("const {} = {}", name.name, value(*v))
        }
        TypedStmtKind::Expr(v) => value(*v),
        TypedStmtKind::AssignLocal {
            ident, value: v, ..
        }
        | TypedStmtKind::AssignGlobal {
            ident, value: v, ..
        } => format!("{} = {}", ident.name, value(*v)),
        TypedStmtKind::AssignField {
            receiver,
            name,
            value: v,
            ..
        } => format!("{}.{} = {}", value(*receiver), name.name, value(*v)),
        TypedStmtKind::AssignIndex {
            receiver,
            index,
            value: v,
            ..
        } => format!("{}[{}] = {}", value(*receiver), value(*index), value(*v)),
        TypedStmtKind::Block(statements) => format!(
            "{{ {} }}",
            statements
                .iter()
                .map(|id| statement(typed_ast, *id))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        TypedStmtKind::Return(Some(v)) => format!("return {}", value(*v)),
        other => format!(
            "<{}>",
            format!("{other:?}").split([' ', '(', '{']).next().unwrap()
        ),
    }
}

/// The statements of the body of the function `name`, rendered.
fn body_of(typed_ast: &TypedAst, name: &str) -> Vec<String> {
    let function = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == name)
        .expect("the function");
    let TypedStmtKind::Block(statements) = &typed_ast.try_stmt(function.body).unwrap().kind else {
        panic!("a body");
    };
    statements
        .iter()
        .map(|id| statement(typed_ast, *id))
        .collect()
}

// ---------------------------------------------------------------------
// Casts
// ---------------------------------------------------------------------

#[test]
fn a_cast_the_types_prove_has_no_check_and_any_other_checks_its_type() {
    // TypeScript's assignability of the operand's type to the cast's
    // decides: an upcast (a literal to its primitive, an object to a type
    // of fewer fields, a value to a union that holds it, to `unknown`) is
    // the `Cast` of no check; a downcast (from `unknown`, from a union, to
    // a literal) checks the cast's type; a cast to the operand's own type
    // is the operand (no `Cast`); `<T>x` is `x as T`.
    let source = "type P = { x: number };\nfunction f(u: unknown, v: string | number, n: number, o: { x: number; y: number }): number {\n  const a = 1 as number;\n  const b = u as number;\n  const c = n as number;\n  const d = <string>u;\n  const e = o as P;\n  const g = v as number;\n  const h = n as number | string;\n  const i = n as unknown;\n  const j = v as \"k\";\n  return a + b + c + d.length + e.x + g + (typeof i === \"number\" ? 1 : 0) + j.length;\n}\n";
    assert_eq!(
        casts(source),
        [
            cast("1 as number", "number", "-"),
            cast("u as number", "number", "number"),
            cast("<string>u", "string", "string"),
            cast("o as P", "P", "-"),
            cast("v as number", "number", "number"),
            cast("n as number | string", "number | string", "-"),
            cast("n as unknown", "unknown", "-"),
            cast("v as \"k\"", "\"k\"", "\"k\""),
        ]
    );
    // Checker types that differ and lower alike (an alias and its object,
    // `Array<T>` and `T[]`): the value as it is, no `Cast`.
    let source = "function f(x: { a: number }, ys: number[]): number {\n  const a = x as { a: number };\n  const b = ys as Array<number>;\n  return a.a + b.length;\n}\n";
    assert_eq!(casts(source), []);
    // A generic function cast to its own type is the value.
    let source = "function ident<T>(x: T): T {\n  return x;\n}\nfunction f(): number {\n  const g = ident as typeof ident;\n  return g(1);\n}\n";
    assert_eq!(casts(source), []);
}

/// The check of a cast names each whole enum by its name over its
/// members' values, as upstream's `reduce_enums_to_members` gives it, so
/// that a failed cast names the enum (D-1059); the cast's own type keeps
/// the enum, and a union that holds one is tested as it is written.
#[test]
fn a_casts_check_names_an_enum_over_its_values() {
    let checks = |target: &str| {
        let source = format!(
            "enum C {{ A = \"a\", B = \"b\" }}\nenum N {{ X, Y }}\ntype Held = {{ c: C }};\nfunction f(u: unknown): void {{ u as {target}; }}"
        );
        let typed_ast = lowered(&source);
        ids(&typed_ast)
            .into_iter()
            .find_map(|id| match &expr(&typed_ast, id).kind {
                TypedExprKind::Cast {
                    target_ty,
                    check: Some(check),
                    ..
                } => Some((target_ty.clone(), (**check).clone())),
                _ => None,
            })
            .expect("a checked cast")
    };
    let named = |ty: &Type, values: &str| match ty {
        Type::Alias { name, ty, args, .. } => {
            assert!(args.is_empty());
            assert_eq!(ty.to_string(), values);
            name.clone()
        }
        other => panic!("no enum by its name: {other:?}"),
    };
    for (target, name, values) in [("C", "C", "\"a\" | \"b\""), ("N", "N", "0 | 1")] {
        let (ty, check) = checks(target);
        assert!(matches!(
            ty,
            Type::StringEnum { member: None, .. } | Type::NumberEnum { member: None, .. }
        ));
        assert_eq!(named(&check, values), name);
    }
    let (_, check) = checks("C[]");
    let Type::Array(element) = &check else {
        panic!("{check:?}");
    };
    assert_eq!(named(element, "\"a\" | \"b\""), "C");
    let (_, check) = checks("Held");
    let Type::Object { fields, .. } = check.peel() else {
        panic!("{check:?}");
    };
    assert_eq!(named(&fields["c"].ty, "\"a\" | \"b\""), "C");
    // Past the type limits (an array 510 deep of the enum's values is too
    // deep), the target as it is, which the validator holds it to as well.
    let deep = format!("C{}", "[]".repeat(510));
    let (ty, check) = checks(&deep);
    assert_eq!(ty, check);
    let (ty, check) = checks(&format!("C{}", "[]".repeat(500)));
    assert_ne!(ty, check);
    // A union names its own enum already; one inside a member of it is
    // named too.
    let (_, check) = checks("C | C[]");
    let Type::Union(members) = &check else {
        panic!("{check:?}");
    };
    assert!(
        members
            .iter()
            .any(|member| matches!(member, Type::StringEnum { member: None, .. }))
    );
    assert!(members.iter().any(|member| {
        matches!(member, Type::Array(element) if named(element, "\"a\" | \"b\"") == "C")
    }));
    // Of a member, or in a union, the target as it is.
    for target in ["C.A", "C | null", "string", "{ a: number }"] {
        let (ty, check) = checks(target);
        assert_eq!(ty, check, "{target}");
    }
}

#[test]
fn a_cast_only_another_rows_hook_rejects_has_no_check() {
    // (PRF-018's review, round 2.) What proves a cast in `submilli` mode
    // is TypeScript's assignability and the hooks of a method's parameters
    // and a callback's results (O-23, O-24) alone (D-919): a number at a
    // numeric enum (O-31) and a `{}` at `object` (O-26) stay TypeScript's
    // casts, of no check, as JavaScript returns their values.
    let source = "enum E {\n  A = 1,\n  B = 2,\n}\nenum F {\n  A = 1,\n  B = 4,\n}\nfunction f(n: number, o: {}): number {\n  const e = n as E;\n  const v = (F.A | F.B) as F;\n  const p = o as object;\n  return e + v + (p === null ? 0 : 1);\n}\n";
    assert_eq!(
        casts(source),
        [
            cast("n as E", "E", "-"),
            cast("(F.A | F.B) as F", "F", "-"),
            cast("o as object", "object", "-"),
        ]
    );
    // Nor does row `rest-and-overrides` (O-35) decide a proof: TypeScript's
    // answer stands.
    let source = "function f(g: (a?: number) => number): number {\n  const h = g as (...a: number[]) => number;\n  return h(1);\n}\n";
    assert_eq!(
        casts(source),
        [cast(
            "g as (...a: number[]) => number",
            "(...arg0: number[]) => number",
            "-"
        )]
    );
    // A cast TypeScript proves only by a method's parameters compared both
    // ways is no proof (O-23): one the run time checks, of a type it tests
    // only in part (row `cast-targets`).
    let source = "class Animal {\n  name = \"a\";\n}\nclass Dog extends Animal {\n  bark(): string {\n    return \"w\";\n  }\n}\ninterface Keeper {\n  keep(a: Animal): number;\n}\ninterface DogKeeper {\n  keep(d: Dog): number;\n}\nfunction f(k: DogKeeper): number {\n  const a = k as Keeper;\n  return a.keep(new Animal());\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>(),
        [common::untested_cast("Keeper").as_str()],
        "{source}"
    );
    // A method of the same parameters is a proof: the cast is of no check.
    let source = source
        .replace("keep(a: Animal)", "keep(a: Dog)")
        .replace("a.keep(new Animal())", "a.keep(new Dog())");
    assert_eq!(casts(&source), [cast("k as Keeper", "Keeper", "-")]);
    // So a method called through a cast takes the cast's parameters by
    // TypeScript's assignability and those rows alone: a number where it
    // takes an enum (O-31) is TypeScript's call, which lowers.
    let source = "enum E {\n  A = 1,\n}\nclass C {\n  static n(x: E): number {\n    return x;\n  }\n}\ninterface I {\n  m(x: number): number;\n}\nfunction main(): number {\n  return (C.n as I[\"m\"])(3);\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
}

#[test]
fn a_cast_of_a_value_whose_type_says_nothing_of_its_members_is_tested() {
    // (INT-491, D-1892.) TypeScript's assignability takes a type of no known
    // member at one whose members are all optional, and proves nothing of the
    // value: the cast is tested, as that of an `unknown` is.
    let declarations =
        "type W = { s?: string };\ninterface E {}\nclass C {}\ntype Box<X> = { readonly v: X };\n";
    let cast_of = |generics: &str, source: &str, target: &str| {
        let source =
            format!("{declarations}function f{generics}(v: {source}): void {{ v as {target}; }}\n");
        casts(&source)
    };
    for (generics, source, target) in [
        ("", "unknown", "W"),
        ("", "object", "W"),
        ("", "{}", "W"),
        ("", "Object", "W"),
        ("", "E", "W"),
        ("", "C", "W"),
        ("<T extends object>", "T", "W"),
        ("<T extends {}>", "T", "W"),
        ("<T, U extends T & object>", "U", "W"),
        ("<T>", "T & {}", "W"),
        ("", "object | W", "W"),
        ("", "object | undefined", "W | undefined"),
        // A mapped type of optional members, two types at once, and a record.
        ("", "object", "Partial<{ s: string }>"),
        ("", "object", "W & { t?: number }"),
        ("", "object", "{ t?: number } | W"),
        ("", "{}", "Record<string, number>"),
        ("", "{}", "Partial<Record<string, number>>"),
        // A member that every object has, beside one that none declares.
        ("", "object", "{ toString(): string; s?: string }"),
        // An index signature of another type than the member's.
        ("", "Record<string, unknown>", "W"),
        ("", "Record<string, number>", "W"),
        ("<T extends Record<string, unknown>>", "T", "W"),
        // One of numbers, or of names of a form, says nothing of the name.
        ("", "{ readonly [index: number]: unknown }", "W"),
        ("", "{ readonly [index: number]: string }", "W"),
        ("", "{ [name: `x-${string}`]: string }", "W"),
        // Wherever the pair is.
        ("", "{ a: object }", "{ a: W }"),
        ("", "object[]", "W[]"),
        ("", "[number, object]", "[number, W]"),
        ("", "Record<string, object>", "Record<string, W>"),
        ("", "Map<string, object>", "Map<string, W>"),
        ("", "Box<object>", "Box<W>"),
    ] {
        // (`toString(): string` is a method: refused, as an `unknown`'s is.)
        if target.contains("toString") {
            let source = format!("function f(v: {source}): void {{ v as {target}; }}\n");
            let found = located(&source);
            assert_eq!(found.len(), 1, "{found:#?}");
            assert!(found[0].1.ends_with("cannot be checked at run time"));
            continue;
        }
        let found = cast_of(generics, source, target);
        assert_eq!(found.len(), 1, "{source} as {target}: {found:#?}");
        assert_eq!(found[0].1, found[0].2, "{source} as {target}");
    }
}

#[test]
fn a_cast_that_the_source_declares_the_members_of_has_no_test() {
    // (INT-491, D-1892.) What the source declares proves the cast: the member,
    // an index signature of its type, or a literal written there, which has the
    // members it lists and no other.
    let declarations = "type W = { s?: string };\ntype H = { a?: number; on?: () => void };\ntype D = { a: number; on?: () => void };\n";
    for (parameters, source, target) in [
        ("v: { s: string }", "v", "W"),
        ("v: { s?: \"a\"; t: number }", "v", "W"),
        ("v: Record<string, string>", "v", "W"),
        ("v: Record<string, unknown>", "v", "{ s?: unknown }"),
        ("v: { a: { s: string } }[]", "v", "{ a: W }[]"),
        ("v: object", "v", "{}"),
        ("v: {}", "v", "object"),
        ("v: object", "v", "unknown"),
        ("", "{}", "H"),
        ("", "{}", "H | undefined"),
        ("", "{}", "Partial<H>"),
        ("", "{}", "Record<string, () => void>"),
        ("", "{ h: {} }", "{ h: H }"),
        ("c: boolean", "(c ? {} : { a: 1 })", "H"),
        ("c: boolean", "{ ...(c ? { a: 1 } : {}) }", "H"),
        ("k: string", "{ [k]: 1 }", "{ a?: number }"),
        ("k: string", "{ [k]: {} }", "Record<string, H>"),
        ("", "({} as const)", "H"),
        ("c: boolean", "(String(c), {})", "H"),
        (
            "c: boolean",
            "(c ? { h: {} } : { h: { a: 1 } })",
            "{ h: H }",
        ),
        (
            "c: boolean",
            "(c ? { h: {} } : { h: undefined })",
            "{ h?: H }",
        ),
        ("", "[{ h: {} }, { h: {} }]", "{ h: H }[]"),
        ("", "[[{}], [{ a: 1 }], []]", "H[][]"),
        ("d: { h: {} }", "{ ...d, h: {} }", "{ h: H }"),
        ("d: { g: number }", "{ h: {}, ...d }", "{ h: H }"),
        ("v: {}", "[{}, v]", "[H, {}]"),
        ("s: Set<D>", "[{}, ...s]", "H[]"),
        ("m: Map<string, D>", "[...m.values(), {}]", "H[]"),
        ("s: string", "[...s, {}]", "(string | H)[]"),
        (
            "i: { h: D } & { n: number }",
            "[{ h: {}, n: 1 }, i]",
            "{ h: H; n: number }[]",
        ),
        ("c: boolean", "(c && {})", "H | false"),
        ("t: D | undefined", "(t || {})", "H"),
        ("t: H | undefined", "(t ?? ({} satisfies H))", "H | {}"),
        ("", "[{}, {}, { a: 1 }]", "H[]"),
        ("", "{}!", "H"),
        ("", "(() => ({}))", "() => H"),
        (
            "c: boolean",
            "(() => { if (c) { return {}; } return { a: 1 }; })",
            "() => H",
        ),
        ("", "(function () { return {}; })", "() => H"),
        ("", "{ m() { return {}; } }", "{ m(): H }"),
        // A mapped type over a type parameter is TypeScript's still (O-610).
        ("v: object", "v", "Partial<T>"),
    ] {
        let source = format!(
            "{declarations}function f<T>({parameters}): void {{ ({source}) as {target}; }}\n"
        );
        let found = casts(&source);
        assert_eq!(found.len(), 1, "{source}: {found:#?}");
        assert_eq!(found[0].2, "-", "{source}");
    }
}

#[test]
fn a_cast_to_a_member_that_the_source_does_not_declare_is_tested() {
    // (Row `cast-adds-optional-member`, O-992; PRF-396.) A type that declares some
    // member says nothing of another: its value may hold one of any type.
    let declarations = "type V = { a: number };\ntype W = { a: number; s?: string };\ntype X = { readonly b: V };\ntype Y = { readonly b: W };\ninterface I { a: number }\ninterface J extends I { s?: string }\nclass C { a = 1; private p = 1; m(): void {} }\nclass Box<T> { constructor(readonly v: T) {} }\ntype U = { k: \"a\" } | { k: \"b\" };\ntype T = { k: \"a\"; n?: number } | { k: \"b\"; t?: string };\n";
    for (parameters, source, target) in [
        ("v: V", "v", "W"),
        ("v: V", "v", "Record<string, number>"),
        ("v: V", "v", "Partial<{ a: number; s: string }>"),
        ("v: V", "v", "{ s?: string }"),
        ("v: V", "v", "V & { s?: string }"),
        ("v: V", "v", "W | { b: string }"),
        ("v: V", "v", "{ a: number; [index: number]: string }"),
        ("v: V", "v", "{ a: number; [name: `x-${string}`]: string }"),
        ("v: V | undefined", "v", "W | undefined"),
        ("v: V & { b: number }", "v", "W"),
        ("v: I", "v", "J"),
        ("v: C", "v", "W"),
        ("v: Error", "v", "Error & { code?: string }"),
        ("v: U", "v", "T"),
        ("v: readonly V[]", "v", "readonly W[]"),
        ("v: [V, number]", "v", "[W, number]"),
        ("v: Record<string, V>", "v", "Record<string, W>"),
        ("v: Map<string, V>", "v", "Map<string, W>"),
        ("v: Box<V>", "v", "Box<W>"),
        ("v: X", "v", "Y"),
        ("v: P", "v", "W"),
        // An index signature of another name says nothing of it either.
        ("v: { a: number; [index: number]: string }", "v", "W"),
        // A copy of a value, or a literal beside one that TypeScript makes of one
        // type with it, at the cast or deeper.
        ("v: V", "{ ...v }", "W"),
        ("v: V", "{ ...v, a: 2 }", "W"),
        ("v: V", "{ b: 1, ...v }", "W"),
        ("v: C, c: boolean", "{ ...(c ? { a: 1 } : v) }", "W"),
        ("v: V", "{ ...{ ...v } }", "W"),
        ("v: V, c: boolean", "{ ...(c ? { a: 1 } : v) }", "W"),
        ("v: V, c: boolean", "(c ? { a: 1 } : v)", "W"),
        ("v: V, c: boolean", "(c ? v : { a: 1 })", "W"),
        ("v: V | undefined", "(v ?? { a: 1 })", "W"),
        ("v: V", "[{ a: 1 }, v]", "W[]"),
        ("v: V", "[{ b: { a: 1 } }, { b: v }]", "Y[]"),
        ("v: V", "[{ a: 1 }, v]", "Record<string, number>[]"),
        // A call may give its literal more.
        ("v: V", "Object.assign({ a: 1 }, v)", "W"),
    ] {
        let source = format!(
            "{declarations}function f<P extends V>({parameters}): void {{ ({source}) as {target}; }}\n"
        );
        let found = casts(&source);
        assert_eq!(found.len(), 1, "{source}: {found:#?}");
        assert_ne!(found[0].2, "-", "{source}");
    }
}

#[test]
fn a_cast_that_adds_members_is_no_error_but_where_no_test_tells_its_type() {
    // (Row `cast-adds-optional-member`, PRF-396.) In `pin` mode TypeScript takes
    // each; in `submilli` mode one of a function alone is an error.
    let source = "type V = { a: number };\nfunction f(v: V): void {\n  v as { a: number; s?: string };\n  v as Record<string, number>;\n  v as V & { on?: () => void };\n}\n";
    let [prelude, host, _] = common::runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let request = ScriptRequest::new(&prelude, &host);
    let pin = submilli_tsc::oracle::check_pin_structured(source, &request).unwrap();
    assert!(pin.is_empty(), "{pin:#?}");
    let submilli = submilli_tsc::oracle::check_submilli(source, &request)
        .unwrap()
        .unwrap();
    let found: Vec<(String, &str)> = submilli
        .iter()
        .map(|one| {
            let text = text_at(source, one.span.start, one.span.end);
            (one.code.to_string(), text)
        })
        .collect();
    assert_eq!(
        found,
        [("STC0086".to_string(), "v as V & { on?: () => void }")]
    );
}

#[test]
fn a_cast_that_adds_nothing_a_value_may_break_has_no_test() {
    // (Row `cast-adds-optional-member`, O-992; PRF-396.) A literal written in the
    // cast has the members it lists and no other; any value is an `unknown`; and a
    // primitive has its type's members alone.
    let declarations = "type V = { a: number };\ntype W = { a: number; s?: string };\ntype H = { a: number; on?: () => void };\n";
    for (parameters, source, target) in [
        ("", "{ a: 1 }", "W"),
        ("", "{ a: 1 }", "H"),
        ("", "{ a: 1 }", "Record<string, number>"),
        ("", "{ a: 1 } as const", "H"),
        ("", "{ a: 1 } satisfies V", "H"),
        ("c: boolean", "(c ? { a: 1 } : { a: 2 })", "H"),
        ("c: boolean", "{ ...(c ? { a: 1 } : { a: 2 }) }", "H"),
        ("c: boolean", "{ a: 1, ...(c && { b: 1 }) }", "H"),
        ("", "[{ a: 1 }, { a: 2 }]", "H[]"),
        ("", "{ h: { a: 1 } }", "{ h: H }"),
        ("", "() => ({ a: 1 })", "() => H"),
        ("n: number", "{ a: 1, [n]: 2 }", "H"),
        // Beside a value of another type, which keeps its own.
        ("v: { b: number }", "[{ a: 1 }, v]", "(H | { b: number })[]"),
        (
            "v: { a: number; b: number }",
            "[{ a: 1 }, v].length",
            "number",
        ),
        ("v: H", "(v ?? { a: 1 })", "H"),
        ("v: H", "{ ...v, a: 1 }", "H"),
        ("v: H, c: boolean", "{ ...(c ? { a: 1 } : v) }", "H"),
        ("v: V", "{ ...v, on: undefined }", "H"),
        // What the source declares.
        ("v: V", "v", "{ readonly a?: number }"),
        ("v: { a: number; on: () => void }", "v", "H"),
        ("v: { a: number } & { s: string }", "v", "W"),
        ("v: W", "v", "V"),
        (
            "v: { a: number; [name: string]: number }",
            "v",
            "{ a: number; b?: number }",
        ),
        // Any value.
        ("v: V", "v", "{ a: number; s?: unknown }"),
        ("v: V", "v", "Record<string, unknown>"),
        (
            "v: V & { on: () => void }",
            "v",
            "{ on: () => void; s?: unknown }",
        ),
        // A primitive.
        ("v: string", "v", "string & { on?: () => void }"),
        ("v: string", "v", "{ length: number; s?: string }"),
    ] {
        assert_proven(declarations, parameters, source, target);
    }
    // An array's elements are asked as any others are.
    let found = casts(&format!(
        "{declarations}function f(v: V): void {{ [v] as W[] & {{ tag?: string }}; }}\n"
    ));
    assert_ne!(found[0].2, "-", "{found:#?}");
}

#[test]
fn a_cast_that_adds_members_to_a_function_or_an_array_written_there_has_no_test() {
    // (As above, PRF-396.)
    let declarations = "type V = { a: number };\ntype H = { a: number; on?: () => void };\ninterface L extends Array<number> { on?: () => void }\ntype F = { on?: () => void };\ninterface R<T> { x: T; n?: R<T[]>; get(): R<{ y: T }> }\ntype G = (() => number) & { tag?: string };\n";
    for (parameters, source, target) in [
        ("", "(x: number) => x", "((x: number) => number) & F"),
        ("", "function () {}", "(() => void) & F"),
        ("", "[1, 2]", "number[] & F"),
        ("", "[1, 2]", "number[] & { s?: string } | undefined"),
        ("v: V", "[v]", "V[] & F"),
        ("", "[1] satisfies number[]", "number[] & F"),
        ("c: boolean", "(c ? [1] : ([2]))", "number[] & F"),
        ("", "[1, \"a\"]", "[number, string] & F"),
        ("", "[1]", "readonly number[] & F"),
        ("", "[]", "number[] & F"),
        ("", "[...[1]]", "number[] & F"),
        ("", "[[1], [2]]", "number[][] & F"),
        ("", "[1]", "(number[] & F) | (string[] & { s?: string })"),
        // Held by another literal, beside one, or given by a function.
        ("", "{ m: [1] }", "{ m: number[] & F }"),
        ("", "{ ...{ m: [1] } }", "{ m: number[] & F }"),
        ("", "[[1], [2]]", "(number[] & F)[]"),
        ("", "[1] as const", "readonly number[] & F"),
        ("v: V", "{ v, m: [...[1]] }", "{ v: V; m: number[] & F }"),
        ("c: boolean", "(c && [1])", "(number[] & F) | false"),
        ("xs: number[] & F", "[[1], xs]", "(number[] & F)[]"),
        (
            "xs: string[]",
            "{ m: [1], xs }",
            "{ m: number[] & F; xs: string[] }",
        ),
        ("v: V", "{ v, m: [v] }", "{ v: V; m: V[] & F }"),
        ("g: G | undefined", "(g ?? (() => 1))", "G"),
        ("g: G", "[() => 1, g]", "G[]"),
        (
            "g: (() => H) | undefined",
            "(g ?? (() => ({ a: 1 })))",
            "() => H",
        ),
        ("", "() => [1]", "() => number[] & F"),
        // An array literal that is no part of the cast's value, or that a function
        // returns beside a value that holds no array.
        (
            "v: V",
            "{ m: [1], n: [2].join(), v }",
            "{ m: number[] & F; n: string; v: V }",
        ),
        (
            "k: (x: number[]) => V",
            "{ m: [1], v: k([1, 2]) }",
            "{ m: number[] & F; v: V }",
        ),
        (
            "i: number",
            "{ m: [1], k: [5, 6][i] }",
            "{ m: L; k: number | undefined }",
        ),
        ("n: number, xs: L", "([1, 2].includes(n) ? [1] : xs)", "L"),
        (
            "v: V",
            "{ g: () => [1], v }",
            "{ g: () => number[] & F; v: V }",
        ),
        ("", "(x: V) => [x.a]", "(x: V) => number[] & F"),
        ("n: number", "(n++, [1])", "number[] & F"),
        // Beside a type whose methods give ever more types.
        (
            "v: Set<number>",
            "{ m: [1], v }",
            "{ m: number[] & F; v: Set<number> }",
        ),
        ("v: Set<number>", "[...v]", "number[] & F"),
        (
            "v: unknown",
            "{ m: () => [1], v }",
            "{ m: () => number[] & F; v: unknown }",
        ),
        (
            "",
            "{ m: [1], v: new Set([2]) }",
            "{ m: number[] & F; v: Set<number> }",
        ),
        (
            "v: R<number>",
            "{ m: [1], v }",
            "{ m: number[] & F; v: R<number> }",
        ),
        (
            "",
            "{ m(n: number) { return [n]; } }",
            "{ m(n: number): number[] & F }",
        ),
        ("", "{ m() { return 1; } }", "{ m: (() => number) & F }"),
        ("", "[1]", "{ length: number; on?: () => void }"),
        ("", "[1]", "L"),
        ("", "{ m: [1] }", "{ m: L }"),
    ] {
        assert_proven(declarations, parameters, source, target);
    }
}

/// Asserts that no cast of `source`, of the `parameters`, to `target` has a test.
fn assert_proven(declarations: &str, parameters: &str, source: &str, target: &str) {
    let source =
        format!("{declarations}function f({parameters}): void {{ ({source}) as {target}; }}\n");
    for (text, _, check) in casts(&source) {
        assert_eq!(check, "-", "{text} of {source}");
    }
}

#[test]
fn a_cast_that_adds_a_function_to_what_the_source_declares_is_refused() {
    // (Rows `cast-adds-optional-member` and `cast-targets`; PRF-396.) No run-time
    // test tells a function, in the member the cast adds or beside it.
    let declarations = "type B = { a: number };\ntype W = { a: number; s?: string };\ninterface S { area(): number }\n";
    for (source, target) in [
        ("B", "B & { onDone?: () => void }"),
        ("B", "{ a: number; on?: () => void }"),
        ("S", "S & { name?: string }"),
        ("() => void", "(() => void) & { tag?: string }"),
        ("() => B", "() => W"),
        // A function of a `W` is not one of a `B`.
        ("(w: W) => string", "(b: B) => string"),
    ] {
        let source = format!("{declarations}function f(v: {source}): void {{ v as {target}; }}\n");
        assert_untested(&source);
    }
}

#[test]
fn a_cast_that_adds_a_member_to_a_value_beside_a_literal_or_held_is_refused() {
    // (As above, PRF-396.)
    // A function beside an arrow, whose type TypeScript drops for the arrow's with
    // the members that it has, or that its result has; an array beside an array
    // literal; a literal that a variable holds or a call is given; a type over an
    // array, whose methods no test tells; and a method called through such a cast.
    let declarations = "type B = { a: number };\ntype W = { a: number; s?: string };\ntype D = { a: number; b: number };\ntype H = { a: number; on?: () => void };\ntype F = { on?: () => void };\ntype T = (() => number) & { tag?: string };\ninterface L extends Array<number> { tag?: string }\ntype Pair = [number, string];\ninterface P extends Pair { tag?: string }\nclass A { h(w: W): number { return w.a; } }\n";
    for (parameters, cast) in [
        ("c: boolean, g: () => number", "(c ? () => 1 : g) as T"),
        (
            "c: boolean, g: (() => number) & { tag: number }",
            "(c ? () => 1 : g) as T",
        ),
        ("g: (() => number) & { tag: number }", "[() => 1, g] as T[]"),
        (
            "g: (() => D) | undefined",
            "(g ?? (() => ({ a: 1 }))) as () => W",
        ),
        (
            "c: boolean, v: D",
            "(c ? () => ({ a: 1 }) : () => v) as () => W",
        ),
        ("v: D", "[() => ({ a: 1 }), () => v] as (() => W)[]"),
        (
            "v: D",
            "[{ m: () => ({ a: 1 }) }, { m: () => v }] as { m: () => W }[]",
        ),
        (
            "g: (() => D) | undefined",
            "({ m: g ?? (() => ({ a: 1 })) }) as { m: () => W }",
        ),
        ("v: D", "[() => ({}), () => v] as (() => { s?: string })[]"),
        ("c: boolean, xs: number[]", "(c ? [1] : xs) as number[] & F"),
        ("xs: number[] | undefined", "(xs ?? [1]) as number[] & F"),
        (
            "c: boolean, xs: number[] & { tag: 1 }",
            "(c ? [1] : xs) as number[] & F",
        ),
        ("xs: number[]", "[[1], xs] as (number[] & F)[]"),
        ("xs: number[]", "[[1], ...[xs]] as (number[] & F)[]"),
        (
            "xs: number[]",
            "({ m: [1], n: xs }) as { m: number[] & F; n: number[] & F }",
        ),
        (
            "c: boolean, xs: number[]",
            "(c ? { m: [1], n: [2] } : { m: [3], n: xs }) as { m: number[]; n: number[] & F }",
        ),
        (
            "xs: number[]",
            "[{ m: xs, n: [] }, { m: [1], n: [1, 2] }] as { m: number[] & F; n: number[] }[]",
        ),
        ("xs: number[]", "(() => xs) as () => number[] & F"),
        ("n: number, xs: number[]", "(n++, xs) as number[] & F"),
        (
            "xs: number[]",
            "({ m: [1], n: [[1], xs][0] }) as { m: number[]; n: number[] & F }",
        ),
        (
            "xs: number[]",
            "({ m: () => [1], xs }) as { m: () => number[]; xs: number[] & F }",
        ),
        (
            "o: { get(): number[] }",
            "({ m: () => [1], o }) as { m: () => number[]; o: { get(): number[] & F } }",
        ),
        (
            "",
            "((x: { length: number; on?: () => void }) => [1]) as (x: number[]) => number[]",
        ),
        (
            "c: boolean, xs: number[]",
            "(c ? () => [1] : () => xs) as () => number[] & F",
        ),
        ("xs: number[] & { q: number }", "xs as number[] & F"),
        (
            "xs: number[] & { q: number }",
            "(() => xs) as () => number[] & F",
        ),
        ("c: boolean, p: Pair", "(c ? () => p : () => p) as () => P"),
        (
            "c: boolean, xs: number[][]",
            "({ m: () => [1], n: xs }) as { m: () => number[] & F; n: number[][] }",
        ),
        (
            "xs: number[]",
            "({ m: [1], g: () => xs }) as { m: number[]; g: () => number[] & F }",
        ),
        (
            "",
            "((xs: number[] & { on: number }) => [1]) as (xs: number[]) => number[]",
        ),
        ("xs: number[]", "xs as L"),
        ("p: Pair", "p as P"),
        ("", "new Map([[\"k\", { a: 1 }]]) as Map<string, H>"),
        ("", "[1].map((a) => ({ a })) as H[]"),
        ("o: A, b: B", "(o.h as (b: B) => number)(b)"),
    ] {
        assert_untested(&format!(
            "{declarations}function f({parameters}): void {{ {cast}; }}\n"
        ));
    }
    assert_untested(&format!(
        "{declarations}function f(): void {{ const o = {{ a: 1 }}; o as H; }}\n"
    ));
}

#[test]
fn a_refused_cast_names_the_member_that_its_source_leaves_out() {
    // (PRF-396.) TypeScript takes the cast, so the note says what it leaves open.
    let note_of = |source: &str| {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:#?}");
        format!("{:?}", diagnostics[0])
    };
    for (source, target, holder, name) in [
        ("B", "B & { onDone?: () => void }", "B", "onDone"),
        ("S", "S & { name?: string }", "S", "name"),
        ("() => B", "() => B & { s?: string }", "B", "s"),
        (
            "(w: B & { s?: string }) => void",
            "(b: B) => void",
            "B",
            "s",
        ),
        (
            "Map<string, B>",
            "Map<string, B & { onDone?: () => void }>",
            "B",
            "onDone",
        ),
    ] {
        let note = note_of(&format!(
            "type B = {{ a: number }};\ninterface S {{ area(): number }}\nfunction f(v: {source}): void {{ v as {target}; }}\n"
        ));
        let expected = format!("`{holder}` does not declare `{name}`");
        assert!(note.contains(&expected), "{note}");
    }
    let note = note_of("function f(v: unknown): void { v as () => void; }\n");
    assert!(!note.contains("does not declare"), "{note}");
}

/// Asserts that the one error of `source` is that of a cast that no run-time test
/// tells.
fn assert_untested(source: &str) {
    let found = located(source);
    assert_eq!(found.len(), 1, "{source}: {found:#?}");
    assert!(
        found[0].1.ends_with("cannot be checked at run time"),
        "{source}: {found:#?}"
    );
}

#[test]
fn an_array_read_from_a_literal_or_given_by_a_call_is_no_literal_of_the_cast() {
    // (PRF-396.) TypeScript marks the type of an array literal, and a call widens it.
    for given in [
        "one(c ? [1] : xs)",
        "same(c ? [1] : xs)",
        "[[1], xs].at(0)!",
        "[[1], xs].map((x) => x)[0]!",
        "new Map([[\"k\", c ? [1] : xs]]).get(\"k\")!",
        "(q = c ? [1] : xs)",
        "Object.assign(c ? [1] : xs, {})",
        "[c ? [1] : xs].concat([])[0]!",
    ] {
        assert_untested(&format!(
            "function one<T>(x: T): T {{ return x; }}\nfunction same<const T>(x: T): T {{ return x; }}\nfunction f(c: boolean, xs: number[], q: number[]): void {{ ({{ m: [1], n: {given} }}) as {{ m: number[]; n: number[] & {{ on?: () => void }} }}; }}\n"
        ));
    }
}

#[test]
fn a_cast_of_an_array_literal_beside_an_error_is_no_error_of_its_own() {
    // (PRF-396.) The fixed program's cast is proven by what the literal lists.
    let source = "const f = (x) => x;\nfunction g(): void { [1, 2] as number[] & { on?: (y: number) => void; p?: typeof f }; }\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].1.contains("implicitly has an 'any' type"),
        "{found:#?}"
    );
    // Nor does the `any` of an error hold an array of its own.
    let source = "function g(a = b, b = a) { return ({ m: () => [1], a, b }) as { m: () => number[] & { on?: () => void }; a: unknown; b: unknown }; }\n";
    for (_, message) in located(source) {
        assert!(!message.contains("cannot be checked"), "{message}");
    }
}

#[test]
fn a_cast_of_a_literal_beside_a_value_of_no_known_member_is_tested() {
    // (INT-491, D-1892.)
    let declarations = "type W = { s?: string };\n";
    // The same literal kept by a variable, or a copy of a value of no known
    // member, is of a value that may hold more.
    for body in [
        "let o = {}; o = v; o as W;",
        "const o = {}; Object.assign(o, v); o as W;",
        "({ ...v }) as W;",
        "({ ...(c ? {} : v) }) as W;",
        "({ ...{ ...v } }) as W;",
        "({ ...r }) as W;",
        "(c ? {} : v) as W;",
        // The literal's type is that of the union, `v`'s being the same to
        // TypeScript.
        "(v || {}) as W;",
        "(v ?? {}) as W;",
        "((c ? {} : (v || {}))) as W;",
        "({ ...(v || {}) }) as W;",
        "(t ?? {}) as W;",
        "(b || {}) as W;",
        "let x; if (c) { x = v; } else { x = {}; } x as W;",
        // An assignment's variable holds the literal too.
        "let o; (o = {}) as W;",
        // A name that may be the member's.
        "({ [k]: 7 }) as W;",
        "({ [k]: v }) as W;",
    ] {
        let source = format!(
            "{declarations}function f<T, B extends {{}}>(v: {{}}, r: Record<string, unknown>, c: boolean, t: T, b: B, k: string): void {{ {body} }}\n"
        );
        let found = casts(&source);
        assert_eq!(found.len(), 1, "{source}: {found:#?}");
        assert_eq!(found[0].2, "W", "{source}");
    }
    for (expression, target) in [
        ("{ a: v || {} }", "{ a: W }"),
        ("[{}, v]", "W[]"),
        ("[{}, ...vs]", "W[]"),
        ("[...[{}], v]", "W[]"),
        // Beside it at the same path, whichever of the two is written first.
        ("(c ? { m: {} } : { m: v })", "{ m: W }"),
        ("(c ? { m: v } : { m: {} })", "{ m: W }"),
        ("[{ m: {} }, { m: v }]", "{ m: W }[]"),
        ("[{ m: {} }, ...[{ m: v }]]", "{ m: W }[]"),
        ("[[{}], [v]]", "W[][]"),
        ("(c ? [{}] : [v])", "W[]"),
        ("[...(c ? [{}] : [v])]", "W[]"),
        ("(o ?? [{}])", "W[]"),
        ("[{}, ...s]", "W[]"),
        ("{ m: {}, ...d }", "{ m: W }"),
        ("[{ m: {}, n: 1 }, i]", "{ m: W; n: number }[]"),
        ("{ m: v, ...(c ? { m: {} } : {}) }", "{ m: W }"),
        ("{ [k]: {}, a: v }", "Record<string, W>"),
        ("(c ? { [k]: {} } : { a: v })", "Record<string, W>"),
    ] {
        let source = format!(
            "{declarations}function f(v: {{}}, vs: {{}}[], c: boolean, o: {{}}[] | undefined, s: Set<{{}}>, d: {{ m?: {{}} }}, i: {{ m: {{}} }} & {{ n: number }}, k: string): void {{ ({expression}) as {target}; }}\n"
        );
        let found = casts(&source);
        assert_eq!(found.len(), 1, "{source}: {found:#?}");
        assert_eq!(found[0].1, found[0].2, "{source}");
    }
    // A function whose results are not all its own literals is of a type that
    // no run-time test tells (row `cast-targets`).
    for function in [
        "() => v || {}",
        "() => { if (c) { return v; } return {}; }",
        "() => { const o = {}; return o; }",
        "(o = {}) => o",
        "c ? () => ({}) : () => v",
    ] {
        let source = format!(
            "{declarations}function f(v: {{}}, c: boolean): void {{ ({function}) as () => W; }}\n"
        );
        assert_eq!(
            located(&source)
                .into_iter()
                .map(|(_, message)| message)
                .collect::<Vec<_>>(),
            [common::untested_cast("() => W")],
            "{source}"
        );
    }
}

#[test]
fn a_cast_that_gives_a_parameter_or_an_erased_type_nothing_is_known_of_is_refused() {
    // (INT-491, D-1892.) A function's parameters relate the other way: one of
    // a `W` is not one of an `object`, whose `s` may be anything, and no test
    // tells a function (row `cast-targets`). A type that the run erases is
    // refused as the cast of an `unknown` is (row `cast-erased`).
    let declarations = "type W = { s?: string };\ninterface Box<X> { v?: X }\ninterface Store<X> { get(): X; set(v: X): void }\n";
    for (source, target) in [
        ("(p: W) => string", "(p: object) => string"),
        ("(p: W) => string", "(p: {}) => string"),
        ("(p: W) => string", "(p: Record<string, unknown>) => string"),
        ("Store<W>", "Store<object>"),
    ] {
        let source = format!("{declarations}function f(v: {source}): void {{ v as {target}; }}\n");
        let found = located(&source);
        assert_eq!(found.len(), 1, "{source}: {found:#?}");
        assert_eq!(found[0].1, common::untested_cast(target), "{source}");
    }
    let refusals = |ty: &str, target: &str| {
        let source = format!("{declarations}function f<T>(v: {ty}): void {{ v as {target}; }}\n");
        let found = located(&source);
        assert_eq!(found.len(), 1, "{source}: {found:#?}");
        found[0].1.clone()
    };
    for target in ["{ v?: Partial<T> }", "{ k?: keyof T }", "Box<T>"] {
        assert_eq!(refusals("object", target), refusals("unknown", target));
    }
}

#[test]
fn a_cast_of_an_object_to_a_callable_member_is_refused_as_that_of_an_unknown() {
    // (INT-491, D-1892; row `cast-targets`.) What no run-time test tells is
    // refused with the row's help, whichever of the two the value is.
    let refusal = |ty: &str| {
        let source = format!(
            "type H = {{ a?: number; on?: () => void }};\nfunction f(v: {ty}): void {{ v as H; }}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(
            at_texts(&source, &diagnostics),
            [("v as H".to_string(), common::untested_cast("H"))]
        );
        diagnostics[0].help.clone()
    };
    let of_unknown = refusal("unknown");
    assert!(
        of_unknown[0].contains("row `cast-targets`"),
        "{of_unknown:#?}"
    );
    for ty in ["object", "{}", "Record<string, unknown>"] {
        assert_eq!(refusal(ty), of_unknown, "{ty}");
    }
}

#[test]
fn a_cast_of_a_member_or_an_empty_object_is_tested_as_the_members_own() {
    // (INT-491, D-1893.) `(x ?? {}) as T` of an `unknown` member is tested, as
    // `x as T` is; parity `1467` holds the text of its `TypeError`.
    for target in ["Record<string, number>", "{ s?: number }"] {
        for operand in ["w[\"b\"]", "(w[\"b\"] ?? {})", "(w[\"b\"] || {})"] {
            let source = format!(
                "function f(w: Record<string, unknown>): void {{ {operand} as {target}; }}\n"
            );
            let found = casts(&source);
            assert_eq!(found.len(), 1, "{source}: {found:#?}");
            assert_eq!(found[0].1, found[0].2, "{source}");
        }
    }
}

#[test]
fn a_cast_of_any_target_the_run_time_tests_checks_that_target() {
    // The check is the cast's type, which the back end tests the value
    // against: an object, an array, a tuple, an interface of fields of the
    // script and one of the global scope, an enum, a template literal, a
    // recursive alias, an intersection, a type parameter's leaf (D-127), a
    // union with `null`.
    let source = "type Tree = { v: number; kids: Tree[] };\ninterface Sized { readonly length: number }\nenum E { A, B }\nfunction f<T>(u: unknown): number {\n  const a = u as { v: number };\n  const b = u as number[];\n  const c = u as [number, string];\n  const d = u as Sized;\n  const e = u as Map<string, number>;\n  const g = u as E;\n  const h = u as `id-${number}`;\n  const j = u as Tree;\n  const k = u as { a: number } & { b: string };\n  const l = u as T;\n  const m = u as T | null;\n  return 0;\n}\n";
    let found = casts(source);
    assert_eq!(found.len(), 11, "{found:#?}");
    for (text, target, check) in &found {
        assert_eq!(target, check, "{text}");
    }
}

#[test]
fn as_const_and_satisfies_change_no_value() {
    // `as const` is a cast to the operand's literal types, which in a
    // constant context are the operand's own: the operand. An array
    // literal there is of the read-only tuple type TypeScript gives it
    // (I-607), at any depth.
    // `satisfies` is its operand.
    let source = "type P = { x: number };\nfunction f(): number {\n  const t = [1, 2] as const;\n  const k = \"a\" as const;\n  const o = { a: 1, b: [2, 3] } as const;\n  const p = { x: 1 } satisfies P;\n  const q = 3 satisfies number;\n  return t[0] + k.length + o.b[1] + p.x + q;\n}\n";
    assert_eq!(casts(source), []);
    let typed_ast = lowered(source);
    let literals: Vec<String> = ids(&typed_ast)
        .iter()
        .map(|id| expr(&typed_ast, *id))
        .filter(|typed| matches!(typed.kind, TypedExprKind::TupleLiteral { .. }))
        .map(|typed| typed.ty.to_string())
        .collect();
    assert_eq!(literals, ["readonly [1, 2]", "readonly [2, 3]"]);
}

#[test]
fn an_array_literal_under_as_const_is_read_only_and_no_other_is() {
    let literals = |statement: &str| -> Vec<String> {
        let source = format!("function f(xs: number[], n: number): void {{\n  {statement}\n}}\n");
        let typed_ast = lowered(&source);
        ids(&typed_ast)
            .iter()
            .map(|id| expr(&typed_ast, *id))
            .filter(|typed| {
                matches!(
                    typed.kind,
                    TypedExprKind::TupleLiteral { .. } | TypedExprKind::ArrayLiteral { .. }
                )
            })
            .map(|typed| typed.ty.to_string())
            .collect()
    };
    // I-607's program: each literal, the inner ones too.
    assert_eq!(
        literals("const pairs = [[{}, 1], [{}, 2]] as const;"),
        [
            "readonly [{}, 1]",
            "readonly [{}, 2]",
            "readonly [readonly [{}, 1], readonly [{}, 2]]"
        ]
    );
    // In an object, in parentheses, under `satisfies`, with a spread.
    assert_eq!(
        literals("const o = { a: ([n]) } as const;"),
        ["readonly [number]"]
    );
    assert_eq!(
        literals("const t = [1, 2] as const satisfies readonly number[];"),
        ["readonly [1, 2]"]
    );
    assert_eq!(
        literals("const t = [...xs] as const;"),
        ["readonly number[]"]
    );
    // No constant context: a mutable literal, though its place is not, and
    // the argument of a call inside one.
    assert_eq!(
        literals("const t: readonly number[] = [1, 2];"),
        ["number[]"]
    );
    assert_eq!(literals("const t: [number] = [1];"), ["[number]"]);
    assert_eq!(
        literals("const o = { a: JSON.stringify([n]) } as const;"),
        ["number[]"]
    );
}

#[test]
fn a_cast_the_run_time_cannot_test_is_refused_with_the_rows_help() {
    // Row `cast-erased` (O-40): a type computed from type parameters and
    // a string mapping, whose test the back end passes whatever the
    // value, anywhere in the target.
    for (cast, target) in [
        ("u as keyof T", "keyof T"),
        ("u as T[\"a\"]", "T[\"a\"]"),
        (
            "u as { [K in keyof T]: number }",
            "{ [K in keyof T]: number; }",
        ),
        ("u as T extends string ? 1 : 2", "T extends string ? 1 : 2"),
        ("u as Uppercase<string>", "Uppercase<string>"),
        ("u as { k: keyof T }", "{ k: keyof T; }"),
        ("u as (keyof T)[]", "(keyof T)[]"),
        // In a generic interface's declared members, of a reference that
        // names a type parameter (round 2).
        ("u as PB<T>", "PB<T>"),
        // In an interface's type arguments (round 1).
        ("u as Box<keyof T>", "Box<keyof T>"),
        ("u as Box<Partial<T>>", "Box<Partial<T>>"),
        ("u as Map<string, keyof T>", "Map<string, keyof T>"),
    ] {
        let source = format!(
            "interface Box<X> {{ v: X }}\ninterface PB<X> {{ p: Partial<X> }}\nfunction f<T extends {{ a: number }}>(u: unknown): number {{\n  const x = {cast};\n  return 0;\n}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(
            at_texts(&source, &diagnostics),
            [(cast.to_string(), common::untested_cast(target))],
            "{cast}"
        );
        let diagnostic = &diagnostics[0];
        assert!(
            diagnostic.help[0].contains("row `cast-erased`"),
            "{diagnostic:#?}"
        );
        assert!(
            diagnostic.notes[0]
                .1
                .contains("test the value with `typeof`"),
            "{diagnostic:#?}"
        );
    }
    // Of a concrete reference, a declared member's erased form is its
    // argument's, which the back end tests (round 3): lowered, checked.
    for (declaration, target) in [
        ("interface PB<X> { p: Partial<X> }", "PB<{ a: number }>"),
        ("interface KB<X> { k: keyof X }", "KB<{ a: number }>"),
    ] {
        let source = format!(
            "{declaration}\nfunction f(u: unknown): number {{\n  const x = u as {target};\n  return 0;\n}}\n"
        );
        let found = casts(&source);
        assert_eq!(found.len(), 1, "{target}: {found:#?}");
        assert_eq!(found[0].1, found[0].2, "{target}");
    }
    // A proven cast tests nothing: lowered, of no check.
    let source = "function f<T extends { a: number }>(k: keyof T & string): keyof T {\n  return k as keyof T;\n}\n";
    assert_eq!(casts(source), [cast("k as keyof T", "keyof T", "-")]);
    // A concrete utility's application the checker evaluates is the type
    // it gives (an object): tested.
    let source = "type P = { x: number; y: number };\nfunction f(u: unknown): number {\n  return (u as Partial<P>).x ?? 0;\n}\n";
    assert_eq!(casts(source).len(), 1);
}

#[test]
fn a_cast_to_an_instance_of_a_type_parameter_a_carrier_may_satisfy_is_refused() {
    // I-116: `Sink<T>` in a generic function is one key of the tree's
    // tests for every bound `T` has, so its carriers are those its name
    // gives, and a string that satisfies `Sink<string>` would fail the
    // check: refused, with the note and its repairs. So is one a host
    // value may satisfy (`Src<T>` of a `RegExp`'s members), and one inside
    // another interface's type arguments (round 1). An interface no
    // primitive, collection or host value has the members of tests its
    // members (with the caller's descriptor of `T`): lowered.
    for (source, at, target) in [
        (
            "interface Sink<T> { readonly length: number; first?: T }\nfunction f<T extends string>(u: unknown): number {\n  const s = u as Sink<T>;\n  return s.length;\n}\n",
            "u as Sink<T>",
            "Sink<T>",
        ),
        (
            "interface Sink<T> { readonly length: number; first?: T }\nfunction f<T extends string>(u: unknown): number {\n  const s = u as { s: Sink<T> }[];\n  return s.length;\n}\n",
            "u as { s: Sink<T> }[]",
            "{ s: Sink<T>; }[]",
        ),
        (
            "interface Sink<T> { readonly length: number; first?: T }\ninterface Box<X> { v: X }\nfunction f<T extends string>(u: unknown): number {\n  return (u as Box<Sink<T>>).v.length;\n}\n",
            "u as Box<Sink<T>>",
            "Box<Sink<T>>",
        ),
        // A nested instance in a generic declaration's member (round 2),
        // and one a host's base satisfies.
        (
            "interface Inner<T> { length: number; tag?: T }\ninterface Outer<T> { inner: Inner<T> }\nfunction f<T>(u: unknown): number {\n  return (u as Outer<T>).inner.length;\n}\n",
            "u as Outer<T>",
            "Outer<T>",
        ),
        (
            "interface Holder<T> { index: number; input: string; tag?: T }\nfunction f<T>(u: unknown): number {\n  return (u as Holder<T>).index;\n}\n",
            "u as Holder<T>",
            "Holder<T>",
        ),
    ] {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(
            at_texts(source, &diagnostics),
            [(at.to_string(), common::untested_cast(target))],
            "{source}"
        );
        assert!(
            diagnostics[0].help[0].contains("row `cast-erased`"),
            "{diagnostics:#?}"
        );
        assert!(
            diagnostics[0].notes[0]
                .1
                .contains("cast to the instance the call passes"),
            "{diagnostics:#?}"
        );
    }
    // An instance no carrier may satisfy lowers: a `RegExp` was one of
    // `Src<T>`'s until it became a class (SUB-2580, INT-123).
    let source = "interface Src<T> { source: string; flags: string; tag?: T }\nfunction f<T>(u: unknown): string {\n  const r = /a/;\n  return (u as Src<T>).source + r.source;\n}\n";
    assert!(
        casts(source).iter().any(|found| found.0 == "u as Src<T>"),
        "{:#?}",
        casts(source)
    );
    // Proven, it checks nothing: lowered.
    let source = "interface Sink<T> { readonly length: number; first?: T }\nfunction f<T extends string>(s: Sink<T>): number {\n  return (s as Sink<T> | null)!.length;\n}\n";
    assert!(
        casts(source).contains(&cast("s as Sink<T> | null", "Sink<T> | null", "-")),
        "{:#?}",
        casts(source)
    );
    let source = "interface Box<T> { v: T; label: string }\nfunction f<T>(u: unknown): T {\n  return (u as Box<T>).v;\n}\n";
    assert_eq!(casts(source), [cast("u as Box<T>", "Box<T>", "Box<T>")]);
    // A concrete reference's declared instance is its argument's (round
    // 3): `Outer<number>`'s `Inner<number>` is tested by its instance.
    let source = "interface Inner<T> { length: number; tag?: T }\ninterface Outer<T> { inner: Inner<T> }\nfunction f(u: unknown): number {\n  return (u as Outer<number>).inner.length;\n}\n";
    assert!(
        casts(source).contains(&cast(
            "u as Outer<number>",
            "Outer<number>",
            "Outer<number>"
        )),
        "{:#?}",
        casts(source)
    );
}

#[test]
fn a_cast_to_a_callable_target_is_refused_with_the_rows_help() {
    // Row `cast-targets` (O-40): the back end tests a function by its
    // arity and calling convention only, a method or a signature of an
    // interface of an object's shape by its name only, so a checked cast
    // to one, anywhere in the target (a member's type, an interface's
    // declared member, a base's), is refused; a proven one lowers.
    for (cast, target) in [
        ("u as () => number", "() => number"),
        ("u as { m(): number }", "{ m(): number; }"),
        (
            "u as { f: (x: number) => string }",
            "{ f: (x: number) => string; }",
        ),
        ("u as Shower", "Shower"),
        ("u as Held", "Held"),
        ("u as Derived", "Derived"),
        ("u as Call", "Call"),
        ("u as Shower[]", "Shower[]"),
        ("u as Iterable<number>", "Iterable<number>"),
    ] {
        let source = format!(
            "interface Shower {{ show(): string }}\ninterface Held {{ f: () => number }}\ninterface Derived extends Shower {{ n: number }}\ninterface Call {{ (x: number): number }}\nfunction f(u: unknown): number {{\n  const x = {cast};\n  return 0;\n}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(
            at_texts(&source, &diagnostics),
            [(cast.to_string(), common::untested_cast(target))],
            "{cast}"
        );
        assert!(
            diagnostics[0].help[0].contains("row `cast-targets`"),
            "{diagnostics:#?}"
        );
    }
    let source = "interface Shower { show(): string }\nfunction f(s: Shower, g: () => number): number {\n  const a = s as Shower | null;\n  const b = g as (() => number) | undefined;\n  return 0;\n}\n";
    assert_eq!(casts(source).len(), 2);
    // A built-in class is tested as a class (since SUB-489 and
    // SUB-2580..2582, INT-123): `Map` by its entries, the others by their
    // class, as a script class is, so a cast to one lowers (`TextEncoder`
    // and `TextDecoder` were tested as any object before).
    let source = "function f(u: unknown): number {\n  const m = u as Map<string, number>;\n  const r = u as RegExp;\n  const e = u as TextEncoder;\n  const d = u as TextDecoder | null;\n  return m.size + r.source.length;\n}\n";
    assert_eq!(casts(source).len(), 4);
}

#[test]
fn a_call_the_run_time_checks_by_its_type_argument_is_held_as_a_cast_to_it() {
    // `Response#json<T>` tests its result by `T` (rows `cast-erased` and
    // `cast-targets`): the error is at the argument, or at a call whose
    // argument TypeScript infers.
    let source = |call: &str| {
        format!(
            "import * as http from \"submilli:http\";\ninterface P {{ a: number }}\nfunction f<T, K extends keyof P>(r: http.Response): void {{\n  {call};\n}}\n"
        )
    };
    for (call, at, row) in [
        ("r.json<keyof T>()", "keyof T", "cast-erased"),
        ("r.json<P[K][]>()", "P[K][]", "cast-erased"),
        ("r.json<() => void>()", "() => void", "cast-targets"),
        (
            "const x: { m(): number } = r.json()",
            "r.json()",
            "cast-targets",
        ),
    ] {
        let source = source(call);
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let [diagnostic] = diagnostics.as_slice() else {
            panic!("{call}: {diagnostics:#?}");
        };
        let found = at_texts(&source, &diagnostics);
        assert_eq!(found[0].0, at, "{call}");
        assert!(
            found[0]
                .1
                .starts_with("the result of this call cannot be checked at run time as `"),
            "{call}: {}",
            found[0].1
        );
        assert!(
            diagnostic.help[0].contains(&format!("row `{row}`")),
            "{call}: {diagnostic:#?}"
        );
    }
    for call in [
        "r.json<P>()",
        "r.json<T>()",
        "r.json<Partial<P>>()",
        "r.json()",
    ] {
        lowered(&source(call));
    }
}

#[test]
fn a_host_value_satisfies_an_interface_of_its_members_at_run_time() {
    // I-110: a match array the program makes is a value of an interface
    // of its members (TypeScript's assignability of the prelude's
    // interface to the instance), so the interface's test names its
    // carrier; with no match array in the program, none. (A `RegExp` is
    // a class since SUB-2580, INT-123: the back end's test of an
    // interface reads its fields as an object's, and no carrier names it,
    // as upstream's front end names none.)
    let carriers = |source: &str, name: &str| -> Vec<InterfaceCarrier> {
        let typed_ast = lowered(source);
        let found = typed_ast.runtime_type_tests.iter().find_map(|(key, test)| {
            matches!(key, Type::InterfaceRef { name: key_name, .. } if key_name == name)
                .then_some(test)
        });
        match found {
            Some(FieldNarrowingTest::Interface(test)) => {
                test.non_shape_carriers.iter().cloned().collect()
            }
            other => panic!("{other:#?}"),
        }
    };
    let pattern = carriers(
        "interface Pattern { source: string; flags: string }\nfunction f(u: unknown): string {\n  const r = /a/;\n  return (u as Pattern).source + r.source;\n}\n",
        "Pattern",
    );
    assert!(!pattern.contains(&InterfaceCarrier::RegExp), "{pattern:?}");
    let without = carriers(
        "interface Hit { index: number; input: string }\nfunction f(u: unknown): number {\n  return (u as Hit).index;\n}\n",
        "Hit",
    );
    assert!(
        !without.contains(&InterfaceCarrier::RegExpMatch),
        "{without:?}"
    );
    // A member the host's interface lacks rules it out.
    let named = carriers(
        "interface Named { index: number; name: string }\nfunction f(u: unknown): number {\n  const m = /b/.exec(\"abc\");\n  return (u as Named).index + (m === null ? 0 : 1);\n}\n",
        "Named",
    );
    assert!(!named.contains(&InterfaceCarrier::RegExpMatch), "{named:?}");
    // Every name, a member type the relation does not take: none (round 2).
    let bad = carriers(
        "interface Bad { index: string; input: string }\nfunction f(u: unknown): number {\n  const m = /b/.exec(\"abc\");\n  return (u as Bad).index.length + (m === null ? 0 : 1);\n}\n",
        "Bad",
    );
    assert!(!bad.contains(&InterfaceCarrier::RegExpMatch), "{bad:?}");
    // A member of a host's base (a match array's `Array`'s `length`): its
    // carrier named (round 2).
    let indexed = carriers(
        "interface HasIndex { index: number; length: number }\nfunction f(u: unknown): number {\n  const m = /b/.exec(\"abc\");\n  return (u as HasIndex).index + (m === null ? 0 : 1);\n}\n",
        "HasIndex",
    );
    assert!(
        indexed.contains(&InterfaceCarrier::RegExpMatch),
        "{indexed:?}"
    );
    // A match array: its own carrier where no array is one, and none
    // where the arrays' carriers admit it.
    let hit = carriers(
        "interface Hit { index: number; input: string }\nfunction f(u: unknown): number {\n  const m = /b/.exec(\"abc\");\n  return (u as Hit).index + (m === null ? 0 : 1);\n}\n",
        "Hit",
    );
    assert!(hit.contains(&InterfaceCarrier::RegExpMatch), "{hit:?}");
    let sized = carriers(
        "interface Sized { readonly length: number }\nfunction f(u: unknown): number {\n  const m = /b/.exec(\"abc\");\n  return (u as Sized).length + (m === null ? 0 : 1);\n}\n",
        "Sized",
    );
    assert!(
        !sized.iter().any(|carrier| matches!(
            carrier,
            InterfaceCarrier::RegExpMatch | InterfaceCarrier::RegExpMatchArray
        )),
        "{sized:?}"
    );
}

#[test]
fn a_cast_in_each_place_of_a_value_lowers() {
    // A receiver, a callee, an element's receiver and key, a spread, a
    // template's substitution, a condition, an operand, an argument, a
    // `typeof`, a double assertion through `unknown` (O-41).
    let source = "function take(n: number): number {\n  return n;\n}\nfunction f(u: unknown, k: unknown, g: unknown): string {\n  const a = (u as string).length;\n  const b = (take as typeof take)(1);\n  const c = (u as number[])[k as number];\n  const d = [...(u as number[])];\n  const e = `${u as string}`;\n  const h = (k as boolean) ? 1 : 2;\n  const i = (k as number) + 1;\n  const j = take(k as number);\n  const l = typeof (u as string);\n  const m = (1 as unknown) as number;\n  return e + a + b + c + d.length + h + i + j + l + m;\n}\n";
    // The eleven the source writes; `e` and `u` held to a string (beside a
    // number converted, in the template), and the eight operands of `+`
    // converted by ToString to the primitives (`stale_reads`, PRF-034).
    assert_eq!(casts(source).len(), 21);
}

// ---------------------------------------------------------------------
// Writes through assertions
// ---------------------------------------------------------------------

#[test]
fn a_write_through_a_non_null_assertion_writes_what_it_asserts() {
    // I-195: `=` writes the reference itself; a compound write, a logical
    // one and an update read the target through its assertion (a
    // `NonNullAssert`, checked, O-42); a postfix update of a name is that
    // read, then the update (`EffectThen`).
    let source = "type O = { p?: number };\nfunction f(o: O, x: number | undefined): number {\n  o.p! = 3;\n  o.p! += 1;\n  x! = 2;\n  x! *= 2;\n  ++x!;\n  const y = x!++;\n  return y;\n}\n";
    let typed_ast = lowered(source);
    let body = body_of(&typed_ast, "f");
    assert_eq!(
        body[..6],
        [
            "o.p = 3",
            "{ const #object_0 = o; const #assigned_1 = (narrowed <LocalNarrowRef>! Add 1); #object_0.p = #assigned_1; } #assigned_1",
            "x = 2",
            "x = (narrowed <LocalNarrowRef>! Mul 2)",
            // (`++` adds to the target's ToNumeric, PRF-034.)
            "x = (<Unary> Add 1)",
            "const y = (narrowed <LocalNarrowRef>!, xInc)",
        ]
    );
    // In a pattern, a `for…of`'s head and through parentheses too.
    let source = "type O = { p?: number };\nfunction f(o: O, xs: number[]): number {\n  let a: number | undefined;\n  [a!, (o.p)!] = [1, 2];\n  for ((a!)! of xs) {}\n  for (o.p! of xs) {}\n  return a!;\n}\n";
    lowered(source);
}

#[test]
fn a_write_through_a_cast_lowers_nothing_beside_its_rows_error() {
    // Row `cast-write-target` (O-150): TypeScript's flow walk does not
    // see a write through a cast, and a cast to a wider
    // type lets in a value of another type than the reference's.
    for (statement, at) in [
        ("(a as number) = 4;", "a as number"),
        ("(a as number) += 1;", "a as number"),
        ("(a as number)!++;", "a as number"),
        ("++(a as number);", "a as number"),
        ("const v = --(<number>a);", "<number>a"),
        ("const v = ((a as number) = 3);", "a as number"),
        ("(<number>a) = 1;", "<number>a"),
        ("[(a as number)] = [4];", "a as number"),
        ("({ p: (a as number) } = { p: 4 });", "a as number"),
        ("for ((a as number) of [1]) {}", "a as number"),
        ("(a as number)! = 4;", "a as number"),
        ("(o.p as number) = 4;", "o.p as number"),
    ] {
        let source = format!(
            "function f(o: {{ p: number }}): number {{\n  let a = 0;\n  {statement}\n  return a;\n}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let found = at_texts(&source, &diagnostics);
        assert_eq!(found.len(), 1, "{statement}: {found:#?}");
        assert_eq!(found[0].0, at, "{statement}");
        assert!(
            found[0].1.starts_with(&format!("`{at}` writes `")),
            "{statement}: {found:#?}"
        );
    }
    // An update through `satisfies`, which TypeScript neither checks nor
    // narrows by (round 3): as a statement and as a value, prefix and
    // postfix, of a name and of a member.
    for (statement, at) in [
        ("(a satisfies number)++;", "a satisfies number"),
        ("--(a satisfies number);", "a satisfies number"),
        ("const v = (a satisfies number)!++;", "a satisfies number"),
        ("(o.p satisfies number)--;", "o.p satisfies number"),
        (
            "const v = ++(o.p satisfies number);",
            "o.p satisfies number",
        ),
    ] {
        let source = format!(
            "function f(o: {{ p: number }}): number {{\n  let a = 0;\n  {statement}\n  return a;\n}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let found = at_texts(&source, &diagnostics);
        assert_eq!(found.len(), 1, "{statement}: {found:#?}");
        assert!(
            found[0].1.starts_with(&format!("`{at}` updates `")),
            "{statement}: {found:#?}"
        );
    }
}

#[test]
fn a_write_through_satisfies_writes_its_operand() {
    // TypeScript types a `satisfies` target as its operand's flow type and
    // checks the value against it (`checkSatisfiesExpression`), so the
    // write is the reference's own (round 2): every route, and a compound
    // write reading the operand. (An update through one is row `cast-write-target`'s error.)
    let source = "type O = { p: number };\nfunction f(o: O, xs: number[]): number {\n  let c: string | number = \"s\";\n  (c satisfies string | number) = \"t\";\n  let a = 1;\n  (a satisfies number) += 2;\n  (o.p satisfies number) = 19;\n  [(o.p satisfies number)] = [20];\n  for ((a satisfies number) of xs) {}\n  ((a satisfies number)!) = 3;\n  return c.length + a + o.p;\n}\n";
    let typed_ast = lowered(source);
    let body = body_of(&typed_ast, "f");
    assert!(body.contains(&"c = \"t\"".to_string()), "{body:#?}");
    assert!(body.contains(&"a = (a Add 2)".to_string()), "{body:#?}");
}

#[test]
fn an_update_of_an_invalid_target_is_the_checkers_error_alone() {
    // A prefix or a postfix update of what is no reference (TS2357): the
    // checker's error alone, which covers the lowering's refusal of the
    // target (round 2); under a suppression directive too, which hides
    // nothing (row `suppression-directives`, PRF-002), beside its warning.
    let error = (
        "(a + 1)".to_string(),
        "The operand of an increment or decrement operator must be a variable or a property access."
            .to_string(),
    );
    for update in ["(a + 1)++;", "--(a + 1);"] {
        let source =
            format!("function main(): number {{\n  let a = 0;\n  {update}\n  return a;\n}}\n");
        assert_eq!(located(&source), std::slice::from_ref(&error), "{update}");
        let source = format!(
            "function main(): number {{\n  let a = 0;\n  // @ts-ignore\n  {update}\n  return a;\n}}\n"
        );
        assert_eq!(
            located(&source),
            [
                error.clone(),
                (
                    "// @ts-ignore".to_string(),
                    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                        .to_string(),
                ),
            ],
            "{update}"
        );
    }
}

// ---------------------------------------------------------------------
// Programs with errors
// ---------------------------------------------------------------------

#[test]
fn casts_and_assertions_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // An error inside a cast's operand, a cast TypeScript rejects
    // (TS2352), a `satisfies` that fails (TS1360), a write through `!`
    // of a name that resolves to nothing, a write through a cast whose
    // operand has an error: the checker's errors alone (INT-026).
    let source = "type P = { x: number };\nfunction f(u: unknown, n: number): number {\n  const a = (missing as number) + 1;\n  const b = (\"s\" as number) + 1;\n  const c = { y: 1 } satisfies P;\n  nowhere! = 1;\n  (nope as number) = 2;\n  const d = (n as string).length;\n  return a + b;\n}\nfunction main(): number { return 0; }\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler")),
        "{found:#?}"
    );
    assert_eq!(found.len(), 6, "{found:#?}");
    // A covered statement's casts are searched: a refusal inside one is
    // reported beside the error.
    let source = "function f(u: unknown): number {\n  const a: string = (u as number) + (({ get v() { return 1; } }).v satisfies number);\n  return 0;\n}\nfunction main(): number { return 0; }\n";
    let found = located(source);
    assert_eq!(
        found
            .iter()
            .filter(|(_, message)| message.starts_with("this compiler"))
            .collect::<Vec<_>>(),
        [&(
            "get v() { return 1; }".to_string(),
            not_lowered("a `GetAccessor`")
        )],
        "{found:#?}"
    );
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn many_casts_lower_in_linear_time() {
    // Each interface's test asks TypeScript's assignability about each
    // host interface the program lowered a type of (I-110), once per
    // interface; each cast's target is walked once for what the back end
    // cannot test and for an instance of a type parameter.
    let mut source = String::from(
        "function f(u: unknown): string {\n  const m = /b/.exec(\"abc\");\n  let s = m === null ? \"\" : m.input;\n",
    );
    for index in 0..1_500 {
        let _ = writeln!(
            source,
            "  s += (u as I{index}).input + (u as {{ k: number; v: string[] }}).v.length + (u as number | string);"
        );
    }
    source.push_str("  return s;\n}\n");
    for index in 0..1_500 {
        let _ = writeln!(
            source,
            "interface I{index} {{ index: number; input: string; k{index}?: number }}"
        );
    }
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
    let tests = typed_ast
        .runtime_type_tests
        .values()
        .filter(|test| {
            matches!(test, FieldNarrowingTest::Interface(test) if test.non_shape_carriers.contains(&InterfaceCarrier::RegExpMatch))
        })
        .count();
    // (A match array's, since a `RegExp` is a class: INT-123; and the
    // tests of the match array's own two interfaces.)
    assert_eq!(tests, 1_502);
    // A target as large as a type may be, walked once.
    let mut fields = String::new();
    for index in 0..4_000 {
        let _ = write!(fields, "f{index}: number; ");
    }
    let source = format!(
        "function f(u: unknown): number {{\n  const o = u as {{ {fields}}};\n  return o.f0;\n}}\n"
    );
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn casts_of_values_of_no_known_member_are_proven_in_linear_time() {
    // (INT-491.) A cast's proof asks of each optional member what an index
    // signature declares of it, and a literal's of each value it spreads.
    let timed = |source: &str| {
        let started = std::time::Instant::now();
        let typed_ast = lowered(source);
        let elapsed = started.elapsed();
        assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
        typed_ast
    };
    let mut fields = String::new();
    for index in 0..4_000 {
        let _ = write!(fields, "f{index}?: number; ");
    }
    timed(&format!(
        "type W = {{ {fields}}};\nfunction f(v: object, r: Record<string, number>, u: Record<string, unknown>): void {{ v as W; r as W; u as W; }}\n"
    ));
    // A type that holds two new ones of itself doubles at each level of a
    // literal beside it: past a bound of them nothing is proven, and before it
    // the types prove the cast.
    for (levels, is_tested) in [(8, false), (16, true)] {
        let deep = format!("{}{{}}{}", "{ m: ".repeat(levels), " }".repeat(levels));
        let deep_type = format!(
            "{}{{ s?: string }}{}",
            "{ m: ".repeat(levels),
            " }".repeat(levels)
        );
        let source = format!(
            "interface R<T> {{ m: R<T[]> | R<{{ x: T }}>; t?: T }}\nfunction f(v: {{ z: number; m: R<number> }}, d: boolean): void {{\n  (d ? {{ q: 1, m: {deep} }} : v) as {{ q: number; m: {deep_type} }} | {{ z: number }};\n}}\n"
        );
        let found = casts(&source);
        assert_eq!(found.len(), 1, "{levels}: {found:#?}");
        assert_eq!(found[0].2 != "-", is_tested, "{levels}: {found:#?}");
    }
    let spreads = "...v, ".repeat(2_000);
    let literals = "{}, ".repeat(4_000);
    let slots = "{ s?: string }, ".repeat(4_000);
    let mut choices = String::from("{}");
    for _ in 0..200 {
        choices = format!("(v || {choices})");
    }
    let nested = format!("{}{{ ...v }}{}", "{ ...".repeat(100), " }".repeat(100));
    let mut casts = String::new();
    for index in 0..500 {
        let _ = writeln!(
            casts,
            "  v as {{ g{index}?: string }}; ({{ ...v }}) as {{ h{index}?: string }};"
        );
    }
    timed(&format!(
        "function f(v: object): void {{\n  ({{ {spreads} }}) as {{ s?: string }};\n  [{literals}] as {{ s?: string }}[];\n  [{literals}] as [{slots}];\n  ({choices}) as {{ s?: string }};\n  ({nested}) as {{ s?: string }};\n{casts}}}\n"
    ));
}

#[test]
fn casts_that_add_members_are_proven_in_bounded_time() {
    // (PRF-396.) A literal's members are compared with those of each value beside
    // it: literals of many shapes, many of one shape at a member, a union of many
    // types, and many casts.
    let many = |count: usize, of: &dyn Fn(usize) -> String| (0..count).map(of).collect::<String>();
    let shapes = many(400, &|index| format!("{{ a{index}: 1 }}, "));
    let shape_members = many(400, &|index| format!("a{index}?: number; "));
    let nested = "{ m: { a: 1 } }, ".repeat(6_000);
    let spreads = "{ ...v, a: 1 }, ".repeat(2_000);
    let kinds = many(200, &|index| format!(" | {{ k: \"k{index}\" }}"));
    let wider = many(200, &|index| {
        format!(" | {{ k: \"k{index}\"; s{index}?: string }}")
    });
    let casts = many(2_000, &|index| {
        format!("  v as {{ a: number; g{index}?: string }};\n")
    });
    let source = format!(
        "type V = {{ a: number }};\ntype W = {{ a: number; s?: string }};\nfunction f(v: V, u: {kinds}): void {{\n  [{shapes}] as {{ {shape_members}s?: string }}[];\n  [{nested}] as {{ m: W }}[];\n  [{spreads}] as W[];\n  u as {wider};\n{casts}}}\n"
    );
    let started = std::time::Instant::now();
    lowered(&source);
    let elapsed = started.elapsed();
    let limit = time_limit(std::time::Duration::from_secs(10));
    assert!(elapsed < limit, "{elapsed:?}");
}

#[test]
fn the_tests_are_the_same_in_any_order_of_the_functions() {
    // The carriers a host value adds (I-110) are asked once the script is
    // lowered, of every instance its types bring: the order of its
    // functions decides none of them.
    let parts = [
        "interface Pattern { source: string }\n",
        "function a(u: unknown): string {\n  return (u as Pattern).source;\n}\n",
        "function b(): string {\n  return /a/.source;\n}\n",
        "function c(u: unknown): number {\n  return (u as { length: number }).length;\n}\n",
        "function d(u: unknown): string {\n  return \"ab\".match(/b/)![0] + (u as Pattern).source;\n}\n",
    ];
    let mut orders = vec![parts.to_vec()];
    let mut reversed = parts.to_vec();
    reversed.reverse();
    orders.push(reversed);
    orders.push(vec![parts[0], parts[3], parts[1], parts[4], parts[2]]);
    let tests: Vec<String> = orders
        .iter()
        .map(|order| format!("{:?}", lowered(&order.concat()).runtime_type_tests))
        .collect();
    assert!(tests.iter().all(|test| *test == tests[0]), "{tests:#?}");
}

#[test]
fn a_method_read_through_a_cast_and_kept_has_the_unbound_note() {
    // A cast to another type that is no call's callee: the method read as
    // a value, with the unbound method's note (EXT-001).
    let source = "function f(xs: number[]): number {\n  const g = xs.push as (x: number) => number;\n  return 0;\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.message.contains("read as a value")
                && diagnostic.notes.iter().any(|(_, note)| {
                    note.starts_with("JavaScript reads `xs.push` off its receiver unbound")
                })
        }),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_method_called_through_satisfies_or_its_own_type_is_the_methods_call() {
    // I-309: the callee under a `satisfies` or a cast to its own type names
    // the member, as in parentheses: the method's call on its receiver.
    for body in [
        "(xs.push satisfies unknown)(4)",
        "(xs.push as typeof xs.push)(3)",
        "((xs.push) satisfies unknown)(4)",
    ] {
        let source = format!("function f(xs: number[]): number {{\n  return {body};\n}}\n");
        let typed_ast = lowered(&source);
        let calls = (0..typed_ast.exprs_len())
            .filter(|index| {
                matches!(
                    typed_ast
                        .try_expr(ExprId(u32::try_from(*index).unwrap()))
                        .unwrap()
                        .kind,
                    TypedExprKind::MethodCall { .. } | TypedExprKind::GenericMethodCall { .. }
                )
            })
            .count();
        assert_eq!(calls, 1, "{body}");
    }
}

// ---------------------------------------------------------------------
// A member called through a cast to another type (I-340, INT-073)
// ---------------------------------------------------------------------

const CALLED: &str = "class C {\n  static s = 2;\n  static m(): number {\n    return this.s;\n  }\n  static n(x: number): number {\n    return this.s + x;\n  }\n  static g<T>(x: T): number {\n    return this.s;\n  }\n  k = 3;\n  i(x: number): number {\n    return this.k * x;\n  }\n}\n";

#[test]
fn a_member_called_through_a_cast_its_type_is_assignable_to_is_its_call_viewed() {
    // JavaScript erases the cast and calls the member on its receiver; the
    // call is the member's own (bound by its signature, of its result), and
    // its result is viewed as the cast's, with no check: the member's type
    // is assignable to the cast's.
    for (body, view) in [
        (
            "return (C.m as () => unknown)() as number;",
            "(C.m as () => unknown)()",
        ),
        (
            "return (<(x: number) => unknown>C.n)(5) as number;",
            "(<(x: number) => unknown>C.n)(5)",
        ),
        (
            "return (new C().i as (x: 1) => unknown)(1) as number;",
            "(new C().i as (x: 1) => unknown)(1)",
        ),
        (
            "const xs = [1];\n  return (xs.push as (x: number) => unknown)(4) as number;",
            "(xs.push as (x: number) => unknown)(4)",
        ),
    ] {
        let source = format!("{CALLED}function main(): number {{\n  {body}\n}}\n");
        let found = casts(&source);
        assert!(
            found.contains(&cast(view, "unknown", "-")),
            "{source}\n{found:#?}"
        );
        // The result's own cast to `number` (a checked one) is the script's.
        assert!(
            found
                .iter()
                .any(|(_, target, check)| target == "number" && check == "number"),
            "{found:#?}"
        );
    }
    // A cast to a type whose result is the member's: the member's call
    // alone; so through a `satisfies`, a `!` and casts between them, and
    // under `?.`.
    for body in [
        "return (C.n as (x: 1) => number)(1);",
        "return (((C.m as () => number) satisfies () => number)! as () => number)();",
        "return (C.m as () => number)?.() ?? 0;",
        "return (C.m! as () => number)();",
    ] {
        let source = format!("{CALLED}function main(): number {{\n  {body}\n}}\n");
        assert_eq!(casts(&source), [], "{source}");
    }
    // Through a `satisfies` around the cast; a spread into the member's
    // parameters and arguments into its rest parameter, whatever their
    // count.
    for (body, view) in [
        (
            "return ((C.m as () => unknown) satisfies unknown)() as number;",
            "((C.m as () => unknown) satisfies unknown)()",
        ),
        (
            "const a: [number] = [3];\n  return (C.n as (...xs: [number]) => unknown)(...a) as number;",
            "(C.n as (...xs: [number]) => unknown)(...a)",
        ),
        (
            "return (R.r as (a: number, b: number) => unknown)(1, 2) as number;",
            "(R.r as (a: number, b: number) => unknown)(1, 2)",
        ),
    ] {
        let source = format!(
            "{CALLED}class R {{\n  static r(...xs: number[]): number {{\n    return xs.length;\n  }}\n}}\nfunction main(): number {{\n  {body}\n}}\n"
        );
        let found = casts(&source);
        assert!(
            found.contains(&cast(view, "unknown", "-")),
            "{source}\n{found:#?}"
        );
    }
    // A generic class's instance's method, at the instance's type
    // arguments.
    let source = "class G<T> {\n  constructor(public v: T) {}\n  get(): T {\n    return this.v;\n  }\n}\nfunction main(): unknown {\n  return (new G<number>(5).get as () => unknown)();\n}\n";
    assert_eq!(
        casts(source),
        [cast(
            "(new G<number>(5).get as () => unknown)()",
            "unknown",
            "-"
        )]
    );
}

#[test]
fn a_method_called_through_a_cast_its_type_does_not_prove_is_refused() {
    // A cast to a type the member's is not assignable to is checked at run
    // time (O-40), and a function type is tested in part (row
    // `cast-targets`): refused as such a cast is.
    let source = format!(
        "{CALLED}function main(): number {{\n  return (C.n as (x: number | string) => number)(1);\n}}\n"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(
        at_texts(&source, &diagnostics),
        [(
            "C.n as (x: number | string) => number".to_string(),
            common::untested_cast("(x: string | number) => number")
        )]
    );
    assert!(
        diagnostics[0].help[0].contains("row `cast-targets`"),
        "{diagnostics:#?}"
    );
    // A built-in method named by a key of a literal type (I-270, INT-080):
    // the member's call, the key run after the receiver, its result viewed
    // as the cast's.
    let source = "function f(xs: number[], k: \"push\"): unknown {\n  return (xs[k] as (x: number) => unknown)(1);\n}\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert!(
        (0..typed_ast.exprs_len()).any(|index| {
            let expr = typed_ast.try_expr(ExprId(u32::try_from(index).unwrap())).unwrap();
            matches!(&expr.kind, TypedExprKind::Cast { value, check: None, .. }
                if matches!(typed_ast.try_expr(*value).unwrap().kind, TypedExprKind::MethodCall { .. } | TypedExprKind::GenericMethodCall { .. }))
        }),
        "{source}"
    );
    // By a key of several names (I-401): the call of the method each name
    // names (`keyed_calls`), its result viewed as the cast's.
    // (Each branch views the held receiver as its group's type.)
    let source = "function f(m: Map<string, number>, k: \"get\" | \"has\"): unknown {\n  return (m[k] as (x: string) => unknown)(\"a\");\n}\n";
    assert!(
        casts(source).contains(&cast(
            "(m[k] as (x: string) => unknown)(\"a\")",
            "unknown",
            "-"
        )),
        "{source}"
    );
    // A value that is no member through a cast: the cast's value, called.
    // A field asserted present under a `!` between casts: the call of the
    // asserted field on its receiver (`o.f!(1)`), its result viewed as the
    // cast's (I-395).
    for (source, at) in [
        (
            "function main(f: (x: number) => number): unknown {\n  return (f as (x: 1) => unknown)(1);\n}\n",
            "f as (x: 1) => unknown",
        ),
        (
            "function main(o: { f?: (x: number) => number }): unknown {\n  return (o.f! as (x: 1) => unknown)(1);\n}\n",
            "(o.f! as (x: 1) => unknown)(1)",
        ),
    ] {
        let found = casts(source);
        assert_eq!(found.len(), 1, "{source}");
        assert_eq!(
            (found[0].0.as_str(), found[0].2.as_str()),
            (at, "-"),
            "{source}"
        );
    }
    // A field's function through a cast is called so too, on its receiver.
    let source = "type F = { f: (x: number) => number };\nfunction main(o: F): unknown {\n  return (o.f as (x: 1) => unknown)(1);\n}\n";
    assert_eq!(
        casts(source),
        [cast("(o.f as (x: 1) => unknown)(1)", "unknown", "-")]
    );
}

#[test]
fn a_call_through_a_cast_whose_parameters_the_member_does_not_take_is_a_checked_cast() {
    // (INT-073's review, round 1.) A cast whose signature a method
    // declares, which TypeScript's assignability compares both ways: the
    // member does not take its parameters, so in `submilli` mode the cast
    // proves nothing (row `method-parameter-variance`, O-23, PRF-018,
    // D-919) and is one the run time checks, of a function type it tests
    // only in part (row `cast-targets`).
    let source = format!(
        "{CALLED}interface I {{\n  m(x: number | string): number;\n}}\nfunction main(): unknown {{\n  return (C.n as I[\"m\"])(5);\n}}\n"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        common::untested_cast("(x: string | number) => number"),
        "{source}"
    );
    assert!(
        diagnostics[0].help[0].contains("row `cast-targets`"),
        "{diagnostics:#?}"
    );
    // So too a cast of the method's value, held at the cast's type: a
    // cast TypeScript proves only by the parameters compared both ways.
    let source = "class K {\n  static n(x: number): number {\n    return x;\n  }\n}\ninterface I {\n  m(x: number | string): number;\n}\nfunction main(): unknown {\n  const f = K.n as I[\"m\"];\n  return f(5);\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>(),
        [common::untested_cast("(x: string | number) => number").as_str()],
        "{source}"
    );
    // A parameter the member takes only by its own method's parameters
    // compared both ways (`Q.f`'s `string` at `P.f`'s `string | number`):
    // no proof in `submilli` mode either (D-919), where TypeScript's would
    // call `C.n`, which calls `p.f(1)`, with a `Q` whose `f` takes strings.
    let source = "interface P {\n  f(x: string | number): number;\n}\ninterface Q {\n  f(x: string): number;\n}\nclass C {\n  static n(p: P): number {\n    return p.f(1);\n  }\n}\ninterface I {\n  m(p: Q): number;\n}\nfunction main(): unknown {\n  const q: Q = { f: (x: string) => x.length };\n  return (C.n as I[\"m\"])(q);\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>(),
        [common::untested_cast("(p: Q) => number").as_str()],
        "{source}"
    );
    // A parameter whose method takes the cast's in the strict relation
    // too (`P.f`'s at `Q.f`'s) proves the cast: the call lowers.
    let source = "interface P {\n  f(x: string | number): number;\n}\ninterface Q {\n  f(x: string): number;\n}\nclass C {\n  static n(q: Q): number {\n    return q.f(\"a\");\n  }\n}\ninterface I {\n  m(p: P): number;\n}\nfunction main(): unknown {\n  const p: P = { f: (x: string | number) => 1 };\n  return (C.n as I[\"m\"])(p);\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
}

/// The call of `source` at the text `at`, which must lower: its kind's
/// name, its arguments rendered, and the call's authored arguments (each
/// rendered), where it keeps them.
fn call_at(source: &str, at: &str) -> (String, Vec<String>, Option<Vec<String>>) {
    let typed_ast = lowered(source);
    let found = ids(&typed_ast).into_iter().find_map(|id| {
        let typed = expr(&typed_ast, id);
        if text_at(source, typed.span.start, typed.span.end) != at {
            return None;
        }
        let (kind, args): (&str, Vec<ExprId>) = match &typed.kind {
            TypedExprKind::Call { args, .. } => ("Call", args.clone()),
            TypedExprKind::MethodCall { args, .. } => ("MethodCall", args.clone()),
            TypedExprKind::GenericCall { args, .. } => {
                ("GenericCall", args.iter().map(|arg| arg.expr).collect())
            }
            TypedExprKind::GenericMethodCall { args, .. } => (
                "GenericMethodCall",
                args.iter().map(|arg| arg.expr).collect(),
            ),
            _ => return None,
        };
        let authored = typed_ast
            .authored_arguments
            .get(&(typed.span.file.0, typed.span.start, typed.span.end))
            .map(|elements| {
                elements
                    .iter()
                    .map(|element| render(&typed_ast, element.expr_id()))
                    .collect()
            });
        Some((
            kind.to_string(),
            args.iter().map(|arg| render(&typed_ast, *arg)).collect(),
            authored,
        ))
    });
    found.unwrap_or_else(|| panic!("no call at `{at}` in\n{source}"))
}

#[test]
fn a_generic_or_overloaded_cast_callee_is_the_members_call_at_the_casts_instance() {
    // (I-395.) The member's signature the relation relates to the
    // signature the call resolved to, instantiated in its context: a
    // generic member at the cast's types, a generic cast at the call's, a
    // cast of several signatures by the overload the call chose; the
    // result viewed as the cast's.
    let source = format!(
        "{CALLED}type Both = ((x: number) => number) & ((x: string) => number);\nclass D {{\n  static m(x: number | string): number {{\n    return typeof x === \"number\" ? x : x.length;\n  }}\n}}\nclass Box<T> {{\n  constructor(public v: T) {{}}\n  map<U>(f: (x: T) => U): U {{\n    return f(this.v);\n  }}\n}}\nfunction main(b: Box<number>): unknown {{\n  (C.g as (x: number) => unknown)(1);\n  (C.g as <U>(x: U) => number)(\"a\");\n  (D.m as Both)(\"ab\");\n  return (b.map as (f: (x: number) => string) => unknown)((x) => \"v\");\n}}\n"
    );
    let found = casts(&source);
    assert!(
        found.contains(&cast("(C.g as (x: number) => unknown)(1)", "unknown", "-")),
        "{found:#?}"
    );
    assert!(
        found.contains(&cast(
            "(b.map as (f: (x: number) => string) => unknown)((x) => \"v\")",
            "unknown",
            "-"
        )),
        "{found:#?}"
    );
    let typed_ast = lowered(&source);
    let type_args: Vec<String> = ids(&typed_ast)
        .into_iter()
        .filter_map(|id| match &expr(&typed_ast, id).kind {
            TypedExprKind::GenericCall { type_args, .. }
            | TypedExprKind::GenericMethodCall { type_args, .. } => Some(
                type_args
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(type_args, ["number", "string", "string"], "{source}");
    // (The overload's call is the member's own, of its one signature.)
    assert_eq!(
        call_at(&source, "(D.m as Both)(\"ab\")").1,
        ["\"ab\""],
        "{source}"
    );
}

#[test]
fn calls_through_casts_bind_their_arguments_as_javascript_does() {
    // (I-395.) More arguments than the member takes, fewer than it
    // requires, a spread into its fixed parameters, a template's
    // substitutions past them: every written argument evaluated in order
    // into the arguments' array, each parameter the read of its position
    // (`undefined` past the end), the extra ones not read; a member of no
    // parameter passes none, the back end evaluating the written ones.
    let classes = "class C {\n  static n(x: number): number {\n    return x;\n  }\n  static z(): number {\n    return 2;\n  }\n  static u(x: number | undefined, y: number | undefined): number {\n    return (x ?? 10) + (y ?? 100);\n  }\n  static t(s: readonly string[]): number {\n    return s.length;\n  }\n}\n";
    for (body, at, args, authored) in [
        (
            "(C.n as (x: number, y?: string) => number)(1, \"a\")",
            "(C.n as (x: number, y?: string) => number)(1, \"a\")",
            vec!["[1, \"a\"][0]"],
            Some(vec!["1", "\"a\""]),
        ),
        (
            "(C.z as (x: number) => number)(1)",
            "(C.z as (x: number) => number)(1)",
            vec![],
            Some(vec!["1"]),
        ),
        (
            "(C.u as (x?: number, y?: number) => number)(1)",
            "(C.u as (x?: number, y?: number) => number)(1)",
            vec!["[1][0]", "[1][1]"],
            Some(vec!["1"]),
        ),
        // (Review round 2's fix check.) A written argument after a spread
        // reaches its position whatever the spread holds.
        (
            "(C.u as (...x: number[]) => number)(1, ...xs, 3)",
            "(C.u as (...x: number[]) => number)(1, ...xs, 3)",
            vec!["[1, ...xs, 3][0]", "[1, ...xs, 3][1]"],
            Some(vec!["1", "xs", "3"]),
        ),
        (
            "(C.u as (...x: number[]) => number)(...xs)",
            "(C.u as (...x: number[]) => number)(...xs)",
            vec!["[...xs][0]", "[...xs][1]"],
            Some(vec!["xs"]),
        ),
        (
            "(C.t as (s: readonly string[], ...r: number[]) => number)`a${1}b`",
            "(C.t as (s: readonly string[], ...r: number[]) => number)`a${1}b`",
            vec!["[template, 1][0]"],
            None,
        ),
    ] {
        let source =
            format!("{classes}function main(xs: number[]): unknown {{\n  return {body};\n}}\n");
        let (kind, found_args, found_authored) = call_at(&source, at);
        assert_eq!(kind, "Call", "{source}");
        assert_eq!(found_args, args, "{source}");
        if let Some(authored) = authored {
            let authored: Vec<String> = authored.into_iter().map(str::to_string).collect();
            assert_eq!(found_authored, Some(authored), "{source}");
        }
    }
    // A parameter of no `undefined` the call may leave out (fewer written
    // arguments, or a spread of an array, through a rest parameter's cast):
    // no tree is both TypeScript's type and JavaScript's value; row
    // `cast-call-missing-argument` (O-172) rejects the cast (TS2352 with
    // the arity's reason, D-906), and its error covers the lowering's
    // refusal of the call.
    for body in [
        "(C.n as (...x: number[]) => number)()",
        "(C.n as (...x: number[]) => number)(...xs)",
        "(C.t as (...x: (readonly string[])[]) => number)()",
    ] {
        let source =
            format!("{classes}function main(xs: number[]): unknown {{\n  return {body};\n}}\n");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert!(
            diagnostics[0].message.starts_with("Conversion of type '")
                && diagnostics[0]
                    .help
                    .iter()
                    .any(|help| help.starts_with("Target signature provides too few arguments.")),
            "{source}\n{diagnostics:#?}"
        );
    }
    // A position the cast's type does not have (`() => number` of a
    // member of one required parameter): row `cast-call-absent-argument`
    // (O-189, D-935) rejects the cast as O-172 does (TS2352 with the
    // arity's reason), and its error covers the lowering's refusal of
    // the cast (a cast to a function type of fewer parameters, row
    // `cast-targets`).
    for body in ["(C.n as () => number)()", "(C.t as () => number)()"] {
        let source =
            format!("{classes}function main(xs: number[]): unknown {{\n  return {body};\n}}\n");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert!(
            diagnostics[0].message.starts_with("Conversion of type '")
                && diagnostics[0]
                    .help
                    .iter()
                    .any(|help| help.starts_with("Target signature provides too few arguments.")),
            "{source}\n{diagnostics:#?}"
        );
    }
    // A member's own arity through a cast passes the written arguments.
    let source = format!(
        "{classes}function main(): unknown {{\n  return (C.n as (x: number) => unknown)(1);\n}}\n"
    );
    assert_eq!(
        call_at(&source, "(C.n as (x: number) => unknown)(1)").1,
        ["1"]
    );
}

#[test]
fn a_propertys_function_called_past_its_parameters_through_a_cast_is_the_casts_value() {
    // (Review round 1.) A property may hold a function of more parameters
    // than its declared type: a call through a cast that passes arguments
    // past them, or a spread, calls the cast's value with every argument;
    // one within them is the member's own call, its result viewed.
    for (source, closure_args) in [
        (
            "function main(o: { f?: (x: number) => number }): number {\n  return (o.f! as (x: number, y?: number) => number)(1, 2);\n}\n",
            Some(2),
        ),
        (
            "function main(o: { f: (x: number) => number }): number {\n  return (o.f as (x: number, y?: number) => number)(1, 2);\n}\n",
            Some(2),
        ),
        (
            "class F {\n  f: (x: number) => number = (x) => x;\n}\nfunction main(c: F): number {\n  return (c.f as (x: number, y?: number) => number)(1, 2);\n}\n",
            Some(2),
        ),
        (
            "function main(o: { f: (x: number) => number }): number {\n  return (o.f as (x: number, y?: number) => number)(1);\n}\n",
            None,
        ),
    ] {
        let typed_ast = lowered(source);
        let closures: Vec<usize> = ids(&typed_ast)
            .into_iter()
            .filter_map(|id| match &expr(&typed_ast, id).kind {
                TypedExprKind::CallClosure { args, callee, .. }
                    if matches!(expr(&typed_ast, *callee).kind, TypedExprKind::Cast { .. }) =>
                {
                    Some(args.len())
                }
                _ => None,
            })
            .collect();
        match closure_args {
            Some(count) => assert_eq!(closures, [count], "{source}"),
            None => assert!(closures.is_empty(), "{source}"),
        }
    }
}

#[test]
fn a_dispatched_call_through_a_cast_binds_its_held_arguments() {
    // (Review round 1.) A union of classes' method through a cast, with
    // fewer arguments than a group's method requires, a spread into its
    // fixed parameters, and more than it takes: each group's call reads
    // the held arguments (`collect_spread` of them), as JavaScript binds
    // them.
    let classes = "class A {\n  m(x: number | undefined, y: number | undefined): number {\n    return (x ?? 7) + (y ?? 100);\n  }\n  t(s: readonly string[]): number {\n    return s.length * 10;\n  }\n}\nclass B {\n  m(x: number | undefined, y: number | undefined): number {\n    return (x ?? 8) * (y ?? 2);\n  }\n  t(s: readonly string[]): number {\n    return s.length * 100;\n  }\n}\n";
    for body in [
        "return (o.m as (...a: number[]) => number)(1);",
        "return (o.m as (...a: number[]) => number)(...xs);",
        "return (o.m as (x: number, y: number, z?: string) => number)(1, 2, \"z\");",
        "return (o.t as (s: readonly string[], ...r: number[]) => number)`a${1}b${2}c`;",
    ] {
        let source =
            format!("{classes}function main(o: A | B, xs: number[]): number {{\n  {body}\n}}\n");
        let typed_ast = lowered(&source);
        assert!(
            ids(&typed_ast)
                .into_iter()
                .any(|id| matches!(expr(&typed_ast, id).kind, TypedExprKind::Sequence { .. })),
            "{source}"
        );
    }
}

#[test]
fn a_union_member_of_methods_and_properties_called_past_its_parameters_is_dispatched() {
    // A method of some values and a property of others (a class's and an
    // object type's, a string's and an object's), called through a cast
    // past the member's parameters (I-416, INT-085, D-507): the member's
    // dispatched call, each property's function viewed as the cast's
    // signature's function type (no check) and called with every argument.
    for (source, arity) in [
        (
            "class A {\n  k = 1;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\ntype B = { m: (x: 1) => number };\nfunction main(u: A | B): number {\n  return (u.m as (x: 1, y: string) => number)(1, \"q\");\n}\n",
            2,
        ),
        (
            "function main(u: string | { charAt: (i: number) => string }): string {\n  return (u.charAt as (i: number, j: number) => string)(1, 2);\n}\n",
            2,
        ),
    ] {
        let typed_ast = lowered(source);
        let viewed = ids(&typed_ast).into_iter().any(|id| {
            let node = expr(&typed_ast, id);
            matches!(
                (&node.kind, &node.ty),
                (
                    TypedExprKind::Cast { check: None, .. },
                    Type::Function { params, .. },
                ) if params.len() == arity
            ) && ids(&typed_ast).into_iter().any(|call| {
                matches!(&expr(&typed_ast, call).kind,
                    TypedExprKind::CallClosure { callee, args, receiver: Some(_), .. }
                        if *callee == id && args.len() == arity)
            })
        });
        assert!(viewed, "{source}");
    }
    // A `!` around a cast to a type of `undefined`, of a member that holds
    // none, asserts nothing: the dispatched call (`unasserting_cast`).
    let typed_ast = lowered(
        "class A {\n  k = 1;\n  m(x: number): number {\n    return this.k + x;\n  }\n}\nclass B {\n  m = (x: number, y?: number): number => x + (y ?? 100);\n}\nfunction f(u: A | B): number {\n  return (u.m as ((x: number, y: number) => number) | undefined)!(1, 2);\n}\n",
    );
    assert!(ids(&typed_ast).into_iter().any(|id| matches!(
        expr(&typed_ast, id).kind,
        TypedExprKind::CallClosure {
            receiver: Some(_),
            ..
        }
    )));
    // A script interface's method beside an object type's property, read
    // by name off whatever object the value is and called with it (I-441,
    // INT-087, `own_calls`' plain rule): plainly, and through a cast as
    // the member's own call.
    for body in [
        "return u.m(1);",
        "return (u.m as (x: number, y: number) => number)(1, 2);",
    ] {
        let source = format!(
            "interface I {{\n  m(x: number): number;\n}}\ntype B = {{ m: (x: number) => number }};\nfunction main(u: I | B): number {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            ids(&typed_ast).into_iter().any(|id| matches!(
                expr(&typed_ast, id).kind,
                TypedExprKind::CallClosure {
                    receiver: Some(_),
                    ..
                }
            )),
            "{source}"
        );
    }
    let source = "class A {\n  k = 1;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\ntype B = { m: (x: 1) => number };\nfunction main(u: A | B): unknown {\n  return (u.m as (x: 1) => unknown)(1);\n}\n";
    lowered(source);
    // A union of script interfaces' methods through a cast past their
    // parameters is the method's call, read by name as the plain call is
    // (I-441's rule, INT-087), never the method read as a value.
    let source = "interface I {\n  v: number;\n  m(x: number, y?: number): number;\n}\ninterface J {\n  v: number;\n  m(x: number, y?: number): number;\n  z: number;\n}\nfunction main(o: I | J): number {\n  return (o.m as (x: number, y: number, z: number) => number)(1, 2, 3);\n}\n";
    lowered(source);
}

#[test]
fn a_non_null_assertion_around_a_cast_of_a_method_is_the_cast() {
    // (Review round 1.) Of a cast's type that holds no `undefined`, or of a
    // method, present: the assertion tests nothing, and the call is the
    // member's through the cast.
    for body in [
        "return ((C.n as (x: number) => number)!)(1);",
        "return ((C.n as ((x: number) => number) | undefined)!)(1);",
        "return (C.n as (x: number) => number)!!(1);",
    ] {
        let source = format!("{CALLED}function main(): number {{\n  {body}\n}}\n");
        let typed_ast = lowered(&source);
        assert!(
            !ids(&typed_ast)
                .into_iter()
                .any(|id| matches!(expr(&typed_ast, id).kind, TypedExprKind::FunctionRef { .. })),
            "{source}"
        );
    }
    // An optional field's function asserted after a cast that may be
    // `undefined` keeps its assertion: the cast's value, asserted, called.
    let source = "function main(o: { f?: (x: number) => number }): unknown {\n  return ((o.f as ((x: number) => unknown) | undefined)!)(1);\n}\n";
    let typed_ast = lowered(source);
    assert!(
        ids(&typed_ast).into_iter().any(|id| matches!(
            expr(&typed_ast, id).kind,
            TypedExprKind::NonNullAssert { .. }
        )),
        "{source}"
    );
}

#[test]
fn an_optional_member_asserted_through_a_cast_is_its_asserted_call() {
    // (I-395.) An optional member under a `!` (no class's or interface's
    // method) through a cast to a type of another result: the call of the
    // asserted member, `o.m!(1)`, its result viewed as the cast's.
    for (source, view) in [
        (
            "function main(o: { k: number; m?(x: number): number }): unknown {\n  return (o.m! as (x: number) => unknown)(1);\n}\n",
            "(o.m! as (x: number) => unknown)(1)",
        ),
        (
            "function main(h: string | { at?(i: number): string }): unknown {\n  return (h.at! as (i: number) => unknown)(0);\n}\n",
            "(h.at! as (i: number) => unknown)(0)",
        ),
        (
            "function main(o: { m?(x: number): number }): unknown {\n  return ((o.m)!! as (x: number) => unknown)(1);\n}\n",
            "((o.m)!! as (x: number) => unknown)(1)",
        ),
    ] {
        let found = casts(source);
        assert!(
            found.contains(&cast(view, "unknown", "-")),
            "{source}\n{found:#?}"
        );
    }
}

#[test]
fn an_optional_call_through_a_cast_of_a_method_calls_the_method() {
    // (I-395.) A `?.` call through a cast to `F | undefined` of a class's
    // method (in a chain of its own too) or of a member a primitive has as
    // a method: the call of the member, which the `?.` tests nothing of
    // (a class's method is on its prototype; a string's is its
    // interface's), or the dispatch's test of the field of the objects
    // that hold it (I-349).
    for (source, view) in [
        (
            "class C {\n  k = 3;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\nfunction main(c: C | undefined): number {\n  return (c?.m as ((x: 1) => number) | undefined)?.(1) ?? 0;\n}\n",
            None,
        ),
        (
            "class C {\n  k = 3;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\nfunction main(c: C): number {\n  return (c.m as ((x: 1) => number) | undefined)?.(1) ?? 0;\n}\n",
            None,
        ),
        (
            "function main(h: string): unknown {\n  return (h.at as ((i: number) => unknown) | undefined)?.(1);\n}\n",
            Some("(h.at as ((i: number) => unknown) | undefined)?.(1)"),
        ),
        (
            "function main(h: string | { at?: (i: number) => string }): unknown {\n  return (h.at as ((i: number) => unknown) | undefined)?.(1);\n}\n",
            None,
        ),
    ] {
        let found = casts(source);
        if let Some(view) = view {
            assert!(
                found.contains(&cast(view, "unknown", "-")),
                "{source}\n{found:#?}"
            );
        }
        // No method read as a value: no closure of one, no refusal.
        let typed_ast = lowered(source);
        assert!(
            !ids(&typed_ast)
                .into_iter()
                .any(|id| matches!(expr(&typed_ast, id).kind, TypedExprKind::FunctionRef { .. })),
            "{source}"
        );
    }
}

#[test]
fn a_call_through_a_cast_in_a_program_with_errors_adds_no_error_of_the_lowerings() {
    // (INT-026.) Beside an unrelated error, and with an argument the
    // checker rejects: the checker's errors alone.
    for (body, error) in [
        (
            "const z: number = \"x\";\n  return (C.m as () => unknown)();",
            "Type 'string' is not assignable to type 'number'.",
        ),
        (
            "return (C.n as (x: number) => unknown)(\"a\");",
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ),
        // (I-395.) A generic member, more arguments, fewer, a spread, a
        // `!` and a `?.` through a cast, beside an error.
        (
            "const z: number = \"x\";\n  (C.g as (x: number) => unknown)(1);\n  (C.n as (x: number, y?: string) => number)(1, \"a\");\n  (C.n as (x: number, ...y: number[]) => number)(1, ...xs);\n  (o.m! as (x: number) => unknown)(1);\n  return (c?.i as ((x: number) => number) | undefined)?.(1);",
            "Type 'string' is not assignable to type 'number'.",
        ),
        // An argument past the member's parameters the checker rejects.
        (
            "return (C.n as (x: number, y?: string) => number)(1, 2);",
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
        ),
    ] {
        let source = format!(
            "{CALLED}function main(xs: number[], o: {{ m?(x: number): number }}, c: C | undefined): unknown {{\n  {body}\n}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let messages: Vec<_> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, [error], "{source}");
    }
}

#[test]
fn a_mixed_member_past_its_parameters_by_a_spread_an_assertion_a_question_dot_or_a_union_property_is_dispatched()
 {
    // (INT-085's reviews, round 2; I-446, INT-087.) A spread, a `!` before
    // the cast, a property optional or of no one function type, a `?.`:
    // each property's function called through the cast's signature with
    // every argument (a spread's bound by the cast's parameters), the
    // method by its declaration, on the receiver.
    let a = "class A {\n  k = 1;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\n";
    for (classes, body) in [
        (
            "class B {\n  m = (x: 1, y?: string): number => 100;\n}\n",
            "const xs: [string] = [\"abc\"];\n  return (u.m as (x: 1, y: string) => number)(1, ...xs);",
        ),
        (
            "class B {\n  m?: (x: 1, y?: number) => number;\n}\n",
            "return (u.m! as (x: 1, y: number) => number)(1, 2);",
        ),
        (
            "class B {\n  m: ((x: 1) => number) | ((x: 1, y?: string) => number) = (x: 1) => 1;\n}\n",
            "return (u.m as (x: 1, y: string) => number)(1, \"q\");",
        ),
        (
            "class B {\n  m = (x: 1, y?: string): number => 100;\n}\n",
            "return (u.m as (x: 1, y: string) => number)?.(1, \"q\") ?? 0;",
        ),
        (
            "class B {\n  m?: (x: 1, y?: number) => number;\n}\n",
            "return (u.m as ((x: 1, y: number) => number) | undefined)?.(1, 2) ?? 0;",
        ),
    ] {
        let source = format!("{a}{classes}function f(u: A | B): number {{\n  {body}\n}}\n");
        let typed_ast = lowered(&source);
        assert!(
            ids(&typed_ast).into_iter().any(|id| matches!(
                expr(&typed_ast, id).kind,
                TypedExprKind::CallClosure {
                    receiver: Some(_),
                    ..
                }
            )),
            "{source}"
        );
    }
    // A cast its types do not prove (`x: number` into the property's `x:
    // 1`, a function type compared strictly), through `?.`: the cast's
    // refusal (row `cast-targets`), not the method read as a value.
    let source = format!(
        "{a}class B {{\n  m?: (x: 1, y?: number) => number;\n}}\nfunction f(u: A | B): number {{\n  return (u.m as ((x: number, y: number) => number) | undefined)?.(1, 2) ?? 0;\n}}\n"
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        common::untested_cast("((x: number, y: number) => number) | undefined"),
        "{source}"
    );
}

/// A `never` of TypeScript's proves every cast: of an empty array that a place holds, or of an
/// element of one, the type of that place does (O-40, D-2013).
#[test]
fn a_cast_of_what_an_empty_array_gives_is_proven_by_the_type_of_its_holder() {
    let among = |body: &str| {
        format!(
            "type SN = string | number;\nfunction f(w: boolean, u: () => never): void {{\n  let o: SN[] = []; let b: string[] = [];\n  {body}\n}}\n"
        )
    };
    let checks = |body: &str| -> Vec<(String, String)> {
        casts(&among(body))
            .into_iter()
            .map(|(text, _, check)| (text, check))
            .collect()
    };
    // (The body, the cast, its check.)
    for (body, cast, check) in [
        (
            "const c = (o = []); c[0]! as string;",
            "c[0]! as string",
            "string",
        ),
        ("const c = (o = []); c[0]! as SN;", "c[0]! as SN", "-"),
        (
            "const c = (b = []); c[0]! as string;",
            "c[0]! as string",
            "-",
        ),
        (
            "const c = (o = []); c as string[];",
            "c as string[]",
            "string[]",
        ),
        ("const c = (o = []); c as SN[];", "c as SN[]", "-"),
        (
            "const c = (o = []); [...c] as string[];",
            "[...c] as string[]",
            "string[]",
        ),
        (
            "const c = (o = []); const q = { v: c[0]! }; q as { v: string };",
            "q as { v: string }",
            "{ v: string }",
        ),
        (
            "const c = (o = []); for (const x of c) { x as string; }",
            "x as string",
            "string",
        ),
        (
            "let c = (b = []); if (w) c = (o = []); c[0]! as string;",
            "c[0]! as string",
            "string",
        ),
        (
            "let c = (o = []); c = (b = []); c[0]! as string;",
            "c[0]! as string",
            "-",
        ),
        // To TypeScript's own type, which took the array or its element in.
        (
            "const c = (o = []); const h = w ? [\"q\"] : c; h as string[];",
            "h as string[]",
            "string[]",
        ),
        (
            "const c = (o = []); [...c, \"q\"] as string[];",
            "[...c, \"q\"] as string[]",
            "string[]",
        ),
        // Of an array that a variable alone holds, by the types that its readers put in it.
        (
            "const c = { x: [] }; (c.x as string[]).push(\"a\"); c.x as string[];",
            "c.x as string[]",
            "-",
        ),
        (
            "const c = { x: [] }; c.x as string[];",
            "c.x as string[]",
            "-",
        ),
        // A literal that no one fills yet, and a value that is none at all.
        ("[] as string[];", "[] as string[]", "-"),
        ("u() as string;", "u() as string", "-"),
    ] {
        let found = checks(body);
        assert_eq!(
            found
                .last()
                .map(|(text, check)| (text.as_str(), check.as_str())),
            Some((cast, check)),
            "{body}"
        );
    }
    // To its own type where the holder's is that too, or where it is of no element, the operand.
    for body in [
        "const c = (b = []); const h = w ? [\"q\"] : c; h as string[];",
        "const c = (o = []); c as typeof c;",
    ] {
        assert!(checks(body).is_empty(), "{body}");
    }
    let found = checks("const c = { x: [] }; (c.x as SN[]).push(1); c.x as string[];");
    let tests: Vec<&str> = found.iter().map(|(_, check)| check.as_str()).collect();
    assert_eq!(tests, ["-", "string[]"]);
}
