//! The first lowering through the API (INT-004, D-154 to D-157, D-167): a
//! script of the subset lowers to a typed AST with the contract's mangled
//! names, kinds and side tables, its types the checker's and its spans the
//! syntax tree's (the parity crate runs such trees through upstream's back
//! end, `submilli-tsc-contract-parity/tests/lowering.rs`); every construct
//! outside the subset is one STC0025 error at the construct, with the
//! others still reported (a read the checker narrowed is a narrowed read
//! since INT-006, `tests/lowering_narrowing.rs`); a tree past the
//! back end's height and a type past its limits are limits, a recursive
//! type a refusal, never a crash.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write;

use common::{typecheck_checked, typecheck_to_typed_ast};
use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::typed_ast::{GlobalKind, TypedExprKind, TypedStmtKind};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{BinOp, Diagnostic, FileId, MangledName, Severity, Span, Type, TypedAst};

const FILE: FileId = FileId(4);

const HELP: &str = "the program type checks, but it cannot be compiled to run until the lowering supports this construct";

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    typed_ast
}

/// The diagnostics of `source`, which must not compile: an error among
/// them, with the whole tree (INT-026).
fn refused(source: &str) -> Vec<Diagnostic> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    );
    diagnostics
}

/// The STC0025 error of `construct` at the first `needle` of `source`.
fn not_lowered(source: &str, needle: &str, construct: &str) -> Diagnostic {
    let start = u32::try_from(source.find(needle).expect("the needle")).unwrap();
    let end = start + u32::try_from(needle.len()).unwrap();
    Diagnostic {
        severity: Severity::Error,
        span: Span::new(FILE, start, end).unwrap(),
        message: format!("this compiler cannot lower {construct} to the runtime's typed AST yet"),
        help: vec![HELP.to_string()],
        notes: Vec::new(),
    }
}

/// `expected`, the STC0025 error of a type that holds a `symbol`, with the
/// help of the feature `symbols` and the note of its row (INT-461).
fn of_symbol(expected: Diagnostic) -> Diagnostic {
    let expected = common::with_runtime_note(expected, "symbols", "symbols");
    common::with_note(expected, common::OF_SYMBOL)
}

/// The STC0025 error of an object literal's accessor at the first
/// `needle` of `source`, which the feature `object-accessors` lets through
/// (every feature is on here) and the runtime does not run (D-859).
fn accessor_refused(source: &str, needle: &str) -> Diagnostic {
    common::with_runtime_note(
        not_lowered(source, needle, "a `GetAccessor`"),
        "accessors of object literals",
        "object-accessors",
    )
}

fn mangled(name: &str) -> MangledName {
    submilli_front_end::mangle::package_symbol("main", name)
}

#[test]
fn a_script_of_the_subset_lowers_with_mangled_names_and_side_tables() {
    let source = "let count = 0;\nconst limit: number = 3;\nfunction bump(by: number): void {\n  count = count + by;\n}\nfunction main(): number {\n  while (count < limit) {\n    bump(1);\n  }\n  return count;\n}\n";
    let typed_ast = lowered(source);
    assert_eq!(typed_ast.package_name, "main");
    let names: Vec<_> = typed_ast
        .globals
        .iter()
        .map(|global| (global.mangled_name.clone(), global.kind, global.ty.clone()))
        .collect();
    assert_eq!(
        names,
        [
            (mangled("count"), GlobalKind::Let, Type::Number),
            (mangled("limit"), GlobalKind::Const, Type::Number),
        ]
    );
    // A `let` global is rebindable, a `const` one is not.
    assert_eq!(
        typed_ast
            .rebindable_globals
            .clone()
            .into_iter()
            .collect::<Vec<_>>(),
        [(mangled("count"), "count".to_string())]
    );
    let functions: Vec<_> = typed_ast
        .functions
        .iter()
        .map(|function| (function.mangled_name.clone(), function.return_type.clone()))
        .collect();
    assert_eq!(
        functions,
        [
            (mangled("bump"), Type::Void),
            (mangled("main"), Type::Number)
        ]
    );
    // The parameter's declared type, by its name's span.
    let by = u32::try_from(source.find("by:").unwrap()).unwrap();
    assert_eq!(
        typed_ast
            .authored_parameter_types
            .clone()
            .into_iter()
            .collect::<Vec<_>>(),
        [((FILE.0, by, by + 2), Type::Number)]
    );
    // Each global's initializer is an `AssignGlobal` of the top level, of
    // the type the checker gave it: a literal's own.
    let values: Vec<Type> = typed_ast
        .top_level_statements
        .iter()
        .map(|id| match &typed_ast.try_stmt(*id).unwrap().kind {
            TypedStmtKind::AssignGlobal { value, .. } => {
                typed_ast.try_expr(*value).unwrap().ty.clone()
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        values,
        [
            Type::NumberLiteral(LiteralF64(0.0)),
            Type::NumberLiteral(LiteralF64(3.0))
        ]
    );
    // Every type of an expression has its runtime test, and only those: a
    // function called by name is no expression.
    let tested: Vec<Type> = typed_ast.runtime_type_tests.keys().cloned().collect();
    let mut expected = vec![
        Type::Number,
        Type::NumberLiteral(LiteralF64(0.0)),
        Type::NumberLiteral(LiteralF64(1.0)),
        Type::NumberLiteral(LiteralF64(3.0)),
        Type::Boolean,
        Type::Void,
    ];
    expected.sort();
    let mut tested = tested;
    tested.sort();
    assert_eq!(tested, expected);
}

#[test]
fn calls_are_direct_for_functions_and_through_values_otherwise() {
    let source = "function add(a: number, b: number): number {\n  return a + b;\n}\nconst plus = add;\nfunction main(): number {\n  const f = add;\n  return add(1, 2) + f(3, 4) + plus(5, 6);\n}\n";
    let typed_ast = lowered(source);
    let mut kinds = Vec::new();
    for id in typed_ast.expr_ids().unwrap() {
        match &typed_ast.try_expr(id).unwrap().kind {
            TypedExprKind::Call { mangled, .. } => kinds.push(format!("Call {mangled}")),
            TypedExprKind::CallClosure { callee, .. } => {
                let callee = &typed_ast.try_expr(*callee).unwrap().kind;
                kinds.push(match callee {
                    TypedExprKind::LocalRef { ident, .. } => format!("CallClosure {}", ident.name),
                    TypedExprKind::GlobalRef { mangled, .. } => format!("CallClosure {mangled}"),
                    other => panic!("{other:?}"),
                });
            }
            TypedExprKind::FunctionRef { mangled, .. } => {
                kinds.push(format!("FunctionRef {mangled}"));
            }
            _ => {}
        }
    }
    kinds.sort();
    // The two reads of `add` as a value; `add(1, 2)` names it in its `Call`.
    assert_eq!(
        kinds,
        [
            "Call main#add",
            "CallClosure f",
            "CallClosure main#plus",
            "FunctionRef main#add",
            "FunctionRef main#add",
        ]
    );
}

#[test]
fn a_construct_outside_the_subset_is_an_error_at_it_and_the_rest_is_still_reported() {
    let source = "function main(): number {\n  let xs: number[] = [1];\n  class K {}\n  return (({ get v() { return \"a\"; } }).v).length;\n}\n";
    let diagnostics = refused(source);
    assert_eq!(
        diagnostics,
        [
            // (The array literal lowers since INT-019, a `for` since
            // INT-022, a `switch` since INT-055, a class of the top level
            // since INT-024.)
            common::with_runtime_note(
                not_lowered(
                    source,
                    "class K {}",
                    "the class `K` declared below the top level"
                ),
                "class expressions and nested classes",
                "nested-classes"
            ),
            accessor_refused(source, "get v() { return \"a\"; }"),
        ]
    );
}

#[test]
fn a_condition_lowers_and_a_read_it_narrows_is_a_narrowed_read() {
    // Conditions the pin's binder narrows on: they lower, and so does a
    // read below them, narrowed or not.
    for condition in [
        "n === 1",
        "1 !== n",
        "(n) === 1",
        "!(n === 2)",
        "b",
        "!b",
        "!!b",
        "b === c",
    ] {
        lowered(&format!(
            "function f(n: number, b: boolean, c: boolean): number {{\n  if ({condition}) {{\n    return 1;\n  }}\n  return 0;\n}}\nfunction g(n: number, b: boolean, c: boolean): number {{\n  while ({condition}) {{\n    break;\n  }}\n  return 0;\n}}\n"
        ));
    }
    // A read the condition leaves of the declared type lowers: `number` is
    // no union, so `n === 1` narrows it in its true branch only.
    lowered(
        "function f(n: number): number {\n  if (n === 1) {\n    return 1;\n  }\n  return n;\n}\n",
    );
    // A read the condition narrows: `n` is `1` there, `b` is `true`.
    for (condition, read, narrowed) in [
        ("n === 1", "n", Type::NumberLiteral(LiteralF64(1.0))),
        ("b", "b", Type::BooleanLiteral(true)),
        ("!(n !== 1)", "n", Type::NumberLiteral(LiteralF64(1.0))),
        ("!b", "b", Type::BooleanLiteral(false)),
    ] {
        let source = format!(
            "function f(n: number, b: boolean): number {{\n  if ({condition}) {{\n    const m = {read};\n  }}\n  return 0;\n}}\n"
        );
        assert_eq!(narrowed_reads(&lowered(&source)), [narrowed], "{condition}");
    }
}

#[test]
fn a_boolean_binding_lowers_narrowed_or_not() {
    // A parameter, a local of a function with a loop, a global assigned in
    // a function: each read has the declared `boolean`.
    lowered("function f(flag: boolean): boolean {\n  return flag;\n}\n");
    lowered(
        "function main(): number {\n  let done = false;\n  let n = 0;\n  while (!done) {\n    n = n + 1;\n    done = n === 3;\n  }\n  return n;\n}\n",
    );
    lowered("let done = false;\nfunction finish(): void {\n  done = true;\n}\n");
    // After an assignment, the pin narrows a `boolean` binding (a union of
    // `true` and `false`) to the value's type: that read is a narrowed
    // one (INT-006; `tests/lowering_narrowing.rs`).
    let typed_ast =
        lowered("function main(): boolean {\n  let b: boolean = true;\n  return b;\n}\n");
    assert_eq!(narrowed_reads(&typed_ast), [Type::BooleanLiteral(true)]);
    // A boolean value that no binding holds lowers.
    lowered("function f(n: number): boolean {\n  return !(n > 3) === n < 2;\n}\n");
}

#[test]
fn logical_operators_lower_on_booleans() {
    let typed_ast = lowered(
        "function f(a: boolean, b: boolean): boolean {\n  return a && b || !a && 1 < 2;\n}\n",
    );
    let operators: Vec<BinOp> = typed_ast
        .expr_ids()
        .unwrap()
        .filter_map(|id| match &typed_ast.try_expr(id).unwrap().kind {
            TypedExprKind::Binary { op, .. } => Some(*op),
            _ => None,
        })
        .collect();
    assert_eq!(operators, [BinOp::And, BinOp::Lt, BinOp::And, BinOp::Or]);
    // The right operand is checked under the left's truth: a read narrowed
    // there is a narrowed read.
    let typed_ast = lowered("function f(b: boolean): boolean {\n  return b && b;\n}\n");
    assert_eq!(narrowed_reads(&typed_ast), [Type::BooleanLiteral(true)]);
}

/// The types of the tree's narrowed reads, in the tree's order.
fn narrowed_reads(typed_ast: &TypedAst) -> Vec<Type> {
    typed_ast
        .expr_ids()
        .unwrap()
        .filter_map(|id| {
            let expression = typed_ast.try_expr(id).unwrap();
            matches!(expression.kind, TypedExprKind::Narrowed { .. }).then(|| expression.ty.clone())
        })
        .collect()
}

// Row `relation-depth` (O-121, D-176; PRF-004, D-906): where a type is
// related past the relation's 100 levels, the pin takes it as related, and
// `submilli` mode rejects it: `g` returning itself through 102 levels,
// TypeScript's unsound acceptance (through the back end `main` would return
// `"[object Function]1"` from a `number` function), is the row's error at
// the `return`; a function whose parameter is 100 levels deep, related to
// nothing past them, lowers (the parity crate's `limits.rs` runs a sound
// parameter type of 511 levels, the type-depth bound).
#[test]
fn a_type_deeper_than_the_relation_relates_is_rejected_where_it_is_related() {
    let arrows = |levels: usize| format!("{}number", "() => ".repeat(levels - 1));
    let mut source = format!(
        "function g(): {} {{\n  return g;\n}}\nfunction main(): number {{\n  const a1 = g();\n",
        arrows(102)
    );
    for i in 2..=102 {
        writeln!(source, "  const a{i} = a{}();", i - 1).unwrap();
    }
    source.push_str("  return a102 + 1;\n}\n");
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    // (At the `return`, where the pin reports a returned value's error.)
    let at = source.find("return g;").unwrap();
    assert_eq!(
        (
            diagnostics[0].span.start as usize,
            diagnostics[0].span.end as usize
        ),
        (at, at + "return".len())
    );
    assert!(
        diagnostics[0]
            .help
            .iter()
            .any(|help| help.starts_with("Excessive stack depth comparing types")),
        "{diagnostics:#?}"
    );
    let source = format!(
        "function f(g: {}): number {{\n  return 1;\n}}\nfunction h(): number {{\n  const k = f;\n  return 1;\n}}\n",
        arrows(100)
    );
    assert_eq!(lowered(&source).functions.len(), 2);
}

#[test]
fn a_fresh_type_past_the_type_depth_is_its_limit_at_its_annotation() {
    // Each function's type is new (its return type a literal of its own),
    // so the descent meets the depth limit with no copy of a lowered type.
    let mut source = String::new();
    for i in (1..=600).rev() {
        let previous = i - 1;
        writeln!(
            source,
            "function f{i}(a: typeof f{previous}): {i} {{\n  return {i};\n}}"
        )
        .unwrap();
    }
    source.push_str("function f0(a: number): string {\n  return \"a\";\n}\n");
    let failure = typecheck_checked(&source, FILE).unwrap_err();
    let Some(CompilerFailure::Limit { message, span, .. }) = failure.fatal else {
        panic!("{:?}", failure.fatal);
    };
    assert_eq!(
        message,
        "type nesting exceeds the compiler limit of 512 levels"
    );
    let at = source.find("typeof f599").unwrap();
    let span = span.unwrap();
    assert_eq!(
        (span.start as usize, span.end as usize),
        (at, at + "typeof f599".len())
    );
}

#[test]
fn a_refused_type_declaration_is_the_one_error_of_the_types_that_name_it() {
    // A script's own `type`, `interface` and `enum` lower (INT-016); one
    // the lowering cannot express is refused at its declaration, and a
    // type that names it, in an annotation or by inference, is no error of
    // its own.
    let names_it = "type A = I[];\nfunction f(x: I, y: A, z: I | null, w: Partial<I>): I {\n  const v = x;\n  return v;\n}\n";
    let source = format!("interface I {{\n  a: symbol;\n}}\n{names_it}");
    assert_eq!(
        refused(&source),
        [of_symbol(not_lowered(
            &source,
            "symbol",
            "the type `symbol`"
        ))]
    );
    // A member of a written `any` is row `any-ban`'s error at the keyword
    // (PRF-015), which roots the declaration's type as the refusal did:
    // the types that name it are no error of their own either.
    let source = format!("interface I {{\n  a: any;\n}}\n{names_it}");
    assert_eq!(
        refused(&source),
        [Diagnostic {
            message: "The type 'any' is excluded from this language profile.".to_string(),
            help: vec![
                "write the type the value holds: a concrete type, an interface, or `unknown`, which is narrowed before it is used".to_string(),
                "where the type is not known, write: `unknown`".to_string()
            ],
            ..not_lowered(&source, "any", "the type `any`")
        }]
    );
    // A type declared in a block is refused there.
    let source = "function f(): number {\n  interface B {\n    new (): number;\n  }\n  const n: B | null = null;\n  return 1;\n}\n";
    assert_eq!(
        refused(source),
        [common::with_runtime_note(
            not_lowered(source, "new (): number;", "a `ConstructSignature`"),
            "construct signatures and classes read as values",
            "class-values"
        )]
    );
}

#[test]
fn a_tree_taller_than_the_back_ends_is_its_limit() {
    // `function` body > `return` > a chain of `k - 1` additions and a
    // literal: k + 2 levels of the typed tree, at most 1,024
    // (`MAX_TYPED_HEIGHT`, which the back end checks).
    let at = |terms: usize| {
        format!(
            "function main(): number {{\n  return {};\n}}\n",
            vec!["1"; terms].join(" + ")
        )
    };
    lowered(&at(1022));
    for terms in [1023, 3000] {
        let failure = typecheck_checked(&at(terms), FILE).unwrap_err();
        assert!(failure.diagnostics.is_empty());
        let Some(CompilerFailure::Limit { stage, message, .. }) = failure.fatal else {
            panic!("{failure:?}");
        };
        assert_eq!(stage, CompilerStage::Infer);
        assert_eq!(
            message,
            "lowered expression nesting exceeds the compiler limit of 1024 levels"
        );
    }
    // Parentheses are no level; nested 2,000 deep (below the parser's
    // nesting limit), they are walked without recursion.
    let source = format!(
        "function main(): number {{\n  return {}1{};\n}}\n",
        "(".repeat(2000),
        ")".repeat(2000)
    );
    lowered(&source);
    // Each kind of level counts: statements, a wrapped body, an `else if`, a
    // callee, a top-level global's `AssignGlobal`.
    let global_chain =
        |terms: usize| format!("let x: number = {};\n", vec!["1"; terms].join(" + "));
    // The `AssignGlobal`, `terms - 1` additions and a literal.
    lowered(&global_chain(1023));
    assert_eq!(
        limit_of(&global_chain(1024)).0,
        "lowered expression nesting exceeds the compiler limit of 1024 levels"
    );
    let closure_calls = |levels: usize| {
        format!(
            "function h(): number {{\n  return 7;\n}}\nfunction main(): number {{\n  const g = h;\n  return {}g(){};\n}}\n",
            "0 + (".repeat(levels),
            ")".repeat(levels)
        )
    };
    // The body, `return`, the additions, the call and its callee.
    lowered(&closure_calls(1020));
    assert_eq!(
        limit_of(&closure_calls(1021)).0,
        "lowered expression nesting exceeds the compiler limit of 1024 levels"
    );
    let nested = |levels: usize| {
        format!(
            "function main(): number {{\n  {}return 1;\n  return 0;\n}}\n",
            "if (1 < 2) ".repeat(levels)
        )
    };
    // The body, then two levels an `if` (its wrapped block), and `return 1`
    // with its literal.
    lowered(&nested(510));
    assert_eq!(
        limit_of(&nested(511)).0,
        "lowered expression nesting exceeds the compiler limit of 1024 levels"
    );
    let else_ifs = |levels: usize| {
        format!(
            "function main(): number {{\n  if (1 > 2) {{\n    return 0;\n  }}{} else {{\n    return 1;\n  }}\n}}\n",
            " else if (1 > 2) { return 0; }".repeat(levels)
        )
    };
    // The body, the `if` and each `else if`, the last block, `return 1` and
    // its literal.
    lowered(&else_ifs(1019));
    assert_eq!(
        limit_of(&else_ifs(1020)).0,
        "lowered expression nesting exceeds the compiler limit of 1024 levels"
    );
}

/// The limit `source` fails with, and how long it took.
fn limit_of(source: &str) -> (String, std::time::Duration) {
    let started = std::time::Instant::now();
    let failure = typecheck_checked(source, FILE).unwrap_err();
    let elapsed = started.elapsed();
    match failure.fatal {
        Some(CompilerFailure::Limit { message, .. }) => (message, elapsed),
        other => panic!("{other:?} {:?}", failure.diagnostics),
    }
}

#[test]
fn a_type_the_checker_shares_is_copied_within_the_type_limits() {
    // Each function takes two parameters of the previous one's type, which
    // the checker shares and the lowering copies: it doubles each level.
    let mut source = "function f0(a: number): number {\n  return a;\n}\n".to_string();
    for i in 1..=16 {
        let previous = i - 1;
        write!(source,
            "function f{i}(a: typeof f{previous}, b: typeof f{previous}): typeof f{previous} {{\n  return a;\n}}\n"
        ).unwrap();
    }
    let (message, elapsed) = limit_of(&source);
    assert_eq!(
        message,
        "type is larger than the compiler limit of 65536 parts"
    );
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
    // The same through aliases the script declares (INT-016): each alias
    // is written out with the type it names (`Type::Alias`), so the type
    // doubles at each level, to the same limit.
    let mut source = "type T0 = number;\n".to_string();
    for i in 1..=16 {
        let previous = i - 1;
        writeln!(
            source,
            "type T{i} = (a: T{previous}, b: T{previous}) => T{previous};"
        )
        .unwrap();
    }
    source.push_str("function f(x: T16): void {}\n");
    let (message, elapsed) = limit_of(&source);
    assert_eq!(
        message,
        "type is larger than the compiler limit of 65536 parts"
    );
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
}

/// `f0` to `f{levels}`, each of two parameters of the previous one's type:
/// `typeof f{levels}` has `5 * 2^levels - 2` parts.
fn doubling_functions(levels: usize) -> String {
    let mut source = "function f0(a: number): number {\n  return a;\n}\n".to_string();
    for i in 1..=levels {
        let previous = i - 1;
        writeln!(
            source,
            "function f{i}(a: typeof f{previous}, b: typeof f{previous}): number {{\n  return 1;\n}}"
        )
        .unwrap();
    }
    source
}

#[test]
fn copies_of_a_large_type_lower() {
    // 200 locals of a type of 1,278 parts.
    let mut source = doubling_functions(8);
    source.push_str("function main(): number {\n");
    for i in 0..200 {
        writeln!(source, "  const g{i} = f8;").unwrap();
    }
    source.push_str("  return 1;\n}\n");
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
}

#[test]
fn a_type_past_the_type_depth_through_a_lowered_one_is_its_limit() {
    // `typeof h` is lowered once, about 300 levels deep (a chain of
    // `typeof`), then met again at the root of each longer chain: the
    // copy's depth counts where it is placed.
    let mut source = "function f0(a: number): number {\n  return a;\n}\n".to_string();
    for i in 1..=300 {
        let previous = i - 1;
        writeln!(
            source,
            "function f{i}(a: typeof f{previous}): number {{\n  return 1;\n}}"
        )
        .unwrap();
    }
    source.push_str("function h(x: typeof f300): void {}\n");
    source.push_str("function g0(a: typeof h): void {}\n");
    for i in 1..=220 {
        let previous = i - 1;
        writeln!(source, "function g{i}(a: typeof g{previous}): void {{}}").unwrap();
    }
    let (message, _) = limit_of(&source);
    assert_eq!(
        message,
        "type nesting exceeds the compiler limit of 512 levels"
    );
}

#[test]
fn a_long_run_of_trivia_before_a_long_chain_is_read_once() {
    // Every node of a left-deep chain starts where the chain does, after
    // the trivia; each would rescan it.
    let source = format!(
        "let a = 1;\nlet x = /*{}*/ {};\n",
        " ".repeat(4 << 20),
        vec!["a"; 4000].join(" + ")
    );
    let started = std::time::Instant::now();
    let (message, _) = limit_of(&source);
    assert_eq!(
        message,
        "lowered expression nesting exceeds the compiler limit of 1024 levels"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_long_run_of_trivia_before_a_lowered_chain_is_read_once() {
    // Below the limits, the lowering walks the chain: each node's span
    // starts after the 16 MB of trivia, read once (the token-start memo).
    let source = format!(
        "let a = 1;\nlet x = /*{}*/ {};\nfunction main(): number {{\n  return x;\n}}\n",
        " ".repeat(16 << 20),
        vec!["a"; 250].join(" + ")
    );
    let started = std::time::Instant::now();
    lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_statements_span_is_its_nodes() {
    // From its first token to its end, a `;` included where it is written;
    // each declarator of a list is its own statement, of its own span.
    let source = "function main(): number {\n  let x = 1\n  x = 2 ;\n  const a = 1, b = 2;\n  return x\n  ;\n}\n";
    let typed_ast = lowered(source);
    let spans: Vec<&str> = typed_ast
        .stmt_ids()
        .unwrap()
        .filter_map(|id| {
            let statement = typed_ast.try_stmt(id).unwrap();
            (!matches!(statement.kind, TypedStmtKind::Block(_)))
                .then(|| &source[statement.span.start as usize..statement.span.end as usize])
        })
        .collect();
    assert_eq!(
        spans,
        ["x = 1", "x = 2 ;", "a = 1", "b = 2", "return x\n  ;"]
    );
}

#[test]
fn a_function_of_any_number_of_parameters_is_lowered() {
    // TypeScript bounds no function's parameters: 256 lower as 255 do,
    // in a function and in a function type. (The back end's closure ABI
    // has 255 slots, and its codegen rejects such a function read as a
    // value and such a type: row `closure-arity`, parity scripts 105 to
    // 107.)
    let parameters = |count: usize| {
        (0..count)
            .map(|i| format!("p{i}: number"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    for count in [255, 256] {
        let typed_ast = lowered(&format!(
            "function f({}): number {{\n  return 1;\n}}\nfunction h(g: ({}) => number): number {{\n  return 1;\n}}\n",
            parameters(count),
            parameters(count)
        ));
        let [f, h] = typed_ast.functions.as_slice() else {
            panic!("{:#?}", typed_ast.functions.len());
        };
        assert_eq!(f.params.len(), count);
        let Type::Function { params, .. } = &h.params[0].ty else {
            panic!("{:#?}", h.params[0].ty);
        };
        assert_eq!(params.len(), count);
    }
}

#[test]
fn a_function_type_with_more_than_one_call_signature_is_refused() {
    // Through a type literal, which no parser rejects: each member beside
    // the call signature, or a second one, is outside a function type, and
    // a type that is called is no object type.
    for (members, text) in [
        ("(): void; p: number", "{ (): void; p: number; }"),
        (
            "(): void; [k: string]: number",
            "{ (): void; [k: string]: number; }",
        ),
        ("(): void; new (): object", "{ (): void; new (): object; }"),
    ] {
        let annotation = format!("{{ {members} }}");
        let source = format!("function f(g: {annotation}): number {{\n  return 1;\n}}\n");
        let mut expected = not_lowered(&source, &annotation, &format!("the type `{text}`"));
        // Members beside the signature: STC0054's repair of the interface.
        if !members.contains("new") {
            expected
                .notes
                .push((expected.span, common::OF_FUNCTION_WITH_MEMBERS.to_string()));
        }
        // A construct signature the feature lets through notes the runtime.
        let expected = if members.contains("new") {
            common::with_note(
                common::with_runtime_note(
                    expected,
                    "construct signatures and classes read as values",
                    "class-values",
                ),
                common::OF_CLASS_VALUE,
            )
        } else {
            expected
        };
        assert_eq!(refused(&source), [expected], "{members}");
    }
    // Two call signatures alone: row `overloads`'s (O-48; the runtime's
    // support, EXT-001).
    let source = "function f(g: { (): void; (x: number): void }): number {\n  return 1;\n}\n";
    let found = refused(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].message,
        "this compiler cannot lower the type `{ (): void; (x: number): void; }` to the runtime's typed AST yet"
    );
    assert!(
        found[0].notes[0].1.contains("row `overloads`"),
        "{found:#?}"
    );
}

#[test]
fn values_of_two_function_types_compare() {
    // The pin checks that the sides are comparable.
    lowered(
        "function f(): number {\n  return 1;\n}\nfunction g(x: number): number {\n  return x;\n}\nfunction main(): boolean {\n  const a = f;\n  const b = g;\n  return a === b;\n}\n",
    );
}

#[test]
fn an_assignment_of_a_narrower_value_lowers() {
    // The pin narrows a binding of a type that is no union by nothing.
    lowered(
        "function f(p: 1): number {\n  let v = 0;\n  v = p;\n  v = 1;\n  v = (2);\n  v = -3;\n  return v;\n}\n",
    );
}

#[test]
fn every_expression_has_the_type_the_checker_gave_it() {
    // Literals have their literal types wherever they are (the pin's fresh
    // literal types), `+1` and `-1` too; a declaration has its declared
    // type.
    let typed_ast = lowered(
        "function g(n: number): number {\n  return n;\n}\nfunction main(): boolean {\n  let x = g(+1);\n  x = -2;\n  return true;\n}\n",
    );
    let types: Vec<(String, Type)> = typed_ast
        .expr_ids()
        .unwrap()
        .map(|id| {
            let expr = typed_ast.try_expr(id).unwrap();
            let kind = format!("{:?}", expr.kind);
            (
                kind.split([' ', '(', '{']).next().unwrap().to_string(),
                expr.ty.clone(),
            )
        })
        .collect();
    let one = Type::NumberLiteral(LiteralF64(1.0));
    assert_eq!(
        types,
        [
            ("LocalRef".to_string(), Type::Number),
            ("Number".to_string(), one.clone()),
            ("Unary".to_string(), one),
            ("Call".to_string(), Type::Number),
            ("Number".to_string(), Type::NumberLiteral(LiteralF64(2.0))),
            ("Unary".to_string(), Type::NumberLiteral(LiteralF64(-2.0))),
            ("Boolean".to_string(), Type::BooleanLiteral(true)),
        ]
    );
    let lets: Vec<Type> = typed_ast
        .stmt_ids()
        .unwrap()
        .filter_map(|id| match &typed_ast.try_stmt(id).unwrap().kind {
            TypedStmtKind::Let { ty, .. } => Some(ty.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(lets, [Type::Number]);
}

/// One program per refusal guard, each of which type checks: the source,
/// the refused construct's text and its phrase (an empty needle: the
/// program lowers).
const GUARDS: [(&str, &str, &str); 56] = [
    // An inferred return type of a generic function type, or that holds
    // one inside it, lowers (INT-038, INT-049).
    (
        "function h<T>(x: T): T {\n  return x;\n}\nfunction g() {\n  return [h];\n}\n",
        "",
        "",
    ),
    (
        "function h<T>(x: T): T {\n  return x;\n}\nfunction g() {\n  return h;\n}\n",
        "",
        "",
    ),
    // `%` and `%=` lower: the runtime's remainder (row
    // `remainder-operator`, D-172); the other compound operators, and an
    // assignment as an expression, since INT-020.
    (
        "function f(n: number): number {\n  n %= 3;\n  return n % 2;\n}\n",
        "",
        "",
    ),
    (
        "function f(n: number): number {\n  n += 1;\n  return n;\n}\n",
        "",
        "",
    ),
    (
        "function f(n: number): number {\n  return n %= 2;\n}\n",
        "",
        "",
    ),
    // A doc lowers with it (INT-118, `tests/lowering_docs.rs`).
    ("/** The count. */\nconst x = 1;\n", "", ""),
    (
        "function f(n: number): number {\n  return n ** 2 >> 1 >>> 0 << 1 ^ 1 | 0 & 3;\n}\n",
        "",
        "",
    ),
    // `&&` and `!` take a value of any type (INT-006).
    ("function f(): number {\n  return 1 && 2;\n}\n", "", ""),
    (
        "function f(b: boolean): boolean {\n  return b || 1 < 2;\n}\n",
        "",
        "",
    ),
    (
        "function f(g: { (x: number): number }): number {\n  return g(1);\n}\n",
        "",
        "",
    ),
    ("function f(): number {\n  return +1;\n}\n", "", ""),
    // `==` lowers as `===` (row `loose-eq-as-strict`, PRF-003).
    ("function f(): boolean {\n  return 1 == 1;\n}\n", "", ""),
    (
        "function f(): string {\n  return \"a\" + \"b\";\n}\n",
        "",
        "",
    ),
    (
        "function f(n: number, s: string): string {\n  return n + s;\n}\n",
        "",
        "",
    ),
    (
        "function f(n: number, s: string): string {\n  return s + n;\n}\n",
        "",
        "",
    ),
    (
        // (Of two kinds, `number | string` and `string`, row
        // `relational-same-type`'s error, PRF-003.)
        "function f(u: \"a\" | \"b\", s: string): boolean {\n  return u < s;\n}\n",
        "",
        "",
    ),
    (
        "function f(): boolean {\n  return 1 < 2 === 3 < 4;\n}\n",
        "",
        "",
    ),
    ("function f(): boolean {\n  return !1;\n}\n", "", ""),
    // (`-` of a string is row `unary-numeric`'s error, PRF-003.)
    (
        "function f(): number | bigint {\n  return -(1 as number | bigint);\n}\n",
        "",
        "",
    ),
    ("function f(): number {\n  return ~\"3\";\n}\n", "", ""),
    // A defaulted, an optional and a rest parameter (INT-037,
    // `tests/lowering_parameters.rs`); a rest parameter of a tuple's type
    // holds the tuple of the arguments (INT-044, `tests/lowering_spread_arguments.rs`).
    (
        "function f(a: number = 1): number {\n  return a;\n}\n",
        "",
        "",
    ),
    ("function f(a?: number): number {\n  return 1;\n}\n", "", ""),
    (
        "function f(...a: number[]): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    (
        "function f(...a: [number, string]): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    // A rest parameter of a type parameter's type holds the array or the
    // tuple the call instantiates it with (INT-050,
    // `tests/lowering_spread_arguments.rs`).
    (
        "function f<T extends unknown[]>(...a: T): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    // (A `this` parameter is O-60's refusal, with its repair note: INT-039,
    // `tests/lowering_methods.rs`.)
    // (A `var` is the gate's, row `var`: below.)
    // A `let` without an initializer lowers (INT-022), and a pattern
    // (INT-057), a computed key in it too (INT-060), a default in an array
    // pattern of a `Set` and an object rest beside a computed key of no
    // literal type (INT-061), and a computed key's assertion (INT-023).
    (
        "function f(): number {\n  let x: number;\n  x = 1;\n  return x;\n}\n",
        "",
        "",
    ),
    (
        "function f(): number {\n  let [x] = [1];\n  return 1;\n}\n",
        "",
        "",
    ),
    (
        "function f(): number {\n  const k = \"a\";\n  const { [k]: x } = { a: 1 };\n  return x;\n}\n",
        "",
        "",
    ),
    (
        "function f(s: Set<number>): number {\n  const [x = 1] = s;\n  return x;\n}\n",
        "",
        "",
    ),
    (
        "function f(o: { a: number; [n: number]: number }, k: number): number {\n  const { [k as number]: x, ...r } = o;\n  return x;\n}\n",
        "",
        "",
    ),
    // A script's `export` of a declaration (INT-025).
    ("export function f(): number {\n  return 1;\n}\n", "", ""),
    // An optional call of a function that is never absent is the call
    // (INT-062).
    (
        "function g(n: number): number {\n  return n;\n}\nfunction f(): number {\n  return g?.(1);\n}\n",
        "",
        "",
    ),
    // A generic function lowers (INT-014), also one whose type parameter
    // has a default or the `const` modifier: both are the checker's.
    ("function g<T>(n: T): T {\n  return n;\n}\n", "", ""),
    (
        "function g<T = number>(n: T): T {\n  return n;\n}\n",
        "",
        "",
    ),
    ("function g<const T>(n: T): T {\n  return n;\n}\n", "", ""),
    // A script's enum lowers (INT-016).
    (
        "enum E {\n  A,\n}\nfunction f(e: E): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    // A value of the global scope is read (INT-014); a namespace is not a
    // value (`lowering_global_scope`'s
    // `a_namespace_read_as_a_value_is_refused_with_its_owner`).
    ("function f(): number {\n  return NaN;\n}\n", "", ""),
    // A function's `length` is the prelude's `Function`'s (INT-053).
    (
        "function f(): number {\n  return 1;\n}\nfunction g(): number {\n  return f.length;\n}\n",
        "",
        "",
    ),
    (
        "function f(a: number): number;\nfunction f(a: number): number {\n  return a;\n}\n",
        "function f(a: number): number;",
        "a `FunctionDeclaration`",
    ),
    // An empty pattern takes nothing apart (INT-057).
    ("function f({}: number): number {\n  return 1;\n}\n", "", ""),
    // A script's `export` of a declaration (INT-025).
    ("export const x = 1;\n", "", ""),
    // A script's `export` of a declaration (INT-025).
    ("export let x = 1;\n", "", ""),
    ("const {} = 1;\n", "", ""),
    (
        "function f(): number {\n  const {} = 1;\n  return 1;\n}\n",
        "",
        "",
    ),
    // A `let` of a block at the top level is a local of the top level's
    // frame (INT-021).
    ("{\n  let x = 1;\n}\n", "", ""),
    (
        "function f(n: number): number {\n  ++n;\n  return n;\n}\n",
        "",
        "",
    ),
    (
        "function f(n: number): number {\n  --n;\n  return n;\n}\n",
        "",
        "",
    ),
    // (`true < false` is row `relational-same-type`'s error, PRF-003.)
    (
        "function f(): boolean {\n  return \"a\" < \"b\";\n}\n",
        "",
        "",
    ),
    // A type guard's function type lowers with its predicate (INT-005),
    // an assertion's with its kind (CD-012, INT-036).
    (
        "function f(g: (x: number) => x is 1): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    (
        "function f(g: (x: unknown) => asserts x is 1): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    (
        "function f(g: (x: unknown) => asserts x): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    // A parameter of a generic function type lowers (INT-038), and one of
    // a type that holds one inside it (INT-049).
    (
        "function f(g: <T>(x: number) => number): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    (
        "function f(g: (<T>(x: number) => number)[]): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    // A callee in parentheses is the callee (INT-021).
    (
        "function g(n: number): number {\n  return n;\n}\nfunction f(): number {\n  return (g)(1);\n}\n",
        "",
        "",
    ),
    // A bigint literal type lowers (INT-005); a symbol's is behind a flag.
    ("function f(a: 1n): number {\n  return 1;\n}\n", "", ""),
    (
        "function f(a: symbol): number {\n  return 1;\n}\n",
        "symbol",
        "the type `symbol`",
    ),
];

#[test]
fn each_construct_outside_the_subset_is_refused_at_its_guard() {
    // One program per guard; each type checks.
    for (source, needle, construct) in GUARDS {
        if needle.is_empty() {
            // Beside a guard: the numbers' operators, `boolean === boolean`,
            // `||` of booleans, a call signature in a type literal, `+1`;
            // since INT-020 the compound assignments, updates, `+` with a
            // string, `-` of a number or a bigint and `~` of any value,
            // and comparisons of two values of one kind (PRF-003's rows
            // reject the others); since PRF-003 `==`.
            lowered(source);
            continue;
        }
        let diagnostics = refused(source);
        // A construct a Cargo feature lets through (every feature is on
        // here) notes that the runtime does not run it (D-859).
        let expected = not_lowered(source, needle, construct);
        let expected = match construct {
            "a `FunctionDeclaration`" => {
                common::with_runtime_note(expected, "overload signatures", "overloads")
            }
            "the type `symbol`" => of_symbol(expected),
            _ => expected,
        };
        assert_eq!(diagnostics[0], expected, "{source}");
    }
    // A member no type declares, read off a function, is the pin's TS2339,
    // under a suppression directive too (which hides nothing, row
    // `suppression-directives`): it covers the read, no field of a
    // function's.
    let source = "function f(): number {\n  return 1;\n}\nfunction g(): number {\n  // @ts-ignore\n  return f.size;\n}\n";
    let diagnostics = refused(source);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "Property 'size' does not exist on type '() => number'.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
        ]
    );
    // A `var` is the gate's one error (row `var`, PRF-001), the
    // lowering's refusal of its statement dropped (D-859).
    for source in [
        "var x = 1;\n",
        "function f(): number {\n  var x = 1;\n  return 1;\n}\n",
    ] {
        let diagnostics = refused(source);
        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            messages,
            ["'var' declarations are excluded from this language profile."],
            "{source}"
        );
    }
    // An enum-typed parameter of an enum the lowering cannot express: the
    // enum's member is refused, and the parameter's type, which names the
    // enum, is no error of its own.
    let source = "enum E {\n  A = \"a\".length,\n}\nfunction f(e: E): number {\n  return 1;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(
            source,
            "A = \"a\".length",
            "the enum member `E.A` computed at run time"
        )]
    );
}

#[test]
fn a_refused_declaration_is_the_one_error_of_its_reads() {
    let source = "const s = ({ get v() { return \"a\"; } }).v;\nfunction main(): string {\n  const t = s;\n  return s;\n}\n";
    assert_eq!(
        refused(source),
        [accessor_refused(source, "get v() { return \"a\"; }")]
    );
    let source = "function main(): number {\n  let [x] = [({ get v() { return 1; } }).v];\n  x = 1;\n  return x;\n}\n";
    assert_eq!(
        refused(source),
        [accessor_refused(source, "get v() { return 1; }")]
    );
    // An assignment's target is lowered before its value, so a refused
    // target is the one error, whatever the value holds (`=` and `%=`).
    for assignment in [
        "x = ({ get v() { return 2; } }).v;",
        "x %= ({ get v() { return 2; } }).v;",
    ] {
        let source = format!(
            "function main(): number {{\n  let x: number = ({{ get v() {{ return 1; }} }}).v;\n  {assignment}\n  return x;\n}}\n"
        );
        assert_eq!(
            refused(&source),
            [accessor_refused(&source, "get v() { return 1; }")],
            "{assignment}"
        );
    }
}

#[test]
fn a_call_of_a_refused_function_is_no_second_error() {
    // A function whose signature has a type outside the subset is one
    // error, at the type: a call of it is no second one, with explicit
    // type arguments or without, generic or not (I-113).
    for source in [
        "function f<T>(a: T, s: symbol | undefined): T {\n  return a;\n}\nconst x = f<string>(\"a\", undefined);\n",
        "function f<T>(a: T, s: symbol | undefined): T {\n  return a;\n}\nconst x = f(\"a\", undefined);\n",
        "function f(a: string, s: symbol | undefined): string {\n  return a;\n}\nconst x = f(\"a\", undefined);\n",
        // Passed to a generic function, whose type argument is inferred
        // from it.
        "function f(s: symbol | undefined): string {\n  return \"x\";\n}\nfunction id<T>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  const g = id(f);\n  return 0;\n}\n",
    ] {
        assert_eq!(
            refused(source),
            [of_symbol(not_lowered(
                source,
                "symbol | undefined",
                "the type `symbol | undefined`"
            ))],
            "{source}"
        );
    }
}

#[test]
fn a_refused_destructuring_is_the_one_error_of_its_names_reads() {
    // Each name a refused pattern declares, nested ones too, is read
    // without a new error: a pattern whose initializer is refused, and
    // one whose element is (a method read as a value, kept: INT-054,
    // D-382), whose other names are refused with it.
    let source = "function main(): number {\n  const [a, b] = [({ get v() { return 1; } }).v, 2];\n  const { length, at: { length: arity } } = \"abc\";\n  const c = a + length;\n  return a + b + arity;\n}\n";
    assert_eq!(
        refused(source),
        [
            accessor_refused(source, "get v() { return 1; }"),
            Diagnostic {
                notes: vec![(
                    not_lowered(source, "at: { length: arity }", "").span,
                    "JavaScript's pattern takes `at` off its value unbound: a call of it runs the built-in on the receiver the call gives (with none, on `undefined`, where most built-ins throw `TypeError`), which the runtime's typed AST has no form for yet (the operator's decision on CD-020, owner EXT-001); call the method on the value where it is used".to_string()
                )],
                ..not_lowered(
                    source,
                    "at: { length: arity }",
                    "the method `at` of a value of the type `\"abc\"` read as a value"
                )
            },
        ]
    );
    // At the top level too.
    let source =
        "const [x] = [({ get v() { return 1; } }).v];\nfunction main(): number {\n  return x;\n}\n";
    assert_eq!(
        refused(source),
        [accessor_refused(source, "get v() { return 1; }")]
    );
}

#[test]
fn a_call_or_copy_of_a_refused_declaration_is_no_new_error() {
    let source = "function g(k: number, { [({ get v() { return k; } }).v]: n, ...r }: { a: number; [n: number]: number }): number {\n  return 1;\n}\nfunction main(): number {\n  return g(0, { a: 1 });\n}\n";
    assert_eq!(
        refused(source),
        [accessor_refused(source, "get v() { return k; }")]
    );
    let source = "const a = ({ get v() { return [1]; } }).v;\nconst b = a;\nfunction main(): number {\n  const c = a;\n  return 1;\n}\n";
    assert_eq!(
        refused(source),
        [accessor_refused(source, "get v() { return [1]; }")]
    );
}

#[test]
fn an_import_that_binds_nothing_imports_its_package() {
    // An import of a package lowers (INT-014; `tests/lowering_global_scope.rs`),
    // a side-effect import too: the package is among the tree's imported
    // packages. `import {} from`, whose empty list TypeScript's import
    // elision drops with the statement (`importelision.go`), loads nothing
    // (INT-025, D-447). A refused import of a relative module, whose
    // bindings are then no new error, is a package test's
    // (`typechecker::infer::tests`).
    for (import, loads) in [
        ("import \"submilli:uuid\";", true),
        ("import {} from \"submilli:uuid\";", false),
    ] {
        let source = format!("{import}\nfunction main(): number {{\n  return 1;\n}}\n");
        let typed_ast = lowered(&source);
        let expected: &[&str] = if loads { &["submilli:uuid"] } else { &[] };
        assert_eq!(
            typed_ast
                .imported_packages
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            expected,
            "{import}"
        );
        assert!(typed_ast.top_level_statements.is_empty(), "{import}");
    }
}

#[test]
fn a_function_whose_own_type_is_outside_the_subset_is_one_error_at_its_name() {
    // An expando: the signature's types lower, the function's own type
    // has a property, which O-84 rejects (INT-053, the repair in the
    // note); its reads and calls are no new error. (A `void` parameter,
    // which a call may leave out, lowers since INT-037:
    // `tests/lowering_parameters.rs`.)
    let source = "function k(): number {\n  return 1;\n}\nk.x = 1;\nfunction main(): number {\n  const a = k();\n  return k();\n}\n";
    // Row `function-expando`'s rule reports the write `k.x` (PRF-013,
    // STC0054), which is the root of the lowering's refusal of the
    // function with properties: one error.
    let diagnostics = refused(source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    let at = source.find("k.x").unwrap();
    assert_eq!(
        (
            diagnostics[0].span.start as usize,
            diagnostics[0].span.end as usize,
            diagnostics[0].message.as_str()
        ),
        (
            at,
            at + "k.x".len(),
            "Properties on functions are excluded from this language profile."
        ),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_refusal_in_one_branch_hides_none_in_another() {
    for source in [
        "function main(n: number): number {\n  if (n > 1) {\n    var x = 1;\n  } else {\n    var y = 2;\n  }\n  return 0;\n}\n",
        "function main(n: number): number {\n  if (n > 1) {\n    var x = 1;\n  } else if (n > 0) {\n    var y = 2;\n  }\n  return 0;\n}\n",
        "function main(n: number): number {\n  while (n === (({ get v() { return \"a\"; } }).v).length) {\n    var y = 2;\n  }\n  return 0;\n}\n",
    ] {
        assert_eq!(refused(source).len(), 2, "{source}");
    }
}

#[test]
fn a_negative_zero_literal_type_is_zeros() {
    // The contract's literal types compare by bits: `-0`'s type is `0`'s
    // (the pin's), so the two have one runtime test.
    let typed_ast = lowered("const z = -0;\nconst o = 0;\n");
    let types: Vec<u64> = typed_ast
        .globals
        .iter()
        .map(|global| match &global.ty {
            Type::NumberLiteral(LiteralF64(value)) => value.to_bits(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(types, [0, 0]);
}
