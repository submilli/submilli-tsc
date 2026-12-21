//! The binder's bounds (D-072): the depth of its walk (`Bound::BindDepth`),
//! the stop after a failure, the recursions over chains that the parser
//! builds in loops (now loops or work stacks), and the stack that the
//! deepest walk the bounds admit needs.

use submilli_tsc_core::budget::{Bound, Budget, Counter, Limits};
use submilli_tsc_core::failure::{Fatal, InternalError, LimitReason};
use submilli_tsc_core::hashing::KeyedState;
use submilli_tsc_syntax::ast::publish_parsed_text;

use crate::ast::FileText;
use crate::prelude::*;

/// The stack the runtime gives a compilation (its `COMPILER_STACK_BYTES`),
/// which the bounds are chosen for (D-070, D-072).
const DOCUMENTED_STACK_BYTES: usize = 16 << 20;

/// A stack on which a recursion along a chain of `CHAIN` links overflows.
const SMALL_STACK_BYTES: usize = 1 << 20;

/// Links of a chain the parser builds in a loop: deeper than a recursion
/// along it fits on `SMALL_STACK_BYTES`.
const CHAIN: usize = 100_000;

/// A stack on which a recursion along a chain of `SHORT_CHAIN` links
/// overflows: 32 bytes a link.
const TINY_STACK_BYTES: usize = 256 << 10;

/// Links of a chain past the depth bound (4,096) whose scans stay within the
/// work allowance (`Counter::BindWork`) up to the bound.
const CHAIN_PAST_THE_BOUND: usize = 4_500;

/// Antecedents of a label, whose additions are quadratic.
const SHORT_CHAIN: usize = 8_000;

fn ast_with(limits: Limits) -> Ast {
    Ast::new(KeyedState::for_tests(), Budget::with_limits(limits))
}

fn bind_depth_limit(max: u64) -> Limits {
    Limits::PRODUCT.with_bound(Bound::BindDepth, max)
}

/// Parses and publishes `text` as `/a.ts` in `ast` and binds it.
fn bind_text<'a>(ast: &'a Ast, text: &str) -> Option<BoundFile<'a>> {
    let file = publish_parsed_text(ast, "/a.ts", FileText::new(text.to_string()))
        .expect("the one publish of a test");
    assert_eq!(ast.budget().failure(), None, "the parse failed");
    let mut symbols = SymbolArena::new_file(ast.names.table_key());
    bind_source_file_detached(ast, file, &mut symbols, false)
}

/// The bound and maximum of the limit the program latched, if one.
fn latched_bound(ast: &Ast) -> Option<(Bound, u64)> {
    match ast.budget().failure()? {
        Fatal::Limit(limit) => match limit.reason() {
            LimitReason::Bound { bound, max } => Some((bound, max)),
            LimitReason::Counter { .. } => None,
        },
        Fatal::Internal(_) => None,
    }
}

/// The counter and allowance of the limit the program latched, if one.
fn latched_counter(ast: &Ast) -> Option<(Counter, u64)> {
    match ast.budget().failure()? {
        Fatal::Limit(limit) => match limit.reason() {
            LimitReason::Counter { counter, max } => Some((counter, max)),
            LimitReason::Bound { .. } => None,
        },
        Fatal::Internal(_) => None,
    }
}

/// Runs `test` on a thread with `stack` bytes of stack.
fn on_stack(stack: usize, test: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(test)
        .unwrap()
        .join()
        .unwrap();
}

fn nest(prefix: &str, open: &str, middle: &str, close: &str, suffix: &str, n: usize) -> String {
    format!(
        "{prefix}{}{middle}{}{suffix}",
        open.repeat(n),
        close.repeat(n)
    )
}

/// The chains that the parser builds in loops, `n` links long: nothing
/// but the binder's own bound caps how deep its walk goes into them.
fn chain_forms(n: usize) -> Vec<(&'static str, String)> {
    vec![
        ("members", format!("x = a{};\n", ".a".repeat(n))),
        ("calls", format!("x = a{};\n", "()".repeat(n))),
        ("elements", format!("x = a{};\n", "[0]".repeat(n))),
        ("non-null", format!("x = a{};\n", "!".repeat(n))),
        ("optional-chain", format!("x = a{};\n", "?.a".repeat(n))),
        ("tagged-templates", format!("x = a{};\n", "``".repeat(n))),
        ("qualified-names", format!("let y: A{};\n", ".A".repeat(n))),
        ("array-types", format!("let y: A{};\n", "[]".repeat(n))),
        (
            "unreachable-binary",
            format!("throw 0;\nx = a{};\n", " + a".repeat(n)),
        ),
    ]
}

/// Every form of the parser's nesting (`frontend/parser/limits_tests.rs`)
/// and the binder's own recursions over nested syntax (destructuring
/// targets, binding patterns, flow containers), `n` levels deep.
fn nesting_forms(n: usize) -> Vec<(&'static str, String)> {
    vec![
        ("parentheses", nest("x = ", "(", "1", ")", ";\n", n)),
        ("arrays", nest("x = ", "[", "1", "]", ";\n", n)),
        ("objects", nest("x = ", "{a:", "1", "}", ";\n", n)),
        ("arrows", nest("x = ", "() => ", "1", "", ";\n", n)),
        (
            "arrow-parameters",
            nest("x = ", "(a = ", "1", ") => 0", ";\n", n),
        ),
        ("calls", nest("x = ", "f(", "1", ")", ";\n", n)),
        ("generic-calls", nest("x = f", "<A", "", ">", "();\n", n)),
        ("new", format!("x = {}X;\n", "new ".repeat(n))),
        ("unary", format!("x = {}1;\n", "- ".repeat(n))),
        ("not", format!("if ({}a) {{}}\n", "!".repeat(n))),
        (
            "await",
            format!("async function f() {{ {}a; }}\n", "await ".repeat(n)),
        ),
        ("type-assertions", format!("x = {}a;\n", "<A>".repeat(n))),
        ("exponents", format!("x = a{};\n", " ** a".repeat(n))),
        ("assignments", format!("a{};\n", " = a".repeat(n))),
        ("conditionals", format!("x = a{};\n", " ? a : a".repeat(n))),
        ("templates", nest("x = ", "`${", "1", "}`", ";\n", n)),
        ("element-access", nest("x = ", "a[", "0", "]", ";\n", n)),
        ("blocks", nest("", "{", "", "}", "\n", n)),
        ("ifs", nest("", "if (a) ", ";", "", "\n", n)),
        (
            "else-ifs",
            format!("if (a) {{}}{}\n", " else if (a) {}".repeat(n)),
        ),
        ("whiles", nest("", "while (a) ", ";", "", "\n", n)),
        ("for-ofs", nest("", "for (const b of a) ", ";", "", "\n", n)),
        (
            "tries",
            nest(
                "",
                "try { ",
                "a = 1;",
                " } catch { a = 2; } finally { a = 3; }",
                "\n",
                n,
            ),
        ),
        (
            "switches",
            nest("", "switch (a) { case 1: ", "break;", " }", "\n", n),
        ),
        ("labels", format!("{};\n", "a: ".repeat(n))),
        (
            "labeled-loops",
            nest("", "l: while (a) { ", "continue l;", " }", "\n", n),
        ),
        ("functions", nest("", "function f() {", "", "}", "\n", n)),
        (
            "iifes",
            nest("", "(function () { ", "a;", " })();", "\n", n),
        ),
        (
            "classes",
            nest("x = ", "class { m() { return ", "1", " } }", ";\n", n),
        ),
        (
            "object-methods",
            nest("x = ", "{ m() { return ", "1", " } }", ";\n", n),
        ),
        ("namespaces", nest("", "namespace a {", "", "}", "\n", n)),
        (
            "dotted-namespace",
            format!("namespace a{} {{}}\n", ".a".repeat(n)),
        ),
        (
            "type-literals",
            nest("type T = ", "{ a: ", "number", " }", ";\n", n),
        ),
        (
            "conditional-types",
            nest("type T<X> = ", "X extends 0 ? ", "1", " : 0", ";\n", n),
        ),
        (
            "infer-types",
            nest(
                "type T<X> = ",
                "X extends (infer U extends ",
                "0",
                ") ? 1 : 0",
                ";\n",
                n,
            ),
        ),
        (
            "type-arguments",
            nest("type T = ", "A<", "number", ">", ";\n", n),
        ),
        (
            "parenthesized-types",
            nest("type T = ", "(", "number", ")", ";\n", n),
        ),
        (
            "function-types",
            nest("type T = ", "() => ", "number", "", ";\n", n),
        ),
        (
            "type-operators",
            format!("type T = {}A;\n", "keyof ".repeat(n)),
        ),
        ("tuples", nest("type T = ", "[", "number", "]", ";\n", n)),
        (
            "array-patterns",
            nest("const ", "[", "a", "]", " = x;\n", n),
        ),
        (
            "object-patterns",
            nest("const ", "{a:", "a", "}", " = x;\n", n),
        ),
        (
            "parameter-patterns",
            nest("function f(", "[", "a", "]", ") {}\n", n),
        ),
        ("array-destructuring", nest("", "[", "a", "]", " = x;\n", n)),
        (
            "object-destructuring",
            nest("(", "{a:", "a", "}", " = x);\n", n),
        ),
        (
            "logical-conditions",
            nest("if (", "a && (", "a", ")", ") {}\n", n),
        ),
        ("optional-calls", nest("x = ", "a?.(", "1", ")", ";\n", n)),
        ("shifts", format!("x = a{};\n", " << a".repeat(n))),
    ]
}

/// The deepest nesting of `form` (up to `max`) that parses with no failure.
fn deepest_parse(form: impl Fn(usize) -> String, max: usize) -> usize {
    let parses = |n: usize| {
        let ast = &Ast::for_tests();
        let _ = publish_parsed_text(ast, "/a.ts", FileText::new(form(n)));
        ast.budget().failure().is_none()
    };
    let (mut good, mut bad) = (1, max + 1);
    if parses(max) {
        return max;
    }
    while bad - good > 1 {
        let middle = good + (bad - good) / 2;
        if parses(middle) {
            good = middle;
        } else {
            bad = middle;
        }
    }
    good
}

// A chain longer than the bound latches `BindDepth` with the bound's
// maximum, and a chain a few links long binds with no failure.
#[test]
fn every_chain_meets_the_bind_depth() {
    for (name, text) in chain_forms(200) {
        let ast = &ast_with(bind_depth_limit(64));
        bind_text(ast, &text);
        assert_eq!(
            latched_bound(ast),
            Some((Bound::BindDepth, 64)),
            "{name} at 200 links"
        );
    }
    for (name, text) in chain_forms(3) {
        let ast = &ast_with(bind_depth_limit(64));
        bind_text(ast, &text);
        assert_eq!(ast.budget().failure(), None, "{name} at 3 links");
    }
}

// The binary frames bind a chain of binary expressions in one level of
// `bind`, reachable or as a condition: a long chain stays far below the
// bound.
#[test]
fn binary_chains_bind_in_one_level() {
    let n = 10_000;
    for (name, text) in [
        ("plus", format!("x = a{};\n", " + a".repeat(n))),
        ("logical", format!("if (a{}) {{}}\n", " && a".repeat(n))),
        ("comma", format!("x = (a{});\n", ", a".repeat(n))),
    ] {
        let ast = &ast_with(bind_depth_limit(64));
        bind_text(ast, &text);
        assert_eq!(ast.budget().failure(), None, "{name}");
    }
}

// The binder's scans that grow faster than their input (D-072) are charged
// to `Counter::BindWork`: each link of a member chain is tested over the
// rest; each branch of a long condition, each assignment of a `try` block,
// each `break` of a `switch`, each declaration of one name and each pattern
// parameter is compared with the ones before it; each labeled `break` and
// each loop walks its labels, each `infer` type and each name of a qualified
// name in a type query its ancestors; each conflicting declaration makes a
// diagnostic per earlier one. Past a low allowance the bind ends in the counter's limit; a small
// program stays far below it.
#[test]
fn quadratic_scans_meet_the_bind_work() {
    let n = 2_000;
    // Each link's flow condition tests the rest of the chain, which tests
    // each link over the rest: cubic, so a shorter chain.
    let links = 400;
    let forms = [
        ("members", format!("x = a{};\n", ".a".repeat(n))),
        ("elements", format!("x = a{};\n", "[i]".repeat(n))),
        (
            "or-condition",
            format!("if (a{}) {{}}\n", " || a".repeat(n)),
        ),
        ("and-value", format!("x = a{};\n", " && a".repeat(n))),
        (
            "optional-calls",
            format!("if (f(){}) {{}}\n", "?.a".repeat(links)),
        ),
        (
            "try-assignments",
            format!("let x;\ntry {{\n{}}} finally {{}}\n", "x = 0;\n".repeat(n)),
        ),
        (
            "switch-breaks",
            format!(
                "switch (a) {{\n{}}}\n",
                (0..n)
                    .map(|i| format!("case {i}: y = {i}; break;\n"))
                    .collect::<String>()
            ),
        ),
        ("redeclarations", "var x;\n".repeat(n)),
        (
            "pattern-parameters",
            format!(
                "function f({}) {{}}\n",
                (0..n)
                    .map(|i| format!("[a{i}]"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ),
        (
            "labeled-breaks",
            format!(
                "{}{{\n{}}}\n",
                (0..1_000).map(|i| format!("l{i}: ")).collect::<String>(),
                "if (a) break l0;\n".repeat(100)
            ),
        ),
        (
            "conflicts",
            format!("{}{}", "var x;\n".repeat(100), "let x;\n".repeat(100)),
        ),
        (
            "labeled-loops",
            format!(
                "{}while (a) {{}}\n",
                (0..100).map(|i| format!("l{i}: ")).collect::<String>()
            )
            .repeat(100),
        ),
        (
            "infer-types",
            format!(
                "type T<X> = X extends {}[{}]{} ? 1 : 0;\n",
                "{ a: ".repeat(20),
                (0..n)
                    .map(|i| format!("infer A{i}"))
                    .collect::<Vec<_>>()
                    .join(", "),
                " }".repeat(20)
            ),
        ),
        (
            "type-query",
            format!("let y: typeof a{};\n", ".a".repeat(n)),
        ),
        (
            "deep-pattern",
            format!(
                "var {}{}{} = x;\n",
                "[".repeat(200),
                (0..n)
                    .map(|i| format!("a{i}"))
                    .collect::<Vec<_>>()
                    .join(", "),
                "]".repeat(200)
            ),
        ),
        (
            "strict-words-deep",
            format!(
                "export {{}};\n{}{}{}\n",
                "{".repeat(200),
                "implements;\n".repeat(n),
                "}".repeat(200)
            ),
        ),
        (
            "nested-namespaces",
            format!(
                "{}{}{}\n",
                "namespace a {".repeat(200),
                (0..n)
                    .map(|i| format!("type T{i} = 1;\n"))
                    .collect::<String>(),
                "}".repeat(200)
            ),
        ),
        (
            "deep-destructuring-defaults",
            format!(
                "{}{}{} = y;\n",
                "[".repeat(200),
                vec!["x = 1"; n].join(", "),
                "]".repeat(200)
            ),
        ),
        (
            "await-words-deep",
            format!(
                "export {{}};\nfunction f() {{\n{}{}{}}}\n",
                "{".repeat(200),
                "await;\n".repeat(n),
                "}".repeat(200)
            ),
        ),
        (
            "private-names-in-chain",
            format!("x = x{};\n", " + ({ #a: 0 })".repeat(n)),
        ),
        (
            "export-specifiers-in-namespace",
            format!(
                "namespace N {{\nexport {{ {} }};\ntype T = 1;\nvar {};\n}}\n",
                (0..100)
                    .map(|i| format!("T as X{i}"))
                    .collect::<Vec<_>>()
                    .join(", "),
                (0..n)
                    .map(|i| format!("a{i}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ),
        (
            "conflicts-with-long-names",
            format!(
                "{}{}",
                format!("var {};\n", "a".repeat(20_000)).repeat(3),
                format!("let {};\n", "a".repeat(20_000)).repeat(3)
            ),
        ),
        (
            "long-labels",
            format!(
                "{}{{\n{}}}\n",
                (0..100)
                    .map(|i| format!("{}{i}: ", "l".repeat(2_000)))
                    .collect::<String>(),
                format!("if (a) break {}0;\n", "l".repeat(2_000)).repeat(50)
            ),
        ),
    ];
    for (name, text) in &forms {
        let ast = &ast_with(Limits::PRODUCT.with_counter(Counter::BindWork, 100_000));
        bind_text(ast, text);
        assert_eq!(
            latched_counter(ast),
            Some((Counter::BindWork, 100_000)),
            "{name}"
        );
    }
    for (name, text) in &forms {
        let ast = &Ast::for_tests();
        bind_text(ast, text);
        assert_eq!(ast.budget().failure(), None, "{name}");
        assert!(ast.budget().spent(Counter::BindWork) > 100_000, "{name}");
    }
    let ast = &Ast::for_tests();
    bind_text(ast, "let a = { b: 1 };\nif (a.b && a.b.c) {}\n");
    assert!(ast.budget().spent(Counter::BindWork) < 1_000);
}

// The ancestor walks of a binding element are charged, one each: a `let`
// pattern walks up once (block scoped); a `var` pattern three times (not block
// scoped, then the catch clause and the parameter tests); in a module, once
// more for its modifiers (`declareModuleMember`).
#[test]
fn ancestor_walks_of_binding_patterns_are_charged() {
    let pattern = format!(
        "{}{}{} = x;\n",
        "[".repeat(200),
        (0..1_000)
            .map(|i| format!("a{i}"))
            .collect::<Vec<_>>()
            .join(", "),
        "]".repeat(200)
    );
    let spent = |text: String| {
        let ast = &Ast::for_tests();
        bind_text(ast, &text);
        assert_eq!(ast.budget().failure(), None);
        ast.budget().spent(Counter::BindWork)
    };
    let block_scoped = spent(format!("let {pattern}"));
    let function_scoped = spent(format!("var {pattern}"));
    let in_module = spent(format!("export {{}};\nvar {pattern}"));
    // 1,000 elements, each about 200 levels deep, at 16 units a level.
    assert!(block_scoped > 1_000 * 200 * 16 / 2, "{block_scoped}");
    assert!(
        function_scoped * 2 > block_scoped * 5,
        "{function_scoped} / {block_scoped}"
    );
    assert!(
        in_module * 5 > function_scoped * 6,
        "{in_module} / {function_scoped}"
    );
}

// The walk over an element access's entity name argument inside the
// narrowable reference test is charged: a chain of 400 element accesses with
// arguments of 10 links each spends several times what the same chain with
// identifier arguments does (each link's test walks the arguments of the rest).
#[test]
fn entity_name_arguments_are_charged() {
    let spent = |argument: &str| {
        let ast = &Ast::for_tests();
        bind_text(
            ast,
            &format!("x = y{};\n", format!("[{argument}]").repeat(400)),
        );
        assert_eq!(ast.budget().failure(), None);
        ast.budget().spent(Counter::BindWork)
    };
    let identifiers = spent("i");
    let entity_names = spent(&format!("a{}", ".a".repeat(10)));
    assert!(
        entity_names > identifiers * 4,
        "{entity_names} / {identifiers}"
    );
}

// The diagnostics of conflicting declarations are charged before they are
// made, so past the allowance no more are made: 100 declarations of a `var`
// and 100 of a `let` of one name make 10,100 at the product's allowance, and
// at most 100 below 100,000 units (2,048 a diagnostic).
#[test]
fn conflict_diagnostics_stop_at_the_bind_work() {
    let text = format!("{}{}", "var x;\n".repeat(100), "let x;\n".repeat(100));
    let ast = &Ast::for_tests();
    let bound = bind_text(ast, &text).unwrap();
    assert_eq!(ast.budget().failure(), None);
    assert_eq!(bound.file_bind.bind_diagnostics.len(), 10_100);
    let ast = &ast_with(Limits::PRODUCT.with_counter(Counter::BindWork, 100_000));
    let bound = bind_text(ast, &text).unwrap();
    assert_eq!(latched_counter(ast), Some((Counter::BindWork, 100_000)));
    assert!(bound.file_bind.bind_diagnostics.len() <= 100);
}

// Every diagnostic object of a conflict is charged, related information
// included: multiple default exports make three for each earlier one. The
// charge covers at least `DIAGNOSTIC` for each object the bind holds.
#[test]
fn every_conflict_diagnostic_object_is_charged() {
    for text in [
        format!("{}{}", "var x;\n".repeat(40), "let x;\n".repeat(40)),
        format!(
            "{}{}",
            "export default function f() {}\n".repeat(40),
            "export default class {}\n".repeat(40)
        ),
    ] {
        let ast = &Ast::for_tests();
        let bound = bind_text(ast, &text).unwrap();
        assert_eq!(ast.budget().failure(), None);
        let objects: u64 = bound
            .file_bind
            .bind_diagnostics
            .iter()
            .map(|diagnostic| 1 + diagnostic.related_information.len() as u64)
            .sum();
        assert!(objects > 1_000, "{objects}");
        assert!(
            ast.budget().spent(Counter::BindWork) >= objects * 2_048,
            "{} units for {objects} diagnostics",
            ast.budget().spent(Counter::BindWork)
        );
    }
}

// Past the allowance the bind adds no antecedent, so the binary frames that
// bind the rest of a long condition scan nothing: the label of the condition
// below stops at about 450 antecedents (450² / 2 steps), not 2,000.
#[test]
fn no_antecedent_is_added_after_a_failure() {
    let ast = &ast_with(Limits::PRODUCT.with_counter(Counter::BindWork, 100_000));
    let bound = bind_text(ast, &format!("if (a{}) {{}}\n", " || a".repeat(2_000))).unwrap();
    assert_eq!(latched_counter(ast), Some((Counter::BindWork, 100_000)));
    let longest = bound
        .flow_nodes
        .iter()
        .map(|flow| flow.antecedents.len())
        .max()
        .unwrap();
    assert!(longest < 1_000, "{longest} antecedents");
}

// The deferred expando assignments are not declared once the budget holds a
// failure: 100 expandos of distinct names before a chain past a low bind
// depth make no symbol each.
#[test]
fn no_expando_is_declared_after_a_failure() {
    let text = format!(
        "function f() {{}}\n{}x = a{};\n",
        (0..100)
            .map(|i| format!("f.a{i} = 1;\n"))
            .collect::<String>(),
        ".a".repeat(100)
    );
    let ast = &Ast::for_tests();
    let bound = bind_text(ast, &text).unwrap();
    assert_eq!(ast.budget().failure(), None);
    assert!(bound.file_bind.symbol_count > 100);
    let ast = &ast_with(bind_depth_limit(16));
    let bound = bind_text(ast, &text).unwrap();
    assert_eq!(latched_bound(ast), Some((Bound::BindDepth, 16)));
    assert!(
        bound.file_bind.symbol_count < 50,
        "{}",
        bound.file_bind.symbol_count
    );
}

// A conflict diagnostic scans the leading trivia of the declaration it is on,
// and multiple default exports put one on the new declaration for each earlier
// one: its span is charged once for each.
#[test]
fn conflict_trivia_is_charged_for_each_diagnostic() {
    let text = format!(
        "{}{}",
        "export default function f() {}\n".repeat(100),
        format!("{}export default class {{}}\n", " ".repeat(10_000)).repeat(2)
    );
    let ast = &Ast::for_tests();
    bind_text(ast, &text);
    assert_eq!(ast.budget().failure(), None);
    let spent = ast.budget().spent(Counter::BindWork);
    // 10,000 bytes of trivia, about 100 diagnostics on it, 4 units a byte.
    assert!(spent > 10_000 * 100 * 4, "{spent}");
}

// The limit is located at the node whose level passes the bound: in
// `x = a.a.a.a`, the file, the statement, the assignment and its operands
// take 4 levels, so the inner `a.a.a` (from the space after `=`, as a
// node's position includes its leading trivia) passes a bound of 4.
#[test]
fn the_limit_is_located_at_its_node() {
    let ast = &ast_with(bind_depth_limit(4));
    bind_text(ast, "x = a.a.a.a;\n");
    let Some(Fatal::Limit(limit)) = ast.budget().failure() else {
        panic!("no limit: {:?}", ast.budget().failure());
    };
    let span = limit.span().unwrap();
    assert_eq!(span.file.0, 0);
    assert_eq!((span.start, span.end), (3, 9));
}

// Once the budget holds a failure, the bind binds nothing: no symbol and no
// flow node but the unreachable one.
#[test]
fn the_binder_stops_after_a_failure() {
    let text = "let a = 1;\nfunction f(b: number) { if (b) { return a; } }\n";
    let ast = &Ast::for_tests();
    let bound = bind_text(ast, text).unwrap();
    assert!(bound.file_bind.symbol_count > 0);
    assert!(bound.flow_nodes.len() > 1);

    let ast = &Ast::for_tests();
    let file = publish_parsed_text(ast, "/a.ts", FileText::new(text.to_string())).unwrap();
    let _ = ast.budget().fail(InternalError::new("test"));
    let mut symbols = SymbolArena::new_file(ast.names.table_key());
    let bound = bind_source_file_detached(ast, file, &mut symbols, false).unwrap();
    assert_eq!(bound.file_bind.symbol_count, 0);
    assert_eq!(bound.flow_nodes.len(), 1);
}

// A file that is bound already is not bound again: the bind gives nothing
// and latches an internal error.
#[test]
fn a_bound_file_is_not_bound_again() {
    let ast = &Ast::for_tests();
    let file =
        publish_parsed_text(ast, "/a.ts", FileText::new("let a = 1;\n".to_string())).unwrap();
    let mut symbols = SymbolArena::new_file(ast.names.table_key());
    let bound = bind_source_file_detached(ast, file, &mut symbols, false).unwrap();
    bound.install(ast);
    assert_eq!(ast.budget().failure(), None);
    assert!(bind_source_file_detached(ast, file, &mut symbols, false).is_none());
    assert!(matches!(ast.budget().failure(), Some(Fatal::Internal(_))));
}

/// Binds each form with a bind depth of 16: the bind stops there, while the
/// node at the top of each chain is walked in full.
fn bind_chains_shallowly(forms: Vec<(&'static str, String)>) {
    for (name, text) in forms {
        let ast = &ast_with(bind_depth_limit(16));
        bind_text(ast, &text);
        assert!(
            matches!(latched_bound(ast), Some((Bound::BindDepth, 16)) | None),
            "{name}: {:?}",
            ast.budget().failure()
        );
    }
}

// The walks along chains that the parser builds in loops are loops or work
// stacks: on a 1 MiB stack, where a recursion along `CHAIN` links overflows,
// each runs over the whole chain: the expando assignment's entity lookup and
// narrowable reference test, and the condition's narrowing tests (an optional
// chain whose links are not narrowable references, so each link's test ends
// at once and the walk stays linear).
#[test]
fn chain_walks_are_loops() {
    on_stack(SMALL_STACK_BYTES, || {
        bind_chains_shallowly(vec![
            (
                "expando",
                format!("function f() {{}}\nf{} = 1;\n", ".a".repeat(CHAIN)),
            ),
            (
                "narrowing-members",
                format!("if (a{}) {{}}\n", ".a".repeat(CHAIN)),
            ),
            (
                "narrowing-elements",
                format!("if (a{}) {{}}\n", "[0]".repeat(CHAIN)),
            ),
            (
                "narrowing-non-null",
                format!("if (a{}) {{}}\n", "!".repeat(CHAIN)),
            ),
            (
                "narrowing-equalities",
                format!("if (a{}) {{}}\n", " == true".repeat(CHAIN)),
            ),
            (
                "narrowing-optional-elements",
                format!("if (a{}) {{}}\n", "?.[g()]".repeat(CHAIN)),
            ),
        ]);
    });
}

// The antecedent lists of a `try` block, one antecedent per assignment, are
// combined in one pass: on a stack that a recursion along `SHORT_CHAIN`
// antecedents overflows. (Adding each antecedent scans the others, as the pin
// does, so the list is shorter than `CHAIN`.)
#[test]
fn antecedent_lists_are_combined_in_one_pass() {
    on_stack(TINY_STACK_BYTES, || {
        bind_chains_shallowly(vec![(
            "try-antecedents",
            format!(
                "let x;\ntry {{\n{}}} finally {{}}\n",
                "x = 0;\n".repeat(SHORT_CHAIN)
            ),
        )]);
    });
}

// At the product's bound every form binds on the stack the runtime
// documents: the chains to the bind's depth limit (just past it, so their
// scans stay within the work allowance on the way), and each nested form at
// the deepest nesting the parser admits (D-072 records the bytes a level).
#[test]
fn the_product_bound_fits_the_documented_stack() {
    assert_eq!(Bound::BindDepth.maximum(), 4096);
    on_stack(DOCUMENTED_STACK_BYTES, || {
        for (name, text) in chain_forms(CHAIN_PAST_THE_BOUND) {
            let ast = &Ast::for_tests();
            bind_text(ast, &text);
            assert_eq!(
                latched_bound(ast),
                Some((Bound::BindDepth, Bound::BindDepth.maximum())),
                "{name}"
            );
        }
        for index in 0..nesting_forms(1).len() {
            let form = |n: usize| nesting_forms(n).swap_remove(index).1;
            let depth = deepest_parse(form, 10_000);
            let ast = &Ast::for_tests();
            bind_text(ast, &form(depth));
            assert!(
                matches!(latched_bound(ast), None | Some((Bound::BindDepth, 4096))),
                "{} at {depth}: {:?}",
                nesting_forms(1)[index].0,
                ast.budget().failure()
            );
        }
    });
}

// Once the budget holds a failure `is_narrowable_reference` answers false at
// once, and so do the narrowing scans built on it: they also run as a bind
// returns from its levels, after a limit stopped it from entering more (the
// cubic flow conditions of an optional chain).
#[test]
fn scans_answer_at_once_after_a_failure() {
    let ast = &Ast::for_tests();
    let file =
        publish_parsed_text(ast, "/a.ts", FileText::new("x = a.b.c;\n".to_string())).unwrap();
    let chain = file.statements(ast).get(0).expression(ast).right(ast);
    assert!(is_narrowable_reference(ast, chain));
    assert!(contains_narrowable_reference(ast, chain));
    assert!(is_narrowing_expression(ast, chain));
    assert!(is_narrowable_operand(ast, chain));
    let _ = ast.budget().fail(InternalError::new("test"));
    assert!(!is_narrowable_reference(ast, chain));
    assert!(!contains_narrowable_reference(ast, chain));
    assert!(!is_narrowing_expression(ast, chain));
    assert!(!is_narrowable_operand(ast, chain));
}

/// Parses and publishes `text` as `/a.ts` in `ast` and binds it with call
/// nodes (`submilli` mode, O-132).
fn bind_text_with_calls<'a>(ast: &'a Ast, text: &str) -> Option<BoundFile<'a>> {
    let file = publish_parsed_text(ast, "/a.ts", FileText::new(text.to_string()))
        .expect("the one publish of a test");
    assert_eq!(ast.budget().failure(), None, "the parse failed");
    let mut symbols = SymbolArena::new_file(ast.names.table_key());
    bind_source_file_detached(ast, file, &mut symbols, true)
}

// Row `narrowing-across-own-calls` (O-132, `merge_past_calls`): past 16
// calls, the flow past a label whose antecedents differ by their calls alone
// is one call node of the nearest node that holds them, found by an ancestor
// walk charged at 16 units a step: 16 calls each 200 parentheses deep and
// the `else`'s one (two paths, neither holding the other's calls) walk up
// about 200 levels from one; 15 and the `else`'s make a call node of each
// and walk nothing. The bind's last charged work is the label's: the walks
// down the paths' chains (`common_call_node`), then the ancestor walk; an
// allowance short of the end stops each (the failure latched).
#[test]
fn the_walk_to_the_node_holding_a_labels_calls_is_charged() {
    let text = |calls: usize| {
        let call = format!("void {}h(){};\n", "(".repeat(200), ")".repeat(200));
        format!(
            "function h(): number {{ return 1; }}\ndeclare const n: number;\nif (n > 0) {{\n{}}} else {{ {call}}}\n",
            call.repeat(calls)
        )
    };
    let spent = |text: &str, calls: bool| {
        let ast = &Ast::for_tests();
        if calls {
            bind_text_with_calls(ast, text);
        } else {
            bind_text(ast, text);
        }
        assert_eq!(ast.budget().failure(), None);
        ast.budget().spent(Counter::BindWork)
    };
    let walked = spent(&text(16), true).saturating_sub(spent(&text(16), false));
    assert!(walked >= 200 * 16, "{walked}");
    let named = spent(&text(15), true).saturating_sub(spent(&text(15), false));
    // The chains' walks (`common_call_node`) charge their steps.
    assert!((64..200 * 16).contains(&named), "{named}");
    // Short of either total, the bind stops at its allowance.
    for (calls, short) in [(16, 1_000), (15, 32)] {
        let allowance = spent(&text(calls), true).saturating_sub(short);
        let ast = &ast_with(Limits::PRODUCT.with_counter(Counter::BindWork, allowance));
        bind_text_with_calls(ast, &text(calls));
        assert_eq!(
            latched_counter(ast),
            Some((Counter::BindWork, allowance)),
            "{calls}"
        );
    }
}

// Row `narrowing-across-own-calls` (O-132, `add_antecedent`): 60,000 jumps
// past calls to one label (`break`, a constructor's and an immediately
// invoked function's `return`), each with its own call node: each is tested on the
// label's list in one comparison (the scan of the list met the bind's work
// limit past about 46,000, in review round 11).
#[test]
fn jumps_past_calls_to_one_label_bind_in_linear_time() {
    let jumps = 60_000;
    for (open, jump, close) in [
        ("b: {\n", "if (gb()) break b;\n", "}\n"),
        (
            "class C {\nconstructor() {\n",
            "if (gb()) return;\n",
            "}\n}\n",
        ),
        ("(() => {\n", "if (gb()) return;\n", "})();\n"),
    ] {
        let text = format!(
            "declare function gb(): boolean;\n{open}{}{close}",
            jump.repeat(jumps)
        );
        let ast = &Ast::for_tests();
        let start = std::time::Instant::now();
        assert!(bind_text_with_calls(ast, &text).is_some());
        let elapsed = start.elapsed();
        assert_eq!(ast.budget().failure(), None, "{jump}");
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "{jump}: {elapsed:?}"
        );
    }
}

// Row `narrowing-across-own-calls` (O-132, `add_antecedent`): a `switch`
// whose clauses end past calls, each end a call node past its own clause
// where the pin's is the clause: the bind is charged the pin's scan of the
// label's list, so it meets the bind's work limit where the pin's does
// (past about 46,000 clauses), with its calls and without.
#[test]
fn clause_ends_past_calls_are_charged_the_pins_scan() {
    for (clauses, fails) in [(20_000, false), (80_000, true)] {
        let text = format!(
            "declare function h(): number;\ndeclare const k: number;\nswitch (k) {{\n{}}}\n",
            (0..clauses)
                .map(|i| format!("case {i}: void h(); break;\n"))
                .collect::<String>()
        );
        for calls in [true, false] {
            let ast = &Ast::for_tests();
            if calls {
                bind_text_with_calls(ast, &text);
            } else {
                bind_text(ast, &text);
            }
            assert_eq!(ast.budget().failure().is_some(), fails, "{clauses} {calls}");
        }
    }
}

// Row `narrowing-across-own-calls` (O-132, `add_antecedent`): 100,000
// jumps past calls to one label, then 20,000 jumps past none: each later
// jump is charged the pin's scan of the label's list without its call
// nodes, not of the call nodes too (about 2 billion units, past the bind's
// work limit, in review round 12).
#[test]
fn jumps_past_no_calls_after_jumps_past_calls_bind_as_the_pins() {
    for (open, jump, close) in [
        ("b: {\n", "break b;\n", "}\n"),
        ("while (gb()) {\n", "break;\n", "}\n"),
        ("class C {\nconstructor() {\n", "return;\n", "}\n}\n"),
    ] {
        let text = format!(
            "declare function gb(): boolean;\nlet y = 0;\n{open}{}{}{close}",
            format!("if (gb()) {jump}").repeat(100_000),
            format!("if (+1) {{ y = 0; {jump}}}\n").repeat(20_000)
        );
        let ast = &Ast::for_tests();
        let start = std::time::Instant::now();
        assert!(bind_text_with_calls(ast, &text).is_some());
        let elapsed = start.elapsed();
        assert_eq!(ast.budget().failure(), None, "{jump}");
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "{jump}: {elapsed:?}"
        );
    }
}

// Row `narrowing-across-own-calls` (O-132, `merge_past_calls`): 3,000
// nested labeled blocks around 100,000 calls, each label's `break` past
// them all: each label passes the calls' run in one step (each label
// walked every call when the walk went node by node: about 300 million
// steps).
#[test]
fn nested_labels_past_many_calls_bind_in_linear_time() {
    on_stack(DOCUMENTED_STACK_BYTES, || {
        let depth = 3_000;
        let labels: String = (0..depth).map(|i| format!("a{i}: ")).collect();
        let breaks: String = (0..depth)
            .map(|i| format!("if (gb()) break a{i};\n"))
            .collect();
        let text = format!(
            "function h(): number {{ return 1; }}\ndeclare function gb(): boolean;\n{labels}{{\n{}{breaks}}}\n",
            "void h();\n".repeat(100_000)
        );
        let ast = &Ast::for_tests();
        let start = std::time::Instant::now();
        assert!(bind_text_with_calls(ast, &text).is_some());
        let elapsed = start.elapsed();
        assert_eq!(ast.budget().failure(), None);
        assert!(elapsed < std::time::Duration::from_secs(2), "{elapsed:?}");
    });
}

// Row `narrowing-across-own-calls` (O-132, `merge_past_calls`): 2,000
// nested labeled blocks around 40,000 `if (gb()) {}`, whose labels part
// the chain of call nodes, each label's `break` past them all: each
// label's walk jumps down the chain (it went call by call, past the bind's
// work limit, in review round 10).
#[test]
fn nested_labels_past_calls_parted_by_labels_bind_in_linear_time() {
    on_stack(DOCUMENTED_STACK_BYTES, || {
        let depth = 2_000;
        let labels: String = (0..depth).map(|i| format!("a{i}: ")).collect();
        let breaks: String = (0..depth)
            .map(|i| format!("if (gb()) break a{i};\n"))
            .collect();
        let text = format!(
            "declare function gb(): boolean;\n{labels}{{\n{}{breaks}}}\n",
            "if (gb()) {}\n".repeat(40_000)
        );
        let ast = &Ast::for_tests();
        let start = std::time::Instant::now();
        assert!(bind_text_with_calls(ast, &text).is_some());
        let elapsed = start.elapsed();
        assert_eq!(ast.budget().failure(), None);
        assert!(elapsed < std::time::Duration::from_secs(2), "{elapsed:?}");
    });
}
