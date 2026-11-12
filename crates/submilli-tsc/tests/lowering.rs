//! The first lowering through the API (INT-004, D-154 to D-157, D-167): a
//! script of the subset lowers to a typed AST with the contract's mangled
//! names, kinds and side tables, its types the checker's and its spans the
//! syntax tree's (the parity crate runs such trees through upstream's back
//! end, `submilli-tsc-contract-parity/tests/lowering.rs`); every construct
//! outside the subset, and every read the checker narrowed, is one STC0025
//! error at the construct, with the others still reported; a tree past the
//! back end's height and a type past its limits are limits, a recursive
//! type a refusal, never a crash.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::fmt::Write;

use submilli_tsc::compile::{typecheck_checked, typecheck_to_typed_ast};
use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};
use submilli_tsc_contract::typed_ast::{GlobalKind, TypedExprKind, TypedStmtKind};
use submilli_tsc_contract::types::LiteralF64;
use submilli_tsc_contract::{
    BinOp, Diagnostic, FileId, MangledName, Severity, Span, Type, TypedAst,
};

const FILE: FileId = FileId(4);

const HELP: &str = "the program type checks, but it cannot be compiled to run until the lowering supports this construct";

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    typed_ast
}

/// The diagnostics of `source`, which must not lower.
fn refused(source: &str) -> Vec<Diagnostic> {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(typed_ast.functions.is_empty() && typed_ast.globals.is_empty());
    assert!(!diagnostics.is_empty());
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

fn mangled(name: &str) -> MangledName {
    submilli_tsc_contract::mangle::package_symbol("main", name)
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
    let source = "function main(): number {\n  let xs: number[] = [1];\n  for (let i = 0; i < 1; i = i + 1) {}\n  return `${1}`.length;\n}\nclass C {}\n";
    let diagnostics = refused(source);
    assert_eq!(
        diagnostics,
        [
            not_lowered(source, "[1]", "an `ArrayLiteralExpression`"),
            not_lowered(
                source,
                "for (let i = 0; i < 1; i = i + 1) {}",
                "a `ForStatement`"
            ),
            not_lowered(source, "`${1}`", "a `TemplateExpression`"),
            not_lowered(source, "class C {}", "a `ClassDeclaration`"),
        ]
    );
}

#[test]
fn a_condition_lowers_and_a_read_it_narrows_is_an_error_at_the_read() {
    // Conditions the pin's binder narrows on: no read below them is
    // narrowed, so they lower.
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
    for (condition, read, facts) in [
        ("n === 1", "n", ("1", "number")),
        ("b", "b", ("true", "boolean")),
        ("!(n !== 1)", "n", ("1", "number")),
        ("!b", "b", ("false", "boolean")),
    ] {
        let source = format!(
            "function f(n: number, b: boolean): number {{\n  if ({condition}) {{\n    const m = {read};\n  }}\n  return 0;\n}}\n"
        );
        let name = format!("the narrowing of `{read}`");
        assert_eq!(
            refused(&source),
            [not_lowered(&source, &format!("= {read};"), &name)
                .with_span_of_last(&source, &format!("{read};"))
                .with_narrowing(read, facts)],
            "{condition}"
        );
    }
}

#[test]
fn a_boolean_binding_lowers_where_the_checker_does_not_narrow_it() {
    // A parameter, a local of a function with a loop, a global assigned in
    // a function: each read has the declared `boolean`.
    lowered("function f(flag: boolean): boolean {\n  return flag;\n}\n");
    lowered(
        "function main(): number {\n  let done = false;\n  let n = 0;\n  while (!done) {\n    n = n + 1;\n    done = n === 3;\n  }\n  return n;\n}\n",
    );
    lowered("let done = false;\nfunction finish(): void {\n  done = true;\n}\n");
    // After an assignment, the pin narrows a `boolean` binding (a union of
    // `true` and `false`) to the value's type: that read is refused.
    let source = "function main(): boolean {\n  let b: boolean = true;\n  return b;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(source, "b;", "the narrowing of `b`")
            .with_span_of_last(source, "b;")
            .with_narrowing("b", ("true", "boolean"))]
    );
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
    // there is refused.
    let source = "function f(b: boolean): boolean {\n  return b && b;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(source, "b;", "the narrowing of `b`")
            .with_span_of_last(source, "b;")
            .with_narrowing("b", ("true", "boolean"))]
    );
}

// D-173 (PRF-011): no operator decision refuses a type deeper than the
// pin's relation relates (D-165 reverted; row `relation-depth` is
// `Proposed`), so it lowers as the pin checks it: `g` returning itself
// through 102 levels, and a function whose parameter is 100 levels deep.
// The first is TypeScript's unsound acceptance: through the back end `main`
// returns `"[object Function]1"` from a `number` function, which row
// `relation-depth` records for the operator; the parity crate's `limits.rs`
// runs a sound parameter type of 511 levels, the type-depth bound.
#[test]
fn a_type_deeper_than_the_relation_relates_lowers_as_the_pin_checks_it() {
    let arrows = |levels: usize| format!("{}number", "() => ".repeat(levels - 1));
    let mut source = format!(
        "function g(): {} {{\n  return g;\n}}\nfunction main(): number {{\n  const a1 = g();\n",
        arrows(102)
    );
    for i in 2..=102 {
        writeln!(source, "  const a{i} = a{}();", i - 1).unwrap();
    }
    source.push_str("  return a102 + 1;\n}\n");
    let typed_ast = lowered(&source);
    assert_eq!(typed_ast.functions.len(), 2);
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
fn a_documented_declaration_waits_for_its_doc() {
    let source = "/** The answer. */\nfunction main(): number {\n  return 42;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(
            source,
            "function main(): number {\n  return 42;\n}",
            "a documentation comment"
        )]
    );
    // A line comment is no documentation.
    lowered("// The answer.\nfunction main(): number {\n  return 42;\n}\n");
}

#[test]
fn a_type_the_script_declares_is_the_one_error_of_the_types_that_name_it() {
    // A script's own `type`, `interface` and `enum` are INT-016's: the
    // declaration's statement is refused, and a type that names it, in an
    // annotation or by inference, is no error of its own.
    let source = "type F = () => F;\nfunction f(): F {\n  return f;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(
            source,
            "type F = () => F;",
            "a `TypeAliasDeclaration`"
        )]
    );
    let source = "interface I {\n  a: number;\n}\ntype A = I[];\nfunction f(x: I, y: A, z: I | null, w: Partial<I>): I {\n  const v = x;\n  return v;\n}\n";
    assert_eq!(
        refused(source),
        [
            not_lowered(
                source,
                "interface I {\n  a: number;\n}",
                "an `InterfaceDeclaration`"
            ),
            not_lowered(source, "type A = I[];", "a `TypeAliasDeclaration`"),
        ]
    );
    // A type declared in a block is refused there.
    let source =
        "function f(): number {\n  type N = number | string;\n  const n: N = 1;\n  return 1;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(
            source,
            "type N = number | string;",
            "a `TypeAliasDeclaration`"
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
    // The same through aliases the script declares, which INT-016 lowers:
    // a type that names one is not walked, so nothing grows.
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
    let started = std::time::Instant::now();
    let diagnostics = refused(&source);
    let elapsed = started.elapsed();
    assert_eq!(diagnostics.len(), 17, "{diagnostics:#?}");
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.message.contains("a `TypeAliasDeclaration`")),
        "{diagnostics:#?}"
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
        (
            "(): void; (x: number): void",
            "{ (): void; (x: number): void; }",
        ),
    ] {
        let annotation = format!("{{ {members} }}");
        let source = format!("function f(g: {annotation}): number {{\n  return 1;\n}}\n");
        assert_eq!(
            refused(&source),
            [not_lowered(
                &source,
                &annotation,
                &format!("the type `{text}`")
            )],
            "{members}"
        );
    }
}

#[test]
fn a_doc_after_a_byte_order_mark_is_a_doc() {
    // The pin's trivia holds the mark; the doc after it is the function's.
    let source = "\u{FEFF}/** The answer. */\nfunction main(): number {\n  return 42;\n}\n";
    let diagnostics = refused(source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(
        diagnostics[0].message.contains("a documentation comment"),
        "{diagnostics:#?}"
    );
    lowered("\u{FEFF}function main(): number {\n  return 42;\n}\n");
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
fn a_doc_after_a_line_comment_of_any_line_break_is_a_doc() {
    for line_break in ["\n", "\r", "\r\n", "\u{2028}", "\u{2029}"] {
        let source =
            format!("// c{line_break}/** d */\nfunction main(): number {{\n  return 1;\n}}\n");
        let diagnostics = refused(&source);
        assert!(
            diagnostics[0].message.contains("a documentation comment"),
            "{line_break:?}: {diagnostics:#?}"
        );
    }
}

#[test]
fn a_block_comment_mentioning_a_doc_is_no_doc() {
    lowered("// see /** here\nfunction main(): number {\n  return 1;\n}\n");
    lowered("/* not /** a doc */\n/**/\nfunction main(): number {\n  return 1;\n}\n");
    refused("/* a */ /** the doc */\nfunction main(): number {\n  return 1;\n}\n");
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
const GUARDS: [(&str, &str, &str); 49] = [
    // An inferred return type is located at the function's name.
    (
        "function h<T>(x: T): T {\n  return x;\n}\nfunction g() {\n  return h;\n}\n",
        "g",
        "the type `<T>(x: T) => T`",
    ),
    // `%` and `%=` lower: the runtime's remainder (row
    // `remainder-operator`, D-172); the other compound operators, and `%=`
    // as an expression, are outside the subset.
    (
        "function f(n: number): number {\n  n %= 3;\n  return n % 2;\n}\n",
        "",
        "",
    ),
    (
        "function f(n: number): number {\n  n += 1;\n  return n;\n}\n",
        "n += 1",
        "the operator `+=`",
    ),
    (
        "function f(n: number): number {\n  return n %= 2;\n}\n",
        "n %= 2",
        "the operator `%=`",
    ),
    (
        "/** The count. */\nconst x = 1;\n",
        "const x = 1;",
        "a documentation comment",
    ),
    (
        "function f(n: number): number {\n  return n ** 2 >> 1 >>> 0 << 1 ^ 1 | 0 & 3;\n}\n",
        "",
        "",
    ),
    (
        "function f(): number {\n  return 1 && 2;\n}\n",
        "1 && 2",
        "the operator `&&` on `1` and `2`",
    ),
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
    (
        "function f(): boolean {\n  return 1 == 1;\n}\n",
        "1 == 1",
        "the operator `==`",
    ),
    (
        "function f(): string {\n  return \"a\" + \"b\";\n}\n",
        "\"a\" + \"b\"",
        "the operator `+` on `\"a\"` and `\"b\"`",
    ),
    (
        "function f(): boolean {\n  return 1 < 2 === 3 < 4;\n}\n",
        "",
        "",
    ),
    (
        "function f(): boolean {\n  return !1;\n}\n",
        "!1",
        "the operator `!` on `1`",
    ),
    (
        "function f(): number {\n  return -\"1\";\n}\n",
        "-\"1\"",
        "the operator `-` on `\"1\"`",
    ),
    (
        "function f(): number {\n  return ~\"3\";\n}\n",
        "~\"3\"",
        "the operator `~` on `\"3\"`",
    ),
    (
        "function f(a: number = 1): number {\n  return a;\n}\n",
        "a: number = 1",
        "a `Parameter`",
    ),
    (
        "function f(a?: number): number {\n  return 1;\n}\n",
        "a?: number",
        "a `Parameter`",
    ),
    (
        "function f(...a: number[]): number {\n  return 1;\n}\n",
        "...a: number[]",
        "a `Parameter`",
    ),
    (
        "function f(this: void): number {\n  return 1;\n}\n",
        "this: void",
        "a `Parameter`",
    ),
    ("var x = 1;\n", "var x = 1;", "a `VariableStatement`"),
    (
        "function f(): number {\n  var x = 1;\n  return 1;\n}\n",
        "var x = 1;",
        "a `VariableStatement`",
    ),
    (
        "function f(): number {\n  let x: number;\n  x = 1;\n  return 1;\n}\n",
        "x: number",
        "a `VariableDeclaration`",
    ),
    (
        "export function f(): number {\n  return 1;\n}\n",
        "export function f(): number {\n  return 1;\n}",
        "a `FunctionDeclaration`",
    ),
    (
        "function g(n: number): number {\n  return n;\n}\nfunction f(): number {\n  return g?.(1);\n}\n",
        "g?.(1)",
        "an optional call",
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
    (
        "enum E {\n  A,\n}\nfunction f(e: E): number {\n  return 1;\n}\n",
        "enum E {\n  A,\n}",
        "an `EnumDeclaration`",
    ),
    // A value of the global scope is read (INT-014); a namespace is not a
    // value.
    ("function f(): number {\n  return NaN;\n}\n", "", ""),
    ("const m = Math;\n", "Math", "the reference to `Math`"),
    (
        "function f(): number {\n  return 1;\n}\nfunction g(): number {\n  return f.length;\n}\n",
        "f.length",
        "a `PropertyAccessExpression`",
    ),
    (
        "function f(a: number): number;\nfunction f(a: number): number {\n  return a;\n}\n",
        "function f(a: number): number;",
        "a `FunctionDeclaration`",
    ),
    (
        "function f({}: number): number {\n  return 1;\n}\n",
        "{}: number",
        "a `Parameter`",
    ),
    (
        "export const x = 1;\n",
        "export const x = 1;",
        "a `VariableStatement`",
    ),
    (
        "export let x = 1;\n",
        "export let x = 1;",
        "a `VariableStatement`",
    ),
    ("const {} = 1;\n", "{} = 1", "a `VariableDeclaration`"),
    (
        "function f(): number {\n  const {} = 1;\n  return 1;\n}\n",
        "{} = 1",
        "a `VariableDeclaration`",
    ),
    (
        "{\n  let x = 1;\n}\n",
        "let x = 1;",
        "a `VariableStatement`",
    ),
    (
        "function f(n: number): number {\n  ++n;\n  return n;\n}\n",
        "++n",
        "a `PrefixUnaryExpression`",
    ),
    (
        "function f(n: number): number {\n  --n;\n  return n;\n}\n",
        "--n",
        "a `PrefixUnaryExpression`",
    ),
    (
        "function f(): boolean {\n  return true < false;\n}\n",
        "true < false",
        "the operator `<` on `true` and `false`",
    ),
    (
        "function f(g: (this: void) => void): number {\n  return 1;\n}\n",
        "(this: void) => void",
        "the type `(this: void) => void`",
    ),
    // A type guard's function type lowers with its predicate (INT-005);
    // an assertion's has no form in the contract.
    (
        "function f(g: (x: number) => x is 1): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    (
        "function f(g: (x: unknown) => asserts x is 1): number {\n  return 1;\n}\n",
        "(x: unknown) => asserts x is 1",
        "the type `(x: unknown) => asserts x is 1`",
    ),
    (
        "function f(g: <T>(x: number) => number): number {\n  return 1;\n}\n",
        "<T>(x: number) => number",
        "the type `<T>(x: number) => number`",
    ),
    (
        "function g(n: number): number {\n  return n;\n}\nfunction f(): number {\n  return (g)(1);\n}\n",
        "(g)(1)",
        "a call of a callee that is not a name",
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
            // `||` of booleans, a call signature in a type literal, `+1`.
            lowered(source);
            continue;
        }
        let diagnostics = refused(source);
        assert_eq!(
            diagnostics[0],
            not_lowered(source, needle, construct),
            "{source}"
        );
    }
    // An enum-typed parameter: the enum's statement is refused, and the
    // parameter's type, which names the enum, is no error of its own.
    let source = "enum E {\n  A,\n}\nfunction f(e: E): number {\n  return 1;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(
            source,
            "enum E {\n  A,\n}",
            "an `EnumDeclaration`"
        )]
    );
}

#[test]
fn a_refused_declaration_is_the_one_error_of_its_reads() {
    let source = "const s = `a`;\nfunction main(): string {\n  const t = s;\n  return s;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(
            source,
            "`a`",
            "a `NoSubstitutionTemplateLiteral`"
        )]
    );
    let source = "function main(): number {\n  let x: number;\n  x = 1;\n  return x;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(source, "x: number", "a `VariableDeclaration`")]
    );
    // An assignment's target is lowered before its value, so a refused
    // target is the one error, whatever the value holds (`=` and `%=`).
    for assignment in ["x = 2 as number;", "x %= 2 as number;"] {
        let source = format!(
            "function main(): number {{\n  let x: number = 1 as number;\n  {assignment}\n  return x;\n}}\n"
        );
        assert_eq!(
            refused(&source),
            [not_lowered(&source, "1 as number", "an `AsExpression`")],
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
            [not_lowered(
                source,
                "symbol | undefined",
                "the type `symbol | undefined`"
            )],
            "{source}"
        );
    }
}

#[test]
fn a_refused_destructuring_is_the_one_error_of_its_names_reads() {
    // Each name a refused pattern declares, nested ones too, is read
    // without a new error.
    let source = "function main(): number {\n  const [a, b] = [1, 2];\n  const { length, at: { length: arity } } = \"abc\";\n  const c = a + length;\n  return a + b + arity;\n}\n";
    assert_eq!(
        refused(source),
        [
            not_lowered(source, "[a, b] = [1, 2]", "a `VariableDeclaration`"),
            not_lowered(
                source,
                "{ length, at: { length: arity } } = \"abc\"",
                "a `VariableDeclaration`"
            ),
        ]
    );
    // At the top level too.
    let source = "const [x] = [1];\nfunction main(): number {\n  return x;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(source, "[x] = [1]", "a `VariableDeclaration`")]
    );
}

#[test]
fn a_call_or_copy_of_a_refused_declaration_is_no_new_error() {
    let source = "function g(n?: number): number {\n  return 1;\n}\nfunction main(): number {\n  return g(1);\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(source, "n?: number", "a `Parameter`")]
    );
    let source = "const a = [1, 2];\nconst b = a;\nfunction main(): number {\n  const c = a;\n  return 1;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(source, "[1, 2]", "an `ArrayLiteralExpression`")]
    );
}

#[test]
fn an_import_that_binds_nothing_imports_its_package() {
    // An import of a package lowers (INT-014; `tests/lowering_global_scope.rs`),
    // in either form that binds nothing too: the package is among the
    // tree's imported packages. A refused import of a relative module,
    // whose bindings are then no new error, is a package test's
    // (`typechecker::infer::tests`).
    for import in [
        "import \"submilli:uuid\";",
        "import {} from \"submilli:uuid\";",
    ] {
        let source = format!("{import}\nfunction main(): number {{\n  return 1;\n}}\n");
        let typed_ast = lowered(&source);
        assert_eq!(
            typed_ast.imported_packages.iter().collect::<Vec<_>>(),
            ["submilli:uuid"],
            "{import}"
        );
        assert!(typed_ast.top_level_statements.is_empty(), "{import}");
    }
}

#[test]
fn a_function_whose_own_type_is_outside_the_subset_is_one_error_at_its_name() {
    // A `void` parameter (not required) and an expando: the signature's
    // types lower, the function's own type does not; its reads and calls
    // are no new error.
    let source = "function k(x: void): number {\n  return 1;\n}\nfunction main(): number {\n  const a = k();\n  const b = k();\n  const c = k;\n  return a;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(source, "k(x", "the type `(x: void) => number`").with_span_of(source, "k(")]
    );
    let source = "function k(): number {\n  return 1;\n}\nk.x = 1;\nfunction main(): number {\n  const a = k();\n  return k();\n}\n";
    let diagnostics = refused(source);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(
        diagnostics[0]
            .message
            .contains("the type `{ (): number; x: number; }`")
    );
    assert!(
        diagnostics[1]
            .message
            .contains("a `PropertyAccessExpression`")
    );
}

#[test]
fn a_refusal_in_one_branch_hides_none_in_another() {
    for source in [
        "function main(n: number): number {\n  if (n > 1) {\n    var x = 1;\n  } else {\n    var y = 2;\n  }\n  return 0;\n}\n",
        "function main(n: number): number {\n  if (n > 1) {\n    var x = 1;\n  } else if (n > 0) {\n    var y = 2;\n  }\n  return 0;\n}\n",
        "function main(n: number): number {\n  while (n === `a`.length) {\n    var y = 2;\n  }\n  return 0;\n}\n",
    ] {
        assert_eq!(refused(source).len(), 2, "{source}");
    }
}

#[test]
fn a_doc_after_a_hashbang_is_a_doc() {
    for source in [
        "#!/usr/bin/env node\n/** The count. */\nconst x = 1;\n",
        "#!/x\n/** f */\nfunction f(): number {\n  return 1;\n}\n",
    ] {
        let diagnostics = refused(source);
        assert!(
            diagnostics.len() == 1 && diagnostics[0].message.contains("a documentation comment"),
            "{source:?}: {diagnostics:#?}"
        );
    }
    lowered("#!/usr/bin/env node\n// A line.\nconst x = 1;\n");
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

#[test]
fn a_documented_local_waits_for_its_doc() {
    let source = "function main(): number {\n  /** the doc */\n  let x = 1;\n  return x;\n}\n";
    assert_eq!(
        refused(source),
        [not_lowered(source, "let x = 1;", "a documentation comment")]
    );
}

trait Respan {
    fn with_span_of(self, source: &str, needle: &str) -> Self;
    fn with_span_of_last(self, source: &str, needle: &str) -> Self;
    fn with_narrowing(self, name: &str, types: (&str, &str)) -> Self;
}

impl Respan for Diagnostic {
    /// The diagnostic with the note of a narrowed read of `name`: its
    /// narrowed and its declared type.
    fn with_narrowing(self, name: &str, (narrowed, declared): (&str, &str)) -> Self {
        let note = format!(
            "the type checker narrows `{name}` to `{narrowed}` here; it is declared `{declared}`"
        );
        Diagnostic {
            notes: vec![(self.span, note)],
            ..self
        }
    }

    /// The diagnostic at the first token of the first `needle` at or after
    /// its own start, one name long.
    fn with_span_of(self, source: &str, needle: &str) -> Self {
        let from = self.span.start as usize;
        let at = from + source[from..].find(needle).unwrap();
        let name_len = needle
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(needle.len());
        let start = u32::try_from(at).unwrap();
        Diagnostic {
            span: Span::new(FILE, start, start + u32::try_from(name_len).unwrap()).unwrap(),
            ..self
        }
    }

    /// The diagnostic at the last `needle` of `source`, one name long.
    fn with_span_of_last(self, source: &str, needle: &str) -> Self {
        let at = source.rfind(needle).unwrap();
        let name_len = needle
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(needle.len());
        let start = u32::try_from(at).unwrap();
        Diagnostic {
            span: Span::new(FILE, start, start + u32::try_from(name_len).unwrap()).unwrap(),
            ..self
        }
    }
}
