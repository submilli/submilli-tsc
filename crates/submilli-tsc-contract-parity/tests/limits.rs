//! The first lowering's limits at their own bounds (INT-004, D-158, D-165,
//! D-167): the limits upstream's back end enforces on a typed AST (its
//! height, `MAX_TYPED_HEIGHT`; the size of its types, `type_size`; the
//! closure ABI's arity) and the refusal of a type deeper than the pin's
//! relation relates. At each bound our tree passes upstream's back end and
//! runs to the result it states; one past it, ours is the limit or the
//! refusal, before the back end sees a tree. The lowering's own copy budget
//! is tested in `submilli-tsc` (`tests/lowering.rs`).

mod common;

use common::back_end::{Runtime, dependencies, run_ours};
use common::on_big_stack;
use submilli_tsc_contract_parity::ours;

/// A left-deep chain of `k` ones: its typed tree is `k + 2` levels (the
/// body, the `return`, `k - 1` additions and a literal).
fn left_chain(k: usize) -> String {
    format!(
        "// result: {k}\nfunction main(): number {{\n  return {};\n}}\n",
        vec!["1"; k].join(" + ")
    )
}

/// `1 + (1 + (… 1))` with `k` additions: `k + 3` levels.
fn right_nested(k: usize) -> String {
    format!(
        "// result: {}\nfunction main(): number {{\n  return {}1{};\n}}\n",
        k + 1,
        "1 + (".repeat(k),
        ")".repeat(k)
    )
}

/// `0 + (0 + (… g()))` with `k` additions, `g` a local function value: `k +
/// 4` levels (the call's callee is a level below it).
fn nested_closure_call(k: usize) -> String {
    format!(
        "// result: 7\nfunction h(): number {{\n  return 7;\n}}\nfunction main(): number {{\n  const g = h;\n  return {}g(){};\n}}\n",
        "0 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A global of a chain of `k` ones: the `AssignGlobal`, `k - 1` additions
/// and a literal, `k + 1` levels.
fn global_chain(k: usize) -> String {
    format!(
        "// result: {k}\nlet x: number = {};\nfunction main(): number {{\n  return x;\n}}\n",
        vec!["1"; k].join(" + ")
    )
}

/// `x %= 1 + (1 + (… 1))` with `k` additions: `k + 4` levels (the body, the
/// `AssignLocal`, the `%` it assigns, the additions and a literal; INT-015,
/// D-172).
fn nested_compound_assignment(k: usize) -> String {
    format!(
        "// result: 0\nfunction main(): number {{\n  let x = 0;\n  x %= {}1{};\n  return x;\n}}\n",
        "1 + (".repeat(k),
        ")".repeat(k)
    )
}

/// A parameter of the type `(q0: typeof g, …, q254: typeof g) => typeof r`,
/// with `g` of 254 parameters and `r` of `k`: 255 × 256 + `k` + 3 nodes,
/// 65,536 at 253.
fn exact_type_nodes(k: usize) -> String {
    let numbers = |count: usize| {
        (0..count)
            .map(|i| format!("p{i}: number"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let typeofs = (0..255)
        .map(|i| format!("q{i}: typeof g"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "// result: 1\nfunction g({}): number {{\n  return 1;\n}}\nfunction r({}): number {{\n  return 1;\n}}\nfunction f(h: ({typeofs}) => typeof r): number {{\n  return 1;\n}}\nfunction main(): number {{\n  return 1;\n}}\n",
        numbers(254),
        numbers(k)
    )
}

/// `k + 1` functions, each of two parameters of the previous one's type:
/// the type grows threefold at each level, which the checker shares.
fn typeof_chain(k: usize) -> String {
    let mut source = "// result: 1\nfunction f0(a: number): number {\n  return a;\n}\n".to_string();
    for i in 1..=k {
        let previous = i - 1;
        source.push_str(&format!(
            "function f{i}(a: typeof f{previous}, b: typeof f{previous}): typeof f{previous} {{\n  return a;\n}}\n"
        ));
    }
    source.push_str("function main(): number {\n  return 1;\n}\n");
    source
}

/// A parameter of `k` function types nested through their results: a type
/// of `k + 1` levels, and the function's own type of `k + 2`.
fn returned_function_types(k: usize) -> String {
    format!(
        "// result: 1\nfunction f(g: {}number): number {{\n  return 1;\n}}\nfunction main(): number {{\n  return 1;\n}}\n",
        "() => ".repeat(k)
    )
}

/// A function of `k` parameters, called.
fn wide_function(k: usize) -> String {
    let params: Vec<String> = (0..k).map(|i| format!("p{i}: number")).collect();
    let args: Vec<String> = (0..k).map(|i| i.to_string()).collect();
    format!(
        "// result: {}\nfunction f({}): number {{\n  return p{};\n}}\nfunction main(): number {{\n  return f({});\n}}\n",
        k - 1,
        params.join(", "),
        k - 1,
        args.join(", ")
    )
}

/// A parameter whose type is a function of `k` parameters.
fn wide_function_type(k: usize) -> String {
    let params: Vec<String> = (0..k).map(|i| format!("p{i}: number")).collect();
    format!(
        "// result: 1\nfunction f(g: ({}) => number): number {{\n  return 1;\n}}\nfunction main(): number {{\n  return 1;\n}}\n",
        params.join(", ")
    )
}

/// A limit: its name, a script of size `k`, the largest size within it, and
/// what one size more gives.
type Limit<'a> = (&'a str, fn(usize) -> String, usize, &'a str);

/// What `source` gives past a bound: ours, each error printed.
fn refused(source: &str) -> Vec<String> {
    match submilli_tsc::compile::typecheck_checked(source, ours::FileId(0)) {
        Ok(warnings) => vec![format!("Ok({warnings:?})")],
        Err(error) => match error.fatal {
            Some(ours::compiler_error::CompilerFailure::Limit { message, .. }) => {
                vec![format!("Limit: {message}")]
            }
            Some(other) => vec![format!("{other:?}")],
            None => error
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.clone())
                .collect(),
        },
    }
}

/// Whether `errors` is the one error `expected` (or, for a type's text the
/// checker shortens, starts with it).
fn is_only(errors: &[String], expected: &str) -> bool {
    matches!(errors, [only] if only.starts_with(expected))
}

const TYPED_HEIGHT: &str =
    "Limit: lowered expression nesting exceeds the compiler limit of 1024 levels";
const TYPE_NODES: &str = "Limit: type is larger than the compiler limit of 65536 parts";
const TYPE_DEPTH: &str = "Limit: type nesting exceeds the compiler limit of 512 levels";
const TOO_DEEP: &str = "this compiler cannot lower a type nested more than 100 levels deep, which the type checker does not relate to the runtime's typed AST yet";

#[test]
fn at_each_bound_our_tree_runs_and_past_it_ours_is_the_limit() {
    let arity = ours::compiler_limits::checked_closure_arity(256)
        .expect_err("256 parameters are past the closure ABI")
        .to_string();
    // The checker's text of the type, which it shortens.
    let wide_type = "this compiler cannot lower the type `(p0: number, p1: number, p2: number";
    let limits: [Limit<'_>; 11] = [
        ("typed height, left-deep", left_chain, 1022, TYPED_HEIGHT),
        (
            "typed height, right-nested",
            right_nested,
            1021,
            TYPED_HEIGHT,
        ),
        (
            "typed height, a callee",
            nested_closure_call,
            1020,
            TYPED_HEIGHT,
        ),
        ("typed height, a global", global_chain, 1023, TYPED_HEIGHT),
        (
            "typed height, a compound assignment",
            nested_compound_assignment,
            1020,
            TYPED_HEIGHT,
        ),
        ("type nodes, shared", typeof_chain, 9, TYPE_NODES),
        ("type nodes, exactly", exact_type_nodes, 253, TYPE_NODES),
        (
            "the relation's depth",
            returned_function_types,
            98,
            TOO_DEEP,
        ),
        ("type depth", returned_function_types, 511, TYPE_DEPTH),
        ("closure arity", wide_function, 255, &arity),
        (
            "closure arity of a type",
            wide_function_type,
            255,
            wide_type,
        ),
    ];
    let failures = on_big_stack(move || {
        let runtime = Runtime::new();
        let dependencies = dependencies();
        let mut failures = Vec::new();
        for (name, shape, bound, past) in limits {
            // At 511 the type is refused (deeper than the relation relates):
            // what runs at the depth bound is the relation's bound.
            if bound != 511 {
                let source = shape(bound);
                match run_ours(&source, "limit.ts", &runtime, &dependencies) {
                    Ok(output)
                        if Some(output.value.as_deref().unwrap_or(""))
                            == source
                                .lines()
                                .next()
                                .and_then(|line| line.strip_prefix("// result: ")) => {}
                    other => failures.push(format!(
                        "{name} at {bound}: {}",
                        format!("{other:?}").chars().take(600).collect::<String>()
                    )),
                }
            } else if !is_only(&refused(&shape(bound)), TOO_DEEP) {
                failures.push(format!("{name} at {bound}: {:?}", refused(&shape(bound))));
            }
            let beyond = refused(&shape(bound + 1));
            if !is_only(&beyond, past) {
                failures.push(format!(
                    "{name} at {}: {}",
                    bound + 1,
                    format!("{beyond:?}").chars().take(600).collect::<String>()
                ));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
