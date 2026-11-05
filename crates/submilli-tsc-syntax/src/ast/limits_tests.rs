//! The bounds of the syntax tree's walks (D-071): the recursions that follow
//! a chain the parser builds in a loop run as loops, the visitor's depth and
//! the dynamic-import scan are bounded, and the recursions over nested
//! syntax, which the parser's nesting bound caps (D-070), fit the documented
//! stack at that bound.

use submilli_tsc_core::budget::{Bound, Budget, Limits};
use submilli_tsc_core::failure::{Fatal, LimitReason};
use submilli_tsc_core::hashing::KeyedState;

use crate::ast::file_info::publish_parse;
use crate::frontend::prelude::*;

/// The stack the runtime gives a compilation (its `COMPILER_STACK_BYTES`),
/// which the bounds are chosen for (D-070).
const DOCUMENTED_STACK_BYTES: usize = 16 << 20;

/// A stack on which a recursion along a chain of `CHAIN` links overflows.
const SMALL_STACK_BYTES: usize = 1 << 20;

/// Links of a chain the parser builds in a loop: deeper than any recursion
/// of the walks above can go on `SMALL_STACK_BYTES`.
const CHAIN: usize = 100_000;

fn ast_with(limits: Limits) -> Ast {
    Ast::new(KeyedState::for_tests(), Budget::with_limits(limits))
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

/// The first statement of `file`.
fn first_statement(ast: &Ast, file: Node) -> Node {
    file.statements(ast).get(0)
}

/// The node at the end of the `step` chain from `node`: `step` gives the
/// next link, nil at the end.
fn last_link(ast: &Ast, node: Node, step: impl Fn(&Ast, Node) -> Node) -> Node {
    let mut node = node;
    loop {
        let next = step(ast, node);
        if next.is_nil() {
            return node;
        }
        node = next;
    }
}

// The walks along `a.b.c...` and `A.B.C...` chains are loops, as the parser's
// chains are: on a 1 MiB stack, where a recursion along 100,000 links would
// overflow, each gives Go's answer.
#[test]
fn chain_walks_are_loops() {
    on_stack(SMALL_STACK_BYTES, || {
        let ast = &Ast::for_tests();
        let text = format!(
            "x = a{};\nlet y: A{};\n",
            ".b".repeat(CHAIN),
            ".B".repeat(CHAIN)
        );
        let file = publish_parse(ast, "/chains.ts", FileText::new(text));
        assert!(ast.budget().failure().is_none());
        let access = first_statement(ast, file).expression(ast).right(ast);
        assert_eq!(access.kind(ast), SyntaxKind::PropertyAccessExpression);
        let declaration = file.statements(ast).get(1);
        let declaration = declaration
            .declaration_list(ast)
            .declarations(ast)
            .nodes(ast)
            .get(0);
        let qualified = declaration.type_(ast).type_name(ast);
        assert_eq!(qualified.kind(ast), SyntaxKind::QualifiedName);

        assert!(is_dotted_name(ast, access));
        assert!(is_entity_name_expression(ast, access));
        assert!(is_property_access_entity_name_expression(ast, access));
        let first = get_first_identifier(ast, access);
        assert_eq!(first.text(ast), "a");
        assert_eq!(get_first_identifier(ast, qualified).text(ast), "A");
        let dotted = entity_name_to_string(ast, access, None);
        assert_eq!(dotted.len(), 1 + 2 * CHAIN);
        assert!(dotted.starts_with("a.b.b") && dotted.ends_with(".b"));
        let qualified_text = entity_name_to_string(ast, qualified, None);
        assert_eq!(qualified_text.len(), 1 + 2 * CHAIN);

        // The walks over the whole tree.
        let names = source_file_get_name_table(ast, file);
        assert_eq!(names.get("a"), Some(&3));
        assert_eq!(names.get("b"), Some(&-1));
        assert!(source_file_has_identifier(ast, file, "B"));
        assert!(source_file_get_declaration_map(ast, file).contains_key("y"));
        assert!(ast.budget().failure().is_none());
    });
}

/// A visitor whose callback visits the children of each node, as the deep
/// clone, the node builder and the printer do, and the deepest level it
/// reached.
fn visit_all(ast: &Ast, node: Node) -> usize {
    let deepest = std::rc::Rc::new(std::cell::Cell::new(0usize));
    let depth = std::rc::Rc::new(std::cell::Cell::new(0usize));
    let (seen, level) = (std::rc::Rc::clone(&deepest), std::rc::Rc::clone(&depth));
    let mut visitor = new_node_visitor(
        ast,
        move |node: Node, v: &mut NodeVisitor<'_, ()>| {
            level.set(level.get() + 1);
            seen.set(seen.get().max(level.get()));
            let visited = v.visit_each_child(node);
            level.set(level.get() - 1);
            visited
        },
        None,
        NodeVisitorHooks::default(),
        (),
    );
    visitor.visit_node(node);
    deepest.get()
}

// The depth of a visit is bounded (`Bound::SyntaxVisitDepth`): a chain of
// 100,000 links visits 4,096 levels, latches the limit at the node it would
// enter, and keeps the rest unvisited. At the bound the walk fits the
// documented stack.
#[test]
fn the_visitor_depth_meets_its_bound() {
    on_stack(DOCUMENTED_STACK_BYTES, || {
        let ast = &Ast::for_tests();
        let text = format!("let y: T{};\n", "[]".repeat(CHAIN));
        let file = publish_parse(ast, "/visit.ts", FileText::new(text));
        assert!(ast.budget().failure().is_none());
        let deepest = visit_all(ast, file);
        assert_eq!(deepest as u64, Bound::SyntaxVisitDepth.maximum());
        assert_eq!(
            latched_bound(ast),
            Some((Bound::SyntaxVisitDepth, Bound::SyntaxVisitDepth.maximum()))
        );
        let Some(Fatal::Limit(limit)) = ast.budget().failure() else {
            panic!("a limit");
        };
        let span = limit.span().expect("a located limit");
        assert_eq!(span.file.0, u32::try_from(file.file_index()).unwrap());
    });
    // A tree within the bound visits every level.
    let ast = &Ast::for_tests();
    let file = publish_parse(ast, "/shallow.ts", "let y: T[][][];\n");
    assert_eq!(visit_all(ast, file), 9);
    assert!(ast.budget().failure().is_none());
}

// The deep clone is a visitor whose callback clones each node and visits its
// children: on a chain past the bound it latches the bound and fits the
// documented stack, in a debug build as in a release build.
#[test]
fn a_deep_clone_meets_the_visitor_bound() {
    on_stack(DOCUMENTED_STACK_BYTES, || {
        let ast = &Ast::for_tests();
        let text = format!("let y: T{};\n", "[]".repeat(CHAIN));
        let file = publish_parse(ast, "/clone.ts", FileText::new(text));
        let statement = first_statement(ast, file);
        let declaration = statement
            .declaration_list(ast)
            .declarations(ast)
            .nodes(ast)
            .get(0);
        let clone = NodeFactory::new(ast).deep_clone_node(declaration.type_(ast));
        assert_eq!(clone.kind(ast), SyntaxKind::ArrayType);
        assert_eq!(
            latched_bound(ast),
            Some((Bound::SyntaxVisitDepth, Bound::SyntaxVisitDepth.maximum()))
        );
    });
}

// Once the budget holds a failure, a visitor visits nothing more.
#[test]
fn a_visitor_stops_after_a_failure() {
    let ast = &Ast::for_tests();
    let file = publish_parse(ast, "/after.ts", "let y: T[][][];\n");
    ast.fail("an earlier failure");
    assert_eq!(visit_all(ast, file), 0);
}

/// The text of the I-018 shape: `depth` open parentheses after `x = import(`,
/// then `words` lines of `import;`.
fn import_words_in_depth(depth: usize, words: usize) -> String {
    format!(
        "x = import({}\n{}",
        "(".repeat(depth),
        "import;\n".repeat(words)
    )
}

// The dynamic-import scan of a file costs, for each `import` or `require`
// word, the levels and children that the descent to its node passes (I-018):
// its steps are bounded (`Bound::DynamicImportWalk`). The parse scans the
// file for its module references, so a parse past the bound latches the
// limit; then the scan has stopped. Below the bound it finds every call.
#[test]
fn the_dynamic_import_walk_meets_its_bound() {
    let limits = Limits::PRODUCT.with_bound(Bound::DynamicImportWalk, 10_000);
    let ast = &ast_with(limits);
    let _ = publish_parse(
        ast,
        "/import-words.ts",
        FileText::new(import_words_in_depth(100, 1000)),
    );
    assert_eq!(latched_bound(ast), Some((Bound::DynamicImportWalk, 10_000)));
    let Some(Fatal::Limit(limit)) = ast.budget().failure() else {
        panic!("a limit");
    };
    assert!(limit.span().is_some(), "the limit is located");

    // Within the bound: every import call, in text order.
    let ast = &Ast::for_tests();
    let file = publish_parse(
        ast,
        "/imports.ts",
        "x = import(\"a\");\ny = ((import(\"b\")));\n// import\nz = require;\n",
    );
    let mut found = Vec::new();
    for_each_dynamic_import_or_require_call(ast, file, false, true, &mut |_, argument| {
        found.push(argument.text(ast).to_string());
        false
    });
    assert_eq!(found, ["a", "b"]);
    assert!(ast.budget().failure().is_none());
}

/// Text that nests `form` past the parser's bound, so the parse latches its
/// limit and leaves a tree as deep as the parser allows.
fn past_the_parser_bound(open: &str, middle: &str, close: &str) -> String {
    let n = usize::try_from(Bound::ParserNesting.maximum()).unwrap() + 100;
    format!("{}{middle}{}", open.repeat(n), close.repeat(n))
}

// The recursions that follow nested syntax (blocks, namespaces,
// parentheses, labels, nested patterns) are capped by the parser's nesting
// bound (D-070). At that bound each fits the documented stack, in a debug
// build as in a release build.
#[test]
fn nested_syntax_walks_fit_the_documented_stack() {
    on_stack(DOCUMENTED_STACK_BYTES, || {
        let ast = &Ast::for_tests();
        let text = format!(
            "function f() {}\n",
            past_the_parser_bound("{", "return 1;", "}")
        );
        let file = publish_parse(ast, "/returns.ts", FileText::new(text));
        assert_eq!(
            latched_bound(ast).map(|(bound, _)| bound),
            Some(Bound::ParserNesting)
        );
        let body = first_statement(ast, file).body(ast);
        let mut returns = 0;
        for_each_return_statement(ast, body, |_| {
            returns += 1;
            false
        });
        assert!(returns <= 1);

        let ast = &Ast::for_tests();
        let text = past_the_parser_bound("namespace a {", "export const x = 1;", "}");
        let file = publish_parse(ast, "/namespaces.ts", FileText::new(text));
        let namespace = first_statement(ast, file);
        assert_eq!(namespace.kind(ast), SyntaxKind::ModuleDeclaration);
        let _ = get_module_instance_state(ast, namespace);

        let ast = &Ast::for_tests();
        let text = format!("{};\n", past_the_parser_bound("(", "x", ")"));
        let file = publish_parse(ast, "/parentheses.ts", FileText::new(text));
        let innermost = last_link(ast, first_statement(ast, file).expression(ast), |ast, n| {
            if n.kind(ast) == SyntaxKind::ParenthesizedExpression {
                n.expression(ast)
            } else {
                Node::NIL
            }
        });
        let _ = is_write_access(ast, innermost);

        let ast = &Ast::for_tests();
        let text = format!("{}for (;;);\n", "a: ".repeat(5000));
        let file = publish_parse(ast, "/labels.ts", FileText::new(text));
        let _ = is_iteration_statement(ast, first_statement(ast, file), true);

        let ast = &Ast::for_tests();
        let text = format!("{} = x;\n", past_the_parser_bound("[", "a", "]"));
        let file = publish_parse(ast, "/patterns.ts", FileText::new(text));
        let pattern = first_statement(ast, file).expression(ast).left(ast);
        let innermost = last_link(ast, pattern, |ast, n| {
            if n.kind(ast) == SyntaxKind::ArrayLiteralExpression {
                n.elements(ast).first().unwrap_or_default()
            } else {
                Node::NIL
            }
        });
        let _ =
            is_array_literal_or_object_literal_destructuring_pattern(ast, innermost.parent(ast));
    });
}
