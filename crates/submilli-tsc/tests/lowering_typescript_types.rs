//! The types of a `TypedAst` where they were not TypeScript's (INT-127):
//! each program's expressions, by their source text, and its slots, at the
//! types TypeScript gives them. What a type does at run time is the parity
//! crate's (`tests/lowering/1189_*.ts`, `1191_*.ts`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{FieldNarrowingTest, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The text of `source` at `span`.
fn text_of(source: &str, span: submilli_front_end::Span) -> String {
    let at = |offset: u32| usize::try_from(offset).unwrap();
    source[at(span.start)..at(span.end)].to_string()
}

/// The types of the expressions of `source` written `text`, in the tree's
/// order, each once; `source` must lower.
fn types_of(source: &str, text: &str) -> Vec<String> {
    let typed_ast = lowered(source);
    let mut found: Vec<String> = Vec::new();
    for index in 0..typed_ast.exprs_len() {
        let id = ExprId(u32::try_from(index).unwrap());
        let expression = typed_ast.try_expr(id).unwrap();
        let ty = expression.ty.to_string();
        if text_of(source, expression.span) == text && !found.contains(&ty) {
            found.push(ty);
        }
    }
    found
}

/// The type of the local `name` of `source`, which must lower.
fn local(source: &str, name: &str) -> String {
    let typed_ast = lowered(source);
    (0..typed_ast.stmts_len())
        .find_map(|index| {
            let id = StmtId(u32::try_from(index).unwrap());
            match &typed_ast.try_stmt(id).unwrap().kind {
                TypedStmtKind::Let {
                    name: local, ty, ..
                }
                | TypedStmtKind::Const {
                    name: local, ty, ..
                } if local.name == name => Some(ty.to_string()),
                _ => None,
            }
        })
        .unwrap_or_else(|| panic!("no local `{name}` in {source}"))
}

/// The type of the global `name` of `source`, which must lower.
fn global(source: &str, name: &str) -> Type {
    let typed_ast = lowered(source);
    typed_ast
        .globals
        .iter()
        .find(|global| global.name.name == name)
        .unwrap_or_else(|| panic!("no global `{name}` in {source}"))
        .ty
        .clone()
}

/// The type of the first parameter of the function `f` of `source`.
fn parameter(source: &str) -> Type {
    let typed_ast = lowered(source);
    typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == "f")
        .unwrap_or_else(|| panic!("no function `f` in {source}"))
        .params[0]
        .ty
        .clone()
}

#[test]
fn a_member_of_an_enum_of_one_value_is_the_enum() {
    // I-609: `NaN` twice makes TypeScript one member type, the enum's.
    let source = |members: &str| {
        format!(
            "enum E {{ {members} }}\nfunction f(): void {{\n  const a: E.A = E.A;\n  const b: E = E.B;\n}}\n"
        )
    };
    let nan = source("A = NaN, B = NaN");
    assert_eq!(local(&nan, "a"), "E");
    assert_eq!(local(&nan, "b"), "E");
    assert_eq!(types_of(&nan, "E.A"), ["E"]);
    assert_eq!(types_of(&nan, "E.B"), ["E"]);
    // Two values: each member its own type.
    let two = source("A = NaN, B = 1");
    assert_eq!(local(&two, "a"), "E.A");
    assert_eq!(local(&two, "b"), "E");
    assert_eq!(types_of(&two, "E.B"), ["E.B"]);
}

#[test]
fn a_generic_value_a_rest_takes_apart_is_of_its_constraint() {
    // I-610: the initializer of a pattern reads a type parameter's value at
    // its constraint, narrowed, with a rest or without.
    let source = |pattern: &str| {
        format!(
            "function f<T extends {{ kind: \"a\"; a: string }} | {{ kind: \"b\"; b: number }}>(t: T): void {{\n  if (t.kind === \"a\") {{ const {pattern} = t; }}\n}}\n"
        )
    };
    for pattern in ["{ kind, ...rest }", "{ kind }"] {
        let types = types_of(&source(pattern), "t");
        assert!(
            types.contains(&"{ a: string; kind: \"a\" }".to_string()),
            "{pattern}: {types:?}"
        );
    }
    let params = "type Params = { foo: string } & ({ tag: \"a\"; n: number } | { tag: \"b\"; n: string });\nfunction g<P extends Params>(params: P): void { const { foo, ...rest } = params; }\n";
    let types = types_of(params, "params");
    assert!(types.contains(&"Params".to_string()), "{types:?}");
    // Of a constraint that is no union: the type parameter.
    let source = "function f<T extends { a: string }>(t: T): void { const { ...rest } = t; }\n";
    assert_eq!(types_of(source, "t"), ["T"]);
}

#[test]
fn a_loop_s_key_over_a_generic_object_is_the_key_typescript_extracts() {
    // I-611: a declared key; every read, a closure's too, is the binding's.
    let key = |source: &str| types_of(source, "k");
    assert_eq!(
        key(
            "function f<T extends object>(o: T): void {\n  for (const k in o) { const g = () => k; const s: string = k; }\n}\n"
        ),
        ["Extract<keyof T, string>"]
    );
    assert_eq!(
        key(
            "function f<K extends string, T>(o: { [P in K]: T }): void {\n  for (let k in o) { const s: string = k; }\n}\n"
        ),
        ["Extract<K, string>"]
    );
    // Of an object that is not generic, and of a variable declared before.
    assert_eq!(
        key(
            "function f(o: { a: number }): void {\n  for (const k in o) { const s: string = k; }\n}\n"
        ),
        ["string"]
    );
    let declared = key(
        "function f<T extends object>(o: T): void {\n  let k: string;\n  for (k in o) { const s: string = k; }\n}\n",
    );
    assert!(
        declared.contains(&"string".to_string())
            && !declared.iter().any(|ty| ty.contains("Extract")),
        "{declared:?}"
    );
}

#[test]
fn an_optional_call_that_finds_its_method_is_widened_by_undefined() {
    // I-612: through `super`, whose method the base's prototype has.
    let source = |body: &str, call: &str| {
        format!(
            "class Base {{ method?(): number {body} }}\nclass D extends Base {{ m() {{ return {call}; }} }}\n"
        )
    };
    for call in ["super.method?.()", "super[\"method\"]?.()"] {
        let source = source("{ return 1; }", call);
        assert!(
            types_of(&source, call).contains(&"number | undefined".to_string()),
            "{call}"
        );
    }
    // No `?.`: the method's own result.
    let plain = "class Base { method(): number { return 1; } }\nclass D extends Base { m() { return super.method(); } }\n";
    assert_eq!(types_of(plain, "super.method()"), ["number"]);
    // A method a class may declare with no body, which a call dispatches.
    let dispatched = "class B { m?(): number; }\nfunction f(b: B): void { const n = b.m?.(); }\n";
    assert_eq!(local(dispatched, "n"), "number | undefined");
}

#[test]
fn an_intersection_with_a_generic_mapped_type_keeps_it() {
    // I-613: a parameter's, a spread's.
    assert_eq!(
        parameter(
            "function f<T>(a: { weak?: string } & Readonly<T> & { name: \"ok\" }): void {}\n"
        )
        .to_string(),
        "{ weak?: string } & Readonly<T> & { name: \"ok\" }"
    );
    let spread = "function f<T extends { a: string }>(obj: T): void {\n  let { a, ...rest } = obj;\n  const o = { ...rest, b: a };\n}\n";
    assert_eq!(local(spread, "o"), "Omit<T, \"a\"> & { b: string }");
    // One no type parameter is in stays one object type.
    assert_eq!(
        parameter("function f(a: { weak?: string } & Readonly<{ x: 1 }>): void {}\n").to_string(),
        "{ weak?: string; readonly x: 1 }"
    );
    // A union's member too.
    assert_eq!(
        parameter("function f<T>(a: (Partial<T> & { n: 1 }) | { n: 2 }): void {}\n").to_string(),
        "{ n: 2 } | Partial<T> & { n: 1 }"
    );
}

#[test]
fn an_element_of_a_union_with_a_generic_mapped_part_is_read_by_name() {
    // I-613: every value is a plain object, which the tree reads by name
    // through a view: the receiver of the element, cast with no check.
    let view = |ty: &str, body: &str| {
        let source = format!(
            "function f<T extends object>(r: {ty}, k: \"a\" | \"n\"): unknown {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        (0..typed_ast.exprs_len())
            .filter_map(|index| {
                let id = ExprId(u32::try_from(index).unwrap());
                match &typed_ast.try_expr(id).unwrap().kind {
                    TypedExprKind::IndexAccess { receiver, .. } => {
                        Some(typed_ast.try_expr(*receiver).unwrap().ty.clone())
                    }
                    _ => None,
                }
            })
            .collect::<Vec<Type>>()
    };
    let union = "(Partial<T> & { a: 1; n: 1 }) | { a: 2; n: 2 }";
    for body in ["return r[k];", "const { [k]: v } = r; return v;"] {
        let views = view(union, body);
        assert!(
            matches!(views.as_slice(), [Type::Refined { ty, .. }] if **ty == Type::any_object()),
            "{body}: {views:?}"
        );
    }
    // Read by name as it is: no union, no generic part.
    for ty in [
        "Partial<T> & { a: 1; n: 1 }",
        "{ a: 1; n: 1 } | { a: 2; n: 2 }",
    ] {
        let views = view(ty, "return r[k];");
        assert!(
            !views.is_empty() && !matches!(views[0], Type::Refined { .. }),
            "{ty}: {views:?}"
        );
    }
}

#[test]
fn an_intersection_too_large_to_write_out_is_the_object_of_its_known_members() {
    // An alias applied twice in each of nested aliases: TypeScript shares
    // each, the tree writes each use. Sixty-four intersections are written;
    // past them, and where the type has no end, the members TypeScript
    // knows are, in bounded time.
    let chain = |levels: usize| {
        let mut source = String::from("type L0<T> = Readonly<T> & Partial<T>;\n");
        for level in 1..=levels {
            writeln!(
                source,
                "type L{level}<T> = Readonly<L{previous}<T>> & Partial<L{previous}<T>>;",
                previous = level - 1
            )
            .unwrap();
        }
        writeln!(
            source,
            "function f<T extends {{ w?: number }}>(o: L{levels}<T>): void {{}}"
        )
        .unwrap();
        source
    };
    // (Level 5 holds 63.)
    let written = |source: &str| parameter(source).without_aliases().clone();
    assert!(matches!(written(&chain(5)), Type::Intersection(_)));
    assert!(matches!(written(&chain(6)), Type::Object { .. }));
    let started = Instant::now();
    assert!(matches!(written(&chain(30)), Type::Object { .. }));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    for body in ["D<T>", "D<T[K]>", "{ a: D<T>; b: D<T[K]> }"] {
        let source = format!(
            "type D<T> = {{ [K in keyof T]: {body} }} & {{ x: number }};\nfunction f<T extends object>(o: D<T>): number {{ return o.x; }}\n"
        );
        assert_eq!(written(&source).to_string(), "{ x: number }", "{body}");
    }
}

/// Sixty-four nested aliases, each an intersection with a generic mapped type
/// that holds the last; a parameter of the `levels`th.
fn nested(levels: usize) -> String {
    let mut source = String::from("type L1<T> = Partial<T> & { x: number };\n");
    for level in 2..=levels {
        let previous = level - 1;
        writeln!(
            source,
            "type L{level}<T> = Partial<T> & {{ x: number; q?: L{previous}<T> }};"
        )
        .unwrap();
    }
    writeln!(
        source,
        "function f<T>(o: L{levels}<T>): number {{ return o.x; }}"
    )
    .unwrap();
    source
}

#[test]
fn an_intersection_nested_too_deep_is_the_object_of_its_known_members() {
    // (Each holds an object type that holds the next: two types a level, and
    // the parts of the deepest one.)
    let is_kept = |levels: usize| {
        let written = parameter(&nested(levels));
        matches!(written.without_aliases(), Type::Intersection(_))
    };
    let deepest = (1..80).take_while(|levels| is_kept(*levels)).count();
    assert!((20..=32).contains(&deepest), "{deepest}");
    assert!(!is_kept(deepest + 1) && !is_kept(79));
}

#[test]
fn an_intersection_that_holds_itself_through_known_members_ends() {
    // Interfaces beside each other are written as the object type of their
    // members, whose merged types no part writes: here one is the
    // intersection asked about.
    for (declarations, ty) in [
        (
            "interface A<T> { child?: Omit<T, \"id\"> }\ninterface B<T> { child?: { up: Tree<T>; x: number } }\ntype Tree<T> = A<T> & B<T>;",
            "Tree<T>",
        ),
        (
            "class A<T> { next?: Readonly<T> = undefined; }\ninterface B<T> { next?: { q: P<T>[] } }\ntype P<T> = A<T> & B<T>;",
            "P<T>",
        ),
        // Through a mapped type of an interface, which is written by its
        // members; a type parameter's bound; an alias's label.
        (
            "interface Up<T> { up?: Tree<T>; z: 1 }\ntype Tree<T> = Partial<T> & { x: number; o?: Omit<Up<T>, \"z\"> };",
            "Tree<T>",
        ),
        (
            "interface A<T> { next: Partial<T> }\ninterface B<T> { next: { q: A<T> & B<T> } }",
            "Partial<T> & { q: A<T> & B<T> }",
        ),
        (
            "type Tree<T> = Partial<T> & { x: number; m?: <U extends Tree<T>>(u: U) => void };",
            "Tree<T>",
        ),
        (
            "type Tag<V, W> = { v: V; w?: W };\ntype Tree<T> = Partial<T> & { x: number; m?: Tag<T, Tree<T>> };",
            "Tree<T>",
        ),
    ] {
        let source = format!("{declarations}\nfunction f<T>(o: {ty}): void {{}}\n");
        // (A type that holds itself with no name to end at has no form:
        // refused at the review base too.)
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        for diagnostic in &diagnostics {
            assert!(
                diagnostic.message.contains("cannot lower"),
                "{source}\n{diagnostic:?}"
            );
        }
    }
    // An interface that holds it by reference ends there.
    assert_eq!(
        parameter(
            "interface Up<T> { up?: Up<T> & Partial<T> }\nfunction f<T>(o: Up<T> & Partial<T>): void {}\n"
        )
        .to_string(),
        "Up<T> & Partial<T>"
    );
}

#[test]
fn an_alias_s_argument_its_body_does_not_name_is_not_written_out() {
    // `D` of twenty-five levels has 2^25 types, which nothing writes.
    let source = "type D<T, P extends unknown[]> = P[\"length\"] extends 25 ? T : { a: D<T, [...P, 1]>; b: D<T, [...P, 2]> };\ntype Tag<T, B> = { v: T };\nfunction f<T>(x: Partial<T> & { x: Tag<T, D<T, []>> }): void {}\n";
    let started = Instant::now();
    assert!(matches!(parameter(source), Type::Intersection(_)));
    // One it names is, within the bound.
    let named = source.replace("{ v: T }", "{ v: T; w?: B }");
    let (_, diagnostics) = typecheck_to_typed_ast(&named, FILE);
    assert!(!diagnostics.is_empty());
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_literal_of_spreads_alone_of_a_type_too_large_to_write_out_is_viewed_as_it() {
    let options = "type Options<T> = Partial<T> & { retries: number; fallback?: Options<T> };\n";
    let two = format!(
        "{options}function f<T>(a: Options<T>, b: Options<T>): void {{ const c = {{ ...a, ...b }}; }}\n"
    );
    assert!(local(&two, "c").contains("retries: number"));
    let beside = format!(
        "{options}function f<T>(a: Options<T>, b: {{ y: number }}): void {{ const c = {{ ...b, ...a }}; }}\n"
    );
    lowered(&beside);
}

#[test]
fn an_intersection_with_a_class_s_instance_is_the_object_of_its_known_members() {
    // (The back end reads a class's members by the class.)
    for (part, field) in [
        ("Held", "v: number"),
        ("Map<string, number>", "size: number"),
    ] {
        let source = format!(
            "class Held {{ constructor(public v: number = 3) {{}} }}\nfunction f<T>(o: Readonly<T> & {part}): void {{}}\n"
        );
        let written = parameter(&source);
        assert!(
            matches!(written.without_aliases(), Type::Object { .. }),
            "{written}"
        );
        assert!(written.to_string().contains(field), "{written}");
    }
    // One in a member is that member's.
    assert_eq!(
        parameter("class Held { v = 1; }\nfunction f<T>(o: Readonly<T> & { h: Held }): void {}\n")
            .to_string(),
        "Readonly<T> & { h: Held }"
    );
}

/// The check of the one checked cast of `source`, which must lower, with its
/// target.
fn checked_cast(source: &str) -> (String, String) {
    let typed_ast = lowered(source);
    let mut casts = (0..typed_ast.exprs_len()).filter_map(|index| {
        let id = ExprId(u32::try_from(index).unwrap());
        match &typed_ast.try_expr(id).unwrap().kind {
            TypedExprKind::Cast {
                target_ty,
                check: Some(check),
                ..
            } => Some((target_ty.to_string(), check.to_string())),
            _ => None,
        }
    });
    let cast = casts.next().unwrap();
    assert_eq!(casts.next(), None, "{source}");
    cast
}

#[test]
fn a_cast_to_an_intersection_with_a_generic_mapped_type_tests_its_known_members() {
    let cast = |target: &str| {
        checked_cast(&format!(
            "interface Box<T> {{ w: Partial<T> & {{ x: number }} }}\ninterface Of<U> {{ v: U }}\nfunction f<T extends object>(u: unknown): void {{ const v = u as {target}; }}\n"
        ))
    };
    assert_eq!(
        cast("Partial<T> & { x: number }"),
        ("Partial<T> & { x: number }".into(), "{ x: number }".into())
    );
    assert_eq!(
        cast("(Partial<T> & { x: number })[]"),
        (
            "(Partial<T> & { x: number })[]".into(),
            "{ x: number }[]".into()
        )
    );
    // An interface's member is tested as its declaration's.
    assert_eq!(cast("Box<T>"), ("Box<T>".into(), "Box<T>".into()));
    assert_eq!(
        cast("Of<Partial<T> & { x: number }>"),
        (
            "Of<Partial<T> & { x: number }>".into(),
            "Of<{ x: number }>".into()
        )
    );
    // `JSON.parse`'s slot is a cast.
    assert_eq!(
        checked_cast(
            "function f<T>(text: string): void { const v: Partial<T> & { x: number } = JSON.parse(text); }\n"
        ),
        ("Partial<T> & { x: number }".into(), "{ x: number }".into())
    );
    // A member only the mapped type has is of a type no test tells, and so
    // is the mapped type alone (row `cast-erased`).
    for (bound, target) in [
        ("{ a: number }", "Partial<T> & { x: number }"),
        ("{ a: number }", "Box<T>"),
        ("object", "Partial<T>"),
    ] {
        let source = format!(
            "interface Box<T extends {bound}> {{ w: Partial<T> & {{ x: number }} }}\nfunction f<T extends {bound}>(u: unknown): void {{ const v = u as {target}; }}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert!(
            diagnostics[0]
                .message
                .contains("cannot be checked at run time"),
            "{source}\n{diagnostics:#?}"
        );
    }
}

/// The runtime test of the type written `of` in the tree of `source`: its
/// members, or the fields of a class, as text.
fn tested_as(source: &str, of: &str) -> String {
    let typed_ast = lowered(source);
    let tests = typed_ast.runtime_type_tests.iter();
    let interfaces = tests.filter_map(|(key, test)| match test {
        FieldNarrowingTest::Interface(interface) if key.without_aliases().to_string() == of => {
            Some(
                interface
                    .members
                    .iter()
                    .map(|(name, member)| format!("{name}: {}", member.ty.without_aliases()))
                    .collect::<Vec<_>>()
                    .join("; "),
            )
        }
        _ => None,
    });
    let classes = typed_ast
        .runtime_class_fields
        .iter()
        .filter(|(key, _)| key.without_aliases().to_string() == of)
        .map(|(_, fields)| fields.without_aliases().to_string());
    let tested: Vec<String> = interfaces.chain(classes).collect();
    assert_eq!(tested.len(), 1, "{source}\n{tested:?}");
    tested.concat()
}

#[test]
fn a_declaration_is_tested_by_the_known_members_of_its_types() {
    let source = |declared: &str, target: &str| {
        format!(
            "type S<T> = {{ [K in keyof T]: string }} & {{ x: number }};\n{declared}\nfunction f<T extends {{ a: number }}>(u: unknown): void {{ const v = u as {target}; }}\n"
        )
    };
    // A member of the mapped type alone is one TypeScript knows.
    let own = source("interface Z<T extends { a: number }> { p: S<T> }", "Z<T>");
    assert_eq!(tested_as(&own, "Z<T>"), "p: { a: string; x: number }");
    let base = source(
        "interface Of<U> { v: U }\ninterface Z<T extends { a: number }> extends Of<S<T>> { z: number }",
        "Z<T>",
    );
    assert_eq!(
        tested_as(&base, "Z<T>"),
        "v: { a: string; x: number }; z: number"
    );
    let class = source(
        "class C<U> { constructor(public v: U) {} }",
        "C<{ [K in keyof T]: string } & { x: number }>",
    );
    assert_eq!(
        tested_as(&class, "C<{ a: string; x: number }>"),
        "{ v: { a: string; x: number } }"
    );
    // A class whose fields, or whose base's, name its type parameter in the
    // mapped type alone is not told apart by them (row `cast-targets`).
    for declared in [
        "class Z<T extends { a: number }> { constructor(public p: { [K in keyof T]: string } & { x: number }) {} }",
        "class C<U> { constructor(public v: U) {} }\nclass Z<T extends { a: number }> extends C<{ [K in keyof T]: string } & { x: number }> { z = 1; }",
    ] {
        let source = source(declared, "Z<T>");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert!(
            diagnostics[0]
                .message
                .contains("a cast to `Z<T>` cannot be checked at run time"),
            "{source}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn a_call_checked_by_its_type_argument_is_checked_by_the_known_members() {
    // `Response#json<T>` tests its result by `T`, as a cast to it does; the
    // call is of TypeScript's type.
    let call = |bound: &str, call: &str| {
        format!(
            "import * as http from \"submilli:http\";\ntype W<T> = Partial<T> & {{ x: number }};\nfunction f<T extends {bound}>(r: http.Response): void {{ {call}; }}\n"
        )
    };
    for written in ["const v = r.json<W<T>>()", "const v: W<T> = r.json()"] {
        let source = call("object", written);
        let typed_ast = lowered(&source);
        let calls: Vec<(String, String)> = (0..typed_ast.exprs_len())
            .filter_map(|index| {
                let id = ExprId(u32::try_from(index).unwrap());
                let expression = typed_ast.try_expr(id).unwrap();
                match &expression.kind {
                    TypedExprKind::GenericMethodCall { type_args, .. } => Some((
                        type_args[0].without_aliases().to_string(),
                        expression.ty.without_aliases().to_string(),
                    )),
                    _ => None,
                }
            })
            .collect();
        assert_eq!(
            calls,
            [(
                "{ x: number }".to_string(),
                "Partial<T> & { x: number }".to_string()
            )],
            "{written}"
        );
    }
    // A member only the mapped type has is of a type no test tells.
    let source = call("{ a: number }", "const v = r.json<W<T>>()");
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(
        diagnostics[0]
            .message
            .contains("cannot be checked at run time as `W<T>`"),
        "{diagnostics:#?}"
    );
}

#[test]
fn an_intersection_with_a_generic_mapped_type_holds_the_generic_functions_of_its_known_members() {
    // Written to a target of another type, or packed into a rest parameter
    // whose bound holds a function: what converts no generic function.
    let source = |member: &str, body: &str| {
        format!(
            "type S = {{ v: number }};\nfunction k<A extends (object | (() => void))[]>(...a: A): number {{ return 1; }}\nfunction f<T extends object>(o: Partial<T> & {{ v: number{member} }}): void {{ {body} }}\n"
        )
    };
    let bodies = [
        "let r: S; ({ ...r } = o);",
        "let d: S; ({ d } = { d: o });",
        "let d: S; const q: { d?: typeof o } = {}; ({ d = o } = q);",
        "let d: S; [d] = [o];",
        "let d: S = o; for (d of [o]) {}",
        "let d: S = o; for ({ d } of [{ d: o }]) {}",
        "k(o);",
    ];
    for body in bodies {
        lowered(&source("", body));
        lowered(&source("; g: (x: number) => number", body));
        // One that holds a generic function is refused, as an object type
        // of the same members is.
        let generic = source("; g: <X>(x: X) => X", body);
        let (_, diagnostics) = typecheck_to_typed_ast(&generic, FILE);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("may hold a generic function")),
            "{generic}\n{diagnostics:#?}"
        );
    }
    // Written to a target of its own type, which the tree writes with other
    // names of its keys: nothing is converted.
    let own = "{ [K in keyof T]: number } & { v: number; g: <X>(x: X) => X }";
    for pattern in [
        format!("const q: {{ d?: {own} }} = {{}}; const {{ d = o }} = q;"),
        format!("const q: ({own} | undefined)[] = [undefined]; const [d = o] = q;"),
        "for (const { d = o } of [{} as { d?: typeof o }]) {}".to_string(),
    ] {
        lowered(&format!(
            "function f<T extends object>(o: {own}): void {{ {pattern} }}\n"
        ));
    }
}

#[test]
fn a_let_assigned_another_literal_s_type_holds_its_declared_type() {
    // I-615: TypeScript declares `foo` of `""` (no widening literal), and
    // types the assignment by the value; the contract's `target_ty` is the
    // slot's own type, which the value `string` is stored in.
    let source = "const empty: \"\" = \"\";\nlet foo = empty;\nfoo = foo + \"bar\";\nconst after: string = foo;\n";
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 0, "{diagnostics:#?}");
    drop(typed_ast);
    assert_eq!(global(source, "foo").to_string(), "\"\"");
    assert_eq!(types_of(source, "foo + \"bar\""), ["string"]);
}

#[test]
fn an_inferred_type_predicate_is_the_function_type_s() {
    // I-770: a tree's function type has its predicate, which its text does
    // not show.
    let of = |body: &str| {
        global(
            &format!(
                "type U = {{ t: \"a\"; n: number }} | {{ t: \"b\"; s: string }};\nconst isA = (u: U) => {body};\n"
            ),
            "isA",
        )
    };
    let Type::Function { predicate, .. } = of("u.t === \"a\"") else {
        panic!("no function type");
    };
    assert!(predicate.is_some());
    let Type::Function { predicate, .. } = of("u.t.length === 1") else {
        panic!("no function type");
    };
    assert!(predicate.is_none());
}
