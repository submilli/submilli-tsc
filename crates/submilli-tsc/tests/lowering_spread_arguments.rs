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
use submilli_front_end::{BinOp, Diagnostic, ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The typed AST of `source`, which writes through a union at each of
/// `writes` (row `union-member-write`'s error, STC0075, PRF-021, D-935)
/// and must lower with no other diagnostic (D-235).
fn lowered_writing(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_through_unions(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The typed AST of `source`, whose spread arguments `spreads` shift the
/// arguments of their call (row `spread-position-shift`'s error, STC0091,
/// O-145, PRF-007) and which must lower with no other diagnostic (D-235).
fn lowered_shifting(source: &str, spreads: &[&str]) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.message.contains("known only at run time")),
        "{source}\n{diagnostics:#?}"
    );
    let at: Vec<String> = at_texts(source, &diagnostics)
        .into_iter()
        .map(|(at, _)| at)
        .collect();
    assert_eq!(at, spreads, "{source}");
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

/// The warning at each `// @ts-ignore` (row `suppression-directives`).
const IGNORED: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

/// `[(at, error)]` and the warning at the one `// @ts-ignore` of the
/// program: the pin's error, which no suppression directive hides.
fn under_a_directive(at: &str, error: &str) -> Vec<(String, String)> {
    vec![
        (at.to_string(), error.to_string()),
        ("// @ts-ignore".to_string(), IGNORED.to_string()),
    ]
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
        TypedExprKind::Ternary { cond, then_, else_ } => format!(
            "({} ? {} : {})",
            render(t, *cond),
            render(t, *then_),
            render(t, *else_)
        ),
        TypedExprKind::Binary {
            op: BinOp::Lt,
            lhs,
            rhs,
        } => format!("{} < {}", render(t, *lhs), render(t, *rhs)),
        TypedExprKind::InterfacePropertyAccess { receiver, name, .. } => {
            format!("{}.{}", render(t, *receiver), name.name)
        }
        TypedExprKind::Cast {
            value,
            target_ty,
            check: None,
        } => format!("({} as {target_ty})", render(t, *value)),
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
    for (source, prefix, expected, shifting) in [
        // A tuple into fixed parameters.
        (
            "function two(a: number, b: string): string {\n  return b;\n}\nfunction main(t: [number, string]): string {\n  return two(...t);\n}\n",
            "two",
            "two(#[...t][0], #[...t][1])",
            &[] as &[&str],
        ),
        // An array into optional parameters, a written argument after it.
        (
            "function opt(a?: number, b?: number, c?: number): number {\n  return 1;\n}\nfunction main(xs: number[]): number {\n  return opt(1, ...xs, 2);\n}\n",
            "opt",
            "opt(#[1, ...xs, 2][0], #[1, ...xs, 2][1], #[1, ...xs, 2][2])",
            &["...xs"],
        ),
        // Into the fixed parameters and the rest's tail.
        (
            "function tail(a: number, ...r: number[]): number {\n  return a;\n}\nfunction main(t: [number, number]): number {\n  return tail(...t, 3);\n}\n",
            "tail",
            "tail(#[...t, 3][0], #[...t, 3].Named(Ident { name: \"slice\"",
            &[],
        ),
        // A callee of no rest parameter: the written ones past the
        // parameters are evaluated, as JavaScript evaluates them.
        (
            "function one(a?: number): number {\n  return 1;\n}\nfunction main(xs: number[]): number {\n  return one(...xs);\n}\n",
            "one",
            "one(#[...xs][0])",
            &[],
        ),
    ] {
        let t = lowered_shifting(source, shifting);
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
fn a_built_ins_parameter_a_spread_ends_before_has_its_default() {
    // INT-155, D-1109: a parameter that tells no argument from `undefined`
    // (`OmittedNumber`, `OmittedString`) has its default where the
    // arguments end before it, which their length at run time decides at
    // each position from the first spread on: a tuple may have grown or
    // shrunk through a view of it as an array.
    for (source, prefix, expected) in [
        (
            "function main(t: [number, number, number]): number {\n  return Date.UTC(...t);\n}\n",
            "Date",
            "(#[...t][0], (1 < #[...t].length ? #[...t][1] : 0), (2 < #[...t].length ? #[...t][2] : 1), (3 < #[...t].length ? #[...t][3] : 0), (4 < #[...t].length ? #[...t][4] : 0), (5 < #[...t].length ? #[...t][5] : 0), (6 < #[...t].length ? #[...t][6] : 0))",
        ),
        (
            "function main(xs: number[], t: [number]): number {\n  return xs.lastIndexOf(...t);\n}\n",
            "xs",
            "(#[...t][0], (1 < #[...t].length ? #[...t][1] : inf))",
        ),
        (
            "function main(xs: number[], ys: number[]): number {\n  return xs.lastIndexOf(1, ...ys);\n}\n",
            "xs",
            "(#[1, ...ys][0], (1 < #[1, ...ys].length ? #[1, ...ys][1] : inf))",
        ),
        // A written argument before a spread is one, whatever it is.
        (
            "function main(t: [number, number, number, number, number]): number {\n  return Date.UTC(2026, undefined, ...t);\n}\n",
            "Date",
            "(#[2026, undefined, ...t][0], #[2026, undefined, ...t][1], (2 < #[2026, undefined, ...t].length ? #[2026, undefined, ...t][2] : 1), (3 < #[2026, undefined, ...t].length ? #[2026, undefined, ...t][3] : 0), (4 < #[2026, undefined, ...t].length ? #[2026, undefined, ...t][4] : 0), (5 < #[2026, undefined, ...t].length ? #[2026, undefined, ...t][5] : 0), (6 < #[2026, undefined, ...t].length ? #[2026, undefined, ...t][6] : 0))",
        ),
        (
            "function main(e: []): string {\n  return String(...e);\n}\n",
            "String",
            "((0 < #[...e].length ? #[...e][0] : \"\"))",
        ),
    ] {
        let t = lowered(source);
        let found = calls(&t, prefix);
        assert_eq!(found.len(), 1, "{source}\n{found:?}");
        assert!(found[0].ends_with(expected), "{source}\n{found:?}");
        assert_eq!(t.tuple_call_spread_sources.len(), 1, "{source}");
    }
    // A choice is of the parameter's slot, as the read is.
    let t = lowered(
        "function main(xs: number[], t: [number, number?]): number {\n  return xs.lastIndexOf(...t);\n}\n",
    );
    let slot = Type::union(vec![Type::Number, Type::Undefined]);
    let choice = ids(&t, |kind| matches!(kind, TypedExprKind::Ternary { .. }));
    assert_eq!(choice.len(), 1);
    assert_eq!(type_of(&t, choice[0]), slot);
    // A parameter whose default an `undefined` has too, and a function's of
    // the program, read their positions alone.
    for source in [
        "function main(s: string, t: [number]): string {\n  return s.slice(...t);\n}\n",
        "function f(a: number, b: number = 2): number {\n  return a + b;\n}\nfunction main(t: [number]): number {\n  return f(...t);\n}\n",
    ] {
        let t = lowered(source);
        assert_eq!(t.call_spread_index_reads.len(), 2, "{source}");
    }
}

#[test]
fn nested_spreads_of_a_built_ins_arguments_take_linear_time() {
    // Each array of a call's arguments is read twice for each parameter
    // that may have its default (and once for each other): a walk at each
    // read doubles at each level.
    let started = std::time::Instant::now();
    for (open, close) in [
        ("Number(...([", "] as [number?]))"),
        ("xs.lastIndexOf(...([", "] as [number, number?]))"),
        ("f(...([", "] as [number, number?]))"),
    ] {
        let source = format!(
            "const xs: number[] = [1];\nfunction f(a: number, b?: number): number {{ return a; }}\nfunction main(): number {{ return {}1{}; }}\n",
            open.repeat(30),
            close.repeat(30)
        );
        lowered(&source);
    }
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_choice_of_a_spread_argument_is_within_the_nesting_limit() {
    // The levels below a choice are the call's to answer for: a program one
    // past the limit is refused, and none is an internal failure.
    let source = |terms: usize| {
        format!(
            "function k(xs: number[], t: [number?]): number {{\n  return xs.lastIndexOf({}1, ...t);\n}}\nfunction main(): number {{\n  return k([1], []);\n}}\n",
            "1 + ".repeat(terms)
        )
    };
    lowered(&source(1_016));
    let refused = located(&source(1_017));
    assert!(
        refused
            .iter()
            .any(|(_, message)| message.contains("nesting exceeds")),
        "{refused:?}"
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
    let source = "function f<T extends readonly unknown[]>(...xs: T): number {\n  return xs.length;\n}\nfunction g<T extends number[]>(n: number, ...xs: T): number {\n  const h = (...ys: T): number => ys.length;\n  return h(...xs) + n;\n}\nfunction main(a: number[]): number {\n  return f(1, \"a\") + f() + f<[string]>(\"b\") + g(1, ...a) + g(2, 3, 4);\n}\n";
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
    // arguments packed into the tuple of them. (`call`'s bound is
    // readonly: the packed `[number]` at a mutable `unknown[]` is O-20's,
    // as `f` is given it, PRF-020, D-933 (10).)
    let source = "function call<T extends readonly unknown[]>(f: (...args: T) => number, ...args: T): number {\n  return f(...args);\n}\nfunction main(): number {\n  const g: <T extends unknown[]>(...a: T) => number = (...a) => a.length;\n  return call((...xs: [number]): number => xs[0], 1) + g(1, \"x\");\n}\n";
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
    // Under a directive, which hides nothing, the same error alone.
    let source = "function g<T extends [number, number]>(f: (...args: T) => number): number {\n  // @ts-ignore\n  return f(1, 2);\n}\n";
    assert_eq!(
        located(source),
        under_a_directive(
            "1, 2",
            "Argument of type '[1, 2]' is not assignable to parameter of type 'T'."
        )
    );
}

// ---------------------------------------------------------------------
// Calls the pin rejects, programs with errors
// ---------------------------------------------------------------------

#[test]
fn a_call_the_pin_rejects_for_its_spread_is_its_error_alone() {
    // An array into a required parameter (TS2556), a tuple of too many
    // (TS2554), too few for a tuple's rest (TS2554): the pin's error covers
    // the call, under a directive too, which hides nothing.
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
        let directed = source.replace("  return", "  // @ts-ignore\n  return");
        let mut expected = found;
        expected.extend(
            directed
                .matches("// @ts-ignore")
                .map(|_| ("// @ts-ignore".to_string(), IGNORED.to_string())),
        );
        assert_eq!(located(&directed), expected, "{directed}");
    }
    // A tuple's rest parameter, too few written arguments (TS2554).
    let source = "function k(...args: [number, string]): number {\n  return 1;\n}\nfunction main(): number {\n  // @ts-ignore\n  return k(1);\n}\n";
    assert_eq!(
        located(source),
        under_a_directive("k", "Expected 2 arguments, but got 1.")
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
    for (source, copied, shifting) in [
        (
            "function main(v: string | number[], t: number[]): number {\n  return v.slice(...t, t.push(5)).length;\n}\n",
            true,
            &["...t"] as &[&str],
        ),
        (
            "function main(v: string | number[], t: [number]): number {\n  return v.slice(...t, t.fill(5).length).length;\n}\n",
            true,
            &[],
        ),
        (
            "function main(v: string | number[], s: Set<number>): number {\n  return v.slice(...s).length;\n}\n",
            false,
            &[],
        ),
    ] {
        let t = lowered_shifting(source, shifting);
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
    // (A value that a rest parameter's function may be is called at the
    // written arguments, INT-459.)
    for (source, prefix, call) in [
        (
            "function f(a: number, b: number = 9, ...r: [string?]): number {\n  return a;\n}\nfunction main(): number {\n  return f(1);\n}\n",
            "f",
            "f(1, undefined, <>)",
        ),
        (
            "function main(): number {\n  const c = (a: number, b?: number, ...r: [string?]): number => a;\n  return c(1);\n}\n",
            "(c",
            "(c as (arg0: number) => number)(1)",
        ),
        (
            "function main(h: (a: number, b?: number, ...r: [string?]) => number): number {\n  return h(1);\n}\n",
            "(h",
            "(h as (arg0: number) => number)(1)",
        ),
    ] {
        let t = lowered(source);
        assert_eq!(calls(&t, prefix), [call], "{source}");
    }
}

#[test]
fn a_dispatched_groups_call_of_no_argument_shares_its_calls_authored_arguments() {
    // A held call whose groups take different arities: the string's `trim`
    // passes none, the object's leaves out its second argument, so the
    // call keeps its written arguments (reads of the held ones) under the
    // span both groups' calls share. The group of no argument has nothing
    // of its own to evaluate from them: they are the other group's.
    let source = "interface O { trim(x?: number, y?: number): string }\nfunction main(v: string | O): string {\n  return v.trim(1);\n}\n";
    let t = lowered(source);
    assert_eq!(authored(&t).len(), 1, "{source}");
    // A function held in a field is called at the written argument alone
    // (INT-459), so its call keeps none.
    let source = "type O = { trim(x?: number, y?: number): string };\nfunction main(v: string | O): string {\n  return v.trim(1);\n}\n";
    let t = lowered(source);
    assert_eq!(authored(&t).len(), 0, "{source}");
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
fn calls_into_rest_unions_lower_in_linear_work() {
    // (INT-081, D-479.) Each call builds the checker's tuple of its
    // arguments once and tests the union's members once: many calls of a
    // view, of a generic union's declared member and of a tuple's spread
    // before a generic rest, and one call of many arguments.
    let time = |count: usize| {
        let mut calls = String::new();
        for i in 0..count {
            use std::fmt::Write as _;
            write!(
                calls,
                "function c{i}(k: \"a\" | \"b\"): number {{\n  return f(k, 1) + g(1, 2);\n}}\nfunction h{i}<T extends number[]>(p: (a: number, b: number, ...ys: T) => number, xs: T): number {{\n  const pair: [number, number] = [1, 2];\n  return p(...pair, ...xs);\n}}\n"
            )
            .unwrap();
        }
        let many = vec!["1"; count].join(", ");
        let source = format!(
            "function f(...xs: [\"a\", number] | [\"b\", number]): number {{\n  return xs[1];\n}}\nfunction g<T>(...xs: [T] | [T, T] | [T, T, T] | [T, T, T, T]): number {{\n  return xs.length;\n}}\nfunction m(...xs: [string] | number[]): number {{\n  return xs.length;\n}}\n{calls}function main(): number {{\n  return m({many});\n}}\n"
        );
        let started = std::time::Instant::now();
        let t = lowered(&source);
        let elapsed = started.elapsed();
        assert!(t.exprs_len() > count * 3);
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
            "function first<T extends readonly P[]>(...a: T): number {\n  return a.length;\n}\n",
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
    // INT-050's review, round 10: a spread with more arguments, or of
    // another array, is no `T`: the pin's error, under a directive too
    // (which hides nothing), covers the call.
    // A tuple's spread at a fixed position before it (review round 11),
    // of required elements that fill the fixed parameters: the tail of
    // the arguments (INT-081, D-479).
    let source = "function f<T extends unknown[]>(a: number, ...r: T): number {\n  return a + r.length;\n}\nfunction g<T extends unknown[]>(...xs: T): number {\n  const pair: [number] = [2];\n  return f(...pair, ...xs);\n}\n";
    let t = lowered(source);
    assert_eq!(calls(&t, "f<>").len(), 1, "{:?}", calls(&t, ""));
    for (call, at, argument) in [
        ("f(...xs, 1, 2)", "...xs, 1, 2", "[...T, number, number]"),
        ("f(1, ...xs)", "1, ...xs", "[1, ...T]"),
        ("f(...zs)", "...zs", "number[]"),
    ] {
        let source = format!(
            "function outer<T extends [number]>(...xs: T): number {{\n  const zs: number[] = [1, 2];\n  const f = (...ys: T): number => ys.length;\n  // @ts-ignore\n  return {call};\n}}\n"
        );
        assert_eq!(
            located(&source),
            under_a_directive(
                at,
                &format!(
                    "Argument of type '{argument}' is not assignable to parameter of type 'T'."
                )
            ),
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
    // instance. (`F` of a bound of fixed parameters: at a bound of a rest
    // parameter, a function of fixed ones is row `rest-and-overrides`'
    // error, O-35, D-918.)
    let t = lowered(
        "function r<T extends unknown[]>(...xs: Readonly<T>): number { return xs.length; }\nfunction main(): number { return r(1, \"a\"); }\n",
    );
    assert_eq!(packed(&t).len(), 1, "{:?}", packed(&t));
    let t = lowered(
        "function p<F extends (a: number, b: number) => number>(fn: F, ...args: Parameters<F>): number { return 2; }\nfunction main(): number { return p((a: number, b: number) => a + b, 1, 2); }\n",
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
fn a_spread_into_a_rest_parameter_of_a_union_packs_the_member_its_elements_are_of() {
    // (INT-081, D-479, I-250.) The checker's tuple of the arguments counts
    // a spread's elements (a variadic element of an array's or a tuple's
    // value, a rest element of another iterable's): the call packs the
    // first member it is of, as written arguments do (D-456).
    for (source, prefix, expected, ty) in [
        (
            "function u(...xs: [number] | [string, string]): number { return xs.length; }\nfunction main(t: [number]): number { return u(...t); }\n",
            "u",
            "u([...t])",
            "[number]",
        ),
        (
            "function u(...xs: [number] | [string, string]): number { return xs.length; }\nfunction main(s: [string, string]): number { return u(...s); }\n",
            "u",
            "u([...s])",
            "[string, string]",
        ),
        (
            "function a(...xs: [number] | string[]): number { return xs.length; }\nfunction main(xs: string[]): number { return a(...xs); }\n",
            "a",
            "a([...xs])",
            "string[]",
        ),
        (
            "function w(...xs: [number, string] | [string]): number { return xs.length; }\nfunction main(t: [string]): number { return w(1, ...t); }\n",
            "w",
            "w([1, ...t])",
            "[number, string]",
        ),
    ] {
        let t = lowered(source);
        assert_eq!(calls(&t, prefix), [expected], "{source}");
        assert!(
            packed(&t)
                .iter()
                .any(|packed| packed.ends_with(&format!(": {ty}"))),
            "{source}\n{:?}",
            packed(&t)
        );
    }
    // (Review round 1.) A spread of a tuple of optional elements is its
    // elements, an optional one's of its type with `undefined`, as the pin
    // reads them (`getEffectiveCallArguments`). (Without a member for the
    // fewest of them it is row `optional-spread-last`'s error.)
    let t = lowered(
        "function u(...xs: [number, string | undefined] | [number]): number { return xs.length; }\nfunction main(opt: [number, string?]): number { return u(...opt); }\n",
    );
    assert_eq!(calls(&t, "u"), ["u([...opt])"]);
    // Another iterable's elements, collected into an array first.
    let t = lowered(
        "function a(...xs: [number] | string[]): number { return xs.length; }\nfunction main(): number { return a(...\"abc\"); }\n",
    );
    assert_eq!(calls(&t, "a(").len(), 1, "{:?}", calls(&t, ""));
    // A spread of a tuple of required elements that fill the fixed
    // parameters: the arguments bound by position, the rest the tail.
    let t = lowered(
        "function f(a: number, b: number, ...xs: [number] | [string, string]): number { return a + b + xs.length; }\nfunction main(p: [number, number]): number { return f(...p, 1); }\n",
    );
    let f = calls(&t, "f(");
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(
        f[0].contains("#[...p, 1][0]") && f[0].contains("slice"),
        "{f:?}"
    );
    // The packed array holds a copy: the spread's value is its source. (The
    // write is row `union-member-write`'s error, PRF-021, D-935.)
    let t = lowered_writing(
        "function m(...xs: [number] | [string, string]): number { xs[0] = 9; return xs.length; }\nfunction main(t: [number]): number { return m(...t) + t[0]; }\n",
        &["xs[0]"],
    );
    assert_eq!(calls(&t, "m"), ["m([...t])"]);
}

#[test]
fn arguments_of_a_union_but_of_no_one_member_are_their_own_tuple_viewed_as_the_union() {
    // (INT-081, D-479, I-250.) A discriminated union's arguments: their
    // own tuple, a `Cast` with no check to the union, which TypeScript's
    // assignability of the tuple to the union proves.
    for (source, prefix, expected) in [
        (
            "function f(...xs: [\"a\", number] | [\"b\", number]): string { return xs[0]; }\nfunction main(k: \"a\" | \"b\"): string { return f(k, 1); }\n",
            "f",
            "f((<k, 1> as [\"a\", number] | [\"b\", number]))",
        ),
        (
            "function g(...xs: [true] | [false]): number { return xs[0] ? 1 : 2; }\nfunction main(b: boolean): number { return g(b); }\n",
            "g",
            "g((<b> as [false] | [true]))",
        ),
        (
            "function f(...xs: [\"a\", number] | [\"b\", number]): string { return xs[0]; }\nfunction main(p: [\"a\" | \"b\", number]): string { return f(...p); }\n",
            "f",
            "f(([...p] as [\"a\", number] | [\"b\", number]))",
        ),
        (
            "class A { m(...xs: [\"a\", number] | [\"b\", number]): string { return xs[0]; } }\nfunction main(k: \"a\" | \"b\"): string { return new A().m(k, 1); }\n",
            "",
            "",
        ),
    ] {
        let t = lowered(source);
        if !expected.is_empty() {
            assert_eq!(calls(&t, prefix), [expected], "{source}");
        }
        let views: Vec<ExprId> = ids(&t, |kind| {
            matches!(kind, TypedExprKind::Cast { check: None, .. })
        });
        assert_eq!(views.len(), 1, "{source}");
        assert!(matches!(type_of(&t, views[0]), Type::Union(_)), "{source}");
    }
    // A tagged template's object among them, of the contract's type.
    let t = lowered(
        "function d(...xs: [readonly string[], \"a\"] | [readonly string[], \"b\"]): string { return xs[1]; }\nfunction main(k: \"a\" | \"b\"): string { return d`x${k}y`; }\n",
    );
    assert_eq!(
        packed(&t)
            .iter()
            .filter(|packed| packed.ends_with(": [readonly string[], \"a\" | \"b\"]"))
            .count(),
        1,
        "{:?}",
        packed(&t)
    );
}

#[test]
fn a_tagged_templates_object_packs_into_a_union_rest_from_the_first_position() {
    // (INT-081, D-479, I-250.) The template object is the first argument
    // of the checker's tuple, of the contract's `readonly string[]`.
    let t = lowered(
        "function tag(...xs: [readonly string[]] | [readonly string[], number]): number { return xs.length; }\nfunction main(): number { return tag`a${1}b` + tag`c`; }\n",
    );
    let mut types: Vec<String> = packed(&t)
        .into_iter()
        .filter_map(|packed| packed.rsplit_once(": ").map(|(_, ty)| ty.to_string()))
        .collect();
    types.sort();
    assert_eq!(
        types,
        ["[readonly string[], number]", "[readonly string[]]"]
    );
}

#[test]
fn a_generic_functions_union_or_intersection_rest_packs_the_declared_member_or_part() {
    // (INT-081, D-479, I-250.) A generic call's array is of the declared
    // elements: the declared member whose instance the arguments are of,
    // the part of an intersection as declared; of a declared function, a
    // closure, a value of a generic function type and a function held in
    // a `const`.
    for (source, ty) in [
        (
            "function g<T>(...xs: [T] | [T, T]): number { return xs.length; }\nfunction main(): number { return g(1); }\n",
            "[T]",
        ),
        (
            "function g<T>(...xs: [T] | [T, T]): number { return xs.length; }\nfunction main(): number { return g(\"a\", \"b\"); }\n",
            "[T, T]",
        ),
        (
            "function g<T>(...xs: [T] | [T, T]): number { return xs.length; }\nfunction main(t: [number, number]): number { return g(...t); }\n",
            "[T, T]",
        ),
        (
            "function h<T>(...xs: T[] & { tag?: 1 }): number { return xs.length; }\nfunction main(): number { return h(1, 2, 3); }\n",
            "T[]",
        ),
        (
            "function k<T>(a: T, ...xs: [number] | [string, string]): number { return xs.length; }\nfunction main(): number { return k(true, \"a\", \"b\"); }\n",
            "[string, string]",
        ),
    ] {
        let t = lowered(source);
        assert!(
            packed(&t)
                .iter()
                .any(|packed| packed.ends_with(&format!(": {ty}"))),
            "{source}\n{:?}",
            packed(&t)
        );
    }
    for source in [
        "function main(): number { const f = <S>(...xs: [S] | [S, S, S]): number => xs.length; return f(true) + f(1, 2, 3); }\n",
        "type F = <T>(...xs: [T] | [T, T]) => number;\nfunction main(): number { const f: F = (...xs) => xs.length; return f(1) + f(\"a\", \"b\"); }\n",
        "function u<T>(...xs: [T] | [T, T]): number { return xs.length; }\nfunction main(): number { const g = u; return g(1); }\n",
        "function main(): number { const f = <T>(a: T, ...xs: [number] | [string, string]): number => xs.length; return f(true, 1); }\n",
        "class H { g<U>(...xs: [U] | [U, U]): number { return xs.length; } }\nfunction main(): number { return new H().g(\"a\") + new H().g(1, 2); }\n",
    ] {
        lowered(source);
    }
    // (Review round 1.) The member is the declared one whose instance at
    // the call's type arguments the arguments are of: of a member that
    // names a type parameter in a union, beside one that does not, and of
    // members that meet once instantiated.
    for (source, ty) in [
        (
            "function g<T>(...xs: [T | undefined] | [T]): string { return typeof xs[0]; }\nfunction main(): string { return g<number>(undefined); }\n",
            "[T | undefined]",
        ),
        (
            "function g<T, U>(...xs: [T | undefined] | [U]): string { return typeof xs[0]; }\nfunction main(): string { return g<number, string>(1); }\n",
            "[T | undefined]",
        ),
        (
            "function g<T>(...xs: [T | undefined] | [T, T]): number { return xs.length; }\nfunction main(): number { return g(1); }\n",
            "[T | undefined]",
        ),
        (
            "function g<T>(...xs: [T[]] | [T]): number { return xs.length; }\nfunction main(): number { return g([1]); }\n",
            "[T[]]",
        ),
        (
            "function g<T>(...xs: [T | string] | [boolean, T]): number { return xs.length; }\nfunction main(): number { return g(1); }\n",
            "[T | string]",
        ),
    ] {
        let t = lowered(source);
        let packed: Vec<String> = packed(&t)
            .into_iter()
            .filter_map(|packed| packed.rsplit_once(": ").map(|(_, ty)| ty.to_string()))
            .collect();
        // (A union's members in either order.)
        let parts = |ty: &str| {
            let mut parts: Vec<String> = ty
                .trim_matches(|c| c == '[' || c == ']')
                .split(" | ")
                .map(String::from)
                .collect();
            parts.sort_unstable();
            parts
        };
        assert!(
            packed.iter().any(|found| parts(found) == parts(ty)),
            "{source}\n{packed:?}"
        );
    }
    lowered(
        "function g<T>(...xs: [T] | [number]): number { return xs.length; }\nfunction main(): number { return g(1); }\n",
    );
    lowered(
        "function g<T, U>(...xs: [T] | [U]): number { return xs.length; }\nfunction main(): number { return g<number, number>(1); }\n",
    );
    // A class's method of its own type parameter (no generic function):
    // the instance's member.
    lowered(
        "class G<T> { m(...xs: [T] | [T, T]): number { return xs.length; } }\nfunction main(): number { return new G<number>().m(1, 2); }\n",
    );
    // In its own scope (a recursive call), the declaration's signature.
    lowered(
        "function rec<T>(...xs: [T] | [T, T]): number { if (xs.length === 1) { return rec(xs[0], xs[0]); } return xs.length; }\nfunction main(): number { return rec(5); }\n",
    );
}

#[test]
fn a_tuples_spread_before_a_generic_rest_passes_the_arguments_tail() {
    // (INT-081, D-479, I-250.) In `T`'s scope, spreads of tuples of
    // required elements that fill the fixed parameters, then the spread
    // of a value of `T`: the fixed parameters read by position, the rest
    // the tail of the arguments' array, of the type `T`.
    for (source, prefix) in [
        (
            "function h<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T): number {\n  const pair: [number, number] = [1, 2];\n  return f(...pair, ...xs);\n}\n",
            "f(",
        ),
        (
            "function i<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T): number {\n  const one: [number] = [1];\n  return f(5, ...one, ...xs);\n}\n",
            "f(",
        ),
        // (Review round 1.) Spreads of empty tuples at the rest's
        // position: the tail too, from the call's first argument where
        // there is no fixed parameter.
        (
            "function h<T extends number[]>(f: (...ys: T) => number, xs: T): number {\n  const e: [] = [];\n  return f(...e, ...xs);\n}\n",
            "f(",
        ),
        (
            "function i<T extends number[]>(f: (a: number, ...ys: T) => number, xs: T): number {\n  const e: [] = [];\n  return f(1, ...e, ...xs);\n}\n",
            "f(",
        ),
        // (Review round 2.) And after it.
        (
            "function h<T extends number[]>(f: (...ys: T) => number, xs: T): number {\n  const e: [] = [];\n  return f(...xs, ...e);\n}\n",
            "f(",
        ),
    ] {
        let t = lowered(source);
        let tails = ids(
            &t,
            |kind| matches!(kind, TypedExprKind::MethodCall { member, .. } if format!("{member:?}").contains("slice")),
        );
        assert_eq!(tails.len(), 1, "{source}");
        assert_eq!(type_of(&t, tails[0]), Type::TypeVar("T".into()), "{source}");
        assert_eq!(calls(&t, prefix).len(), 1, "{source}");
    }
}

#[test]
fn rest_unions_left_are_refused_with_their_owners() {
    // (INT-081, D-479.) Arguments of no member under a directive: the
    // pin's error, which no suppression directive hides (row
    // `suppression-directives`).
    assert_eq!(
        located(
            "function u(...xs: [number] | [string, string]): number { return xs.length; }\nfunction main(): number {\n  // @ts-ignore\n  return u(true);\n}\n",
        ),
        under_a_directive(
            "true",
            "Argument of type '[true]' is not assignable to parameter of type '[number] | [string, string]'."
        )
    );
    // A spread of an array at a fixed parameter, the pin's TS2556 under a
    // directive (INT-083's review, round 1).
    assert_eq!(
        located(
            "function f(a: number, ...xs: [number] | [string, string]): number { return xs.length; }\nfunction main(nums: number[]): number {\n  // @ts-ignore\n  return f(...nums);\n}\n",
        ),
        under_a_directive(
            "...nums",
            "A spread argument must either have a tuple type or be passed to a rest parameter."
        )
    );
    let refusal = |source: &str| {
        let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        (
            at_texts(source, &diagnostics).remove(0),
            diagnostics[0]
                .notes
                .first()
                .map(|note| note.1.clone())
                .unwrap_or_default(),
        )
    };
    // A tagged template's object, of a member the pin's
    // `TemplateStringsArray` is of and the contract's `readonly string[]`
    // is not: no claim of a hidden error (INT-081's review, round 2); the
    // contract has no type of an array that holds `raw` (CD-016), EXT-001's
    // (INT-083, D-485).
    let ((at, _), note) = refusal(
        "function t(...xs: [{ readonly raw: readonly string[] }] | [number]): number { return xs.length; }\nfunction main(): number { return t`a`; }\n",
    );
    assert_eq!(at, "t`a`");
    assert!(!note.contains("suppression-directives"), "{note}");
    assert!(note.contains("EXT-001"), "{note}");
    // Of no member as the pin types the object either, under a directive:
    // the pin's error.
    assert_eq!(
        located(
            "function t(...xs: [{ readonly raw: number }] | [number]): number { return xs.length; }\nfunction main(): number {\n  // @ts-ignore\n  return t`a`;\n}\n",
        ),
        under_a_directive(
            "`a`",
            "Argument of type '[TemplateStringsArray]' is not assignable to parameter of type '[number] | [{ readonly raw: number; }]'."
        )
    );
    // A spread of a tuple of optional elements before a generic rest's,
    // whose arguments fit the fixed parameters (row
    // `optional-spread-generic-rest`): row `spread-position-shift`'s error
    // where they shift the rest's, the positions the run time's; with the
    // pin's error under a directive, that error.
    lowered_shifting(
        "function h<T extends number[]>(f: (a: number, b?: number, ...ys: T) => number, xs: T, pair: [number, number?]): number {\n  return f(...pair, ...xs);\n}\n",
        &["...pair"],
    );
    assert_eq!(
        located(
            "function h<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T, pair: [number, number?]): number {\n  // @ts-ignore\n  return f(...pair, ...xs);\n}\n",
        ),
        under_a_directive(
            "...pair",
            "Argument of type 'number | undefined' is not assignable to parameter of type 'number'."
        )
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
fn a_covered_call_into_a_union_rest_is_the_checkers_error_alone() {
    // (INT-072, review round 2; INT-081.) A call the checker's error
    // covers is that error's alone (INT-026), and the lowered forms beside
    // an error elsewhere add none of the lowering's.
    let source = "function f(...xs: [{ a: number }] | [string, string]): string { return String(xs.length); }\nfunction main(): string { return f({ a: 1, b: \"x\" }); }\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(!found[0].1.starts_with("this compiler"), "{found:#?}");
    for source in [
        "function g<T>(...xs: [T] | [T, T]): number { return xs.length; }\nfunction main(): number { return g(missing); }\n",
        "function f(...xs: [\"a\", number] | [\"b\", number]): string { return xs[0] + missing; }\nfunction main(k: \"a\" | \"b\"): string { return f(k, 1); }\n",
        "function g<T>(...xs: [T] | [T, T]): number { return xs.length + missing; }\nfunction main(t: [number]): number { return g(1, 2) + g(...t); }\n",
        "function h<T extends number[]>(f: (a: number, b: number, ...ys: T) => number, xs: T): number {\n  const pair: [number, number] = [1, 2];\n  return f(...pair, ...xs) + missing;\n}\n",
        // (INT-083, D-485: the views of arguments of no one member, a
        // generic value's common instance.)
        "function u(...xs: [number] | [string, string]): number { return xs.length + missing; }\nfunction main(v: [number] | [string, string]): number { return u(...v); }\n",
        "function g<T>(...xs: [\"a\", T] | [\"b\", T]): string { return xs[0] + missing; }\nfunction main(k: \"a\" | \"b\"): string { return g(k, 1); }\n",
        "function f(a: number, ...xs: [\"a\", number] | [\"b\", number]): string { return xs[0] + missing; }\nfunction main(one: [number], k: \"a\" | \"b\"): string { return f(...one, k, 2); }\n",
        "function f(a: number, ...xs: [number] | [string, string]): number { return xs.length + missing; }\nfunction main(t: [number, number]): number { return f(...t); }\n",
        "const id = <T,>(x: T): T => x;\nfunction h(f: ((x: number) => number) | ((x: number) => number | string)): string { return String(f(3)) + missing; }\nfunction main(): string { return h(id); }\n",
    ] {
        let found = located(source);
        assert!(!found.is_empty(), "{source}");
        assert!(
            found
                .iter()
                .all(|(_, message)| !message.starts_with("this compiler")),
            "{source}\n{found:#?}"
        );
    }
}

/// The `slice` tails of the arrays of `t`'s calls' arguments, with their
/// types, in order.
fn tails(t: &TypedAst) -> Vec<Type> {
    ids(
        t,
        |kind| matches!(kind, TypedExprKind::MethodCall { member, .. } if format!("{member:?}").contains("slice")),
    )
    .into_iter()
    .map(|id| type_of(t, id))
    .collect()
}

#[test]
fn rest_union_arguments_of_no_one_member_are_viewed_as_the_union() {
    // (INT-083, I-408, I-409, D-485.) A spread of a value of a union of
    // tuples, or of `never`: the array of the arguments, of `unknown`
    // elements, viewed as the union (at a generic function's declared
    // union too).
    for (source, call, view) in [
        (
            "function u(...xs: [number] | [string, string]): number { return xs.length; }\nfunction main(v: [number] | [string, string]): number { return u(...v); }\n",
            "u(([...",
            "] as [number] | [string, string]))",
        ),
        (
            "function w(...xs: [number, number] | [number, string, string]): number { return xs.length; }\nfunction main(v: [number] | [string, string]): number { return w(1, ...v); }\n",
            "w(([1, ...",
            "] as [number, number] | [number, string, string]))",
        ),
        (
            "function f(...xs: [\"a\", number] | [\"b\", number]): number { return xs.length; }\nfunction thrower(): never { throw new Error(\"x\"); }\nfunction main(): number { return f(...thrower()); }\n",
            "f(([...Array.",
            " as [\"a\", number] | [\"b\", number]))",
        ),
        (
            "function g<T>(...xs: [T] | [string, string]): number { return xs.length; }\nfunction main(v: [number] | [string, string]): number { return g(...v); }\n",
            "g<>(([...",
            "] as [string, string] | [T]))",
        ),
    ] {
        let t = lowered(source);
        let found = calls(&t, call);
        assert!(
            matches!(found.as_slice(), [one] if one.ends_with(view)),
            "{source}\n{found:#?}"
        );
        let packed = packed(&t);
        assert!(
            packed
                .last()
                .is_some_and(|last| last.ends_with(": unknown[]")),
            "{source}\n{packed:#?}"
        );
    }
    // A generic function's arguments of no one member at the instance: the
    // tuple of its declared slots (`"a" | "b"`, `T`), viewed as the
    // declared union, written or spread.
    for (source, call, literal) in [
        (
            "function g<T>(...xs: [\"a\", T] | [\"b\", T]): string { return xs[0]; }\nfunction main(k: \"a\" | \"b\"): string { return g(k, 1); }\n",
            "g<>((<k, 1> as [\"a\", T] | [\"b\", T]))",
            "<k, 1>: [\"a\" | \"b\", T]",
        ),
        (
            "function g<T>(...xs: [\"a\", T] | [\"b\", T]): string { return xs[0]; }\nfunction main(pair: [\"a\" | \"b\", number]): string { return g(...pair); }\n",
            "g<>(([...pair] as [\"a\", T] | [\"b\", T]))",
            "[...pair]: [\"a\" | \"b\", T]",
        ),
    ] {
        let t = lowered(source);
        assert_eq!(calls(&t, "g<>"), [call], "{source}");
        assert_eq!(packed(&t), [literal], "{source}");
    }
    // After a spread at a fixed position, the tail of the arguments'
    // array, of their tuple, viewed as the union (a generic function's at
    // the instance); a spread across the rest's position, the tail of the
    // member it fits; a tuple of optional elements there, as the pin reads
    // it (row `optional-spread-generic-rest`).
    for (source, call, tail) in [
        (
            "function f(a: number, ...xs: [\"a\", number] | [\"b\", number]): string { return xs[0]; }\nfunction main(one: [number], k: \"a\" | \"b\"): string { return f(...one, k, 2); }\n",
            "f(#[...one, k, 2][0], (#[...one, k, 2].",
            "[\"a\" | \"b\", 2]",
        ),
        (
            "function h<T>(a: T, ...xs: [\"a\", T] | [\"b\", T]): string { return xs[0]; }\nfunction main(one: [number], k: \"a\" | \"b\"): string { return h(...one, k, 2); }\n",
            "h<>(#[...one, k, 2][0], (#[...one, k, 2].",
            "[\"a\" | \"b\", 2]",
        ),
        (
            "function f(a: number, ...xs: [number] | [string, string]): number { return xs.length; }\nfunction main(t: [number, number]): number { return f(...t); }\n",
            "f(#[...t][0], #[...t].",
            "[number]",
        ),
        (
            "function f(a: number, ...xs: [number | undefined] | []): number { return xs.length; }\nfunction main(opt: [number, number?]): number { return f(...opt); }\n",
            "f(#[...opt][0], #[...opt].",
            "[number | undefined]",
        ),
    ] {
        let t = lowered(source);
        let found = calls(&t, call);
        assert_eq!(found.len(), 1, "{source}\n{:#?}", calls(&t, ""));
        let found: Vec<String> = tails(&t).iter().map(ToString::to_string).collect();
        assert_eq!(found, [tail], "{source}");
    }
}

#[test]
fn rest_union_views_of_generic_values_and_static_methods() {
    // (INT-083's review, round 1.) A generic function value's declared
    // slots are written by its renamed type parameters; a generic class's
    // constructor views its union as a function does.
    for source in [
        "function g<T>(...xs: [\"a\", T] | [\"b\", T]): string { return xs[0]; }\nfunction main(k: \"a\" | \"b\"): string { const f = g; return f(k, 3); }\n",
        "function g<T>(...xs: [\"a\", T] | [\"b\", T]): string { return xs[0]; }\nfunction main(pair: [\"a\" | \"b\", number]): string { const f = g; return f(...pair); }\n",
        "class G<T> { n: number; constructor(...xs: [T] | [string, string]) { this.n = xs.length; } }\nfunction main(v: [number] | [string, string]): number { return new G(...v).n; }\n",
        "class G<T> { s: string; constructor(...xs: [\"a\", T] | [\"b\", T]) { this.s = xs[0]; } }\nfunction main(k: \"a\" | \"b\"): string { return new G(k, 1).s; }\n",
    ] {
        lowered(source);
    }
    // A generic static method's call packs its rest into an array of its
    // declared slots, as a generic function's does (I-411, INT-074): of an
    // array, a tuple, a union of tuples, its arguments of no one member
    // and a spread of a union's value viewed as the union.
    for source in [
        "class K { static s<U>(...xs: U[]): number { return xs.length; } }\nfunction main(): number { return K.s(1, 2); }\n",
        "class K { static s<U>(...xs: [U, U]): number { return xs.length; } }\nfunction main(): number { return K.s(1, 2); }\n",
        "class K { static s<U>(...xs: [U] | [U, U]): number { return xs.length; } }\nfunction main(): number { return K.s(\"a\") + K.s(1, 2); }\n",
        "class K { static s<U>(a: string, ...xs: U[]): number { return xs.length; } }\nfunction main(ys: number[]): number { return K.s(\"a\") + K.s(\"b\", ...ys, 3); }\n",
        "class S { static g<T>(...xs: [\"a\", T] | [\"b\", T]): string { return xs[0]; } }\nfunction main(k: \"a\" | \"b\"): string { return S.g(k, 2); }\n",
        "class S { static g<T>(...xs: [T] | [string, string]): number { return xs.length; } }\nfunction main(v: [number] | [string, string]): number { return S.g(...v); }\n",
    ] {
        lowered(source);
    }
    // Its view of a tail after a spread at a fixed position runs.
    lowered(
        "class S { static h<T>(a: T, ...xs: [\"a\", T] | [\"b\", T]): string { return xs[0]; } }\nfunction main(one: [number], k: \"a\" | \"b\"): string { return S.h(...one, k, 2); }\n",
    );
}

#[test]
fn rest_union_views_of_folded_slots_nested_generics_and_omitted_parameters() {
    // (INT-083's reviews, round 2.) A generic function's declared slot
    // whose union folds (`true | false`, an enum's members) is the view's
    // slot; slots naming an enclosing function's type parameter; optional
    // fixed parameters left out before a rest union (the empty tuple).
    for source in [
        "function g<T>(...xs: [true, T] | [false, T]): number { return xs.length; }\nfunction main(b: boolean): number { return g(b, 1); }\n",
        "enum E { A, B }\nfunction g<T>(...xs: [E.A, T] | [E.B, T]): number { return xs.length; }\nfunction main(e: E): number { return g(e, 1); }\n",
        "enum S { X = \"x\", Y = \"y\" }\nfunction g<T>(...xs: [S.X, T] | [S.Y, T]): number { return xs.length; }\nfunction main(e: S): number { return g(e, 1); }\n",
        "function g<T>(...xs: [true, T] | [false, T] | [\"x\", T]): number { return xs.length; }\nfunction main(b: boolean | \"x\"): number { return g(b, 1); }\n",
        "function g<T>(...xs: [\"a\", true, T] | [\"a\", false, T] | [\"b\", true, T] | [\"b\", false, T]): number { return xs.length; }\nfunction main(pair: [\"a\" | \"b\", boolean, number]): number { return g(...pair); }\n",
        "function g<T>(...xs: [true, T] | [false, T]): number { return xs.length; }\nfunction main(b: boolean): number { const f = g; return f(b, 1); }\n",
        "function outer<U>(u: U, k: \"a\" | \"b\"): string {\n  function g<T>(...xs: [\"a\", T, U] | [\"b\", T, U]): string { return xs[0]; }\n  return g(k, 1, u);\n}\n",
        "function outer<U>(u: U, k: \"a\" | \"b\"): string {\n  function g(...xs: [\"a\", U] | [\"b\", U]): string { return xs[0]; }\n  return g(k, u);\n}\n",
        "function f(a?: number, ...xs: [] | [string, string]): number { return xs.length; }\nfunction main(): number { return f(); }\n",
        "function f(a: number, b?: number, ...xs: [] | [\"a\", number] | [\"b\", number]): number { return xs.length; }\nfunction main(): number { return f(1); }\n",
        "function f(a?: number, ...xs: [] | [string, string]): number { return xs.length; }\nfunction main(e: []): number { return f(...e); }\n",
    ] {
        lowered(source);
    }
    // A slot of a generic function type: no converted instance in the
    // declared slots, INT-047's.
    let source = "function g<T>(...xs: [\"a\", <V>(v: V) => V, T] | [\"b\", <V>(v: V) => V, T]): string { return xs[0]; }\nconst id = <V,>(v: V): V => v;\nfunction main(k: \"a\" | \"b\"): string { return g(k, id, 3); }\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(at_texts(source, &diagnostics)[0].0, "g(k, id, 3)");
    let note = diagnostics[0]
        .notes
        .first()
        .map(|note| note.1.clone())
        .unwrap_or_default();
    assert!(note.contains("INT-047"), "{note}");
}

#[test]
fn a_spread_of_never_is_collected_as_javascript_iterates_it() {
    // (INT-083's behavior review, round 2.) TypeScript's own unsoundness
    // may put a value where `never` is (a method's bivariant parameter):
    // a spread of it iterates what is there, `Array.from` of `unknown`
    // elements, in an array literal and a call alike.
    for (source, call) in [
        (
            "function u(...xs: [number] | [string, string]): number { return xs.length; }\nfunction f(x: never): number { return u(...x); }\n",
            "u(([...Array.",
        ),
        (
            "function f(x: never): number { return [...x].length; }\n",
            "Array.",
        ),
    ] {
        let t = lowered(source);
        assert!(
            !calls(&t, call).is_empty(),
            "{source}\n{:#?}",
            calls(&t, "")
        );
        let froms = ids(
            &t,
            |kind| matches!(kind, TypedExprKind::MethodCall { member, .. } if format!("{member:?}").contains("\"from\"")),
        );
        assert_eq!(froms.len(), 1, "{source}");
        assert_eq!(
            type_of(&t, froms[0]),
            Type::Array(Box::new(Type::Unknown)),
            "{source}"
        );
    }
    // A pattern of `never` is the pin's error (TS2488) alone: no
    // collection of the lowering's (review round 6).
    let found = located(
        "function thrower(): never { throw new Error(\"t\"); }\nfunction main(): number {\n  const [a, ...r] = thrower();\n  return r.length;\n}\n",
    );
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(!found[0].1.starts_with("this compiler"), "{found:#?}");
}

#[test]
fn rest_union_views_of_wide_unions_lower_in_linear_work() {
    // (INT-083's rust review, round 3.) The validator holds each slot of a
    // generic call's view to the members' elements by sets: a union of
    // many members (a template literal's) costs about linearly in them per
    // call.
    let time = |first: &str| {
        let source = format!(
            "type D = \"0\" | \"1\" | \"2\" | \"3\" | \"4\" | \"5\" | \"6\" | \"7\" | \"8\" | \"9\";\ntype K = `${{{first}}}${{D}}${{D}}${{D}}`;\nfunction g<T>(...xs: {{ [P in K]: [P, T] }}[K]): number {{\n  return xs.length;\n}}\nfunction main(k: \"0000\" | \"0001\"): number {{\n  return g(k, 0) + g(k, 1) + g(k, 2) + g(k, 3) + g(k, 4) + g(k, 5);\n}}\n"
        );
        let started = std::time::Instant::now();
        let t = lowered(&source);
        let elapsed = started.elapsed();
        assert!(t.exprs_len() > 6);
        elapsed
    };
    let small = time("\"0\"");
    let large = time("\"0\" | \"1\" | \"2\" | \"3\"");
    // Four times the members in well under sixteen times the time.
    assert!(
        large < small * 10 + std::time::Duration::from_millis(500),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn rest_union_views_lower_in_linear_work() {
    // (INT-083, D-485.) Each call reads its arguments' tuple once, a
    // generic one's declared slots once each, and a spread across the
    // rest's position once: many calls, and one call of many arguments.
    let time = |count: usize| {
        let mut calls = String::new();
        for i in 0..count {
            use std::fmt::Write as _;
            write!(
                calls,
                "function c{i}(k: \"a\" | \"b\", v: [number] | [string, string], one: [number], t: [number, number]): number {{\n  return g(k, 1).length + u(...v) + f(...one, k, 2).length + a(...t);\n}}\n"
            )
            .unwrap();
        }
        let ones = vec!["1"; count].join(", ");
        let numbers = vec!["number"; count].join(", ");
        let source = format!(
            "function g<T>(...xs: [\"a\", T] | [\"b\", T]): string {{\n  return xs[0];\n}}\nfunction u(...xs: [number] | [string, string]): number {{\n  return xs.length;\n}}\nfunction f(a: number, ...xs: [\"a\", number] | [\"b\", number]): string {{\n  return xs[0];\n}}\nfunction a(n: number, ...xs: [number] | [string, string]): number {{\n  return n;\n}}\nfunction m(n: number, ...xs: number[] | string[]): number {{\n  return xs.length;\n}}\n{calls}function main(): number {{\n  const big: [{numbers}] = [{ones}];\n  return m(...big);\n}}\n"
        );
        let started = std::time::Instant::now();
        let t = lowered(&source);
        let elapsed = started.elapsed();
        assert!(t.exprs_len() > count * 3);
        elapsed
    };
    let small = time(200);
    let large = time(800);
    // Four times the input in well under sixteen times the time.
    assert!(
        large < small * 10 + std::time::Duration::from_millis(200),
        "{small:?} -> {large:?}"
    );
}

#[test]
fn every_call_that_packs_a_rest_parameter_is_listed_by_its_span() {
    // D-704: a call whose callee has a rest parameter is listed in
    // `rest_packed_calls` by the call's span, as upstream's front end lists
    // every call its `pack_rest_tail` packs (a spread's included): the back
    // end passes the packed array to a closure of a rest parameter (the
    // prelude's `console.log` since SUB-2582) as that parameter's array
    // instead of packing it again. A call of no rest parameter is not.
    let source = "function f(...xs: number[]): number {\n  return xs.length;\n}\nfunction g(a: number): number {\n  return a;\n}\nfunction main(): number {\n  console.log(\"a\", 1);\n  const xs = [1, 2];\n  return f(1, 2) + f() + f(...xs) + g(1) + Math.max(1, 2);\n}\n";
    let t = lowered(source);
    let listed: Vec<&str> = t
        .rest_packed_calls
        .iter()
        .map(|(file, start, end)| {
            assert_eq!(*file, FILE.0);
            &source[usize::try_from(*start).unwrap()..usize::try_from(*end).unwrap()]
        })
        .collect();
    assert_eq!(
        listed,
        [
            "console.log(\"a\", 1)",
            "f(1, 2)",
            "f()",
            "f(...xs)",
            "Math.max(1, 2)"
        ]
    );
}

#[test]
fn a_call_listed_by_another_copy_stays_listed_when_one_copy_is_taken_back() {
    // A static method's body is lowered for each class it runs on (D-435),
    // so its call is listed once per copy, by one span (D-704). `D`'s copy
    // is refused (row `static-this-construct`) and taken back: `A`'s copy,
    // which stays in the tree, keeps the call listed.
    let source = "class A {\n  constructor(n: number) {}\n  static make(): number {\n    return Math.max(1, 2) + (new this(1) instanceof A ? 1 : 0);\n  }\n}\nclass D extends A {\n  constructor(s: string) {\n    super(1);\n  }\n}\nfunction main(): number {\n  return A.make();\n}\n";
    let (t, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(
        diagnostics[0]
            .message
            .starts_with("`new this(…)` in the static member `A.make`"),
        "{diagnostics:#?}"
    );
    let listed: Vec<&str> = t
        .rest_packed_calls
        .iter()
        .map(|(_, start, end)| {
            &source[usize::try_from(*start).unwrap()..usize::try_from(*end).unwrap()]
        })
        .collect();
    assert_eq!(listed, ["Math.max(1, 2)"]);
}
