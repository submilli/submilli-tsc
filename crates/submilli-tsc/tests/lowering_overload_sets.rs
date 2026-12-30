//! The value of an overloaded function or method of a package (CD-035,
//! INT-125), through the API: its type, how its calls and its flows view
//! or instantiate it, and what stays refused. The parity crate runs such
//! programs through upstream's back end
//! (`submilli-tsc-contract-parity/tests/packages/modules/overloaded_*`,
//! `tests/lowering/1293_*.ts` and on); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::{described_calls, runtime};
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{
    Diagnostic, ExprId, FileId, GenericParameters, MethodOverload, PackageDeclaration, Param, Span,
    Type, TypedAst, ValueKind, ValueSymbol,
};
use submilli_tsc::typechecker::infer::infer_with_features;
use submilli_tsc::{Features, SyntaxTree};

const FILE: FileId = FileId(4);
const DEP: &str = "@acme/dep";

fn var() -> Type {
    Type::TypeVar("T".to_string())
}

fn array_of(element: Type) -> Type {
    Type::Array(Box::new(element))
}

/// An overload of the type parameters `generics`, the parameters `params`
/// (the last one a rest parameter where `rest`) and the result `result`.
fn overload(generics: &[&str], params: &[Type], rest: bool, result: Type) -> MethodOverload {
    let mut params: Vec<Param> = params
        .iter()
        .enumerate()
        .map(|(at, ty)| Param::new(format!("p{at}"), ty.clone()))
        .collect();
    if let Some(last) = params.last_mut().filter(|_| rest) {
        last.rest = true;
    }
    MethodOverload {
        generics: GenericParameters::unconstrained(
            generics.iter().map(ToString::to_string).collect(),
        ),
        params,
        ret: result,
        predicate: None,
    }
}

/// `@acme/dep` with the functions `functions`, each of its overloads.
fn declaring(functions: Vec<(&str, Vec<MethodOverload>)>) -> PackageDeclaration {
    let mut dep = PackageDeclaration::with_package(DEP);
    for (name, mut overloads) in functions {
        let first = overloads.remove(0);
        dep.values.insert(
            name.to_string(),
            ValueSymbol {
                name: name.to_string(),
                mangled_name: submilli_front_end::mangle::package_symbol(DEP, name),
                declaration_span: Span::at(FileId(0)),
                kind: ValueKind::Function {
                    generics: first.generics,
                    params: first.params,
                    ret: first.ret,
                    type_predicate: first.predicate,
                    overloads,
                    doc: None,
                },
                type_only: false,
            },
        );
    }
    dep
}

/// `@acme/dep` with
/// - `pick(p0: string): number`, `pick(p0: string[], p1: number): boolean`;
/// - `rest(...p0: string[]): string`, `rest(p0: number, ...p1: number[]): number`;
/// - `box<T>(p0: T): T[]`, `box<T>(p0: T, p1: number): T`;
/// - `half(p0: string): string`, `half<T>(p0: T[]): T`.
fn dep() -> PackageDeclaration {
    declaring(vec![
        (
            "pick",
            vec![
                overload(&[], &[Type::String], false, Type::Number),
                overload(
                    &[],
                    &[array_of(Type::String), Type::Number],
                    false,
                    Type::Boolean,
                ),
            ],
        ),
        (
            "rest",
            vec![
                overload(&[], &[array_of(Type::String)], true, Type::String),
                overload(
                    &[],
                    &[Type::Number, array_of(Type::Number)],
                    true,
                    Type::Number,
                ),
            ],
        ),
        (
            "box",
            vec![
                overload(&["T"], &[var()], false, array_of(var())),
                overload(&["T"], &[var(), Type::Number], false, var()),
            ],
        ),
        (
            "half",
            vec![
                overload(&[], &[Type::String], false, Type::String),
                overload(&["T"], &[array_of(var())], false, var()),
            ],
        ),
    ])
}

/// The typed AST and the diagnostics of the function body `body` under the
/// declarations `shapes`, with [`dep`]'s functions in scope.
fn inferred(shapes: &str, body: &str) -> (TypedAst, Vec<Diagnostic>) {
    let source = format!(
        "import {{ pick, rest, box, half }} from \"{DEP}\";\n{shapes}\nexport function main(): unknown {{\n{body}\n}}\n"
    );
    inferred_with(&source, &dep())
}

fn inferred_with(source: &str, dep: &PackageDeclaration) -> (TypedAst, Vec<Diagnostic>) {
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, [], "{source}");
    let runtime = runtime();
    let all: Vec<&PackageDeclaration> = runtime.iter().chain([dep]).collect();
    infer_with_features(Features::ALL, source, "main", &tree, &all, &[]).unwrap()
}

/// What the tree says of the functions it reads, views, instantiates and
/// calls, in the order they were made: `ref: <type>`, `view as <type>`
/// (`cast` with a check), `instantiate<types>: <type>`, `call/<number of
/// arguments>: <type>`.
fn shapes_of(typed_ast: &TypedAst) -> Vec<String> {
    (0..typed_ast.exprs_len())
        .filter_map(|index| {
            let expr = typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap();
            match &expr.kind {
                TypedExprKind::FunctionRef { .. } => Some(format!("ref: {}", expr.ty)),
                TypedExprKind::Cast {
                    target_ty, check, ..
                } => {
                    assert_eq!(target_ty, &expr.ty);
                    let target = match target_ty {
                        Type::Refined { ty, .. } => ty,
                        other => other,
                    };
                    let how = if check.is_none() { "view" } else { "cast" };
                    Some(format!("{how} as {target}"))
                }
                TypedExprKind::InstantiateFunction { type_args, .. } => {
                    let args: Vec<String> = type_args.iter().map(ToString::to_string).collect();
                    Some(format!("instantiate<{}>: {}", args.join(", "), expr.ty))
                }
                TypedExprKind::CallClosure { args, .. } => {
                    Some(format!("call/{}: {}", args.len(), expr.ty))
                }
                _ => None,
            }
        })
        .collect()
}

#[track_caller]
fn assert_shapes(body: &str, expected: &[&str]) -> TypedAst {
    let (typed_ast, diagnostics) = inferred("", body);
    assert_eq!(diagnostics, [], "{body}");
    assert_eq!(shapes_of(&typed_ast), expected, "{body}");
    typed_ast
}

/// Each refusal of `body` under `shapes`: its message and first note.
fn refusals(shapes: &str, body: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = inferred(shapes, body);
    diagnostics
        .into_iter()
        .map(|diagnostic| {
            let note = diagnostic
                .notes
                .first()
                .map_or_else(String::new, |(_, note)| note.clone());
            (diagnostic.message, note)
        })
        .collect()
}

const PICK: &str = "((arg0: string) => number) & ((arg0: string[], arg1: number) => boolean)";

const REST: &str =
    "((...arg0: string[]) => string) & ((arg0: number, ...arg1: number[]) => number)";
const BOX: &str = "(<T_1>(arg0: T_1) => T_1[]) & (<T_2>(arg0: T_2, arg1: number) => T_2)";
const HALF: &str = "((arg0: string) => string) & (<T_1>(arg0: T_1[]) => T_1)";

/// The reading of a function of the type `set`, as [`shapes_of`] writes it.
fn read(set: &str) -> String {
    format!("ref: {set}")
}

#[test]
fn the_value_is_of_the_intersection_of_its_signatures_and_flows_as_it_is() {
    // Kept, passed on, read back, and at a function type of one signature,
    // which one of its plain signatures fits: the value itself.
    assert_shapes("  const f = pick;\n  return f;", &[&read(PICK)]);
    assert_shapes(
        "  const f: (x: string) => number = pick;\n  return [f, [pick], { pick }];",
        &[&read(PICK), &read(PICK), &read(PICK)],
    );
}

#[test]
fn a_call_views_the_value_as_the_resolved_signature_at_its_arguments() {
    assert_shapes(
        "  const f = pick;\n  return [f(\"a\"), f([\"a\"], 1)];",
        &[
            &read(PICK),
            "view as (arg0: string) => number",
            "call/1: number",
            "view as (arg0: string[], arg1: number) => boolean",
            "call/2: boolean",
        ],
    );
    // A rest parameter's elements, one parameter each.
    assert_shapes(
        "  const f = rest;\n  return [f(), f(\"a\", \"b\"), f(1), f(1, 2)];",
        &[
            &read(REST),
            "view as () => string",
            "call/0: string",
            "view as (arg0: string, arg1: string) => string",
            "call/2: string",
            "view as (arg0: number) => number",
            "call/1: number",
            "view as (arg0: number, arg1: number) => number",
            "call/2: number",
        ],
    );
    // A field's that may be absent.
    assert_shapes(
        "  const g: { f?: typeof pick } = { f: pick };\n  return g.f?.(\"a\");",
        &[
            &read(PICK),
            "view as (arg0: string) => number",
            "call/1: number",
        ],
    );
    // A generic signature's, with its type parameters.
    let typed_ast = assert_shapes(
        "  const f = box;\n  return [f(\"a\"), f<number>(1, 2)];",
        &[
            &read(BOX),
            "view as <T_1>(arg0: T_1) => T_1[]",
            "call/1: string[]",
            "view as <T_2>(arg0: T_2, arg1: number) => T_2",
            "call/2: number",
        ],
    );
    assert!(typed_ast.runtime_type_tests.contains_key(&Type::Number));
}

#[test]
fn a_call_with_a_spread_is_one_of_objects_call_signature() {
    // Its argument count is known at run time alone.
    let typed_ast = assert_shapes(
        "  const f = rest;\n  const xs = [1, 2];\n  return f(1, ...xs);",
        &[&read(REST)],
    );
    assert_eq!(
        described_calls(&typed_ast),
        ["submilli:prelude#Object.(call)(2): number"]
    );
    // So is one of more arguments than a closure takes; not one of as many.
    let limit = submilli_front_end::compiler_limits::MAX_CLOSURE_ARITY;
    for (count, by_object) in [(limit, 0), (limit + 1, 1)] {
        let arguments = vec!["\"a\""; count].join(", ");
        let body = format!("  const f = rest;\n  return f({arguments});");
        let (typed_ast, diagnostics) = inferred("", &body);
        assert_eq!(diagnostics, []);
        assert_eq!(described_calls(&typed_ast).len(), by_object, "{count}");
    }
}

#[test]
fn a_generic_set_is_received_as_the_first_overload_that_fits() {
    assert_shapes(
        "  const f: (x: number) => number[] = box;\n  return f(1);",
        &[
            &read(BOX),
            "instantiate<number>: (arg0: number) => number[]",
            "call/1: number[]",
        ],
    );
    // A plain one, viewed; a generic one, instantiated.
    assert_shapes(
        "  const f: (x: string) => string = half;\n  return f(\"a\");",
        &[
            &read(HALF),
            "view as (arg0: string) => string",
            "call/1: string",
        ],
    );
    let instantiated = "instantiate<number>: (arg0: number[]) => number";
    assert_shapes(
        "  const f: (x: number[]) => number = half;\n  return f;",
        &[&read(HALF), instantiated],
    );
    // One of a union's members.
    assert_shapes(
        "  const f: ((x: number[]) => number) | undefined = half;\n  return f;",
        &[&read(HALF), instantiated],
    );
    // At its own type, and at `unknown`, as it is.
    assert_shapes(
        "  const f: typeof half = half;\n  const g: unknown = half;\n  return g ?? f;",
        &[&read(HALF), &read(HALF)],
    );
}

#[test]
fn an_instantiation_expression_instantiates_each_signature_that_takes_its_type_arguments() {
    assert_shapes(
        "  const f = box<number>;\n  return f(1);",
        &[
            &read(BOX),
            "instantiate<number>: ((arg0: number) => number[]) & ((arg0: number, arg1: number) => number)",
            "view as (arg0: number) => number[]",
            "call/1: number[]",
        ],
    );
    assert_shapes(
        "  const f = half<number>;\n  return f([1]);",
        &[
            &read(HALF),
            "instantiate<number>: (arg0: number[]) => number",
            "call/1: number",
        ],
    );
}

#[test]
fn the_preludes_static_methods_are_values_of_their_signatures() {
    let (typed_ast, diagnostics) = inferred(
        "",
        "  const from = Array.from;\n  const assign = Object.assign;\n  return [from([1]), assign({}, { a: 1 })];",
    );
    assert_eq!(diagnostics, []);
    let calls: Vec<String> = shapes_of(&typed_ast)
        .into_iter()
        .filter(|shape| shape.starts_with("call"))
        .collect();
    assert_eq!(calls, ["call/1: number[]", "call/2: { a: number }"]);
}

#[test]
fn what_is_no_packages_overloaded_function_stays_refused() {
    // (Rows `overloads`, O-48, and CD-020: owner EXT-001.)
    let own = "function own(x: string): number;\nfunction own(x: number): string;\nfunction own(x: string | number): string | number { return x; }";
    let two = "interface Two { (x: number): number[]; (x: number, y: number): number }";
    for (shapes, body, message) in [
        (
            own,
            "  const f = own;\n  return f(1);",
            "this compiler cannot lower a `FunctionDeclaration`",
        ),
        (
            two,
            "  const f = (t: Two) => t(1);\n  return f;",
            "this compiler cannot lower the overloads of the call signature of the interface `Two`",
        ),
        (
            two,
            "  const f: Two = box;\n  return f;",
            "this compiler cannot lower the overloads of the call signature of the interface `Two`",
        ),
        (
            "",
            "  const f = [1].find;\n  return f;",
            "this compiler cannot lower the method `[1].find` read as a value",
        ),
    ] {
        let found = refusals(shapes, body);
        assert!(!found.is_empty(), "{body}");
        for (found, note) in found {
            assert!(found.starts_with(message), "{body}\n{found}");
            assert!(!note.contains("INT-125"), "{note}");
        }
    }
}

#[test]
fn a_generic_set_no_one_conversion_reaches_is_refused() {
    // Inside an object the value is there already (row
    // `generic-value-conversions`); of a union of two function types, each
    // fits another instance.
    let nested = refusals(
        "",
        "  const o = { box };\n  const p: { box: (x: number) => number[] } = o;\n  return p;",
    );
    assert_eq!(nested.len(), 1, "{nested:#?}");
    assert!(
        nested[0].0.contains("it holds the generic function type"),
        "{nested:#?}"
    );
    // Through the bound of the callee's type parameter, at which its body
    // may call it.
    let bounded = refusals(
        "function run<F extends (x: number) => number[]>(f: F): number[] { return f(1); }",
        "  return run(box);",
    );
    assert_eq!(bounded.len(), 1, "{bounded:#?}");
    assert!(
        bounded[0].0.contains("is used as `F`, whose bound"),
        "{bounded:#?}"
    );
    let ambiguous = refusals(
        "",
        "  const f: ((x: number) => number[]) | ((x: string) => string[]) = box;\n  return f;",
    );
    assert_eq!(ambiguous.len(), 1, "{ambiguous:#?}");
    assert!(
        ambiguous[0]
            .0
            .starts_with("this compiler cannot lower a value of the type"),
        "{ambiguous:#?}"
    );
}

#[test]
fn many_overloads_and_many_calls_lower_in_bounded_time() {
    let overloads: Vec<MethodOverload> = (0..100)
        .map(|at| {
            let literal = Type::StringLiteral(format!("k{at}"));
            overload(&[], std::slice::from_ref(&literal), false, literal.clone())
        })
        .collect();
    let dep = declaring(vec![("many", overloads)]);
    let mut source = format!(
        "import {{ many }} from \"{DEP}\";\nexport function main(): string {{\n  const f = many;\n  let s = \"\";\n"
    );
    for call in 0..500 {
        writeln!(source, "  s += f(\"k{}\");", call % 100).unwrap();
    }
    source.push_str("  return s;\n}\n");
    let start = Instant::now();
    let (typed_ast, diagnostics) = inferred_with(&source, &dep);
    let elapsed = start.elapsed();
    assert_eq!(diagnostics, []);
    let calls = shapes_of(&typed_ast)
        .iter()
        .filter(|shape| shape.starts_with("call"))
        .count();
    assert_eq!(calls, 500);
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

/// The message of each error of `body` under `shapes`.
fn errors(shapes: &str, body: &str) -> Vec<String> {
    let (_, diagnostics) = inferred(shapes, body);
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// A class with a method, and an interface of one.
const SOURCES: &str =
    "class Q { q = 2; m(): number { return this.q; } }\ninterface I { x: number; m(): number }";

#[test]
fn a_call_of_the_value_of_array_from_or_object_assign_has_the_errors_of_the_methods() {
    // Rows `array-from-array-like` (O-124) and `object-assign-member-type`
    // (O-174).
    const LENGTH: &str = "`Array.from` gives `undefined` for each element";
    for (body, message) in [
        (
            "  const from = Array.from;\n  const xs: number[] = from<number>({ length: 2 });\n  return xs;",
            LENGTH,
        ),
        (
            "  const { from } = Array;\n  return from({ length: 2 }, (v: string, i) => v.length + i);",
            LENGTH,
        ),
        (
            "  const run = (f: typeof Array.from): number[] => f<number>({ length: 2 });\n  return run(Array.from);",
            LENGTH,
        ),
        ("  return (0, Array.from)<number>({ length: 2 });", LENGTH),
        (
            "  const go = (x: string[] | number[]): string[] => { const from = Array.from; return from(x); };\n  return go([1]);",
            "`Array.from` gives the elements of `number[]`",
        ),
        (
            "  const assign = Object.assign;\n  const to = { v: 1 };\n  assign(to, { v: \"x\" });\n  return to;",
            "`Object.assign` writes",
        ),
    ] {
        let found = errors(SOURCES, body);
        assert_eq!(found.len(), 1, "{body}\n{found:#?}");
        assert!(found[0].starts_with(message), "{body}\n{found:#?}");
    }
    let (_, diagnostics) = inferred(
        "",
        "  const from = Array.from;\n  return from({ length: 2 }, (_, i) => i);",
    );
    assert_eq!(diagnostics, []);
}

#[test]
fn a_flow_that_loses_those_errors_is_refused() {
    // (Owner PRF-185.) The value at a function type, by which the call has
    // none of them.
    for (method, slot) in [
        ("Array.from", "(s: { readonly length: number }) => number[]"),
        (
            "Array.from",
            "(s: { readonly length: number }, by: (v: string, i: number) => number) => number[]",
        ),
        ("Array.from", "(s: string[] | number[]) => string[]"),
        // O-217, O-215, O-216, O-174, O-169 and O-151.
        (
            "Object.assign",
            "(t: { a: number }, s: Q) => { a: number } & Q",
        ),
        (
            "Object.assign",
            "(t: { a: number }, s: string) => { a: number } & string",
        ),
        (
            "Object.assign",
            "(t: { a: number }, s: { b: number } | undefined) => { a: number } & { b: number }",
        ),
        (
            "Object.assign",
            "(t: { v: number }, s: { v: string }) => unknown",
        ),
        (
            "Object.assign",
            "(t: { a: number }, s: { b: string }, u: { b: number }) => void",
        ),
        (
            "Object.assign",
            "(t: { a: number }, s: I) => { a: number } & I",
        ),
        ("Object.assign", "(t: Console, s: { x: number }) => unknown"),
    ] {
        for body in [
            format!("  const f: {slot} = {method};\n  return f;"),
            format!(
                "  const held = {method};\n  const run = (f: {slot}): unknown => f;\n  return run(held);"
            ),
        ] {
            let found = refusals(SOURCES, &body);
            assert_eq!(found.len(), 1, "{body}\n{found:#?}");
            let expected = format!("this compiler cannot lower the value of `{method}` used as");
            assert!(found[0].0.starts_with(&expected), "{body}\n{found:#?}");
            assert!(found[0].1.contains("write the function"), "{found:#?}");
        }
    }
    // An instance of the set flows as it is, with no conversion to see.
    for instance in ["Array.from<number>", "Object.assign<{ a: number }, Q>"] {
        let found = refusals(SOURCES, &format!("  const f = {instance};\n  return f;"));
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0]
                .0
                .starts_with("this compiler cannot lower an instantiation expression of"),
            "{found:#?}"
        );
    }
}

#[test]
fn object_assign_is_refused_at_an_enclosing_functions_type_parameter() {
    // (Owner PRF-185.) An instance makes it a string, or an instance of a
    // class; `Array.from` is read as at any other type.
    for (source, method) in [
        (
            "function mk<T extends {}, U>(): (t: T, u: U) => T & U { return Object.assign; }",
            "Object.assign",
        ),
        (
            "function mk<U extends { b: number }>(): (t: { a: number }, u: U | null) => unknown { return Object.assign; }",
            "Object.assign",
        ),
        (
            "function mk<T>(): (s: { readonly length: number }) => T[] { return Array.from; }",
            "Array.from",
        ),
    ] {
        let found = refusals(source, "  return mk;");
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        let expected = format!("this compiler cannot lower the value of `{method}` used as");
        assert!(found[0].0.starts_with(&expected), "{source}\n{found:#?}");
    }
    let held = "function mk<U>(): (t: { a: number }, u: { b: U }) => { a: number } & { b: U } { return Object.assign; }\nfunction all<T>(): (s: readonly T[]) => T[] { return Array.from; }";
    assert_eq!(refusals(held, "  return [mk, all];"), []);
}

#[test]
fn a_flow_that_keeps_what_the_methods_give_is_converted() {
    for (method, slot) in [
        ("Array.from", "(s: Iterable<number>) => number[]"),
        (
            "Array.from",
            "(s: { readonly length: number }) => (number | undefined)[]",
        ),
        (
            "Array.from",
            "(s: { readonly length: number }, by: (v: unknown, i: number) => number) => number[]",
        ),
        (
            "Object.assign",
            "(t: { a: number }, s: string) => { a: number }",
        ),
        (
            "Object.assign",
            "(t: { a: number }, s: Q) => { a: number; q: number }",
        ),
        (
            "Object.assign",
            "(t: { a: number }, s: { b: number }, u: { a: number }) => { a: number; b: number }",
        ),
        ("Object.assign", "(t: { a: number }, s: Q) => void"),
    ] {
        let body = format!("  const f: {slot} = {method};\n  return f;");
        assert_eq!(refusals(SOURCES, &body), [], "{body}");
    }
}

#[test]
fn array_from_and_object_assign_are_refused_at_a_generic_function_type() {
    // (Owner PRF-185.) Whatever that type's parameters are, and from inside
    // another value too.
    const BY_LENGTH: &str = "<T>(s: { readonly length: number }) => T[]";
    const MERGE: &str = "<T extends {}, U>(t: T, u: U) => T & U";
    let sources = format!(
        "interface Tools {{ copy: {BY_LENGTH} }}\nfunction use<F extends {BY_LENGTH}>(f: F): unknown {{ return f; }}\nconst on: boolean = String(1) === \"1\";\nconst off: {{ f?: typeof Array.from }} = {{}};\nfunction run(...fs: ({BY_LENGTH})[]): unknown {{ return fs; }}"
    );
    for body in [
        format!("  const f: {BY_LENGTH} = Array.from;\n  return f;"),
        format!("  const f: {MERGE} = Object.assign;\n  return f;"),
        "  const f: <T>(s: Iterable<T>) => T[] = Array.from;\n  return f;".to_owned(),
        format!("  const f: ({BY_LENGTH}) | string = Array.from;\n  return f;"),
        format!("  return Array.from as {BY_LENGTH};"),
        "  const t: Tools = { copy: Array.from };\n  return t;".to_owned(),
        "  return use(Array.from);".to_owned(),
        "  return run(...[Array.from]);".to_owned(),
        format!("  const fs = [Array.from];\n  const gs: ({BY_LENGTH})[] = fs;\n  return gs;"),
        // As a part of an operator's value.
        format!("  const f: {BY_LENGTH} = Array.from!;\n  return f;"),
        format!("  const f: {BY_LENGTH} = off.f ?? Array.from;\n  return f;"),
        format!("  const f: {BY_LENGTH} = off.f || Array.from;\n  return f;"),
        format!("  const f: {MERGE} = on ? Object.assign : Object.assign;\n  return f;"),
        "  return use(on ? Array.from : (Array.from));".to_owned(),
        format!("  const f = () => Object.assign;\n  const g: () => {MERGE} = f;\n  return g;"),
    ] {
        let found = refusals(&sources, &body);
        assert_eq!(found.len(), 1, "{body}\n{found:#?}");
        assert!(
            found[0]
                .0
                .starts_with("this compiler cannot lower a value of the type"),
            "{body}\n{found:#?}"
        );
    }
    // At its own type, in a union of it, and where it is no function.
    for body in [
        "  const f: typeof Array.from | string = Array.from;\n  return f;",
        "  const fs = [Array.from];\n  const gs: readonly (typeof Array.from)[] = fs;\n  return gs;",
        "  const f: unknown = [Object.assign];\n  return f;",
        "  const f: typeof Array.from = Array.from!;\n  return f;",
        "  const on: boolean = String(1) === \"1\";\n  const f: typeof Object.assign = on ? Object.assign : Object.assign;\n  return f;",
        "  const off: { f?: typeof Array.from } = {};\n  const f: (s: readonly number[]) => number[] = off.f ?? Array.from;\n  return f;",
    ] {
        assert_eq!(refusals("", body), [], "{body}");
    }
}

#[test]
fn a_flow_the_checker_rejects_has_its_error_alone() {
    for body in [
        "  const f: (x: number) => number = Object.assign;\n  return f;",
        "  const f: (x: boolean) => boolean = half;\n  return f;",
    ] {
        let found = errors("", body);
        assert_eq!(found.len(), 1, "{body}\n{found:#?}");
        assert!(found[0].contains("is not assignable to type"), "{found:#?}");
    }
}

#[test]
fn a_programs_own_generic_overloads_keep_the_rules_error() {
    // (Row `generic-value-conversions`, O-141, beside the functions' own
    // refusals, O-48: only a package's set is converted at its root.)
    let own = "function own<T>(x: T): T;\nfunction own<T>(x: T, y: number): T[];\nfunction own<T>(x: T, y?: number): T | T[] { return y === undefined ? x : [x]; }";
    let found = errors(
        own,
        "  const o = { own };\n  const p: { own: (x: number) => number } = o;\n  return p;",
    );
    assert!(
        found
            .iter()
            .any(|message| message.contains("it holds the generic function type")),
        "{found:#?}"
    );
}

#[test]
fn a_view_past_the_type_limit_is_the_limits_error() {
    let wide = |at: u32| Type::Object {
        fields: (0..25_000)
            .map(|field| {
                (
                    format!("f{at}_{field}"),
                    submilli_front_end::ObjectField {
                        ty: Type::Number,
                        optional: false,
                        readonly: false,
                        method: false,
                    },
                )
            })
            .collect(),
        index: None,
        more_indexes: Vec::new(),
    };
    let dep = declaring(vec![(
        "wide",
        vec![
            overload(&[], &[wide(0)], false, Type::Number),
            overload(&[], &[wide(1)], false, Type::Number),
            overload(&["T"], &[array_of(var())], false, var()),
        ],
    )]);
    let source = format!(
        "import {{ wide }} from \"{DEP}\";\nexport function main(): unknown {{\n  const f: (x: never) => number = wide;\n  return f;\n}}\n"
    );
    let (tree, _) = SyntaxTree::parse(&source, FILE).unwrap();
    let runtime = runtime();
    let all: Vec<&PackageDeclaration> = runtime.iter().chain([&dep]).collect();
    let failure =
        infer_with_features(Features::ALL, &source, "main", &tree, &all, &[]).unwrap_err();
    let failure = format!("{failure:?}");
    assert!(failure.contains("Limit"), "{failure}");
    assert!(
        failure.contains("type is larger than the compiler limit"),
        "{failure}"
    );
}

#[test]
fn a_view_of_a_programs_own_intersection_has_no_limit_of_its_own() {
    // (I-2044: the type is within the limit, written twice in the view it
    // is past it.)
    let fields = |name: &str| -> String {
        let fields: Vec<String> = (0..22_000)
            .map(|field| format!("{name}{field}: number"))
            .collect();
        fields.join("; ")
    };
    let source = format!(
        "type A = {{ {} }};\ntype B = {{ {} }};",
        fields("a"),
        fields("b")
    );
    let found = refusals(
        &format!(
            "{source}\nfunction go(f: ((x: A | undefined) => number) & ((x: B | string) => number)): number {{ return f(undefined) + f(\"a\"); }}"
        ),
        "  return go;",
    );
    assert_eq!(found, []);
}
