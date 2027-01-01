//! Generic function values, through the API (INT-038, D-322, D-323): a
//! value of a generic function type as `Type::Function` with its
//! `generics` where that type is the whole type of the value, a generic
//! closure's own `generics`, a call of a generic value with the call's
//! `CallClosure.type_args`, and its conversion to the plain function type
//! its contextual type is as `InstantiateFunction`, at the type arguments
//! the checker instantiates it at. The parity crate runs such trees
//! through upstream's back end (`submilli-tsc-contract-parity/tests/
//! lowering/425_*.ts` to `430_*.ts`); these tests hold the tree's form
//! and that a higher-order result held as a generic value is rejected
//! (INT-051, D-347, `lowering_higher_order.rs`). INT-048's exact
//! forms are here too (a conditional callee with a generic branch, an
//! assignment whose value is read, an interface of one call signature, a
//! union of function types, a cast; parity `433_*.ts` to `437_*.ts`); the
//! rule of row `generic-value-conversions` is `generic_conversions.rs`'s.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind};
use submilli_front_end::{ExprId, FileId, Type, TypedAst};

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

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn expressions(typed_ast: &TypedAst) -> Vec<(ExprId, &TypedExpr)> {
    (0..typed_ast.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .map(|id| (id, typed_ast.try_expr(id).unwrap()))
        .collect()
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

/// The type arguments of each call of a function value, in order.
fn closure_call_type_args(typed_ast: &TypedAst) -> Vec<Vec<Type>> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::CallClosure { type_args, .. } => Some(type_args.clone()),
            _ => None,
        })
        .collect()
}

/// Each `InstantiateFunction`: its type arguments, its value's type and
/// its own.
fn instantiations(typed_ast: &TypedAst) -> Vec<(Vec<Type>, Type, Type)> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::InstantiateFunction { value, type_args } => Some((
                type_args.clone(),
                expr(typed_ast, *value).ty.clone(),
                e.ty.clone(),
            )),
            _ => None,
        })
        .collect()
}

/// Each closure's own type parameters' names and its `runtime_generics`,
/// in the order the closures were made.
fn closure_generics(typed_ast: &TypedAst) -> Vec<(Vec<String>, Vec<String>)> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::Closure {
                generics,
                runtime_generics,
                ..
            } => Some((generics.names.clone(), runtime_generics.clone())),
            _ => None,
        })
        .collect()
}

fn literal(value: f64) -> Type {
    Type::NumberLiteral(submilli_front_end::types::LiteralF64(value))
}

fn plain(params: Vec<Type>, ret: Type) -> Type {
    Type::Function {
        generics: submilli_front_end::GenericParameters::default(),
        params,
        optional: 0,
        ret: Box::new(ret),
        predicate: None,
        has_rest: false,
    }
}

const ID: &str = "function id<T>(x: T): T {\n  return x;\n}\n";

/// The error of row `generic-value-conversions` (STC0036) at a held
/// higher-order call of `id` (INT-051, D-347).
const HELD: &str = "a call whose generic result `<T>(a: T) => T` TypeScript infers from a generic argument is held as a value";

#[test]
fn a_generic_function_read_as_a_value_is_of_its_generic_type_and_called_at_its_type_arguments() {
    // A script's generic function read as a value (`FunctionRef`), held by
    // a local and a global, and called through them at the call's type
    // arguments, inferred and written.
    let source = format!(
        "{ID}const held = id;\nfunction main(): number {{\n  const f = id;\n  const s: string = f<string>(\"a\");\n  return f(3) + held(4) + s.length;\n}}\n"
    );
    let typed_ast = lowered(&source);
    let reads: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter(|(_, e)| matches!(e.kind, TypedExprKind::FunctionRef { .. }))
        .map(|(_, e)| &e.ty)
        .collect();
    assert_eq!(reads.len(), 2);
    for read in reads {
        let Type::Function {
            generics,
            params,
            ret,
            ..
        } = read
        else {
            panic!("{read:?}");
        };
        assert_eq!(generics.names.len(), 1, "{read:?}");
        let own = Type::TypeVar(generics.names[0].clone());
        assert_eq!((params.as_slice(), &**ret), (&[own.clone()][..], &own));
        // By its own name: the script's one type parameter `T` is it, and
        // nothing binds `T` around the read (I-676, D-787).
        assert_eq!(generics.names[0], "T");
    }
    // (TypeScript infers the literal's type for `T`.)
    assert_eq!(
        closure_call_type_args(&typed_ast),
        [vec![Type::String], vec![literal(3.0)], vec![literal(4.0)]]
    );
}

#[test]
fn a_generic_closure_has_its_own_type_parameters_and_lists_those_around_it() {
    // A generic arrow function, function expression and nested function,
    // and one inside a generic function and inside a generic closure: its
    // own type parameters by fresh names, positional to its type, and the
    // ones in scope around it in `runtime_generics`.
    let typed_ast = lowered(
        "function outer<T>(x: T): T {\n  const keep = <U>(u: U, t: T): T => t;\n  return keep(1, x);\n}\nfunction main(): number {\n  const arrow = <T>(x: T): T => x;\n  const expr = function <T>(x: T): T {\n    return x;\n  };\n  function nested<T>(x: T): T[] {\n    return [x];\n  }\n  const two = <A>(a: A) => {\n    const inner = <B>(b: B): [A, B] => [a, b];\n    return inner(6)[1];\n  };\n  return arrow(1) + expr(2) + nested(3).length + two(\"a\");\n}\n",
    );
    let found = closure_generics(&typed_ast);
    // `keep`; at `main`'s start `nested` (its placeholder and its
    // closure); `arrow`, `expr`, `inner` (in `two`'s body) and `two`, in
    // the order they were made.
    assert_eq!(found.len(), 7, "{found:?}");
    let [keep, placeholder, nested, arrow, expr, inner, two] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(keep.0.len(), 1);
    assert_eq!(keep.1, ["T"]);
    for own in [placeholder, nested, arrow, expr, two] {
        assert_eq!(own.0.len(), 1, "{own:?}");
        assert!(own.1.is_empty(), "{own:?}");
    }
    assert_eq!(placeholder, nested);
    // The closure inside `two` lists `two`'s own type parameter.
    assert_eq!(inner.1, two.0);
    assert_ne!(inner.0, two.0);
    // Each closure's own names differ from every other's.
    let mut names: Vec<&String> = [keep, nested, arrow, expr, inner, two]
        .iter()
        .map(|own| &own.0[0])
        .collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 6, "{names:?}");
    // Each call of a closure is at its type arguments: `keep`'s, `inner`'s
    // (in `two`'s body), then `arrow`'s, `expr`'s, `nested`'s and `two`'s.
    assert_eq!(
        closure_call_type_args(&typed_ast),
        [
            vec![Type::Number],
            vec![Type::Number],
            vec![literal(1.0)],
            vec![literal(2.0)],
            vec![Type::Number],
            vec![Type::String],
        ]
    );
}

#[test]
fn a_shadowing_type_parameter_is_written_by_a_name_of_its_own() {
    // A generic closure whose type parameter has the name of the generic
    // function's around it: two names, so neither captures the other.
    let typed_ast = lowered(
        "function outer<T>(x: T): T {\n  const inner = <T>(y: T): T => y;\n  return inner(x);\n}\nfunction main(): number {\n  return outer(4);\n}\n",
    );
    let found = closure_generics(&typed_ast);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, ["T"]);
    assert_eq!(found[0].0.len(), 1);
    assert_ne!(found[0].0[0], "T");
    // The call passes the function's own type parameter.
    assert_eq!(
        closure_call_type_args(&typed_ast),
        [vec![Type::TypeVar("T".to_string())]]
    );
}

#[test]
fn an_unannotated_function_literal_at_a_generic_type_takes_its_type_parameters() {
    // TypeScript gives a context-sensitive function literal the type
    // parameters of its generic contextual signature
    // (`assignContextualParameterTypes`): a generic closure, at a
    // binding's type and at a parameter's.
    let typed_ast = lowered(
        "const g: <T>(x: T) => T = (x) => x;\nfunction use(f: <T>(x: T) => T): number {\n  return f(2);\n}\nfunction main(): number {\n  return g(1) + use((y) => y);\n}\n",
    );
    let found = closure_generics(&typed_ast);
    assert_eq!(found.len(), 2, "{found:?}");
    for (own, around) in &found {
        assert_eq!(own.len(), 1);
        assert!(around.is_empty());
    }
    // Passed at a generic type of the same type parameters: no
    // instantiation.
    assert!(instantiations(&typed_ast).is_empty());
    assert_eq!(
        closure_call_type_args(&typed_ast),
        [vec![literal(2.0)], vec![literal(1.0)]]
    );
}

#[test]
fn a_generic_value_converted_to_a_plain_function_type_is_instantiated_where_it_flows() {
    // Where the value flows to a plain function type, its contextual type
    // (an argument of a call that infers or of a plain parameter, an
    // annotated initializer, an assignment, a return and a default), an
    // `InstantiateFunction` at the type arguments the checker instantiates
    // it at, typed as that target.
    let number_fn = plain(vec![Type::Number], Type::Number);
    for (body, type_arg, target) in [
        (
            "  return [1, 2].map(id).length;\n",
            Type::Number,
            plain(
                vec![
                    Type::Number,
                    Type::Number,
                    Type::Array(Box::new(Type::Number)),
                ],
                Type::Number,
            ),
        ),
        ("  return apply(id, 4);\n", Type::Number, number_fn.clone()),
        (
            "  const f: (x: number) => number = id;\n  return f(3);\n",
            Type::Number,
            number_fn.clone(),
        ),
        (
            "  let f: (x: string) => string = (s) => s;\n  f = id;\n  return f(\"a\").length;\n",
            Type::String,
            plain(vec![Type::String], Type::String),
        ),
        (
            "  const mk = (): ((x: number) => number) => id;\n  return mk()(5);\n",
            Type::Number,
            number_fn.clone(),
        ),
        ("  return withDefault();\n", Type::Number, number_fn),
    ] {
        let source = format!(
            "{ID}function apply(g: (x: number) => number, v: number): number {{\n  return g(v);\n}}\nfunction withDefault(g: (x: number) => number = id): number {{\n  return g(8);\n}}\nfunction main(): number {{\n{body}}}\n"
        );
        let typed_ast = lowered(&source);
        let found = instantiations(&typed_ast);
        // (The default's instantiation is in `withDefault`, one in each
        // program.)
        let of_body: Vec<_> = found.iter().filter(|(_, _, ty)| *ty == target).collect();
        assert!(!of_body.is_empty(), "{body}\n{found:?}");
        for (type_args, value_ty, _) in of_body {
            assert_eq!(type_args, std::slice::from_ref(&type_arg), "{body}");
            assert!(value_ty.is_generic_function(), "{body}");
        }
    }
}

#[test]
fn a_value_made_of_parts_is_converted_once_as_a_whole() {
    // A conditional's branches, a non-null assertion's operand, `??`'s
    // and parentheses' are parts of a value TypeScript relates to the
    // target as a whole: the whole is instantiated, once.
    for value in ["c ? id : id2", "id!", "held ?? id2", "((id))"] {
        let source = format!(
            "{ID}function id2<T>(x: T): T {{\n  return x;\n}}\nfunction main(): number {{\n  const c = Math.random() < 2;\n  const held: <T>(x: T) => T = id;\n  const f: (x: number) => number = {value};\n  return f(3);\n}}\n"
        );
        let typed_ast = lowered(&source);
        let found = instantiations(&typed_ast);
        assert_eq!(found.len(), 1, "{value}\n{found:?}");
        assert_eq!(found[0].0, [Type::Number], "{value}");
    }
}

#[test]
fn a_generic_value_at_a_generic_type_of_its_type_parameters_by_position_is_passed_as_it_is() {
    // The relation instantiates the value at the target's own type
    // parameters, in order, with the same bounds: no instantiation, by
    // another name or by `typeof`.
    for (target, value) in [
        ("<U>(x: U) => U", "id"),
        ("typeof id", "id"),
        ("<U extends string>(x: U) => U", "bounded"),
    ] {
        let source = format!(
            "{ID}function bounded<T extends string>(x: T): T {{\n  return x;\n}}\nfunction main(): number {{\n  const g: {target} = {value};\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(instantiations(&typed_ast).is_empty(), "{target}");
    }
    // A plain closure at a generic type (`() => []` at `<T>() => T[]`),
    // which TypeScript relates to it as it is.
    let typed_ast = lowered(
        "function main(): number {\n  const g: <T>() => T[] = () => [];\n  return g<number>().length;\n}\n",
    );
    assert!(instantiations(&typed_ast).is_empty());
    assert_eq!(closure_call_type_args(&typed_ast), [vec![Type::Number]]);
}

#[test]
fn a_function_of_a_generic_parameter_or_result_is_called_by_its_declaration() {
    // A script function whose parameter or result is of a generic function
    // type, which its own type holds inside it: its calls bind by its
    // declaration; its result called at the call's type arguments.
    let typed_ast = lowered(&format!(
        "{ID}function useId(f: <T>(x: T) => T): number {{\n  return f(2);\n}}\nfunction make(): <T>(x: T) => T {{\n  return id;\n}}\nfunction main(): number {{\n  return useId(id) + make()(5);\n}}\n"
    ));
    assert_eq!(
        closure_call_type_args(&typed_ast),
        [vec![literal(2.0)], vec![literal(5.0)]]
    );
    // Read as a value, it is of its type, which holds the generic one
    // (INT-049).
    lowered(&format!(
        "{ID}function useId(f: <T>(x: T) => T): number {{\n  return f(2);\n}}\nconst u = useId;\n"
    ));
}

#[test]
fn each_flow_into_a_type_that_holds_a_generic_function_lowers() {
    // INT-049: a generic function type inside another type (an object, an
    // array, a union with `undefined`) or as a type argument, the value
    // passed as it is. (A conversion to a generic type of other type
    // parameters is the rule's of row `generic-value-conversions`,
    // `generic_conversions.rs`; `tests/lowering_nested_generic_functions.rs`
    // holds the forms.)
    for statement in [
        "const o = { f: id };",
        "const a = [id];",
        "let u: (<T>(x: T) => T) | undefined = id;",
        "const k = id(id);",
    ] {
        let source = format!("{ID}function main(): number {{\n  {statement}\n  return 0;\n}}\n");
        lowered(&source);
    }
}

#[test]
fn generic_values_lower_in_programs_with_errors_with_the_checkers_diagnostics_alone() {
    // INT-026: a generic closure, a generic value's call and a conversion
    // in a program with an error: the checker's error, none of the
    // lowering's.
    for (source, error) in [
        (
            "function main(): number {\n  const g = <T>(x: T): T => x;\n  const s: string = g(3);\n  return 0;\n}\n",
            "Type 'number' is not assignable to type 'string'.",
        ),
        (
            "function id<T>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  const f: (x: number) => string = id;\n  const g: (x: number) => number = id;\n  return g(1);\n}\n",
            "Type '<T>(x: T) => T' is not assignable to type '(x: number) => string'.",
        ),
        (
            "function id<T>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  const f = id;\n  return f<string>(1);\n}\n",
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
        ),
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
        let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert!(found.contains(&error), "{source}\n{found:#?}");
        assert!(
            !found.iter().any(|m| m.starts_with("this compiler")),
            "{source}\n{found:#?}"
        );
        assert!(typed_ast.exprs_len() > 0, "{source}");
    }
}

#[test]
fn many_generic_values_lower_in_linear_work() {
    // Each generic closure names its type parameters once and each
    // conversion asks the checker once: a script of many of them, and of
    // a deep conditional of generic values, lowers in time linear in it.
    let time = |count: usize| {
        let mut closures = String::new();
        for i in 0..count {
            write!(
                closures,
                "  const g{i} = <T>(x: T): T => x;\n  const r{i} = apply(g{i}, {i});\n"
            )
            .unwrap();
        }
        let mut conditional = "id".to_string();
        for _ in 0..count.min(200) {
            conditional = format!("(c ? {conditional} : id)");
        }
        let source = format!(
            "{ID}function apply(g: (x: number) => number, v: number): number {{\n  return g(v);\n}}\nfunction main(): number {{\n  let total = 0;\n  const c = total === 0;\n{closures}  const f: (x: number) => number = {conditional};\n  return total + f(1);\n}}\n"
        );
        let started = std::time::Instant::now();
        let typed_ast = lowered(&source);
        let elapsed = started.elapsed();
        assert_eq!(instantiations(&typed_ast).len(), count + 1);
        elapsed
    };
    let small = time(250);
    let large = time(1_000);
    // Four times the input in well under sixteen times the time.
    assert!(
        large < small * 10 + std::time::Duration::from_millis(200),
        "{small:?} -> {large:?}"
    );
}

const LOADS: &str = "function load<T>(key: string): T | undefined {\n  return undefined;\n}\nfunction loadNum(key: string): number | undefined {\n  return -100;\n}\n";

#[test]
fn a_generic_value_inside_a_value_reduced_to_a_plain_type_is_instantiated_at_it() {
    // TypeScript reduces `c ? load : loadNum` (and an array's elements, an
    // inferred result) to the plain type the generic `load` is a subtype
    // of: the generic part is instantiated at that type, where it is
    // (`InstantiateFunction`, `T = number`), with or without a contextual
    // type; the parent is no generic value to convert.
    let plain_load = plain(
        vec![Type::String],
        Type::union(vec![Type::Number, Type::Undefined]),
    );
    for body in [
        "  const f = c ? load : loadNum;\n  return f(\"n\") ?? 0;\n",
        "  const f: (key: string) => number | undefined = c ? load : loadNum;\n  return f(\"n\") ?? 0;\n",
        "  const none = c ? undefined : loadNum;\n  const f = none ?? load;\n  return f(\"n\") ?? 0;\n",
        "  const fs = [load, loadNum];\n  return fs[0](\"n\") ?? 0;\n",
        "  const o = { g: c ? load : loadNum };\n  return o.g(\"n\") ?? 0;\n",
        "  return pick(c)(\"n\") ?? 0;\n",
    ] {
        // (`pick`'s `return load;` is the instantiation of the last.)
        let pick = if body.contains("pick") {
            "function pick(c: boolean) {\n  if (c) {\n    return load;\n  }\n  return loadNum;\n}\n"
        } else {
            ""
        };
        let source = format!(
            "{LOADS}{pick}function main(): number {{\n  const c = Math.random() < 2;\n{body}}}\n"
        );
        let typed_ast = lowered(&source);
        let found = instantiations(&typed_ast);
        assert_eq!(found.len(), 1, "{body}\n{found:?}");
        assert_eq!(found[0].0, [Type::Number], "{body}");
        assert_eq!(found[0].2, plain_load, "{body}");
    }
}

#[test]
fn an_assignment_of_a_generic_value_whose_value_is_read_holds_it_and_writes_its_instance() {
    // The value of `a = id` is `id` itself, of its generic type, and what
    // `a` (or `o.f`) holds is the instance at the target's type (INT-048):
    // the value is held, its instance held and written, and the value read
    // back. As a statement the write converts it in place.
    let source = format!(
        "{ID}function main(): number {{\n  let a: (x: number) => number = (x) => 0;\n  const g = (a = id);\n  const o: {{ f: (x: number) => number }} = {{ f: (x) => 1 }};\n  const h = (o.f = id);\n  return a(1) + g(2) + h(3) + o.f(4);\n}}\n"
    );
    let typed_ast = lowered(&source);
    let found = instantiations(&typed_ast);
    assert_eq!(found.len(), 2, "{found:?}");
    for (type_args, value, own) in &found {
        assert_eq!(type_args, &[Type::Number]);
        assert!(value.is_generic_function(), "{value:?}");
        assert_eq!(own, &plain(vec![Type::Number], Type::Number));
    }
    // Each instance is of the held value, `#assigned_<n>`, held in
    // `#instance_<n>`, and each sequence's value is the held value.
    let instances: Vec<&str> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::InstantiateFunction { value, .. } => {
                match &expr(&typed_ast, *value).kind {
                    TypedExprKind::LocalRef { ident, .. } => Some(ident.name.as_str()),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect();
    assert!(
        instances.iter().all(|name| name.starts_with("#assigned_")),
        "{instances:?}"
    );
    let sequences: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter(|(_, e)| matches!(e.kind, TypedExprKind::Sequence { .. }))
        .map(|(_, e)| &e.ty)
        .collect();
    assert_eq!(sequences.len(), 2);
    assert!(sequences.iter().all(|ty| ty.is_generic_function()));
    // `g` and `h` are generic: their calls pass type arguments.
    assert_eq!(
        closure_call_type_args(&typed_ast),
        [vec![], vec![literal(2.0)], vec![literal(3.0)], vec![]]
    );
    let typed_ast = lowered(&format!(
        "{ID}function main(): number {{\n  let a: (x: number) => number = (x) => 0;\n  a = id;\n  return a(1);\n}}\n"
    ));
    assert_eq!(instantiations(&typed_ast).len(), 1);
}

#[test]
fn a_local_of_a_generic_function_type_read_before_its_declaration_lowers() {
    // A closure or a nested function of the block reads it by its name
    // (CD-014): its binding is of the generic function type.
    for source in [
        "function main(): number {\n  const h = (n: number): number => g(n);\n  const g = <T>(x: T): T => x;\n  return h(4);\n}\n",
        "function main(): number {\n  const f = <T>(x: T): T => x;\n  function g(u: number): number {\n    return f(u);\n  }\n  return g(6);\n}\n",
        "function id<T>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  const f = id;\n  function g<U>(u: U): U {\n    return f(u);\n  }\n  return g(6);\n}\n",
    ] {
        let typed_ast = lowered(source);
        assert!(!closure_call_type_args(&typed_ast).is_empty(), "{source}");
    }
}

#[test]
fn a_call_at_another_generic_functions_type_parameters_is_rejected_where_its_result_is_held() {
    // Higher-order inference passes `id`'s own type parameter to `pipe`
    // (`pipe(id)` is `<T>(a: T) => T`), free at the call: where the result
    // is held as a generic value, row `generic-value-conversions` rejects
    // it (STC0036, the operator's D-347), and the lowering reports nothing
    // of its own inside it; `lowering_higher_order.rs` lowers it where it
    // is instantiated once.
    let source = format!(
        "{ID}function pipe<A, B>(f: (a: A) => B): (a: A) => B {{\n  return f;\n}}\nfunction main(): number {{\n  const h = pipe(id);\n  return h(3);\n}}\n"
    );
    assert_eq!(messages(&source), [HELD]);
}

#[test]
fn a_part_of_another_generic_type_than_the_wholes_is_related_to_it() {
    // TypeScript reduces `c ? k1 : k2` to `k1`'s type where each is a
    // subtype of the other: `k2`, of its type parameters in another
    // order, is held at `k1`'s type, which the relation reads by other
    // positions: the rule of row `generic-value-conversions` rejects it
    // (G2, `generic_conversions.rs`), and the lowering reports nothing of
    // its own; a part of the whole's own type is converted with it.
    let source = "function k1<A, B>(a: A, b: B): A {\n  return a;\n}\nfunction k2<B, A>(a: A, b: B): A {\n  return a;\n}\nfunction main(): number {\n  const c = Math.random() > 2;\n  const f = c ? k1 : k2;\n  return f(1, \"s\");\n}\n";
    assert_eq!(
        messages(source),
        [
            "the generic function type `<B, A>(a: A, b: B) => A` is used as the generic function type `<A, B>(a: A, b: B) => A`, whose type parameters differ by position"
        ]
    );
}

#[test]
fn an_assignment_on_the_left_of_a_comma_is_no_value_read() {
    let typed_ast = lowered(&format!(
        "{ID}function main(): number {{\n  let a: (x: number) => number = (x) => 0;\n  let n = 0;\n  a = id, n = 1;\n  return a(4) + n;\n}}\n"
    ));
    assert_eq!(instantiations(&typed_ast).len(), 1);
}

#[test]
fn a_call_whose_result_typescript_infers_generic_is_rejected_in_a_generic_function_too() {
    // Higher-order inference inside a generic function of a type parameter
    // of the same name as the argument's (`T` of `outer` and of `id`),
    // whose result is held: the call is rejected (D-347), not given
    // `outer`'s `T`.
    let source = format!(
        "{ID}function pipe<A, B>(f: (a: A) => B): (a: A) => B {{\n  return f;\n}}\nfunction outer<T>(v: T): number {{\n  const g = pipe(id);\n  return g<string>(\"s\") === \"s\" ? 1 : 0;\n}}\nfunction main(): number {{\n  return outer(5);\n}}\n"
    );
    assert_eq!(messages(&source), [HELD]);
}

/// Each `Ternary` with the types of its branches and its own.
fn ternaries(typed_ast: &TypedAst) -> Vec<(Type, Type, Type)> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::Ternary { then_, else_, .. } => Some((
                expr(typed_ast, *then_).ty.clone(),
                expr(typed_ast, *else_).ty.clone(),
                e.ty.clone(),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn a_conditional_callee_instantiates_its_generic_branch_at_the_calls_type_arguments() {
    // `(flag ? echo : len)("abc")` calls the function of the branch taken,
    // at TypeScript's union signature (`<T>(x: T & string) => T |
    // number`, `T = "abc"`): the generic branch is instantiated where it
    // is, the conditional is of its branches' union, and the call views it
    // as its signature (INT-048, INT-042's union call).
    let header = "const echo = <T,>(x: T): T => x;\nconst len = (x: string): number => x.length;\nfunction id<U>(x: U): U {\n  return x;\n}\n";
    let abc = Type::StringLiteral("abc".to_string());
    let typed_ast = lowered(&format!(
        "{header}function main(): number {{\n  const flag = Math.random() < 2;\n  const r = (flag ? echo : len)(\"abc\");\n  return 0;\n}}\n"
    ));
    let found = instantiations(&typed_ast);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, std::slice::from_ref(&abc));
    assert_eq!(found[0].2, plain(vec![abc.clone()], abc.clone()));
    let found = ternaries(&typed_ast);
    let [(then_, else_, own)] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(then_, &plain(vec![abc.clone()], abc));
    assert_eq!(else_, &plain(vec![Type::String], Type::Number));
    assert!(
        matches!(own.peel(), Type::Union(members) if members.len() == 2),
        "{own:?}"
    );
    assert!(
        closure_call_type_args(&typed_ast).iter().all(Vec::is_empty),
        "{:?}",
        closure_call_type_args(&typed_ast)
    );
    // Nested conditionals, each generic branch instantiated at the call's
    // type arguments by position.
    let typed_ast = lowered(&format!(
        "{header}function main(): number {{\n  const flag = Math.random() < 2;\n  const r = (flag ? (flag ? id : len) : echo)(\"q\");\n  return 0;\n}}\n"
    ));
    let found: Vec<Vec<Type>> = instantiations(&typed_ast)
        .into_iter()
        .map(|(type_args, _, _)| type_args)
        .collect();
    let q = Type::StringLiteral("q".to_string());
    assert_eq!(found, [vec![q.clone()], vec![q]]);
    // Two generic branches of one type by position: TypeScript reduces the
    // conditional to one generic function type, which the call passes its
    // type arguments to (INT-038).
    let typed_ast = lowered(&format!(
        "{header}function main(): number {{\n  const flag = Math.random() < 2;\n  return (flag ? id : echo)(4);\n}}\n"
    ));
    assert!(instantiations(&typed_ast).is_empty());
    assert!(closure_call_type_args(&typed_ast).contains(&vec![literal(4.0)]));
    // Type arguments written on the call instantiate the generic branch.
    let typed_ast = lowered(&format!(
        "{header}function main(): number {{\n  const flag = Math.random() < 2;\n  const r = (flag ? echo : len)<string>(\"abc\");\n  return 0;\n}}\n"
    ));
    let found = instantiations(&typed_ast);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, [Type::String]);
    // A conditional of no generic branch is INT-042's union call.
    let typed_ast = lowered(&format!(
        "{header}function main(): number {{\n  const flag = Math.random() < 2;\n  return (flag ? len : (x: string) => 1)(\"a\");\n}}\n"
    ));
    assert!(instantiations(&typed_ast).is_empty());
}

#[test]
fn a_generic_value_at_an_interface_of_one_call_signature_is_its_signatures_instance() {
    // The instance is of the signature's function type, which the
    // interface holds as it holds a closure of it, with an optional member
    // or not (INT-048; with one, beside O-46's error at the interface,
    // PRF-013, and, at each flow, row `optional-member-width`'s TS2322,
    // O-33, as the function declares no `tag`: PRF-020, D-933).
    for (interface, expected) in [
        ("interface NumFn {\n  (x: number): number;\n}\n", vec![]),
        (
            "interface NumFn {\n  (x: number): number;\n  tag?: string;\n}\n",
            vec![
                "Type '<T>(x: T) => T' is not assignable to type 'NumFn'.",
                "Type '<T>(x: T) => T' is not assignable to type 'NumFn'.",
                "Interfaces with a call signature and fields are excluded from this language profile.",
            ],
        ),
    ] {
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(
            &format!(
                "{ID}{interface}function main(): number {{\n  const f: NumFn = id;\n  const g: NumFn | undefined = id;\n  return f(1) + (g === undefined ? 0 : g(2));\n}}\n"
            ),
            FILE,
        );
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect::<Vec<_>>(),
            expected,
            "{interface}"
        );
        let found = instantiations(&typed_ast);
        assert_eq!(found.len(), 2, "{interface}{found:?}");
        for (type_args, _, own) in &found {
            assert_eq!(type_args, &[Type::Number], "{interface}");
            assert_eq!(own, &plain(vec![Type::Number], Type::Number), "{interface}");
        }
    }
}

#[test]
fn a_generic_value_at_a_union_of_function_types_is_instantiated_at_the_member_it_fits() {
    // The value is the instance of the one member it is assignable to:
    // `id` is no `(x: number) => string`, so it is the instance of `(x:
    // number) => number`, held at the union. One that fits more than one
    // member has no one instance that is what the program means (the
    // union's order is no fact of it): refused (INT-047, review round 2).
    let typed_ast = lowered(&format!(
        "{ID}function main(): number {{\n  const f: ((x: number) => string) | ((x: number) => number) = id;\n  return 0;\n}}\n"
    ));
    let found = instantiations(&typed_ast);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, [Type::Number]);
    assert_eq!(found[0].2, plain(vec![Type::Number], Type::Number));
    assert_eq!(
        messages(&format!(
            "{ID}function main(): number {{\n  const g: ((x: string) => string) | ((x: number) => number) = id;\n  return 0;\n}}\n"
        )),
        [not_lowered(
            "a conversion of a value of the generic function type `<T>(x: T) => T` to the union type `((x: string) => string) | ((x: number) => number)`, more than one member of which it fits"
        )]
    );
    let (_, diagnostics) = typecheck_to_typed_ast(
        &format!(
            "{ID}function main(): number {{\n  const g: ((x: string) => string) | ((x: number) => number) = id;\n  return 0;\n}}\n"
        ),
        FileId(4),
    );
    let note = diagnostics[0]
        .notes
        .first()
        .map(|note| note.1.clone())
        .unwrap_or_default();
    assert!(note.contains("INT-047"), "{note}");
}

#[test]
fn a_generic_value_that_fits_several_members_at_one_instance_is_that_instance() {
    // (INT-083, I-412, D-485.) Where TypeScript instantiates the value at
    // the same type arguments at each member it fits, that instance, of
    // its own function type: a parameter's union, a rest union's view, two
    // equal members (distinct types), and an argument packed into one
    // member of a rest union, at that member's element.
    for (declarations, call, own) in [
        (
            "function h(f: ((x: number) => number) | ((x: number) => number | string)): number { return 0; }\n",
            "h(id)",
            plain(vec![Type::Number], Type::Number),
        ),
        (
            "function v(...xs: [\"a\", (x: number) => number] | [\"b\", (x: number) => number | string]): number { return 0; }\nfunction key(): \"a\" | \"b\" { return \"a\"; }\n",
            "v(key(), id)",
            plain(vec![Type::Number], Type::Number),
        ),
        (
            "function eq(...xs: [\"a\", (x: number) => number] | [\"b\", (x: number) => number]): number { return 0; }\nfunction key(): \"a\" | \"b\" { return \"a\"; }\n",
            "eq(key(), id)",
            plain(vec![Type::Number], Type::Number),
        ),
        (
            "function one(...xs: [\"a\", (x: number) => number] | [\"b\", (x: string) => string]): number { return 0; }\n",
            "one(\"b\", id)",
            plain(vec![Type::String], Type::String),
        ),
        (
            "function gen<U>(...xs: [\"a\", (x: number) => number, U] | [\"b\", (x: string) => string, U]): number { return 0; }\n",
            "gen(\"a\", (id), 1)",
            plain(vec![Type::Number], Type::Number),
        ),
    ] {
        let typed_ast = lowered(&format!(
            "{ID}{declarations}function main(): number {{\n  return {call};\n}}\n"
        ));
        let found = instantiations(&typed_ast);
        assert_eq!(found.len(), 1, "{call}: {found:?}");
        assert_eq!(found[0].2, own, "{call}");
    }
    // The viewed tuple holds the instance, of its own type.
    let typed_ast = lowered(&format!(
        "{ID}function v(...xs: [\"a\", (x: number) => number] | [\"b\", (x: number) => number | string]): number {{ return 0; }}\nfunction main(k: \"a\" | \"b\"): number {{\n  return v(k, id);\n}}\n"
    ));
    let tuples: Vec<String> = expressions(&typed_ast)
        .into_iter()
        .filter(|(_, e)| matches!(e.kind, TypedExprKind::TupleLiteral { .. }))
        .map(|(_, e)| e.ty.to_string())
        .collect();
    assert_eq!(tuples, ["[\"a\" | \"b\", (arg0: number) => number]"]);
    // A member it fits at another instance (`(x: string) => string`)
    // besides: no one instance; at the member a call packs, of another
    // instance than another member's, the member's.
    let found = messages(&format!(
        "{ID}function k(f: ((x: number) => number) | ((x: string) => string) | ((x: number) => number | string)): number {{ return 0; }}\nfunction main(): number {{\n  return k(id);\n}}\n"
    ));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("more than one member of which it fits"),
        "{found:?}"
    );
    // An argument after a spread at a fixed position is at the member's
    // element too (review round 1).
    let typed_ast = lowered(&format!(
        "{ID}function one(a: number, ...xs: [\"a\", (x: number) => number] | [\"b\", (x: string) => string]): number {{ return a; }}\nfunction main(p: [number]): number {{\n  return one(...p, \"a\", id);\n}}\n"
    ));
    let found = instantiations(&typed_ast);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].2, plain(vec![Type::Number], Type::Number));
}

#[test]
fn a_generic_value_at_several_members_a_call_fits_is_no_members_instance_by_order() {
    // (INT-083's review, round 1.) Where the arguments are of more than one
    // member of the rest's union, whose elements differ, the union's order
    // is no fact of the program: the value is converted at the union of
    // the elements, at no instance here (owner INT-047), in either order,
    // at a generic callee too.
    let pass = "const pass = <T,>(x: T, y: unknown): T => y as T;\n";
    for members in [
        "[\"a\", (x: number, y: unknown) => unknown] | [\"a\", (x: number | string, y: unknown) => unknown]",
        "[\"a\", (x: number | string, y: unknown) => unknown] | [\"a\", (x: number, y: unknown) => unknown]",
    ] {
        for (declaration, call) in [
            (
                format!("function two(...xs: {members}): number {{ return 0; }}\n"),
                "two(\"a\", pass)",
            ),
            (
                format!("function two<U>(u: U, ...xs: {members}): number {{ return 0; }}\n"),
                "two(1, \"a\", pass)",
            ),
        ] {
            let source =
                format!("{pass}{declaration}function main(): number {{\n  return {call};\n}}\n");
            let (_, diagnostics) = typecheck_to_typed_ast(&source, FileId(4));
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert!(
                diagnostics[0]
                    .message
                    .contains("more than one member of which it fits"),
                "{source}\n{diagnostics:#?}"
            );
            let note = diagnostics[0]
                .notes
                .first()
                .map(|note| note.1.clone())
                .unwrap_or_default();
            assert!(note.contains("INT-047"), "{note}");
        }
    }
}

#[test]
fn many_members_a_generic_value_fits_lower_in_linear_work() {
    // (INT-083, D-485.) Each conversion instantiates the value once per
    // member it fits.
    let time = |count: usize| {
        let mut members = Vec::new();
        for i in 0..count {
            members.push(format!("((x: number) => number | {{ k{i}: number }})"));
        }
        let union = members.join(" | ");
        let source = format!(
            "{ID}function h(f: {union}): number {{\n  return 0;\n}}\nfunction main(): number {{\n  return h(id) + h(id);\n}}\n"
        );
        let started = std::time::Instant::now();
        let typed_ast = lowered(&source);
        let elapsed = started.elapsed();
        assert_eq!(instantiations(&typed_ast).len(), 2);
        elapsed
    };
    let small = time(50);
    let large = time(200);
    assert!(
        large < small * 20 + std::time::Duration::from_millis(500),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn a_cast_of_a_generic_value_to_a_function_type_is_its_instance() {
    // `id as (x: number) => number` and `<(x: string) => string>id` are
    // the instance (INT-048, upstream's front end's form); a cast to a
    // function type the instance is not of, or to anything else, is the
    // generic value used as a type it does not convert to (row
    // `generic-value-conversions`); a cast of any other value lowers
    // (INT-023, `lowering_casts.rs`).
    let typed_ast = lowered(&format!(
        "{ID}function main(): number {{\n  const f = id as (x: number) => number;\n  const g = <(x: string) => string>id;\n  const h = (id as (x: number) => number)(3);\n  const s = id as <U>(x: U) => U;\n  return f(1) + g(\"ab\").length + h + s(4);\n}}\n"
    ));
    let found: Vec<Vec<Type>> = instantiations(&typed_ast)
        .into_iter()
        .map(|(type_args, _, _)| type_args)
        .collect();
    assert_eq!(
        found,
        [vec![Type::Number], vec![Type::String], vec![Type::Number]]
    );
    for (statement, construct) in [
        (
            "const f = id as (x: number) => string;",
            "a value of the type `<T>(x: T) => T` used as `(x: number) => string`",
        ),
        (
            "const f = id as unknown;",
            "a value of the type `<T>(x: T) => T` used as `unknown`",
        ),
        (
            "const f = id as ((x: string) => number) | ((x: boolean) => number);",
            "a value of the type `<T>(x: T) => T` used as `((x: string) => number) | ((x: boolean) => number)`",
        ),
    ] {
        let source = format!("{ID}function main(): number {{\n  {statement}\n  return 0;\n}}\n");
        assert_eq!(messages(&source), [not_lowered(construct)], "{statement}");
    }
    let source =
        format!("{ID}function main(): number {{\n  const f = (1 as number);\n  return 0;\n}}\n");
    assert_eq!(messages(&source), Vec::<String>::new());
}

#[test]
fn the_conversions_of_int048_lower_in_programs_with_errors_with_the_checkers_diagnostics_alone() {
    // INT-026: each form beside a checker's error, and a cast inside an
    // expression the checker rejected: the checker's error, none of the
    // lowering's.
    let error = "  const bad: string = 1;\n";
    let header = format!(
        "{ID}const len = (x: string): number => x.length;\ninterface NumFn {{\n  (x: number): number;\n}}\n"
    );
    for statement in [
        "const r = (Math.random() < 2 ? id : len)(\"abc\");",
        "let a: (x: number) => number = (x) => 0;\n  const g = (a = id);",
        "const f: NumFn = id;",
        "const u: ((x: number) => string) | ((x: number) => number) = id;",
        "const c = id as (x: number) => number;",
        "const n: string = (id as (x: number) => number)(1);",
        // (A conversion the checker rejects, beside its error: none of
        // the lowering's.)
        "const v: ((x: string) => number) | ((x: boolean) => number) = id;",
    ] {
        let source =
            format!("{header}function main(): number {{\n{error}  {statement}\n  return 0;\n}}\n");
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert!(
            found
                .iter()
                .all(|m| m.starts_with("Type '") && m.contains("is not assignable to type '")),
            "{statement}\n{found:#?}"
        );
        assert!(!found.is_empty(), "{statement}");
        assert!(typed_ast.exprs_len() > 0, "{statement}");
    }
}

#[test]
fn a_generic_value_whose_unnamed_type_parameter_differs_by_inference_is_passed_by_position() {
    // A type parameter no parameter or result names gets no inference in
    // TypeScript's relation (`A` becomes `unknown`), yet a call through the
    // target passes it by position as the value takes it: the value is
    // passed as it is (INT-048, `same_positions`).
    let typed_ast = lowered(
        "function main(): number {\n  const f: <A, D extends number>(depth?: D) => number = <B, E extends number>(depth?: E): number => 2;\n  return f<string, 3>(3);\n}\n",
    );
    assert!(instantiations(&typed_ast).is_empty());
}

#[test]
fn the_held_writes_of_generic_values_take_each_form_of_target_and_value() {
    // At a generic target of the value's own positions the held value is
    // written as it is (no instance); an element's write and nested writes
    // each convert where they write; at a target of other positions the
    // rule's error (G2) is the only diagnostic.
    let typed_ast = lowered(&format!(
        "{ID}function main(): number {{\n  let q: <T>(x: T) => T = (x) => x;\n  const r = (q = id);\n  return r(1);\n}}\n"
    ));
    assert!(instantiations(&typed_ast).is_empty());
    let typed_ast = lowered(&format!(
        "{ID}function main(): number {{\n  const arr: ((x: number) => number)[] = [(x) => x];\n  const n = (arr[0] = id);\n  return n(1) + arr[0](2);\n}}\n"
    ));
    assert_eq!(instantiations(&typed_ast).len(), 1);
    let typed_ast = lowered(&format!(
        "{ID}function main(): number {{\n  let a: (x: number) => number = (x) => 0;\n  let b: (x: string) => string = (x) => x;\n  const g = (a = (b = id));\n  return a(1) + b(\"s\").length + g(3);\n}}\n"
    ));
    let found: Vec<Vec<Type>> = instantiations(&typed_ast)
        .into_iter()
        .map(|(type_args, _, _)| type_args)
        .collect();
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.contains(&vec![Type::Number]) && found.contains(&vec![Type::String]));
    assert_eq!(
        messages(&format!(
            "{ID}function main(): number {{\n  let a: <A, B>(a: A) => A = (a) => a;\n  const g = (a = id);\n  return 0;\n}}\n"
        )),
        [
            "the generic function type `<T>(x: T) => T` is used as the generic function type `<A, B>(a: A) => A`, whose type parameters differ by position"
        ]
    );
}

#[test]
fn a_conditional_callees_generic_branch_may_be_any_value_of_a_generic_type() {
    // A call's result, a comma's last operand, `!`, a cast: each generic
    // branch is instantiated where it is.
    let header = format!(
        "{ID}const len = (x: string): number => x.length;\nfunction make(): <T>(x: T) => T {{\n  return id;\n}}\n"
    );
    for branch in [
        "make()",
        "(len(\"x\"), id)",
        "id!",
        "(id as <U>(x: U) => U)",
    ] {
        let typed_ast = lowered(&format!(
            "{header}function main(): number {{\n  const flag = Math.random() < 2;\n  const r = (flag ? {branch} : len)(\"abc\");\n  return 0;\n}}\n"
        ));
        assert_eq!(instantiations(&typed_ast).len(), 1, "{branch}");
    }
}

/// The names each generic function type in `typed_ast`'s declarations and
/// parameters binds, in the order they are written.
fn function_type_binders(typed_ast: &TypedAst) -> Vec<String> {
    let text = format!("{:?} {:?}", typed_ast.types, typed_ast.functions);
    text.match_indices("Function { generics: GenericParameters { names: [")
        .filter_map(|(at, found)| {
            let rest = text.get(at + found.len()..)?;
            let end = rest.find(']')?;
            Some(rest.get(..end)?.replace('"', ""))
        })
        .filter(|names| !names.is_empty())
        .collect()
}

#[test]
fn a_generic_function_types_own_type_parameter_keeps_its_source_name() {
    // The script's one `T` (I-676, D-787): `<T>(item: T) => T`, as
    // upstream's front end writes it.
    // (The alias's declaration and the parameter's alias both write it.)
    let typed_ast = lowered("type Id = <T>(item: T) => T;\nfunction f(g: Id): void {}\n");
    assert_eq!(function_type_binders(&typed_ast), ["T", "T"]);
    // Another type parameter of the script named `T`, whose uses a type
    // may hold: a fresh name.
    let typed_ast = lowered(
        "type Id = <T>(item: T) => T;\nfunction k<T>(x: T): T {\n  return x;\n}\nfunction f(g: Id): void {}\n",
    );
    let binders = function_type_binders(&typed_ast);
    assert!(
        !binders.is_empty() && binders.iter().all(|name| name != "T"),
        "{binders:?}"
    );
    // Another instance of the same declaration, here one inside the other:
    // the name is given once, so the inner binds another.
    let typed_ast = lowered(
        "type Chain<U> = <T>(item: T, prior: U) => T;\nfunction f(c: Chain<Chain<number>>): void {}\n",
    );
    let binders = function_type_binders(&typed_ast);
    assert!(binders.iter().any(|name| name == "T"), "{binders:?}");
    assert!(
        binders.iter().any(|name| name.starts_with("T_")),
        "{binders:?}"
    );
}

#[test]
fn kept_type_parameter_names_are_found_in_linear_time() {
    // Many generic function types, each of a type parameter of its own
    // name and many of one shared name (I-676, D-787): the script's
    // declarations of each name are gathered once, so each type parameter
    // is named at a constant cost.
    let time = |count: usize| {
        let mut source = String::new();
        for i in 0..count {
            writeln!(
                source,
                "type Own{i} = <U{i}>(item: U{i}) => U{i};\ntype Shared{i} = <T>(item: T) => T;\nfunction f{i}(g: Own{i}, h: Shared{i}): void {{}}"
            )
            .unwrap();
        }
        let started = std::time::Instant::now();
        let typed_ast = lowered(&source);
        let elapsed = started.elapsed();
        assert_eq!(typed_ast.functions.len(), count);
        elapsed
    };
    let small = time(250);
    let large = time(1_000);
    // Four times the input in well under sixteen times the time.
    assert!(
        large < small * 10 + std::time::Duration::from_millis(500),
        "{small:?} {large:?}"
    );
}

#[test]
fn a_type_parameter_the_script_does_not_declare_is_never_kept() {
    // The closure's own type parameter is the prelude's (`Array.of`'s
    // `T`), and the script declares one `T`, `k`'s (I-676, D-787): the
    // name is the script's declaration's alone, so the closure's is named
    // afresh, never `T`, which `k`'s `T` binds around it.
    let typed_ast = lowered(
        "function k<T>(x: T): number {\n  const c: typeof Array.of = (...items) => items;\n  return c(1, 2).length;\n}\nfunction main(): number {\n  return k(\"a\") - 2;\n}\n",
    );
    let text = format!("{typed_ast:?}");
    let binders: Vec<&str> = text
        .match_indices("GenericParameters { names: [")
        .filter_map(|(at, opening)| {
            let rest = text.get(at + opening.len()..)?;
            rest.get(..rest.find(']')?)
        })
        .collect();
    assert_eq!(
        binders.iter().filter(|names| **names == "\"T\"").count(),
        1,
        "{binders:?}"
    );
    assert!(
        binders.iter().any(|names| names.starts_with("\"T_")),
        "{binders:?}"
    );
}

#[test]
fn a_closure_typed_by_its_enclosing_generic_declaration_names_its_type_parameter_afresh() {
    // A generic closure typed by the signature of the function, method or
    // closure it is in (`const h: typeof k = (y) => y` in `k<T>`) binds
    // that declaration's type parameter inside the declaration's own
    // binder, which writes it by its source name: the closure's is named
    // afresh (INT-142's rust review, round 3), and each tree validates.
    for source in [
        "function k<T>(x: T): T {\n  const h: typeof k = (y) => y;\n  return h(x);\n}\nfunction main(): number {\n  return k(4);\n}\n",
        "class C {\n  m<T>(x: T): T {\n    const h: C[\"m\"] = (y) => y;\n    return h(x);\n  }\n}\nfunction main(): number {\n  return new C().m(4);\n}\n",
        "function k<T>(x: T): T {\n  const h: K = (y) => y;\n  return h(x);\n}\ntype K = typeof k;\nfunction main(): number {\n  return k(4);\n}\n",
        "const k = <T>(x: T): T => {\n  const h: typeof k = (y) => y;\n  return h(x);\n};\nfunction main(): number {\n  return k(4);\n}\n",
    ] {
        lowered(source);
    }
}

/// The type arguments of each call of a generic function by its name or its value,
/// in order.
fn call_type_args(typed_ast: &TypedAst) -> Vec<Vec<Type>> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::GenericCall { type_args, .. }
            | TypedExprKind::CallClosure { type_args, .. }
                if !type_args.is_empty() =>
            {
                Some(type_args.clone())
            }
            _ => None,
        })
        .collect()
}

const CAST: &str = "function id<T>(v: unknown): T {\n  return v as T;\n}\n";

#[test]
fn a_type_parameter_that_only_a_dropped_result_decides_takes_any_value() {
    // (I-4197, INT-604.) Held at a type that returns `void`.
    for body in [
        "const g: (v: unknown) => void = id;",
        "const g: { f: (v: unknown) => void } = { f: id };",
        "const g = id as (v: unknown) => void;",
        "[1].forEach(id);",
    ] {
        let typed_ast = lowered(&format!("{CAST}function f(): void {{\n  {body}\n}}\n"));
        let found = instantiations(&typed_ast);
        assert_eq!(found.len(), 1, "{body}");
        assert_eq!(found[0].0, [Type::Unknown], "{body}");
        let Type::Function { ret, .. } = &found[0].2 else {
            panic!("{body}: {:?}", found[0].2);
        };
        assert_eq!(**ret, Type::Void, "{body}");
    }
    // Called where the value is dropped.
    for body in [
        "return id(1);",
        "[1].forEach((v) => id(v));",
        "const g: void = id(1);",
    ] {
        let typed_ast = lowered(&format!("{CAST}function f(): void {{\n  {body}\n}}\n"));
        assert_eq!(call_type_args(&typed_ast), [[Type::Unknown]], "{body}");
    }
}

#[test]
fn a_void_the_program_gives_a_type_parameter_is_its_type_argument() {
    for (declared, body) in [
        (CAST, "id<void>(1);"),
        (CAST, "return id<void>(1);"),
        (
            "function of<T>(v: unknown, g: () => T): T {\n  return v as T;\n}\ndeclare const n: () => void;\n",
            "return of(1, n);",
        ),
        (
            "function of<T>(v: unknown, t: T): T {\n  return v as T;\n}\n",
            "const n: void = undefined; return of(1, n);",
        ),
    ] {
        let declared =
            declared.replace("declare const n: () => void;", "const n = (): void => {};");
        let typed_ast = lowered(&format!("{declared}function f(): void {{\n  {body}\n}}\n"));
        assert_eq!(call_type_args(&typed_ast), [[Type::Void]], "{body}");
    }
    for body in [
        "const g: (v: unknown) => void = id<void>;",
        // (A parameter's `void` is the program's.)
        "const g: (v: void) => void = (<T,>(v: T): T => v);",
    ] {
        let typed_ast = lowered(&format!("{CAST}function f(): void {{\n  {body}\n}}\n"));
        let found = instantiations(&typed_ast);
        assert_eq!(found.len(), 1, "{body}");
        assert_eq!(found[0].0, [Type::Void], "{body}");
    }
}

#[test]
fn what_else_names_the_void_decides_whether_the_run_time_tests_it() {
    // (D-2168.) A union callee, and a tagged template's tag.
    let typed_ast = lowered(
        "class A {\n  m<T>(v: unknown): T {\n    return v as T;\n  }\n}\nclass B {\n  m<T>(v: unknown): T {\n    return v as T;\n  }\n}\nfunction f(o: A | B): void {\n  return o.m(1);\n}\n",
    );
    let methods: Vec<_> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|(_, e)| match &e.kind {
            TypedExprKind::GenericMethodCall { type_args, .. } => Some(type_args.clone()),
            _ => None,
        })
        .collect();
    assert!(!methods.is_empty());
    assert!(
        methods
            .iter()
            .all(|type_args| type_args == &[Type::Unknown])
    );
    let typed_ast = lowered(
        "function tag<T>(s: readonly string[], ...v: unknown[]): T {\n  return v[0] as T;\n}\nfunction f(): void {\n  return tag`a${1}b`;\n}\n",
    );
    assert_eq!(call_type_args(&typed_ast), [[Type::Unknown]]);
    // A function literal whose parameters the signature types says nothing of
    // the type parameter; one that writes them gives its `void`.
    let of = "function of<T>(v: unknown, g: (n: number) => T): T {\n  return v as T;\n}\n";
    for (argument, expected) in [
        ("(n) => {}", Type::Unknown),
        ("(n: number) => {}", Type::Void),
    ] {
        let typed_ast = lowered(&format!(
            "{of}function f(): void {{\n  return of(1, {argument});\n}}\n"
        ));
        assert_eq!(call_type_args(&typed_ast), [[expected]], "{argument}");
    }
    // A default is the call's own; a function held at a type takes none.
    let of = "function of<T = void>(v: unknown): T {\n  return v as T;\n}\n";
    let typed_ast = lowered(&format!("{of}function f(): void {{\n  return of(1);\n}}\n"));
    assert_eq!(call_type_args(&typed_ast), [[Type::Void]]);
    let typed_ast = lowered(&format!(
        "{of}function f(): void {{\n  const g: (v: unknown) => void = of;\n}}\n"
    ));
    assert_eq!(instantiations(&typed_ast)[0].0, [Type::Unknown]);
    // An instance that would not be of the type TypeScript chose stays at it:
    // a `void` inside the result, a parameter of the type parameter's.
    let of = "function of<T>(v: unknown): { v: T } {\n  return { v: v as T };\n}\n";
    let typed_ast = lowered(&format!(
        "{of}function f(): void {{\n  const g: (v: unknown) => {{ v: void }} = of;\n}}\n"
    ));
    assert_eq!(instantiations(&typed_ast)[0].0, [Type::Void]);
    for (parameter, argument, expected) in [
        ("d?: T[]", "1", Type::Unknown),
        ("cb: (x: T) => void", "1, () => {}", Type::Void),
    ] {
        let typed_ast = lowered(&format!(
            "function of<T>(v: unknown, {parameter}): T {{\n  return v as T;\n}}\nfunction f(): void {{\n  return of({argument});\n}}\n"
        ));
        assert_eq!(call_type_args(&typed_ast), [[expected]], "{parameter}");
    }
}

#[test]
fn many_dropped_results_lower_in_linear_work() {
    // Each call and each held function whose `void` its place gives asks
    // TypeScript's inference once more, of its own arguments.
    let time = |count: usize| {
        let mut body = String::new();
        for i in 0..count {
            write!(
                body,
                "  [1].forEach((v) => id(v));\n  const g{i}: (v: unknown) => void = id;\n"
            )
            .unwrap();
        }
        let arguments = "1, ".repeat(count);
        let source = format!(
            "{CAST}function first<T>(...v: unknown[]): T {{\n  return v[0] as T;\n}}\nfunction f(): void {{\n{body}  return first({arguments}1);\n}}\n"
        );
        let started = std::time::Instant::now();
        let typed_ast = lowered(&source);
        let elapsed = started.elapsed();
        assert_eq!(instantiations(&typed_ast).len(), count);
        let calls = call_type_args(&typed_ast);
        assert_eq!(calls.len(), count + 1);
        assert!(calls.iter().all(|type_args| type_args == &[Type::Unknown]));
        elapsed
    };
    let small = time(250);
    let large = time(1_000);
    // Four times the input in well under sixteen times the time.
    assert!(
        large < small * 10 + std::time::Duration::from_millis(200),
        "{small:?} -> {large:?}"
    );
}
