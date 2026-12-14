//! Higher-order inference, through the API (INT-051, D-345): a call whose
//! generic result TypeScript infers from a generic argument (`pipe(id)` is
//! `<T>(a: T) => T`, its type arguments `id`'s own `T`) is lowered at the
//! one instance its result is given where it is used: called at once
//! (`pipe(id)(3)`, in parentheses, with written type arguments, as a
//! conditional callee's branch) or converted to a plain function type
//! (`pipe(pipe(id))(5)`'s inner call). Its type arguments, its arguments'
//! conversions and its closures' types are then written at that instance:
//! `pipe<number, number>(id<number>)(3)`. A result held as a generic value
//! (`const h = pipe(id)`), whose calls would instantiate it again while
//! the call ran once, is rejected by row `generic-value-conversions`
//! (STC0036, the operator's D-347), as is a call held at a generic type
//! whose own type parameters it infers. The parity crate runs such
//! trees through upstream's back end (`submilli-tsc-contract-parity/tests/
//! lowering/473_*.ts` to `476_*.ts`).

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

/// The error of row `generic-value-conversions` (STC0036) at a held
/// higher-order call of `id`.
fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

const HELD: &str = "a call whose generic result `<T>(a: T) => T` TypeScript infers from a generic argument is held as a value";

/// The expressions of the tree past the header's functions (whose
/// bodies hold calls and a closure of their own).
fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    let past = u32::try_from(HEADER.len()).unwrap();
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .filter(|e| e.span.start >= past)
        .collect()
}

fn expr(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
}

/// The type arguments of each call of a script's generic function, in
/// the order the calls were made, with the call's type.
fn generic_calls(typed_ast: &TypedAst) -> Vec<(Vec<Type>, Type)> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::GenericCall { type_args, .. } => Some((type_args.clone(), e.ty.clone())),
            _ => None,
        })
        .collect()
}

/// The type arguments of each call of a function value, with its
/// callee's type.
fn closure_calls(typed_ast: &TypedAst) -> Vec<(Vec<Type>, Type)> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::CallClosure {
                type_args, callee, ..
            } => Some((type_args.clone(), expr(typed_ast, *callee).ty.clone())),
            _ => None,
        })
        .collect()
}

/// Each `InstantiateFunction`'s type arguments and its own type.
fn instantiations(typed_ast: &TypedAst) -> Vec<(Vec<Type>, Type)> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::InstantiateFunction { type_args, .. } => {
                Some((type_args.clone(), e.ty.clone()))
            }
            _ => None,
        })
        .collect()
}

/// Each closure's own type parameters' names and its parameters' types.
fn closures(typed_ast: &TypedAst) -> Vec<(Vec<String>, Vec<Type>)> {
    expressions(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Closure {
                generics, params, ..
            } => Some((
                generics.names.clone(),
                params.iter().map(|param| param.ty.clone()).collect(),
            )),
            _ => None,
        })
        .collect()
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

fn literal(value: f64) -> Type {
    Type::NumberLiteral(submilli_front_end::types::LiteralF64(value))
}

/// Whether `ty` names a type variable anywhere.
fn names_a_type_variable(ty: &Type) -> bool {
    !submilli_front_end::type_size::free_type_vars(ty).is_empty()
}

const HEADER: &str = "function id<T>(x: T): T {\n  return x;\n}\nfunction pipe<A, B>(f: (a: A) => B): (a: A) => B {\n  return f;\n}\nfunction pipe2<A, B, C>(f: (a: A) => B, g: (b: B) => C): (a: A) => C {\n  return (a) => g(f(a));\n}\n";

fn program(body: &str) -> String {
    format!("{HEADER}function main(): number {{\n{body}\n}}\n")
}

#[test]
fn a_higher_order_call_called_at_once_is_lowered_at_that_calls_type_arguments() {
    // `pipe(id)` is `<T>(a: T) => T`; called at `3`, it is `pipe<3,
    // 3>(id<3>)`, the instance `(a: 3) => 3` called with no type
    // arguments of its own.
    for body in [
        "  return pipe(id)(3);",
        "  return (pipe(id))(3);",
        "  return ((pipe(id)))(3);",
    ] {
        let typed_ast = lowered(&program(body));
        let three = literal(3.0);
        let instance = plain(vec![three.clone()], three.clone());
        assert_eq!(
            generic_calls(&typed_ast),
            [(vec![three.clone(), three.clone()], instance.clone())],
            "{body}"
        );
        assert_eq!(
            instantiations(&typed_ast),
            [(vec![three.clone()], instance.clone())],
            "{body}"
        );
        assert_eq!(
            closure_calls(&typed_ast),
            [(Vec::new(), instance)],
            "{body}"
        );
    }
}

#[test]
fn written_type_arguments_of_the_result_instantiate_the_call() {
    let typed_ast = lowered(&program("  return pipe(id)<number>(3);"));
    let instance = plain(vec![Type::Number], Type::Number);
    assert_eq!(
        generic_calls(&typed_ast),
        [(vec![Type::Number, Type::Number], instance.clone())]
    );
    assert_eq!(
        instantiations(&typed_ast),
        [(vec![Type::Number], instance.clone())]
    );
    assert_eq!(closure_calls(&typed_ast), [(Vec::new(), instance)]);
}

#[test]
fn a_generic_closure_argument_is_instantiated_at_the_instance() {
    // `pipe(<U>(x: U) => x)` passes the closure's own `U`: the closure
    // keeps its type parameter (by a name of its own), and its conversion
    // is at the instance's.
    let typed_ast = lowered(&program("  return pipe(<U,>(x: U) => x)(4);"));
    let four = literal(4.0);
    assert_eq!(
        generic_calls(&typed_ast),
        [(
            vec![four.clone(), four.clone()],
            plain(vec![four.clone()], four.clone())
        )]
    );
    assert_eq!(
        instantiations(&typed_ast),
        [(vec![four.clone()], plain(vec![four.clone()], four))]
    );
    let made = closures(&typed_ast);
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(made[0].0.len(), 1);
    assert_eq!(made[0].1, [Type::TypeVar(made[0].0[0].clone())]);
}

#[test]
fn a_type_operator_of_the_results_type_parameters_resolves_at_the_instance() {
    // Each type inside the call is the checker's instance at the instance's
    // type arguments: `U["a"]` and `keyof U` at `{ a: number }` are
    // `number` and `"a"`, as TypeScript's call `pipe<{ a: number },
    // number>` has them, no operator over a concrete type.
    let object = Type::Object {
        fields: [(
            "a".to_string(),
            submilli_front_end::types::ObjectField {
                ty: Type::Number,
                optional: false,
                readonly: false,
                method: false,
            },
        )]
        .into_iter()
        .collect(),
        index: None,
        more_indexes: Vec::new(),
    };
    for (body, result) in [
        (
            "  return pipe(<U extends { a: number },>(x: U): U[\"a\"] => x.a)({ a: 1 });",
            Type::Number,
        ),
        (
            "  const k = pipe(<U,>(x: U): keyof U => bottom<keyof U>())({ a: 1 });\n  return k === \"a\" ? 0 : 1;",
            Type::StringLiteral("a".to_string()),
        ),
    ] {
        let source = format!(
            "{HEADER}function bottom<V>(): V {{\n  return bottom<V>();\n}}\nfunction main(): number {{\n{body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        let calls: Vec<_> = generic_calls(&typed_ast)
            .into_iter()
            .filter(|(type_args, _)| type_args.len() == 2)
            .collect();
        assert_eq!(calls.len(), 1, "{body}: {calls:?}");
        assert_eq!(calls[0].0, [object.clone(), result], "{body}");
    }
}

#[test]
fn a_closure_typed_by_the_inferred_type_parameters_is_written_at_the_instance() {
    // `pipe2(id, (x) => [x])`: the second closure's `x` is of `id`'s `T`,
    // free at the call; at the instance it is the call's `number`.
    let typed_ast = lowered(&program(
        "  const xs: number[] = pipe2(id, (x) => [x])(5);\n  return xs[0];",
    ));
    let calls = generic_calls(&typed_ast);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(
        calls[0].0.iter().all(|ty| !names_a_type_variable(ty)),
        "{calls:?}"
    );
    let made = closures(&typed_ast);
    assert_eq!(made.len(), 1, "{made:?}");
    assert!(made[0].0.is_empty());
    assert_eq!(made[0].1, [Type::Number]);
    for e in expressions(&typed_ast) {
        assert!(!names_a_type_variable(&e.ty), "{e:?}");
    }
}

#[test]
fn a_higher_order_call_inside_another_is_instantiated_where_it_flows() {
    // The inner `pipe(id)` flows to the outer's parameter, a plain function
    // type at the outer's instance: it is lowered at the relation's type
    // arguments there.
    let source = program("  return pipe(pipe(pipe(id)))(5);");
    let typed_ast = lowered(&source);
    let five = literal(5.0);
    let instance = plain(vec![five.clone()], five.clone());
    let calls = generic_calls(&typed_ast);
    assert_eq!(calls.len(), 3, "{calls:?}");
    for (type_args, ty) in calls {
        assert_eq!(type_args, [five.clone(), five.clone()]);
        assert_eq!(ty, instance);
    }
    assert_eq!(instantiations(&typed_ast), [(vec![five], instance)]);
}

#[test]
fn an_instance_at_a_generic_function_type_holds_the_generic_value() {
    // `pipe(id)(id)` instantiates the result at `id`'s own type (`G`):
    // the call's type arguments are a generic function type.
    let typed_ast = lowered(&program("  return pipe(id)(id)(6);"));
    let calls = generic_calls(&typed_ast);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(
        calls[0]
            .0
            .iter()
            .all(|ty| matches!(ty, Type::Function { generics, .. } if !generics.is_empty())),
        "{calls:?}"
    );
    // `id` given to `pipe` at the instance's `(a: G) => G`; the second
    // `id` passed as it is at `G`, and the result, of `G`, called at the
    // outer call's type arguments.
    assert_eq!(instantiations(&typed_ast).len(), 1);
    let six = literal(6.0);
    assert!(
        closure_calls(&typed_ast)
            .iter()
            .any(|(type_args, _)| type_args == std::slice::from_ref(&six)),
        "{:?}",
        closure_calls(&typed_ast)
    );
}

#[test]
fn a_higher_order_call_in_a_generic_function_takes_its_type_parameter() {
    // Inside `outer<T>`, `id`'s `T` (another type parameter of the same
    // name) is the call's `T` of `outer`: the call names `outer`'s.
    let source = format!(
        "{HEADER}function outer<T>(v: T): T {{\n  return pipe(id)(v);\n}}\nfunction main(): number {{\n  return outer(7);\n}}\n"
    );
    let typed_ast = lowered(&source);
    let t = Type::TypeVar("T".to_string());
    let calls = generic_calls(&typed_ast);
    assert!(
        calls.contains(&(vec![t.clone(), t.clone()], plain(vec![t.clone()], t))),
        "{calls:?}"
    );
}

#[test]
fn a_generic_closure_of_a_type_parameter_in_scope_keeps_both() {
    // The closure `g` declares a `T` of its own inside `outer<T>`: its
    // conversion at the instance is at `number`, and its own type
    // parameter is named apart from `outer`'s.
    let source = format!(
        "{HEADER}function outer<T>(v: T): number {{\n  const g = <T,>(x: T): T => x;\n  return pipe(g)(1) + (v ? 1 : 0);\n}}\nfunction main(): number {{\n  return outer(true);\n}}\n"
    );
    let typed_ast = lowered(&source);
    let made = closures(&typed_ast);
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(made[0].0.len(), 1);
    assert_ne!(made[0].0[0], "T");
    assert_eq!(
        instantiations(&typed_ast),
        [(vec![literal(1.0)], plain(vec![literal(1.0)], literal(1.0)))]
    );
}

#[test]
fn a_higher_order_call_through_a_value_a_member_and_a_conditional_is_instantiated() {
    let header = format!("{HEADER}const neg = (x: number): number => -x;\n");
    for body in [
        "  const p = pipe;\n  return p(id)(3);",
        "  const o = { pipe };\n  return o.pipe(id)(3);",
        "  const flag = Math.random() < 2;\n  return (flag ? pipe(id) : neg)(3);",
        "  const f = (n: number) => pipe(id)(n);\n  return f(8);",
    ] {
        let source = format!("{header}function main(): number {{\n{body}\n}}\n");
        let typed_ast = lowered(&source);
        for e in expressions(&typed_ast) {
            assert!(!names_a_type_variable(&e.ty), "{body}: {e:?}");
        }
    }
}

#[test]
fn a_result_held_as_a_generic_value_is_rejected_and_nothing_inside_it_refused() {
    // Each call of the held value would instantiate it again, while the
    // call ran once, before: row `generic-value-conversions` rejects it
    // (STC0036, the operator's D-347), and the lowering reports nothing of
    // its own inside it (its argument's conversion names `id`'s `T`).
    for body in [
        "  const h = pipe(id);\n  return h(3);",
        "  const k = pipe2(id, id);\n  return k(1);",
        "  pipe(id);\n  return 0;",
        "  const hs = [pipe(id)];\n  return hs.length;",
        "  const h = pipe(pipe(id));\n  return h(2);",
        "  const h = pipe(id)!;\n  return h(3);",
    ] {
        assert_eq!(messages(&program(body)), [HELD], "{body}");
    }
    // Given to a called-at-once result that holds it as a generic value
    // (`T` of the outer result is `<T>(a: T) => T`): the held one alone,
    // nothing of the outer call's.
    assert_eq!(
        messages(&program("  return pipe(id)(pipe(id))(3);")),
        [HELD]
    );
    // What the lowering refuses for its syntax inside the held call is
    // reported beside it: it stays once the call is repaired.
    assert_eq!(
        messages(&program(
            "  const h = pipe(<U,>(x: U) => {\n    const a = { get v() { return 1; } };\n    return x;\n  });\n  return h(3);"
        )),
        [
            "a call whose generic result `<U>(a: U) => U` TypeScript infers from a generic argument is held as a value".to_string(),
            not_lowered("a `GetAccessor`"),
        ]
    );
    // In a generic function of a type parameter of the argument's name
    // too: the call is rejected, not given `outer`'s `T`.
    let source = format!(
        "{HEADER}function outer<T>(v: T): number {{\n  const g = pipe(id);\n  return g<string>(\"s\") === \"s\" ? 1 : 0;\n}}\nfunction main(): number {{\n  return outer(5);\n}}\n"
    );
    assert_eq!(messages(&source), [HELD]);
    // Inside another call whose lowering an error inside covers (the
    // placeholder's search does not walk into the held call), and given
    // to a bound (row `generic-value-conversions`' G1 through a bound,
    // whose error is at the held call).
    let source = format!(
        "{HEADER}function take<F extends (x: number) => number>(f: F): number {{\n  return f(1);\n}}\nfunction main(): number {{\n  return take(pipe(id));\n}}\n"
    );
    assert_eq!(
        messages(&source),
        [
            "a value of the type `<T>(a: T) => T` is used as `F`, whose bound `(x: number) => number` takes no type arguments"
        ]
    );
}

#[test]
fn the_repairs_of_a_held_result_lower_at_their_instances() {
    // The place declared with the function type it is called at, one for
    // each instance: TypeScript infers the call's type arguments from it
    // (no higher-order inference), as any call.
    let typed_ast = lowered(&program(
        "  const hn: (a: number) => number = pipe(id);\n  const hs: (a: string) => string = pipe(id);\n  return hn(3) + (hs(\"s\") === \"s\" ? 1 : 0);",
    ));
    let number = Type::Number;
    let string = Type::String;
    assert_eq!(
        generic_calls(&typed_ast),
        [
            (
                vec![number.clone(), number.clone()],
                plain(vec![number.clone()], number)
            ),
            (
                vec![string.clone(), string.clone()],
                plain(vec![string.clone()], string)
            ),
        ]
    );
    for e in expressions(&typed_ast) {
        assert!(!names_a_type_variable(&e.ty), "{e:?}");
    }
}

#[test]
fn a_result_called_through_a_non_null_assertion_or_a_comma_is_called_at_once() {
    // `pipe(id)!(3)` and `(tick(), pipe(id))(3)` call the result once,
    // there: lowered at that call's type arguments.
    for body in [
        "  return pipe(id)!(3);",
        "  return (pipe(id)!)<number>(3);",
        "  return (Math.random(), pipe(id))(3);",
        "  const flag = Math.random() < 2;\n  return (flag ? pipe(id) : pipe(id))!(3);",
        "  const flag = Math.random() < 2;\n  return (Math.random(), flag ? pipe(id) : pipe(id))(3);",
        "  const flag = Math.random() < 2;\n  return (flag ? (Math.random(), pipe(id)) : pipe(id))(3);",
        "  const flag = Math.random() < 2;\n  return (flag ? pipe(id)! : pipe(id))(3);",
        "  const flag = Math.random() < 2;\n  return (flag ? pipe(id)! : pipe(id)!)(3);",
        "  const flag = Math.random() < 2;\n  return (flag ? (Math.random(), pipe(id)) : (Math.random(), pipe(id)))(3);",
        "  return (Math.random(), pipe(id))<number>(3);",
    ] {
        let typed_ast = lowered(&program(body));
        for e in expressions(&typed_ast) {
            assert!(!names_a_type_variable(&e.ty), "{body}: {e:?}");
        }
    }
}

#[test]
fn a_type_argument_that_is_the_declared_generic_type_is_no_held_call() {
    // `id(ident)` at `typeof ident` passes the generic type itself, its
    // own type parameters bound inside it: nothing free at the call, so
    // it lowers as any call (by a declaration, an arrow or a local alias).
    for body in [
        "  const g: typeof ident = id(ident);\n  return g(3);",
        "  const g: typeof arrow = id(arrow);\n  return g(3);",
        "  return use(id(ident));",
        "  type Id2 = <T>(x: T) => T;\n  const myId: Id2 = (x) => x;\n  const g: Id2 = id(myId);\n  return g(3);",
    ] {
        lowered(&format!(
            "{HEADER}function ident<T>(x: T): T {{\n  return x;\n}}\nconst arrow = <T,>(x: T): T => x;\nfunction use(f: typeof ident): number {{\n  return f(1);\n}}\nfunction main(): number {{\n{body}\n}}\n"
        ));
    }
}

#[test]
fn a_call_held_at_a_contextual_generic_type_is_rejected() {
    // TypeScript infers `pipe(id)`'s type arguments here from the
    // contextual generic type's own `U` (no higher-order inference): free
    // at the call too, and rejected (D-347).
    let at = "a call whose type arguments TypeScript infers from the type parameters of the generic function type `<U>(u: U) => U` is held at that type";
    for source in [
        program("  const g: <U>(u: U) => U = pipe(id);\n  return g(1);"),
        // (A contextually typed closure as the type argument: its
        // parameter is the contextual `U`.)
        program("  const g: <U>(u: U) => U = id((u) => u);\n  return g(4);"),
        format!(
            "{HEADER}function mk(): <U>(u: U) => U {{\n  return pipe(id);\n}}\nfunction main(): number {{\n  return mk()(2);\n}}\n"
        ),
    ] {
        assert_eq!(messages(&source), [at], "{source}");
    }
    // The repair: the place declared with the function type it is called
    // at.
    let typed_ast = lowered(&program(
        "  const g: (u: number) => number = pipe(id);\n  return g(1);",
    ));
    for e in expressions(&typed_ast) {
        assert!(!names_a_type_variable(&e.ty), "{e:?}");
    }
}

#[test]
fn a_conditional_of_higher_order_calls_as_a_callee_is_instantiated_in_each_branch() {
    // `flag ? pipe(id) : pipe(id)` is one generic function type (no
    // union: subtype reduction keeps one), called at the call's type
    // arguments: each branch is lowered at them, as a conditional callee
    // of a union type is (INT-048), written or inferred, nested or not.
    for (body, argument) in [
        (
            "  const flag = Math.random() < 2;\n  return (flag ? pipe(id) : pipe(id))(3);",
            literal(3.0),
        ),
        (
            "  const flag = Math.random() < 2;\n  return (flag ? pipe(id) : pipe(id))<number>(5);",
            Type::Number,
        ),
        (
            "  const flag = Math.random() < 2;\n  return (flag ? (pipe(id)) : flag ? pipe(id) : pipe2(id, id))(3);",
            literal(3.0),
        ),
    ] {
        let typed_ast = lowered(&program(body));
        for e in expressions(&typed_ast) {
            assert!(!names_a_type_variable(&e.ty), "{body}: {e:?}");
        }
        let instance = plain(vec![argument.clone()], argument.clone());
        let calls = generic_calls(&typed_ast);
        assert!(!calls.is_empty(), "{body}");
        for (_, ty) in calls {
            assert_eq!(ty, instance, "{body}");
        }
    }
}

#[test]
fn a_higher_order_call_in_a_program_with_errors_keeps_the_checkers_diagnostics() {
    let source = program("  const x: string = 5;\n  return pipe(id)(3) + x.length;");
    assert_eq!(
        messages(&source),
        ["Type 'number' is not assignable to type 'string'."]
    );
    // An error inside the call of the instance: a placeholder, whose
    // search reads the higher-order call for its syntax alone.
    for (body, error) in [
        (
            "  return pipe2(id, (x) => x)(nope);",
            "Cannot find name 'nope'.",
        ),
        (
            "  const r = pipe(pipe(id))(nope);\n  return r;",
            "Cannot find name 'nope'.",
        ),
        (
            "  return pipe(id)(undefinedName);",
            "Cannot find name 'undefinedName'. Did you mean 'undefined'?",
        ),
    ] {
        assert_eq!(messages(&program(body)), [error], "{body}");
    }
    // TypeScript's own error inside the inferred call
    // (`pipe2(id, (x) => () => x)(4)()` is `T`, TS2322).
    let source = program("  return pipe2(id, (x) => () => x)(4)();");
    assert_eq!(
        messages(&source),
        ["Type 'T' is not assignable to type 'number'."]
    );
}

#[test]
fn many_and_deeply_nested_higher_order_calls_are_linear() {
    use std::time::{Duration, Instant};
    // 2,000 functions, each with a higher-order call called at once, one
    // of a generic closure and one of a closure typed by the inferred
    // type parameters; and a call nested 40 deep.
    let mut source = String::from(HEADER);
    for i in 0..2_000 {
        let _ = writeln!(
            source,
            "function f{i}(n: number): number {{ return pipe(id)(n) + pipe(<U,>(x: U) => x)({i}) + pipe2(id, (x) => x)(n); }}"
        );
    }
    let mut nested = String::from("id");
    for _ in 0..40 {
        nested = format!("pipe({nested})");
    }
    let _ = writeln!(
        source,
        "function main(): number {{ return {nested}(1) + f0(1); }}"
    );
    let started = Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn many_held_calls_and_a_long_conditional_callee_are_linear() {
    use std::time::{Duration, Instant};
    // 20,000 held results, each rejected once (the rule's and the
    // lowering's reading of each call is one), and a conditional callee of
    // 900 higher-order branches, a chain of conditionals, each branch at
    // the call's type arguments.
    let mut source = String::from(HEADER);
    for i in 0..20_000 {
        let _ = writeln!(
            source,
            "function f{i}(n: number): number {{ const h = pipe(id); return n; }}"
        );
    }
    let mut chain = String::from("pipe(id)");
    for _ in 0..900 {
        chain = format!("flag ? pipe(id) : {chain}");
    }
    let _ = writeln!(
        source,
        "function main(): number {{ const flag = Math.random() < 2; return ({chain})(1) + f0(1); }}"
    );
    let started = Instant::now();
    let found = messages(&source);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(found.len(), 20_000);
    assert!(found.iter().all(|message| message == HELD));
}

#[test]
fn nested_conditionals_of_calls_held_at_a_generic_type_are_quadratic_at_most() {
    use std::time::{Duration, Instant};
    // A chain of 1,000 conditionals of calls held at a generic type, in
    // sixteen statements: each level's placeholder searches the rest, and
    // each call's contextual type (a walk up the chain) is asked once
    // (about 4 s; asked at each visit, cubic, about ten times that).
    let mut chain = String::from("pipe(id)");
    for _ in 0..1_000 {
        chain = format!("c ? pipe(id) : {chain}");
    }
    let mut body = String::from("  const c = Math.random() < 2;\n");
    for i in 0..16 {
        let _ = writeln!(body, "  const g{i}: <U>(u: U) => U = {chain};");
    }
    body.push_str("  return 0;");
    let started = Instant::now();
    let found = messages(&program(&body));
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(found.len(), 16 * 1_001);
}

#[test]
fn the_tables_are_the_same_in_any_order_of_higher_order_calls() {
    // A higher-order call is lowered with memos of its own and its
    // result's type parameters written as types: the order of such calls
    // and of the generic function types around them decides no runtime
    // test and no shape.
    let statements = [
        "const a = pipe(id)<number[]>([1]);\n",
        "const b = pipe(<U,>(x: U) => [x])({ k: 1n });\n",
        "const c = pipe2(id, (x) => [x])(true);\n",
        "const d: <V>(v: V) => V = id;\nconst e = d<bigint[]>([2n]);\n",
        "const f = pipe(pipe(id))<{ list: number[] }>({ list: [] });\n",
    ];
    let tables = |order: &[usize]| {
        let body: String = order.iter().map(|index| statements[*index]).collect();
        let typed_ast = lowered(&format!("{HEADER}{body}"));
        // (The shapes are listed in the order first used.)
        (typed_ast.runtime_type_tests, typed_ast.shapes.len())
    };
    let first = tables(&[0, 1, 2, 3, 4]);
    for order in [
        [4, 3, 2, 1, 0],
        [1, 0, 3, 2, 4],
        [2, 4, 0, 1, 3],
        [3, 1, 4, 0, 2],
    ] {
        assert_eq!(tables(&order), first, "{order:?}");
    }
}
