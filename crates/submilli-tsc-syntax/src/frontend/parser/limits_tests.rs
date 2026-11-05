//! The parser's and the scanner's bounds (D-070): the nesting levels of the
//! parser and of the regular-expression scanner, the size of a scanned text,
//! the stop after a failure, and the walks the port turned into loops.

use std::cell::OnceCell;

use submilli_tsc_core::budget::{Bound, Budget, Limits};
use submilli_tsc_core::failure::{Fatal, LimitReason};
use submilli_tsc_core::hashing::KeyedState;

use crate::frontend::prelude::*;
use crate::frontend::scanner::{RegExpParser, RegularExpressionFlags, new_reg_exp_parser};

/// The stack the runtime gives a compilation (its `COMPILER_STACK_BYTES`),
/// which the bounds are chosen for (D-070).
const DOCUMENTED_STACK_BYTES: usize = 16 << 20;

fn ast_with(limits: Limits) -> Ast {
    Ast::new(KeyedState::for_tests(), Budget::with_limits(limits))
}

fn nesting_limit(max: u64) -> Limits {
    Limits::PRODUCT.with_bound(Bound::ParserNesting, max)
}

fn parse(ast: &Ast, text: &str) -> ParsedSourceFile {
    parse_source_file(
        ast,
        &SourceFileParseOptions {
            file_name: "/a.ts".to_string(),
            path: Path("/a.ts".to_string()),
            ..Default::default()
        },
        FileText::new(text.to_string()),
        ScriptKind::TS,
    )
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

fn repeat_joined(item: &str, separator: &str, n: usize) -> String {
    vec![item; n].join(separator)
}

/// Every form of the grammar's recursion, `n` levels of it deep: each
/// cycle of the parser's recursion (`Parser::nested`) and the forms of the
/// crash corpus (`scripts/crash-corpus.py`). A `@see` tag makes the parse
/// read a JSDoc comment at once (it is otherwise lazy).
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
        ("labels", format!("{};\n", "a: ".repeat(n))),
        ("functions", nest("", "function f() {", "", "}", "\n", n)),
        (
            "classes",
            nest("x = ", "class { m() { return ", "1", " } }", ";\n", n),
        ),
        ("namespaces", nest("", "namespace a {", "", "}", "\n", n)),
        (
            "dotted-namespace",
            format!("namespace a{} {{}}\n", ".a".repeat(n)),
        ),
        // A decorator's expression can be a decorated class expression.
        (
            "decorators",
            format!("x = {}a class {{}};\n", "@".repeat(n)),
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
            "open-type-parentheses",
            format!("let x: {};\n", "(".repeat(n)),
        ),
        (
            "array-patterns",
            nest("const ", "[", "a", "]", " = x;\n", n),
        ),
        (
            "object-patterns",
            nest("const ", "{a:", "a", "}", " = x;\n", n),
        ),
        (
            "jsdoc-types",
            nest(
                "/** @see x\n @type {",
                "{a:",
                "number",
                "}",
                "} */\nlet x;\n",
                n,
            ),
        ),
        (
            "jsdoc-nested-parameters",
            format!(
                "/** @see x\n{} */\nfunction f(a) {{}}\n",
                (1..=n)
                    .map(|i| format!(" * @param {{Object}} {}\n", repeat_joined("a", ".", i)))
                    .collect::<String>()
            ),
        ),
        (
            "jsdoc-callbacks",
            format!("/** @see x\n{} */\nlet x;\n", " * @callback C\n".repeat(n)),
        ),
        (
            "jsdoc-overloads",
            format!(
                "/** @see x\n{} */\nfunction f() {{}}\n",
                " * @overload\n".repeat(n)
            ),
        ),
        (
            "jsdoc-dotted-typedef",
            format!(
                "/** @see x\n @typedef {{number}} a{} */\nlet x;\n",
                ".a".repeat(n)
            ),
        ),
        // Each bare `<` is tried as type arguments that hold what follows.
        (
            "comparisons",
            format!("x = [{}];\n", repeat_joined("a < b", ", ", n)),
        ),
        ("shifts", format!("x = a{};\n", " << a".repeat(n))),
    ]
}

// A form nested past the bound latches `ParserNesting` with the bound's
// maximum, and one nested a few levels parses with no failure.
#[test]
fn every_nesting_form_meets_the_bound() {
    for (name, text) in nesting_forms(200) {
        let ast = &ast_with(nesting_limit(64));
        parse(ast, &text);
        assert_eq!(
            latched_bound(ast),
            Some((Bound::ParserNesting, 64)),
            "{name} at 200 levels"
        );
    }
    for (name, text) in nesting_forms(3) {
        let ast = &ast_with(nesting_limit(64));
        parse(ast, &text);
        assert_eq!(ast.budget().failure(), None, "{name} at 3 levels");
    }
}

// The bound counts the levels the parser enters: 4,096 at the product's
// maximum. Parentheses enter two per pair (an assignment expression and a
// primary expression), so 2,040 pairs parse and 2,050 do not.
#[test]
fn the_product_bound_counts_parser_levels() {
    assert_eq!(Bound::ParserNesting.maximum(), 4096);
    on_stack(DOCUMENTED_STACK_BYTES, || {
        let parentheses = |n| nest("x = ", "(", "1", ")", ";\n", n);
        let ast = &Ast::for_tests();
        parse(ast, &parentheses(2_040));
        assert_eq!(ast.budget().failure(), None);
        let ast = &Ast::for_tests();
        parse(ast, &parentheses(2_050));
        assert_eq!(latched_bound(ast), Some((Bound::ParserNesting, 4096)));
    });
}

// At the product's maximum every form parses to the bound and stops on the
// stack the runtime documents (D-070: measured at most 1.4 KB a level in
// release and 2.9 KB unoptimized, 5.7 MiB and 11.6 MiB at the bound).
#[test]
fn the_product_bound_fits_the_documented_stack() {
    on_stack(DOCUMENTED_STACK_BYTES, || {
        for (name, text) in nesting_forms(10_000) {
            let ast = &Ast::for_tests();
            parse(ast, &text);
            assert_eq!(
                latched_bound(ast),
                Some((Bound::ParserNesting, Bound::ParserNesting.maximum())),
                "{name}"
            );
        }
    });
}

// Past the bound the scanner reads only the end of the text, so the rest
// of the file is not parsed: the statements after a deep expression are
// not in the tree.
#[test]
fn the_parse_ends_at_the_limit() {
    let ast = &ast_with(nesting_limit(64));
    let text = format!(
        "{}{}",
        nest("x = ", "(", "1", ")", ";\n", 100),
        "let y = 1;\n".repeat(10_000)
    );
    let file = parse(ast, &text);
    assert_eq!(latched_bound(ast), Some((Bound::ParserNesting, 64)));
    assert_eq!(file.statements(ast).nodes(ast).len(), 1);
    assert_eq!(
        file.end_of_file_token.pos(ast),
        i32::try_from(text.len()).unwrap()
    );
}

// A level past the bound inside a speculation ends the parse too: the type
// arguments of a generic call are tried, and the limit stays latched after
// the parser rewinds the try.
#[test]
fn a_limit_in_a_speculation_ends_the_parse() {
    let ast = &ast_with(nesting_limit(64));
    let file = parse(
        ast,
        &format!(
            "{}let y = 1;\n",
            nest("x = f", "<A", "", ">", "(0);\n", 100)
        ),
    );
    assert_eq!(latched_bound(ast), Some((Bound::ParserNesting, 64)));
    assert_eq!(file.statements(ast).nodes(ast).len(), 1);
}

// The limit is located at the token where the parse passed the bound, in
// the parsed file.
#[test]
fn the_limit_is_located_at_its_token() {
    let ast = &ast_with(nesting_limit(8));
    parse(ast, "x = ((((((((((1))))))))));\n");
    let Some(Fatal::Limit(limit)) = ast.budget().failure() else {
        panic!("no limit");
    };
    let span = limit.span().unwrap();
    assert_eq!(span.file.0, 0);
    // Two levels per parenthesis and one for the statement: the fourth `(`
    // (at 7) opens the ninth level.
    assert_eq!((span.start, span.end), (7, 8));
}

// After any failure a scan gives the end of the text.
#[test]
fn the_scanner_stops_after_a_failure() {
    let ast = &Ast::for_tests();
    let mut scanner = new_scanner(&ast.names);
    scanner.set_text("let x = 1;");
    assert_eq!(scanner.scan(), SyntaxKind::LetKeyword);
    let _ = ast
        .budget()
        .fail(submilli_tsc_core::failure::InternalError::new("test"));
    assert_eq!(scanner.scan(), SyntaxKind::EndOfFile);
    assert_eq!(scanner.token_start(), 10);
    scanner.reset_token_state(0);
    assert_eq!(scanner.scan(), SyntaxKind::EndOfFile);
    assert_eq!(scanner.scan_js_doc_token(), SyntaxKind::EndOfFile);
}

// A text past `SourceTextBytes` latches the limit and scans as empty.
#[test]
fn a_text_past_its_bound_scans_as_empty() {
    let ast = &ast_with(Limits::PRODUCT.with_bound(Bound::SourceTextBytes, 8));
    let mut scanner = new_scanner(&ast.names);
    scanner.set_text("let x = 1;");
    assert_eq!(latched_bound(ast), Some((Bound::SourceTextBytes, 8)));
    assert_eq!(scanner.scan(), SyntaxKind::EndOfFile);
    assert_eq!(scanner.token_end(), 0);
    let ast = &ast_with(Limits::PRODUCT.with_bound(Bound::SourceTextBytes, 10));
    let mut scanner = new_scanner(&ast.names);
    scanner.set_text("let x = 1;");
    assert_eq!(ast.budget().failure(), None);
    assert_eq!(scanner.scan(), SyntaxKind::LetKeyword);
}

/// Checks the regular expression body `pattern` with `flags`, as the
/// checker's grammar check does.
fn check_pattern(ast: &Ast, pattern: &str, flags: RegularExpressionFlags) {
    let mut scanner = new_scanner(&ast.names);
    scanner.set_text(pattern);
    let end = i32::try_from(pattern.len()).unwrap();
    let mut parser: RegExpParser<'_, '_> = new_reg_exp_parser(
        &mut scanner,
        end,
        flags,
        flags.intersects(RegularExpressionFlags::ANY_UNICODE_MODE),
        flags.intersects(RegularExpressionFlags::UNICODE_SETS),
        true,
        false,
    );
    parser.run();
}

// Groups and class sets nest at most `RegExpNesting` deep.
#[test]
fn regular_expression_nesting_meets_its_bound() {
    let limits = Limits::PRODUCT.with_bound(Bound::RegExpNesting, 4);
    let ast = &ast_with(limits);
    check_pattern(ast, "((((a))))", RegularExpressionFlags::NONE);
    assert_eq!(ast.budget().failure(), None);
    let ast = &ast_with(limits);
    check_pattern(ast, "(((((a)))))", RegularExpressionFlags::NONE);
    assert_eq!(latched_bound(ast), Some((Bound::RegExpNesting, 4)));
    let ast = &ast_with(limits);
    check_pattern(ast, "[[[[a]]]]", RegularExpressionFlags::UNICODE_SETS);
    assert_eq!(ast.budget().failure(), None);
    let ast = &ast_with(limits);
    check_pattern(ast, "[[[[[a]]]]]", RegularExpressionFlags::UNICODE_SETS);
    assert_eq!(latched_bound(ast), Some((Bound::RegExpNesting, 4)));
}

// 100,000 nested groups end at the product's bound on the documented stack.
#[test]
fn deep_regular_expressions_fit_the_documented_stack() {
    on_stack(DOCUMENTED_STACK_BYTES, || {
        let n = 100_000;
        let groups = format!("{}a{}", "(".repeat(n), ")".repeat(n));
        let ast = &Ast::for_tests();
        check_pattern(ast, &groups, RegularExpressionFlags::NONE);
        assert_eq!(latched_bound(ast), Some((Bound::RegExpNesting, 256)));
        let classes = format!("{}a{}", "[".repeat(n), "]".repeat(n));
        let ast = &Ast::for_tests();
        check_pattern(ast, &classes, RegularExpressionFlags::UNICODE_SETS);
        assert_eq!(latched_bound(ast), Some((Bound::RegExpNesting, 256)));
    });
}

/// A stack far below what the old recursions needed for a chain of 100,000.
const SMALL_STACK_BYTES: usize = 1 << 20;

// A heritage name of 100,000 members converts to a qualified name in a
// loop, with the innermost name made first, as Go's recursion makes them.
#[test]
fn long_heritage_names_convert_in_a_loop() {
    on_stack(SMALL_STACK_BYTES, || {
        let n = 100_000;
        let ast = &Ast::for_tests();
        let file = parse(
            ast,
            &format!("interface I extends a{} {{}}\n", ".b".repeat(n)),
        );
        assert_eq!(ast.budget().failure(), None);
        let interface = file.statements(ast).nodes(ast).get(0);
        let clause = interface.heritage_clauses(ast).nodes(ast).get(0);
        let reference = clause.types(ast).nodes(ast).get(0);
        assert_eq!(reference.kind(ast), SyntaxKind::TypeReference);
        let mut name = reference.type_name(ast);
        let mut depth = 0;
        let mut previous_pos = i32::MAX;
        while name.kind(ast) == SyntaxKind::QualifiedName {
            // Inner names are made first, so they have lower node ids.
            assert!(name.left(ast).0 < name.0);
            assert!(name.pos(ast) <= previous_pos);
            previous_pos = name.pos(ast);
            name = name.left(ast);
            depth += 1;
        }
        assert_eq!(depth, n);
        assert_eq!(name.text(ast), "a");
    });
}

// The walks of a deep tree that the parser makes in loops (a member chain,
// array types, a binary chain) need no stack: `import.meta` is found in a
// file whose tree is 100,000 deep, and a JSDoc `Object[]...` type is read
// as an object type.
#[test]
fn deep_trees_are_walked_in_loops() {
    on_stack(SMALL_STACK_BYTES, || {
        let n = 100_000;
        let ast = &Ast::for_tests();
        let file = parse(
            ast,
            &format!(
                "export {{}};\nx = a{} + import.meta.url;\n",
                " + a".repeat(n)
            ),
        );
        assert_eq!(ast.budget().failure(), None);
        assert!(file.external_module_indicator.is_some());
        let ast = &Ast::for_tests();
        parse(
            ast,
            &format!(
                "/** @see x\n * @param {{Object{}}} a\n * @param {{number}} a.b\n */\nfunction f(a) {{}}\n",
                "[]".repeat(n)
            ),
        );
        assert_eq!(ast.budget().failure(), None);
    });
}

// `parsed_kind_and_flags` reads a node of the parse from its store's header
// with one read: it is the node's kind and flags, for every node of a
// parse that the store has not published yet.
#[test]
fn parsed_kind_and_flags_reads_the_node() {
    let ast = &Ast::for_tests();
    let text = "class C<T> extends D { m(a?: number) { return a?.b!.c[0](1)<T>; } }\n\
                let x = <T>y, z = (a, b) => a ** b;\n\
                type U = { [K in keyof T]?: T[K] } | `a${T}`;\n";
    let cut = OnceCell::new();
    let mut p = new_parser(ast, &cut);
    p.initialize_state(
        &SourceFileParseOptions {
            file_name: "/a.ts".to_string(),
            path: Path("/a.ts".to_string()),
            ..Default::default()
        },
        text,
        ScriptKind::TS,
    );
    p.store = new_file_store(ast, "/a.ts", FileText::new(text.to_string())).unwrap();
    p.factory = NodeFactory::for_file(ast, p.store);
    p.next_token();
    let statements = p.parse_list_index(
        ParsingContext::SourceElements,
        Parser::parse_toplevel_statement,
    );
    let mut pending: Vec<Node> = statements.to_vec();
    let mut checked = 0;
    while let Some(node) = pending.pop() {
        assert_eq!(
            super::utilities::parsed_kind_and_flags(ast, node),
            (node.kind(ast), node.flags(ast))
        );
        checked += 1;
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    assert!(checked > 50, "{checked} nodes");
}

// The JSDoc comment text keeps the whitespace between words and past the
// margin, as Go `parseJSDocCommentWorker` cuts it (its indent arithmetic is
// the port's saturating steps now).
#[test]
fn jsdoc_comment_text_keeps_its_whitespace() {
    let ast = &Ast::for_tests();
    let file = parse(
        ast,
        "/**\n * Adds   two  numbers.\n *     indented   line\n * @see x\n */\nlet x;\n",
    );
    let statement = file.statements(ast).nodes(ast).get(0);
    let jsdoc = file
        .jsdoc_cache
        .get(&statement)
        .and_then(|jsdocs| jsdocs.first().copied())
        .unwrap();
    assert_eq!(
        crate::scanner_util::get_text_of_js_doc_comment(ast, jsdoc.comment(ast)),
        "Adds   two  numbers.\n    indented   line"
    );
    // An asterisk past the margin: the whitespace after it is kept whole.
    let ast = &Ast::for_tests();
    let file = parse(ast, "/**\n * Adds\n        *   b\n * @see x\n */\nlet x;\n");
    let statement = file.statements(ast).nodes(ast).get(0);
    let jsdoc = file
        .jsdoc_cache
        .get(&statement)
        .and_then(|j| j.first().copied())
        .unwrap();
    assert_eq!(
        crate::scanner_util::get_text_of_js_doc_comment(ast, jsdoc.comment(ast)),
        "Adds\n        b"
    );
}

// Past a limit the parse skips the module references and the top-level
// `await` reparse: their walks would cost the open levels once per word of
// the text, and the parse is not published. A deep `import(` followed by
// many `import` words ends at once, and its `import("m", ...)` is not
// collected.
#[test]
fn a_parse_past_its_limit_collects_no_module_references() {
    let ast = &ast_with(nesting_limit(64));
    let text = format!(
        "x = import(\"m\", {}a;\n{}",
        "(".repeat(3_000),
        "import;\n".repeat(100_000)
    );
    let started = std::time::Instant::now();
    let file = parse(ast, &text);
    assert_eq!(latched_bound(ast), Some((Bound::ParserNesting, 64)));
    assert!(file.imports.is_empty());
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

// `is_start_of_type` recurses through its parenthesized-type lookahead,
// which no parse of a type encloses: `A[` followed by parentheses. The
// lookahead's own level stops it on the documented stack.
#[test]
fn the_parenthesized_type_lookahead_meets_the_bound() {
    on_stack(DOCUMENTED_STACK_BYTES, || {
        let ast = &Ast::for_tests();
        parse(ast, &format!("type T = A[{};\n", "(".repeat(200_000)));
        assert_eq!(
            latched_bound(ast),
            Some((Bound::ParserNesting, Bound::ParserNesting.maximum()))
        );
    });
}

// A lazy JSDoc parse (no `@see` tag, so read on first access) meets the
// bound too, located in the node's file.
#[test]
fn a_lazy_jsdoc_parse_meets_the_bound_in_its_file() {
    let ast = &ast_with(nesting_limit(64));
    let text = format!(
        "let y = 1;\n/** @type {{{}number{}}} */\nlet x;\n",
        "{a: ".repeat(200),
        "}".repeat(200)
    );
    let file = parse(ast, &text);
    assert_eq!(ast.budget().failure(), None);
    let statement = file.statements(ast).nodes(ast).get(1);
    let jsdoc = super::jsdoc::parse_js_doc_for_node(
        ast,
        &SourceFileParseOptions {
            file_name: "/a.ts".to_string(),
            path: Path("/a.ts".to_string()),
            ..Default::default()
        },
        &text,
        ScriptKind::TS,
        statement,
    );
    assert_eq!(jsdoc.len(), 1);
    let Some(Fatal::Limit(limit)) = ast.budget().failure() else {
        panic!("no limit");
    };
    let span = limit.span().unwrap();
    assert_eq!(span.file.0, u32::try_from(statement.file_index()).unwrap());
    assert!(span.start > 11, "{span:?}");
}
