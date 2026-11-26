//! Spread arguments through the API (INT-044, D-315): a call's arguments
//! that a value's elements give, bound by their positions at run time as
//! upstream's front end writes them (`call_spread_values`,
//! `tuple_call_spread_sources`, `call_spread_index_reads`), and the rest
//! parameters of a tuple's type or typed through an alias of an array. The
//! parity crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/410_*.ts` on); these tests
//! hold the tree's form, the refusals and programs with errors.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedArrayElement, TypedExprKind};
use submilli_front_end::{Diagnostic, ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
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
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// The ids of the expressions of `t` that `found` picks, in order.
fn ids(t: &TypedAst, found: impl Fn(&TypedExprKind) -> bool) -> Vec<ExprId> {
    (0..t.exprs_len())
        .map(|index| ExprId(u32::try_from(index).unwrap()))
        .filter(|id| found(&t.try_expr(*id).unwrap().kind))
        .collect()
}

/// The expression `id` as a text of its form: an array of a call's
/// arguments bound by position is `#[…]`, a read of it `#[n]`.
fn render(t: &TypedAst, id: ExprId) -> String {
    let expression = t.try_expr(id).unwrap();
    let list = |ids: &[ExprId]| {
        ids.iter()
            .map(|id| render(t, *id))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let elements = |elements: &[TypedArrayElement]| {
        elements
            .iter()
            .map(|element| match element {
                TypedArrayElement::Value(id) => render(t, *id),
                TypedArrayElement::Spread(id) => format!("...{}", render(t, *id)),
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    match &expression.kind {
        TypedExprKind::Number(value) => value.to_string(),
        TypedExprKind::String(value) => format!("{value:?}"),
        TypedExprKind::Undefined => "undefined".to_string(),
        TypedExprKind::Null => "null".to_string(),
        TypedExprKind::LocalRef { ident, .. } => ident.name.clone(),
        TypedExprKind::GlobalRef { name, .. } | TypedExprKind::FunctionRef { name, .. } => {
            name.name.clone()
        }
        TypedExprKind::Call { mangled, args, .. } => {
            let name = mangled.as_str().rsplit('#').next().unwrap_or_default();
            format!("{name}({})", list(args))
        }
        TypedExprKind::GenericCall { mangled, args, .. } => {
            let name = mangled.as_str().rsplit('#').next().unwrap_or_default();
            let args: Vec<ExprId> = args.iter().map(|arg| arg.expr).collect();
            format!("{name}<>({})", list(&args))
        }
        TypedExprKind::IntrinsicCall { kind, args } => format!("{kind:?}({})", list(args)),
        TypedExprKind::CallClosure { callee, args, .. } => {
            format!("{}({})", render(t, *callee), list(args))
        }
        TypedExprKind::MethodCall {
            receiver,
            member,
            args,
            ..
        } => format!("{}.{member:?}({})", render(t, *receiver), list(args)),
        TypedExprKind::GenericMethodCall {
            receiver,
            member,
            args,
            ..
        } => {
            let args: Vec<ExprId> = args.iter().map(|arg| arg.expr).collect();
            format!("{}.{member:?}<>({})", render(t, *receiver), list(&args))
        }
        TypedExprKind::ArrayLiteral {
            elements: written, ..
        } if t.tuple_call_spread_sources.contains(&id) => format!("#[{}]", elements(written)),
        TypedExprKind::ArrayLiteral {
            elements: written, ..
        } => format!("[{}]", elements(written)),
        TypedExprKind::TupleLiteral { elements, .. } => format!("<{}>", list(elements)),
        TypedExprKind::IndexAccess { receiver, index } => {
            format!("{}[{}]", render(t, *receiver), render(t, *index))
        }
        TypedExprKind::Sequence { result, .. } => format!("seq {}", render(t, *result)),
        other => format!("{other:?}").chars().take(40).collect(),
    }
}

/// The calls of `t` whose rendering starts with `prefix`, rendered.
fn calls(t: &TypedAst, prefix: &str) -> Vec<String> {
    ids(t, |kind| {
        matches!(
            kind,
            TypedExprKind::Call { .. }
                | TypedExprKind::CallClosure { .. }
                | TypedExprKind::GenericCall { .. }
                | TypedExprKind::MethodCall { .. }
                | TypedExprKind::GenericMethodCall { .. }
                | TypedExprKind::IntrinsicCall { .. }
        )
    })
    .into_iter()
    .map(|id| render(t, id))
    .filter(|text| text.starts_with(prefix))
    .collect()
}

/// The type of the expression `id` of `t`.
fn type_of(t: &TypedAst, id: ExprId) -> Type {
    t.try_expr(id).unwrap().ty.clone()
}

/// The written arguments `t` keeps for each call, rendered.
fn authored(t: &TypedAst) -> Vec<String> {
    t.authored_arguments
        .values()
        .map(|list| {
            list.iter()
                .map(|element| match element {
                    TypedArrayElement::Value(id) => render(t, *id),
                    TypedArrayElement::Spread(id) => format!("...{}", render(t, *id)),
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
        .collect()
}

// ---------------------------------------------------------------------
// Into the rest parameter
// ---------------------------------------------------------------------

#[test]
fn a_spread_into_a_rest_parameter_is_an_element_of_its_array() {
    // Every spread past the fixed parameters, which the written arguments
    // before it fill: the rest parameter's array holds the others, each
    // spread its source (`call_spread_values`), on each call path.
    for (source, prefix, expected) in [
        (
            "function sum(a: number, ...r: number[]): number {\n  return a;\n}\nfunction main(xs: number[]): number {\n  return sum(1, ...xs, 2, ...xs);\n}\n",
            "sum",
            "sum(1, [...xs, 2, ...xs])",
        ),
        (
            "function main(xs: number[]): number {\n  return Math.max(...xs, 7);\n}\n",
            "max",
            "max([...xs, 7])",
        ),
        (
            "function main(xs: number[]): number {\n  const g = (...r: number[]): number => r.length;\n  return g(...xs);\n}\n",
            "g",
            "g([...xs])",
        ),
        (
            "function first<T>(...xs: T[]): T {\n  return xs[0];\n}\nfunction main(xs: string[]): string {\n  return first(...xs, \"a\");\n}\n",
            "first",
            "first<>([...xs, \"a\"])",
        ),
        (
            "function main(h: (a: number, ...r: number[]) => number, xs: number[]): number {\n  return h(1, ...xs);\n}\n",
            "h",
            "h(1, [...xs])",
        ),
    ] {
        let t = lowered(source);
        assert_eq!(calls(&t, prefix), [expected], "{source}");
        assert!(t.tuple_call_spread_sources.is_empty(), "{source}");
        assert!(t.call_spread_index_reads.is_empty(), "{source}");
        let values: Vec<String> = t
            .call_spread_values
            .iter()
            .map(|id| render(&t, *id))
            .collect();
        assert!(
            !values.is_empty() && values.iter().all(|value| value == "xs"),
            "{source}\n{values:?}"
        );
    }
    // A method of a generic interface: `push`'s array of the receiver's
    // elements.
    let t = lowered(
        "function main(xs: number[]): number {\n  const ys: number[] = [];\n  return ys.push(...xs);\n}\n",
    );
    let push = calls(&t, "ys");
    assert_eq!(push.len(), 1, "{push:?}");
    assert!(push[0].ends_with("([...xs])"), "{push:?}");
    // The call keeps its written arguments, the spread as a spread.
    let t = lowered(
        "function sum(a: number, ...r: number[]): number {\n  return a;\n}\nfunction main(xs: number[]): number {\n  return sum(1, ...xs);\n}\n",
    );
    assert_eq!(authored(&t), ["1, ...xs"]);
}

#[test]
fn an_iterable_spread_is_collected_into_an_array_where_it_is() {
    // A `Set`, a string: `Array.from` of it, the spread's source.
    let t = lowered(
        "function main(s: Set<number>, w: string): number {\n  const r: (number | string)[] = [];\n  return r.push(...s, ...w);\n}\n",
    );
    let push = calls(&t, "r");
    assert_eq!(push.len(), 1, "{push:?}");
    assert!(
        push[0].contains("[...Array.Named(Ident { name: \"from\"")
            && push[0].matches("from").count() == 2,
        "{push:?}"
    );
    assert_eq!(t.call_spread_values.len(), 2);
}

// ---------------------------------------------------------------------
// Into fixed parameters
// ---------------------------------------------------------------------

#[test]
fn a_spread_at_a_fixed_parameter_binds_by_position() {
    for (source, prefix, expected) in [
        // A tuple into fixed parameters.
        (
            "function two(a: number, b: string): string {\n  return b;\n}\nfunction main(t: [number, string]): string {\n  return two(...t);\n}\n",
            "two",
            "two(#[...t][0], #[...t][1])",
        ),
        // An array into optional parameters, a written argument after it.
        (
            "function opt(a?: number, b?: number, c?: number): number {\n  return 1;\n}\nfunction main(xs: number[]): number {\n  return opt(1, ...xs, 2);\n}\n",
            "opt",
            "opt(#[1, ...xs, 2][0], #[1, ...xs, 2][1], #[1, ...xs, 2][2])",
        ),
        // Into the fixed parameters and the rest's tail.
        (
            "function tail(a: number, ...r: number[]): number {\n  return a;\n}\nfunction main(t: [number, number]): number {\n  return tail(...t, 3);\n}\n",
            "tail",
            "tail(#[...t, 3][0], #[...t, 3].Named(Ident { name: \"slice\"",
        ),
        // A callee of no rest parameter: the written ones past the
        // parameters are evaluated, as JavaScript evaluates them.
        (
            "function one(a?: number): number {\n  return 1;\n}\nfunction main(xs: number[]): number {\n  return one(...xs);\n}\n",
            "one",
            "one(#[...xs][0])",
        ),
    ] {
        let t = lowered(source);
        let found = calls(&t, prefix);
        assert_eq!(found.len(), 1, "{source}\n{found:?}");
        assert!(found[0].starts_with(expected), "{source}\n{found:?}");
        assert_eq!(t.tuple_call_spread_sources.len(), 1, "{source}");
        assert!(t.call_spread_values.is_empty(), "{source}");
    }
    // Each read is of its parameter's slot: `undefined` too for one a call
    // may leave out, which a read past the end gives.
    let t = lowered(
        "function opt(a: number, b?: string): string {\n  return \"\";\n}\nfunction main(t: [number, string?]): string {\n  return opt(...t);\n}\n",
    );
    let reads: Vec<Type> = t
        .call_spread_index_reads
        .iter()
        .map(|id| type_of(&t, *id))
        .collect();
    assert_eq!(
        reads,
        [
            Type::Number,
            Type::union(vec![Type::String, Type::Undefined])
        ]
    );
    assert_eq!(authored(&t), ["...t"]);
    // A generic callee's parameter is of the call's type argument, as the
    // checker instantiates it (upstream's `collect_call_arguments`).
    let t = lowered(
        "function pick<T>(a: T, b?: T): T {\n  return a;\n}\nfunction main(p: [string, string?]): string {\n  return pick(...p);\n}\n",
    );
    let reads: Vec<Type> = t
        .call_spread_index_reads
        .iter()
        .map(|id| type_of(&t, *id))
        .collect();
    assert_eq!(
        reads,
        [
            Type::String,
            Type::union(vec![Type::String, Type::Undefined])
        ]
    );
    // The array of a call's arguments is evaluated once: its reads share
    // it.
    let t = lowered(
        "function two(a: number, b: number): number {\n  return a;\n}\nfunction pair(): [number, number] {\n  return [1, 2];\n}\nfunction main(): number {\n  return two(...pair());\n}\n",
    );
    let sources: Vec<ExprId> = t.tuple_call_spread_sources.iter().copied().collect();
    assert_eq!(sources.len(), 1);
    let reading = ids(
        &t,
        |kind| matches!(kind, TypedExprKind::IndexAccess { receiver, .. } if *receiver == sources[0]),
    );
    assert_eq!(reading.len(), 2);
    assert_eq!(
        ids(&t, |kind| matches!(kind, TypedExprKind::Call { mangled, .. } if mangled.as_str().ends_with("pair")))
            .len(),
        1
    );
}

#[test]
fn a_spread_into_no_parameter_passes_none_and_keeps_its_arguments() {
    // A callee of no parameter, which TypeScript passes an empty tuple's
    // spread: nothing is passed, and the written arguments, which the
    // back end evaluates after the callee, are the call's
    // `authored_arguments`. No array of them is built.
    for (source, prefix, expected) in [
        (
            "function none(): number {\n  return 1;\n}\nfunction main(e: []): number {\n  return none(...e, ...e);\n}\n",
            "none",
            "none()",
        ),
        (
            "function main(e: []): number {\n  const f = (): number => 1;\n  return f(...e);\n}\n",
            "f",
            "f()",
        ),
        (
            "function main(e: [], xs: number[]): number | undefined {\n  return xs.pop(...e);\n}\n",
            "xs",
            "xs.Named(Ident { name: \"pop\"",
        ),
    ] {
        let t = lowered(source);
        let found = calls(&t, prefix);
        assert_eq!(found.len(), 1, "{source}\n{found:?}");
        assert!(found[0].starts_with(expected), "{source}\n{found:?}");
        assert!(found[0].ends_with("()"), "{source}\n{found:?}");
        assert!(t.tuple_call_spread_sources.is_empty(), "{source}");
        assert!(
            authored(&t).iter().any(|list| list.starts_with("...e")),
            "{source}"
        );
    }
}

#[test]
fn json_stringify_reads_the_positions_of_its_spread() {
    // The value, the replacer and the indent, as far as the written
    // arguments reach, the value of its own type.
    let t = lowered(
        "function main(a: [{ x: number }, null, number]): string {\n  return JSON.stringify(...a);\n}\n",
    );
    assert_eq!(
        calls(&t, "JsonStringify"),
        ["JsonStringify(#[...a][0], #[...a][1], #[...a][2])"]
    );
    let reads: Vec<Type> = t
        .call_spread_index_reads
        .iter()
        .map(|id| type_of(&t, *id))
        .collect();
    assert!(
        matches!(reads[0], Type::Object { .. }) && reads[1] == Type::Unknown,
        "{reads:?}"
    );
    let t = lowered("function main(a: [number]): string {\n  return JSON.stringify(...a);\n}\n");
    assert_eq!(calls(&t, "JsonStringify"), ["JsonStringify(#[...a][0])"]);
    // Past a spread of no tuple, all three.
    let t = lowered("function main(xs: null[]): string {\n  return JSON.stringify(1, ...xs);\n}\n");
    assert_eq!(
        calls(&t, "JsonStringify"),
        ["JsonStringify(#[1, ...xs][0], #[1, ...xs][1], #[1, ...xs][2])"]
    );
}

// ---------------------------------------------------------------------
// Rest parameters of a tuple's type, through an alias
// ---------------------------------------------------------------------

#[test]
fn a_rest_parameter_of_a_tuple_type_holds_the_written_arguments() {
    let source = "function k(...args: [number, string?]): number {\n  return args.length;\n}\nfunction main(t: [number, string?]): number {\n  return k(1) + k(1, \"a\") + k(...t);\n}\n";
    let t = lowered(source);
    let k = t
        .functions
        .iter()
        .find(|function| function.mangled_name.as_str().ends_with("#k"))
        .unwrap();
    assert!(k.params[0].rest, "{:?}", k.params);
    assert!(matches!(&k.params[0].ty, Type::Tuple(tuple) if tuple.optional == 1));
    // The tuple of the written ones, of their positions' types; a spread
    // into it, the array of `unknown` elements of the tuple's type.
    assert_eq!(calls(&t, "k"), ["k(<1>)", "k(<1, \"a\">)", "k([...t])"]);
    let tuples: Vec<Type> = ids(&t, |kind| {
        matches!(kind, TypedExprKind::TupleLiteral { .. })
    })
    .into_iter()
    .map(|id| type_of(&t, id))
    .collect();
    assert!(
        matches!(&tuples[..], [Type::Tuple(one), Type::Tuple(two)] if one.elements == [Type::Number] && two.elements.len() == 2),
        "{tuples:?}"
    );
    // A closure's type, and a function's value, have its rest parameter.
    let t = lowered(
        "function k(...args: [number, number]): number {\n  return 1;\n}\nfunction main(): number {\n  const q = (...args: [number, number]): number => args[0];\n  const f: (a: number, b: number) => number = k;\n  return q(1, 2) + f(1, 2);\n}\n",
    );
    let closures: Vec<Type> = ids(&t, |kind| matches!(kind, TypedExprKind::Closure { .. }))
        .into_iter()
        .chain(ids(&t, |kind| {
            matches!(kind, TypedExprKind::FunctionRef { .. })
        }))
        .map(|id| type_of(&t, id))
        .collect();
    assert_eq!(closures.len(), 2);
    for ty in closures {
        assert!(
            matches!(&ty, Type::Function { params, has_rest: true, .. } if matches!(params[..], [Type::Tuple(_)])),
            "{ty:?}"
        );
    }
    // A fixed parameter before it.
    let t = lowered(
        "function lead(x: string, ...rest: [number, number]): number {\n  return rest.length;\n}\nfunction main(): number {\n  return lead(\"s\", 1, 2) + lead(\"s\", ...[3, 4]);\n}\n",
    );
    assert_eq!(
        calls(&t, "lead"),
        ["lead(\"s\", <1, 2>)", "lead(\"s\", [...<3, 4>])"]
    );
}

#[test]
fn a_function_type_of_a_tuples_rest_takes_the_written_arguments() {
    // A function type whose rest parameter is a tuple's keeps it (D-316):
    // a call through it packs the tuple of the written arguments, as a
    // call of the function does, so a closure of that rest parameter
    // holds what JavaScript passes; through an inferred type and a written
    // one, with a spread too.
    for (source, prefix, expected) in [
        (
            "function main(): number {\n  const q = (...args: [number, number?]): number => args.length;\n  return q(1);\n}\n",
            "q",
            "q(<1>)",
        ),
        (
            "function run(f: (...args: [number, number?]) => number, t: [number]): number {\n  return f(...t);\n}\nfunction main(): number {\n  return 1;\n}\n",
            "f",
            "f([...t])",
        ),
        (
            "function k(...args: [number, string?]): number {\n  return args.length;\n}\nfunction main(): number {\n  const g = k;\n  return g(1);\n}\n",
            "g",
            "g(<1>)",
        ),
    ] {
        let t = lowered(source);
        assert_eq!(calls(&t, prefix), [expected], "{source}");
    }
}

#[test]
fn a_rest_parameter_through_an_alias_packs_its_array() {
    // The alias names the array upstream's `rest_element` does not peel:
    // the slot keeps the alias, a call packs the array.
    let t = lowered(
        "type A = number[];\nfunction n(...xs: A): number {\n  return xs.length;\n}\nfunction main(): number {\n  const c = (...xs: A): number => xs.length;\n  return n(1, 2) + c(...[3]);\n}\n",
    );
    let n = t
        .functions
        .iter()
        .find(|function| function.mangled_name.as_str().ends_with("#n"))
        .unwrap();
    assert!(
        matches!(&n.params[0].ty, Type::Alias { .. }),
        "{:?}",
        n.params
    );
    assert_eq!(calls(&t, "n"), ["n([1, 2])"]);
    assert_eq!(calls(&t, "c"), ["c([...<3>])"]);
}

#[test]
fn a_rest_parameter_of_a_type_parameters_type_holds_what_the_call_instantiates_it_with() {
    // INT-050: the parameter keeps its type, `T`; a call packs the tuple
    // of its written arguments where TypeScript infers or the call writes a
    // tuple, the array of them where an array, and a spread of a value of
    // `T` where the call is in `T`'s scope (a copy, as JavaScript packs
    // it); a function type of such a rest parameter is one of `T`.
    let source = "function f<T extends unknown[]>(...xs: T): number {\n  return xs.length;\n}\nfunction g<T extends number[]>(n: number, ...xs: T): number {\n  const h = (...ys: T): number => ys.length;\n  return h(...xs) + n;\n}\nfunction main(a: number[]): number {\n  return f(1, \"a\") + f() + f<[string]>(\"b\") + g(1, ...a) + g(2, 3, 4);\n}\n";
    let t = lowered(source);
    let f = t
        .functions
        .iter()
        .find(|function| function.mangled_name.as_str().ends_with("#f"))
        .unwrap();
    assert!(
        matches!(f.params.as_slice(), [param] if param.rest && param.ty == Type::TypeVar("T".to_string())),
        "{:?}",
        f.params
    );
    assert_eq!(
        calls(&t, "f"),
        ["f<>(<1, \"a\">)", "f<>(<>)", "f<>(<\"b\">)"]
    );
    assert_eq!(calls(&t, "g"), ["g<>(1, [...a])", "g<>(2, <3, 4>)"]);
    // (The spread of a value of `T` is collected by `Array.from`, as any
    // iterable that is no array or tuple is, `literals`.)
    let h = calls(&t, "h");
    assert!(
        matches!(h.as_slice(), [call] if call.starts_with("h([...Array.") && call.contains("(xs, undefined)])")),
        "{h:?}"
    );
    let packed: Vec<Type> = expressions(&t)
        .filter(|expression| matches!(&expression.kind, TypedExprKind::ArrayLiteral { elements, .. } if elements.len() == 1 && matches!(elements[0], TypedArrayElement::Spread(_))))
        .map(|expression| expression.ty.clone())
        .collect();
    assert!(
        packed.contains(&Type::TypeVar("T".to_string())),
        "{packed:?}"
    );
}

/// Every expression of `t`.
fn expressions(t: &TypedAst) -> impl Iterator<Item = &submilli_front_end::typed_ast::TypedExpr> {
    (0..t.exprs_len()).map(|index| t.try_expr(ExprId(u32::try_from(index).unwrap())).unwrap())
}

#[test]
fn a_call_through_a_function_type_of_a_rest_parameter_of_t() {
    // INT-050: a function type of such a rest parameter has it last, of
    // `T`; a call through it spreads a value of `T`; a generic function
    // value of one is called at the call's type arguments, its written
    // arguments packed into the tuple of them.
    let source = "function call<T extends unknown[]>(f: (...args: T) => number, ...args: T): number {\n  return f(...args);\n}\nfunction main(): number {\n  const g: <T extends unknown[]>(...a: T) => number = (...a) => a.length;\n  return call((...xs: [number]): number => xs[0], 1) + g(1, \"x\");\n}\n";
    let t = lowered(source);
    let call = t
        .functions
        .iter()
        .find(|function| function.mangled_name.as_str().ends_with("#call"))
        .unwrap();
    assert!(
        matches!(&call.params[0].ty, Type::Function { params, has_rest: true, .. } if params.last() == Some(&Type::TypeVar("T".to_string()))),
        "{:?}",
        call.params
    );
    let tuples = expressions(&t)
        .filter(|expression| matches!(&expression.kind, TypedExprKind::TupleLiteral { elements, .. } if elements.len() == 2))
        .count();
    assert_eq!(tuples, 1);
}

#[test]
fn a_call_that_writes_arguments_for_an_uninstantiated_rest_of_t_is_the_pins_error() {
    // TypeScript passes a rest parameter of `T` that the call does not
    // instantiate only a spread of a value of `T` (TS2345): the pin's
    // error covers the call (INT-026), and the lowering adds nothing.
    let source = "function g<T extends [number, number]>(f: (...args: T) => number): number {\n  return f(1, 2);\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FileId(4));
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["Argument of type '[1, 2]' is not assignable to parameter of type 'T'."],
        "{diagnostics:#?}"
    );
    // Hidden by a directive, the call is refused (a defence).
    let source = "function g<T extends [number, number]>(f: (...args: T) => number): number {\n  // @ts-ignore\n  return f(1, 2);\n}\n";
    assert_eq!(
        located(source),
        [(
            "f(1, 2)".to_string(),
            not_lowered("a call that packs its arguments into `T`")
        )]
    );
}

// ---------------------------------------------------------------------
// Calls the pin rejects, programs with errors
// ---------------------------------------------------------------------

#[test]
fn a_call_the_pin_rejects_for_its_spread_is_its_error_alone() {
    // An array into a required parameter (TS2556), a tuple of too many
    // (TS2554), too few for a tuple's rest (TS2554): the pin's error covers
    // the call; under a directive that hides it, the call is refused.
    for (source, error) in [
        (
            "function two(a: number, b: number): number {\n  return a;\n}\nfunction main(xs: number[]): number {\n  return two(...xs);\n}\n",
            "A spread argument must either have a tuple type or be passed to a rest parameter.",
        ),
        (
            "function none(): number {\n  return 1;\n}\nfunction main(t: [number]): number {\n  return none(...t);\n}\n",
            "Expected 0 arguments, but got 1.",
        ),
        (
            "function k(...args: [number, string]): number {\n  return 1;\n}\nfunction main(t: [number]): number {\n  return k(...t);\n}\n",
            "Expected 2 arguments, but got 1.",
        ),
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert_eq!(found[0].1, error, "{source}\n{found:#?}");
        let hidden = source.replace("  return", "  // @ts-ignore\n  return");
        let found = located(&hidden);
        assert_eq!(found.len(), 1, "{hidden}\n{found:#?}");
        assert!(
            found[0].1 == not_lowered("a `CallExpression`"),
            "{hidden}\n{found:#?}"
        );
    }
    // A tuple's rest parameter, too few written arguments (TS2554).
    let source = "function k(...args: [number, string]): number {\n  return 1;\n}\nfunction main(): number {\n  // @ts-ignore\n  return k(1);\n}\n";
    assert_eq!(
        located(source),
        [("k(1)".to_string(), not_lowered("a `CallExpression`"))]
    );
}

#[test]
fn a_spread_of_a_tuple_with_a_rest_element_counts_its_leading_elements() {
    // TypeScript reads such a spread as its leading elements, one argument
    // each, then any number: the pin's arity holds, and the call is no
    // error of the lowering's. The tuple's type, which the contract's
    // tuple cannot express, is the one refusal.
    for source in [
        "function f(a: number, ...r: number[]): number {\n  return a;\n}\nfunction main(xs: number[]): number {\n  return f(...[1, ...xs]);\n}\n",
        "function f(a: number, b?: string, c?: string): number {\n  return a;\n}\nfunction main(strs: string[]): number {\n  return f(...[1, ...strs]);\n}\n",
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0]
                .1
                .starts_with("this compiler cannot lower the type `["),
            "{source}\n{found:#?}"
        );
    }
    // A spread of no tuple before a required parameter is the pin's error
    // (TS2556) all the same.
    let source = "function f(a: number, b: number, ...r: number[]): number {\n  return a;\n}\nfunction main(xs: number[]): number {\n  return f(...[1, ...xs]);\n}\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .any(|(_, message)| message.starts_with("A spread argument must")),
        "{found:#?}"
    );
}

#[test]
fn an_intrinsics_spread_reads_its_positions() {
    // `assert`, `JSON.parse` and `BigInt.fromString` bind by their
    // parameters, a spread by position.
    for (source, prefix) in [
        (
            "function main(t: [boolean, string]): number {\n  assert(...t);\n  return 1;\n}\n",
            "Assert",
        ),
        (
            "function main(t: [string]): unknown {\n  return JSON.parse(...t);\n}\n",
            "JsonParse",
        ),
        (
            "function main(t: [string]): bigint {\n  return BigInt.fromString(...t);\n}\n",
            "BigIntFromString",
        ),
    ] {
        let t = lowered(source);
        let found = calls(&t, prefix);
        assert_eq!(found.len(), 1, "{source}\n{found:?}");
        assert!(found[0].contains("#[...t][0]"), "{source}\n{found:?}");
    }
}

#[test]
fn a_spreads_source_in_a_call_that_matched_no_signature_is_searched() {
    // A placeholder's search walks a spread's source as a value: what the
    // lowering does not take there is reported beside the pin's error
    // (INT-026).
    let source = "function two(a: number, ...r: number[]): number {\n  return a;\n}\nfunction main(): number {\n  return two(\"x\", ...[(({ get v() { return 1; } }).v)]);\n}\n";
    let found = located(source);
    assert!(
        found.contains(&(
            "get v() { return 1; }".to_string(),
            not_lowered("a `GetAccessor`")
        )),
        "{found:#?}"
    );
    assert_eq!(found.len(), 2, "{found:#?}");
    // A statement left out takes back what its spreads gave the tables.
    let source = "function two(a: number, b: number): number {\n  return a;\n}\nfunction main(t: [number, number], xs: number[]): number {\n  const v = [two(...t), Math.max(...xs), (({ get v() { return 1; } }).v)];\n  return 0;\n}\n";
    let (t, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        at_texts(source, &diagnostics),
        [(
            "get v() { return 1; }".to_string(),
            not_lowered("a `GetAccessor`")
        )]
    );
    assert!(t.tuple_call_spread_sources.is_empty());
    assert!(t.call_spread_index_reads.is_empty());
    assert!(t.call_spread_values.is_empty());
}

#[test]
fn a_dispatched_call_holds_its_spreads_source() {
    // A method of a union of a primitive and an array, dispatched by the
    // value's tag (INT-030): the spread's source is held where JavaScript
    // evaluates it, and each group's call reads its positions from the
    // temporary.
    let source = "function main(v: string | number[], t: [number, number?]): number {\n  return v.slice(...t).length;\n}\n";
    let t = lowered(source);
    let reads: Vec<String> = t
        .call_spread_index_reads
        .iter()
        .map(|id| render(&t, *id))
        .collect();
    assert!(!reads.is_empty(), "{reads:?}");
    assert!(
        reads.iter().all(|read| read.starts_with("#[...#argument_")),
        "{reads:?}"
    );
}

#[test]
fn a_dispatched_call_holds_a_copy_of_a_spread_array() {
    // The spread's elements where it is: an array held as a copy, an
    // argument after it that writes the array writes none of them (review
    // round 2); a `Set` is collected, a fresh array, held as it is.
    for (source, copied) in [
        (
            "function main(v: string | number[], t: number[]): number {\n  return v.slice(...t, t.push(5)).length;\n}\n",
            true,
        ),
        (
            "function main(v: string | number[], t: [number]): number {\n  return v.slice(...t, t.push(5)).length;\n}\n",
            true,
        ),
        (
            "function main(v: string | number[], s: Set<number>): number {\n  return v.slice(...s).length;\n}\n",
            false,
        ),
    ] {
        let t = lowered(source);
        let held: Vec<String> = ids(&t, |kind| matches!(kind, TypedExprKind::Sequence { .. }))
            .into_iter()
            .map(|id| render(&t, id))
            .collect();
        assert!(!held.is_empty(), "{source}");
        let copies = ids(&t, |kind| {
            matches!(kind, TypedExprKind::ArrayLiteral { elements, .. } if matches!(elements[..], [TypedArrayElement::Spread(_)]))
        })
        .into_iter()
        .filter(|id| !t.tuple_call_spread_sources.contains(id))
        .count();
        assert_eq!(copies > 0, copied, "{source}");
    }
}

#[test]
fn a_dispatched_groups_tuple_rest_takes_every_argument() {
    // The union's signature passes more than a group's tuple holds: the
    // group's call passes them all, as JavaScript does (review round 2).
    let source = "type O = { slice(...a: [number?]): string };\nfunction main(v: string | O, t: [number, number]): string {\n  return v.slice(1, 3) + v.slice(...t);\n}\n";
    let t = lowered(source);
    let tuples: Vec<Type> = ids(&t, |kind| {
        matches!(kind, TypedExprKind::TupleLiteral { .. })
    })
    .into_iter()
    .map(|id| type_of(&t, id))
    .collect();
    assert!(
        tuples
            .iter()
            .any(|ty| matches!(ty, Type::Tuple(tuple) if tuple.elements.len() == 2)),
        "{tuples:?}"
    );
}

#[test]
fn a_tuples_rest_of_no_required_element_after_an_omittable_parameter_may_be_left_out() {
    // TypeScript's fewest arguments are the declaration's where the tuple
    // has no required element (`getMinArgumentCount`; review round 2): of a
    // function, a closure and a function type.
    for (source, prefix) in [
        (
            "function f(a: number, b: number = 9, ...r: [string?]): number {\n  return a;\n}\nfunction main(): number {\n  return f(1);\n}\n",
            "f",
        ),
        (
            "function main(): number {\n  const c = (a: number, b?: number, ...r: [string?]): number => a;\n  return c(1);\n}\n",
            "c",
        ),
        (
            "function main(h: (a: number, b?: number, ...r: [string?]) => number): number {\n  return h(1);\n}\n",
            "h",
        ),
    ] {
        let t = lowered(source);
        assert_eq!(
            calls(&t, prefix),
            [format!("{prefix}(1, undefined, <>)")],
            "{source}"
        );
    }
}

#[test]
fn a_dispatched_groups_call_of_no_argument_shares_its_calls_authored_arguments() {
    // A held call whose groups take different arities: the string's `trim`
    // passes none, the object's leaves out its second argument, so the
    // call keeps its written arguments (reads of the held ones) under the
    // span both groups' calls share. The group of no argument has nothing
    // of its own to evaluate from them: they are the other group's.
    let source = "type O = { trim(x?: number, y?: number): string };\nfunction main(v: string | O): string {\n  return v.trim(1);\n}\n";
    let t = lowered(source);
    assert_eq!(authored(&t).len(), 1, "{source}");
    // With a spread too, into each group's positions.
    let source = "type O = { trim(x?: number, y?: number): string };\nfunction main(v: string | O, t: [number]): string {\n  return v.trim(...t);\n}\n";
    let t = lowered(source);
    assert_eq!(t.tuple_call_spread_sources.len(), 1, "{source}");
}

#[test]
fn many_spread_arguments_lower_in_linear_work() {
    // Each argument is an element of its call's array once, and each
    // position read once.
    let time = |count: usize| {
        let spreads = vec!["...t"; count].join(", ");
        let source = format!(
            "function opt(a?: number, ...r: number[]): number {{\n  return 1;\n}}\nfunction sum(...xs: number[]): number {{\n  return xs.length;\n}}\nfunction main(t: [number]): number {{\n  return opt({spreads}) + sum({spreads});\n}}\n"
        );
        let started = std::time::Instant::now();
        let t = lowered(&source);
        let elapsed = started.elapsed();
        assert_eq!(t.call_spread_values.len(), count);
        assert_eq!(t.call_spread_index_reads.len(), 1);
        elapsed
    };
    let small = time(500);
    let large = time(2_000);
    // Four times the input in well under sixteen times the time.
    assert!(
        large < small * 10 + std::time::Duration::from_millis(200),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn a_generic_function_packed_into_a_rest_whose_bound_holds_a_function_is_refused() {
    // INT-050's review, round 10: the callee calls the element through the
    // bound with no type arguments; a bound of plain data takes it
    // (`tests/lowering/468_*`).
    let header = "function load<T>(key: string): T | undefined {\n  return undefined;\n}\ntype P = (key: string) => number | undefined;\n";
    for (decl, call) in [
        (
            "function first<T extends [P]>(...a: T): number {\n  return a[0](\"n\") ?? -1;\n}\n",
            "first(load)",
        ),
        (
            "function first<T extends P[]>(...a: T): number {\n  return a.length;\n}\n",
            "first(load)",
        ),
        (
            "function first<T extends P[]>(...a: T): number {\n  return a.length;\n}\n",
            "first<[typeof load]>(load)",
        ),
    ] {
        let source = format!("{header}{decl}function main(): number {{\n  return {call};\n}}\n");
        let found = located(&source);
        assert!(
            matches!(found.as_slice(), [(at, message)] if at == call && message.contains("packed into a rest parameter whose bound holds a function type")),
            "{source}\n{found:#?}"
        );
    }
    let source = format!(
        "{header}function count<T extends unknown[]>(...a: T): number {{\n  return a.length;\n}}\nfunction main(): number {{\n  return count(load, 1);\n}}\n"
    );
    lowered(&source);
    // In `T`'s scope, the copy of a value of `T` (review round 13).
    lowered(&format!(
        "{header}function run<T extends P[]>(f: (...a: T) => number, ...xs: T): number {{\n  return f(...xs);\n}}\nfunction twice<T extends P[]>(...xs: T): number {{\n  const f = (...a: T): number => a.length;\n  return f(...xs);\n}}\n"
    ));
}

#[test]
fn a_rest_of_t_in_its_scope_takes_the_spread_of_a_value_of_t_alone() {
    // INT-050's review, round 10: under a directive, a spread with more
    // arguments, or of another array, is no `T`: refused.
    // A tuple's spread at a fixed position before it (review round 11).
    let source = "function f<T extends unknown[]>(a: number, ...r: T): number {\n  return a + r.length;\n}\nfunction g<T extends unknown[]>(...xs: T): number {\n  const pair: [number] = [2];\n  return f(...pair, ...xs);\n}\n";
    assert_eq!(
        located(source),
        [(
            "f(...pair, ...xs)".to_string(),
            not_lowered("a call that packs its arguments into `T`")
        )]
    );
    for call in ["f(...xs, 1, 2)", "f(1, ...xs)", "f(...zs)"] {
        let source = format!(
            "function outer<T extends [number]>(...xs: T): number {{\n  const zs: number[] = [1, 2];\n  const f = (...ys: T): number => ys.length;\n  // @ts-ignore\n  return {call};\n}}\n"
        );
        assert_eq!(
            located(&source),
            [(
                call.to_string(),
                not_lowered("a call that packs its arguments into `T`")
            )],
            "{source}"
        );
    }
}

// ---------------------------------------------------------------------
// Rest parameters of unions, intersections and generic types (INT-072)
// ---------------------------------------------------------------------

/// Each tuple or array literal of `t`, rendered with its type, in the
/// order the lowering built them.
fn packed(t: &TypedAst) -> Vec<String> {
    ids(t, |kind| {
        matches!(
            kind,
            TypedExprKind::TupleLiteral { .. } | TypedExprKind::ArrayLiteral { .. }
        )
    })
    .into_iter()
    .map(|id| format!("{}: {}", render(t, id), type_of(t, id)))
    .collect()
}

#[test]
fn a_rest_parameter_of_a_union_packs_the_member_its_arguments_are_of() {
    // (INT-072, D-456, I-250.) The first member the checker finds the
    // arguments' tuple assignable to, of a declared function, a closure
    // and a function type.
    let t = lowered(
        "function u(...xs: [number] | [string, string]): number { return xs.length; }\nfunction main(): number { return u(1) + u(\"a\", \"b\"); }\n",
    );
    assert_eq!(
        packed(&t),
        ["<1>: [number]", "<\"a\", \"b\">: [string, string]"]
    );
    let t = lowered(
        "function main(): number { const f = (...xs: [number] | [string, string]): number => xs.length; return f(1) + f(\"a\", \"b\"); }\n",
    );
    assert_eq!(
        packed(&t),
        ["<1>: [number]", "<\"a\", \"b\">: [string, string]"]
    );
    // An array member and a tuple member; no argument; two members of
    // which both take the arguments, the first.
    let t = lowered(
        "function a(...xs: number[] | [string]): number { return xs.length; }\nfunction main(): number { return a(1, 2) + a(\"s\") + a(); }\n",
    );
    assert_eq!(
        packed(&t),
        ["[1, 2]: number[]", "<\"s\">: [string]", "[]: number[]"]
    );
    let t = lowered(
        "function b(...xs: [number] | [number | string]): number { return xs.length; }\nfunction main(): number { return b(1); }\n",
    );
    assert_eq!(packed(&t), ["<1>: [number]"]);
    // A member that is an intersection with a tuple.
    let t = lowered(
        "function c(...xs: ([number] & { tag?: 1 }) | [string, string]): number { return xs.length; }\nfunction main(): number { return c(1) + c(\"a\", \"b\"); }\n",
    );
    assert_eq!(
        packed(&t),
        ["<1>: [number]", "<\"a\", \"b\">: [string, string]"]
    );
}

#[test]
fn a_rest_parameter_of_an_intersection_or_a_generic_type_packs_by_its_part_or_instance() {
    // An intersection's one part of an array's type, of written arguments
    // and of a spread.
    let t = lowered(
        "function s(...xs: number[] & { tag?: 1 }): number { return xs.length; }\nfunction main(): number { const ys = [1, 2]; return s(1, 2) + s(...ys); }\n",
    );
    assert_eq!(packed(&t)[0], "[1, 2]: number[]");
    assert_eq!(calls(&t, "s(").len(), 2);
    // A generic intersection's and a generic union's instance.
    let t = lowered(
        "function g<T extends number[]>(...xs: T & { tag?: 1 }): number { return xs.length; }\nfunction main(): number { return g(1, 2); }\n",
    );
    assert_eq!(calls(&t, "g").len(), 1);
    let t = lowered(
        "function h<T extends [number] | [string, string]>(...xs: T): number { return xs.length; }\nfunction main(): number { return h<[number] | [string, string]>(\"a\", \"b\"); }\n",
    );
    assert_eq!(packed(&t), ["<\"a\", \"b\">: [string, string]"]);
    // `Readonly<T>` and `Parameters<F>`, generic rests packed by their
    // instance.
    let t = lowered(
        "function r<T extends unknown[]>(...xs: Readonly<T>): number { return xs.length; }\nfunction main(): number { return r(1, \"a\"); }\n",
    );
    assert_eq!(packed(&t).len(), 1, "{:?}", packed(&t));
    let t = lowered(
        "function p<F extends (...a: number[]) => number>(fn: F, ...args: Parameters<F>): number { return args.length; }\nfunction main(): number { return p((a: number, b: number) => a + b, 1, 2); }\n",
    );
    assert_eq!(packed(&t).len(), 1, "{:?}", packed(&t));
    // A generic intersection with an array part is a generic rest, packed
    // by its instance; a `T[K]` too (a type of the erased slot).
    let t = lowered(
        "function i<T extends { a?: 1 }>(...xs: T & number[]): number { return xs.length; }\nfunction main(): number { return i(1, 2, 3); }\n",
    );
    assert_eq!(packed(&t).len(), 1, "{:?}", packed(&t));
    let t = lowered(
        "function k<O extends { a: number[] }, K extends \"a\">(o: O, key: K, ...xs: O[K]): number { return xs.length; }\nfunction main(): number { return k({ a: [9] }, \"a\", 1, 2); }\n",
    );
    assert_eq!(calls(&t, "k").len(), 1);
    // In `T`'s scope, the spread of a value of a subtype of the rest's
    // type passes its copy, as one of the rest's own type does.
    lowered(
        "function q<T extends number[], U extends T>(f: (...ys: T) => number, xs: U): number { return f(...xs); }\nfunction main(): number { return q((...zs: number[]) => zs.length, [1, 2]); }\n",
    );
}

#[test]
fn a_rest_parameter_of_a_union_that_no_member_packs_for_is_refused() {
    // A spread into it: its value is of no one member (owner INT-081).
    let source = "function u(...xs: [number] | [string, string]): number { return xs.length; }\nfunction main(): number { const t: [number] = [1]; return u(...t); }\n";
    assert_eq!(
        located(source),
        [(
            "u(...t)".to_string(),
            not_lowered("a spread into a rest parameter of the type `[number] | [string, string]`")
        )]
    );
    // Arguments of no member, the pin's error hidden by a directive; and
    // of a generic union's instance.
    let source = "function u(...xs: [number] | [string, string]): number { return xs.length; }\nfunction main(): number {\n  // @ts-ignore\n  return u(true);\n}\n";
    assert_eq!(
        located(source),
        [(
            "u(true)".to_string(),
            not_lowered("a call that packs its arguments into `[number] | [string, string]`")
        )]
    );
    // A tagged template's object among the packed arguments (a rest
    // parameter from the first position), which the arguments' tuple does
    // not hold (I-250, owner INT-081).
    let source = "function tag(...xs: [readonly string[]] | [readonly string[], number]): number { return xs.length; }\nfunction main(): number { return tag`a${1}b`; }\n";
    assert_eq!(
        located(source),
        [(
            "tag`a${1}b`".to_string(),
            not_lowered(
                "a call that packs its arguments into `[readonly string[]] | [readonly string[], number]`"
            )
        )]
    );
    let source = "function h<T extends [number] | [string, string]>(...xs: T): number { return xs.length; }\nfunction main(): number { const t: [number] = [1]; return h<[number] | [string, string]>(...t); }\n";
    assert_eq!(
        located(source),
        [(
            "h<[number] | [string, string]>(...t)".to_string(),
            not_lowered("a spread into a rest parameter of the type `[number] | [string, string]`")
        )]
    );
}

#[test]
fn rest_parameters_of_unions_in_a_program_with_errors_add_no_error_of_the_lowerings() {
    // The checker's errors alone (INT-026).
    let source = "function u(...xs: [number] | [string, string]): number { return xs.length + missing; }\nfunction main(): number { return u(1) + u(\"a\", 2); }\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler")),
        "{found:#?}"
    );
    assert_eq!(found.len(), 2, "{found:#?}");
}

#[test]
fn a_generic_functions_union_or_intersection_rest_and_a_covered_call_are_refused_or_covered() {
    // (INT-072, review round 2.) A generic call's array is of the declared
    // elements, which name the type parameters: a rest of a union or an
    // intersection is refused there (owner INT-081); a call the checker's
    // error covers is that error's alone (INT-026).
    for (source, at, rest) in [
        (
            "function g<T>(...xs: [T] | [T, T]): number { return xs.length; }\nfunction main(): number { return g(1); }\n",
            "g(1)",
            "[T] | [T, T]",
        ),
        (
            "function g<T>(...xs: T[] & { tag?: 1 }): number { return xs.length; }\nfunction main(): number { return g(1, 2, 3); }\n",
            "g(1, 2, 3)",
            "T[] & { tag?: 1 }",
        ),
    ] {
        assert_eq!(
            located(source),
            [(
                at.to_string(),
                not_lowered(&format!("a call that packs its arguments into `{rest}`"))
            )],
            "{source}"
        );
    }
    let source = "function f(...xs: [{ a: number }] | [string, string]): string { return String(xs.length); }\nfunction main(): string { return f({ a: 1, b: \"x\" }); }\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(!found[0].1.starts_with("this compiler"), "{found:#?}");
    let source = "function g<T>(...xs: [T] | [T, T]): number { return xs.length; }\nfunction main(): number { return g(missing); }\n";
    let found = located(source);
    assert!(
        found
            .iter()
            .all(|(_, message)| !message.starts_with("this compiler")),
        "{found:#?}"
    );
    // A discriminated union's arguments, of no one member: refused (owner
    // INT-081).
    let source = "function f(...xs: [\"a\", number] | [\"b\", number]): string { return xs[0] + xs[1]; }\nfunction main(): string { const k: \"a\" | \"b\" = \"b\"; return f(k as \"a\" | \"b\", 1); }\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].1.contains("a call that packs its arguments into"),
        "{found:#?}"
    );
}

#[test]
fn a_generic_function_values_union_or_intersection_rest_is_refused() {
    // (INT-072, review round 2.) A generic closure, a value of a generic
    // function type and a generic function held in a `const`: the call's
    // array is of the declared slots (owner INT-081); a closure of the
    // class's type parameter is no generic function and packs.
    for source in [
        "function main(): number { const f = <S>(...xs: [S] | [S, S, S]): number => xs.length; return f(true); }\n",
        "type F = <T>(...xs: [T] | [T, T]) => number;\nfunction main(): number { const f: F = (...xs) => xs.length; return f(1); }\n",
        "function u<T>(...xs: [T] | [T, T]): number { return xs.length; }\nfunction main(): number { const g = u; return g(1); }\n",
        "function main(): number { const f = <T>(a: T, ...xs: [number] | [string, string]): number => xs.length; return f(true, 1); }\n",
    ] {
        let found = located(source);
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(
            found[0].1.contains("a call that packs its arguments into"),
            "{source}\n{found:#?}"
        );
    }
    lowered(
        "class G<T> { m(...xs: [T] | [T, T]): number { return xs.length; } }\nfunction main(): number { return new G<number>().m(1, 2); }\n",
    );
}
