//! The grammar a file is parsed in (row `typed-multi-catch`, the
//! operator's O-96; PRF-012): Submilli's takes several catch clauses of a
//! `try`, the pin's one (TS1005 at the second `catch`, which it parses as
//! no statement it knows).

use submilli_tsc_core::budget::{Budget, Limits};
use submilli_tsc_core::hashing::KeyedState;

use crate::frontend::prelude::*;
use crate::printer::{PrintHandlers, PrinterOptions, new_printer};

const SOURCE: &str = "try { a(); } catch (e: TypeError) { b(); } catch ({ message }: RangeError) { c(); } catch { d(); } finally { f(); }\n";

fn parse(ast: &Ast, text: &str, grammar: Grammar) -> ParsedSourceFile {
    parse_source_file(
        ast,
        &SourceFileParseOptions {
            file_name: "/a.ts".to_string(),
            path: Path("/a.ts".to_string()),
            grammar,
            ..Default::default()
        },
        FileText::new(text.to_string()),
        ScriptKind::TS,
    )
}

fn new_ast() -> Ast {
    Ast::new(
        KeyedState::for_tests(),
        Budget::with_limits(Limits::PRODUCT),
    )
}

/// The `try` statements of the file, in order.
fn try_statements(ast: &Ast, root: Node) -> Vec<Node> {
    let mut found = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind(ast) == SyntaxKind::TryStatement {
            found.push(node);
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    found
}

/// The text of `node` in `text`, from its first token.
fn node_text<'t>(ast: &Ast, root: Node, node: Node, text: &'t str) -> &'t str {
    let start = crate::scanner_util::get_token_pos_of_node(ast, node, root, false);
    &text[usize::try_from(start).unwrap()..usize::try_from(node.end(ast)).unwrap()]
}

#[test]
fn submilli_grammar_takes_several_catch_clauses() {
    let ast = new_ast();
    let file = parse(&ast, SOURCE, Grammar::Submilli);
    assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics);
    let statements = try_statements(&ast, file.root);
    assert_eq!(statements.len(), 1);
    let statement = statements[0];
    assert_eq!(
        node_text(&ast, file.root, statement.catch_clause(&ast), SOURCE),
        "catch (e: TypeError) { b(); }"
    );
    let later: Vec<&str> = statement
        .later_catch_clauses(&ast)
        .nodes(&ast)
        .iter()
        .map(|clause| node_text(&ast, file.root, clause, SOURCE))
        .collect();
    assert_eq!(
        later,
        ["catch ({ message }: RangeError) { c(); }", "catch { d(); }"]
    );
    assert_eq!(
        node_text(&ast, file.root, statement.finally_block(&ast), SOURCE),
        "{ f(); }"
    );
    // Each later clause is a child of the statement, in order, between
    // the first clause and the `finally`.
    let mut children = Vec::new();
    statement.for_each_child(&ast, |child| {
        children.push(child.kind(&ast));
        false
    });
    assert_eq!(
        children,
        [
            SyntaxKind::Block,
            SyntaxKind::CatchClause,
            SyntaxKind::CatchClause,
            SyntaxKind::CatchClause,
            SyntaxKind::Block
        ]
    );
    // A `try` of one clause, and of none, has no later clauses.
    let ast = new_ast();
    let file = parse(
        &ast,
        "try { } catch (e) { }\ntry { } finally { }\n",
        Grammar::Submilli,
    );
    assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics);
    for statement in try_statements(&ast, file.root) {
        assert!(statement.later_catch_clauses(&ast).nodes(&ast).is_empty());
    }
}

#[test]
fn the_pins_grammar_takes_one_catch_clause() {
    let ast = new_ast();
    let file = parse(&ast, SOURCE, Grammar::Pin);
    let codes: Vec<i32> = file.diagnostics.iter().map(|d| d.code()).collect();
    assert!(codes.contains(&1005), "{codes:?}");
    for statement in try_statements(&ast, file.root) {
        assert!(statement.later_catch_clauses(&ast).nodes(&ast).is_empty());
    }
    // The default is the pin's.
    assert_eq!(SourceFileParseOptions::default().grammar, Grammar::Pin);
}

#[test]
fn a_try_of_several_catch_clauses_prints_each() {
    let ast = new_ast();
    let file = parse(&ast, SOURCE, Grammar::Submilli);
    let mut printer = new_printer(
        &ast,
        PrinterOptions::default(),
        PrintHandlers::default(),
        None,
    );
    let printed = printer.emit_source_file_exported(file.root);
    let expected = "try {\n    a();\n}\ncatch (e: TypeError) {\n    b();\n}\ncatch ({ message }: RangeError) {\n    c();\n}\ncatch {\n    d();\n}\nfinally {\n    f();\n}\n";
    assert_eq!(printed, expected);
}

#[test]
fn a_clone_of_a_try_keeps_its_later_catch_clauses() {
    let ast = new_ast();
    let file = parse(&ast, SOURCE, Grammar::Submilli);
    let statement = try_statements(&ast, file.root)[0];
    let original: Vec<Node> = statement
        .later_catch_clauses(&ast)
        .nodes(&ast)
        .iter()
        .collect();
    let factory = NodeFactory::new(&ast);
    // A shallow clone shares the clauses; a deep one (the visitor, the
    // update) makes new ones, in order.
    let shallow = factory.clone_node(statement);
    assert_ne!(shallow, statement);
    let shared: Vec<Node> = shallow
        .later_catch_clauses(&ast)
        .nodes(&ast)
        .iter()
        .collect();
    assert_eq!(shared, original);
    let deep = factory.deep_clone_node(statement);
    let cloned: Vec<Node> = deep.later_catch_clauses(&ast).nodes(&ast).iter().collect();
    assert_eq!(cloned.len(), 2);
    for (clone, clause) in cloned.iter().zip(original.iter()) {
        assert_ne!(clone, clause);
        assert_eq!(clone.kind(&ast), SyntaxKind::CatchClause);
        assert_eq!(
            clone.variable_declaration(&ast).is_some(),
            clause.variable_declaration(&ast).is_some()
        );
    }
}
