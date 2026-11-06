//! Tests of `ast::store` (the syntax crate) that load a program. The syntax
//! crate cannot load one, so they are here (ARC-007).

use crate::prelude::*;

/// A program of the one file `a.ts` with text `text`, with no library.
fn program_of(text: &str) -> crate::frontend::compiler::Program {
    program_of_files(&[("a.ts", text)])
}

/// A program of `files` (names and texts), with no library.
fn program_of_files(files: &[(&str, &str)]) -> crate::frontend::compiler::Program {
    static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "store_program-{}-{}",
        std::process::id(),
        CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let names: Vec<String> = files.iter().map(|(name, _)| format!("{name:?}")).collect();
    let config = dir.join("tsconfig.json");
    std::fs::write(
        &config,
        format!(
            r#"{{ "compilerOptions": {{ "noLib": true, "types": [] }}, "files": [{}] }}"#,
            names.join(",")
        ),
    )
    .unwrap();
    let program = crate::program::load_input(
        crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()).unwrap(),
    )
    .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
    let _ = std::fs::remove_dir_all(&dir);
    program
}

/// The SourceFile node of the one file of `program_of`.
fn root_of(program: &crate::frontend::compiler::Program) -> Node {
    crate::program::source_files(program)[0]
}

/// The name of the first variable of `root`.
fn first_name(ast: &Ast, root: Node) -> Node {
    let statement = root.statements(ast).get(0);
    let declarations = statement.declaration_list(ast).declarations(ast);
    declarations.nodes(ast).get(0).name(ast)
}

// File ids start at 0 in each `Ast`, so a node of two live programs can have
// one handle. Everything a read computes once is the program's own: the
// node text, the tables of the file, the line map and the node ids.
#[test]
fn two_live_programs_keep_their_files_apart() {
    let a = program_of("const alpha = 1;\nconst beta = 'é';\n");
    let b = program_of("const gamma = 2;\n\n\nconst delta = 3;\n");
    let (ast_a, ast_b) = (a.ast(), b.ast());
    let (root_a, root_b) = (root_of(&a), root_of(&b));
    assert_eq!(root_a.file_index(), 0);
    assert_eq!(root_a, root_b, "the same handle in each program");
    let (alpha, gamma) = (first_name(ast_a, root_a), first_name(ast_b, root_b));
    assert_eq!(alpha, gamma, "the same handle in each program");
    // Each read twice and by turns: the first read of a program must not
    // answer the other one.
    for _ in 0..2 {
        assert_eq!(alpha.text(ast_a), "alpha");
        assert_eq!(gamma.text(ast_b), "gamma");
        assert!(source_file_has_identifier(ast_a, root_a, "beta"));
        assert!(!source_file_has_identifier(ast_b, root_b, "beta"));
        assert!(source_file_has_identifier(ast_b, root_b, "delta"));
        assert!(source_file_get_name_table(ast_a, root_a).contains_key("alpha"));
        assert!(!source_file_get_name_table(ast_b, root_b).contains_key("alpha"));
        assert!(source_file_get_declaration_map(ast_a, root_a).contains_key("beta"));
        assert!(source_file_get_declaration_map(ast_b, root_b).contains_key("delta"));
        assert_eq!(
            crate::scanner_util::get_ecma_line_starts(ast_a, root_a).len(),
            3
        );
        assert_eq!(
            crate::scanner_util::get_ecma_line_starts(ast_b, root_b).len(),
            5
        );
        assert_eq!(source_file_ecma_line_map(ast_b, root_b).len(), 5);
        let ascii = source_file_get_position_map(ast_b, root_b);
        assert!(ascii.entries.is_empty(), "program B is ASCII");
        assert!(
            !source_file_get_position_map(ast_a, root_a)
                .entries
                .is_empty()
        );
    }
    // Each `Ast` gives ids in its own order.
    assert_eq!(get_node_id(ast_a, alpha), 1);
    assert_eq!(get_node_id(ast_a, root_a), 2);
    assert_eq!(get_node_id(ast_b, root_b), 1);
    assert_eq!(get_node_id(ast_b, gamma), 2);
    assert_eq!(get_node_id(ast_a, root_a), 2);
}

// The caches of an `Ast` go by file: each file of one program has its own
// tables, whichever is read first.
#[test]
fn the_caches_of_an_ast_go_by_file() {
    let program = program_of_files(&[
        ("a.ts", "export const alpha = 1;\n"),
        ("b.ts", "export const beta = 'é';\n\n"),
    ]);
    let ast = program.ast();
    let roots = crate::program::source_files(&program);
    let (a, b) = (roots[0], roots[1]);
    assert!(source_file_has_identifier(ast, a, "alpha"));
    assert!(!source_file_has_identifier(ast, b, "alpha"));
    assert!(source_file_get_name_table(ast, a).contains_key("alpha"));
    assert!(source_file_get_name_table(ast, b).contains_key("beta"));
    assert!(source_file_get_declaration_map(ast, a).contains_key("alpha"));
    assert!(source_file_get_declaration_map(ast, b).contains_key("beta"));
    assert!(source_file_get_position_map(ast, a).entries.is_empty());
    assert!(!source_file_get_position_map(ast, b).entries.is_empty());
    assert_eq!(source_file_ecma_line_map(ast, a).len(), 2);
    assert_eq!(source_file_ecma_line_map(ast, b).len(), 3);
}

// A program reads its lazy JSDoc from its own file, and the second read
// gives the same nodes.
#[test]
fn two_live_programs_keep_their_lazy_js_doc() {
    let a = program_of("/** First. */\nfunction f() {}\n");
    let b = program_of("/** The second one, longer. */\nfunction f() {}\n");
    let (ast_a, ast_b) = (a.ast(), b.ast());
    let (root_a, root_b) = (root_of(&a), root_of(&b));
    let (f_a, f_b) = (
        root_a.statements(ast_a).get(0),
        root_b.statements(ast_b).get(0),
    );
    assert_eq!(f_a, f_b, "the same handle in each program");
    assert!(f_a.eager_js_doc(ast_a, root_a).is_empty(), "nothing parsed");
    let doc_a = f_a.js_doc(ast_a, root_a).to_vec();
    assert_eq!(doc_a.len(), 1);
    assert!(
        f_b.eager_js_doc(ast_b, root_b).is_empty(),
        "the other program has parsed nothing"
    );
    let doc_b = f_b.js_doc(ast_b, root_b).to_vec();
    assert_eq!(doc_b.len(), 1);
    let made = synthetic_slot_count(ast_a);
    assert_eq!(f_a.js_doc(ast_a, root_a).to_vec(), doc_a, "the same nodes");
    assert_eq!(synthetic_slot_count(ast_a), made, "one parse");
    assert_eq!(f_a.eager_js_doc(ast_a, root_a).to_vec(), doc_a);
    assert_eq!(doc_a[0].end(ast_a), 13);
    assert_eq!(doc_b[0].end(ast_b), 30);
    drop(b);
    assert_eq!(doc_a[0].end(ast_a), 13, "a drop leaves the other program");
}

// A program owns its synthetic nodes, so the JSDoc nodes of a lazy parse go
// with the program, as the file that caches them does.
#[test]
fn lazy_js_doc_nodes_go_with_their_program() {
    let program = program_of("/** First. */\nfunction f() {}\n");
    let ast = program.ast();
    let root = root_of(&program);
    let f = root.statements(ast).get(0);
    let before = synthetic_live_slot_count(ast);
    let doc = f.js_doc(ast, root).to_vec();
    assert_eq!(doc.len(), 1);
    assert!(
        synthetic_live_slot_count(ast) > before + 1,
        "the parse made nodes"
    );
    let chunk = crate::ast::synthetic::data_chunk_of(ast, doc[0]);
    drop(program);
    assert!(chunk.upgrade().is_none(), "the drop frees the JSDoc nodes");
}

// A factory node that copied `HAS_JS_DOC` keeps its lazy JSDoc as a parsed
// node does: a second read gives the same nodes, and the eager read finds
// them.
#[test]
fn a_factory_node_keeps_its_lazy_js_doc_in_the_caches() {
    let program = program_of("/** Doc. */\nfunction f() {}\n");
    let ast = program.ast();
    let root = root_of(&program);
    let f = root.statements(ast).get(0);
    let clone = NodeFactory::new(ast).new_identifier("g");
    set_node_flags(ast, clone, NodeFlags::HAS_JS_DOC);
    set_node_loc(ast, clone, f.loc(ast));
    assert!(clone.eager_js_doc(ast, root).is_empty(), "nothing parsed");
    let first = clone.js_doc(ast, root).to_vec();
    assert_eq!(first.len(), 1);
    assert_eq!(clone.js_doc(ast, root).to_vec(), first, "one parse");
    assert_eq!(clone.eager_js_doc(ast, root).to_vec(), first);
    assert_eq!(clone.js_doc(ast, root).get(0), first[0]);
}

// An `Ast` publishes once, and a file parsed after that takes the id after
// the published ones, so it names no published file. It stays a store.
#[test]
fn a_parse_after_the_publish_takes_the_next_id() {
    let program = program_of("const x = 1;\n");
    let ast = program.ast();
    let late = new_file_store(ast, "/late.ts", "").unwrap();
    assert_eq!(late, 1, "the id after the published file");
    let name = NodeFactory::for_file(ast, late).new_identifier("late");
    freeze_file_store(ast, late);
    assert_eq!(name.text(ast), "late");
    assert!(!is_published(ast, late));
    assert_eq!(unpublished_file_ids(ast), 1..2);
    assert_eq!(first_name(ast, root_of(&program)).text(ast), "x");
    assert_eq!(
        publish_file_stores(ast, Vec::new()).unwrap_err().message(),
        "publish_file_stores: an Ast publishes once"
    );
    assert_eq!(first_name(ast, root_of(&program)).text(ast), "x");

    let unpublished = Ast::for_tests();
    new_file_store(&unpublished, "/a.ts", "");
    let error = publish_file_stores(&unpublished, Vec::new()).unwrap_err();
    assert!(
        error
            .message()
            .starts_with("publish_file_stores: a publish needs one LoadedFile per store"),
        "{error}"
    );
    assert_eq!(
        unpublished_file_ids(&unpublished),
        0..1,
        "nothing published"
    );
}
