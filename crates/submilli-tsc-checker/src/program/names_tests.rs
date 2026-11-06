//! Tests of `core::names` (the syntax crate) that load or check a program.
//! The syntax crate can do neither, so they are here (ARC-007).

use crate::prelude::*;

/// A program made by the loader, with `source` as its one file.
fn program_of(tag: &str, source: &str) -> crate::frontend::compiler::Program {
    let dir = std::env::temp_dir().join(format!("submilli_tsc_names_{}_{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.ts"), source).unwrap();
    std::fs::write(
        dir.join("tsconfig.json"),
        r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.ts"] }"#,
    )
    .unwrap();
    let config = dir.join("tsconfig.json");
    let program = crate::program::load_input(
        crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()).unwrap(),
    )
    .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
    let _ = std::fs::remove_dir_all(&dir);
    program
}

/// The name of the first declaration of the one file of `program`.
fn first_declared_name(program: &crate::frontend::compiler::Program) -> Name {
    let ast = program.ast();
    let file = crate::program::source_files(program)
        .into_iter()
        .find(|&file| {
            crate::ast::source_file_info(ast, file)
                .file_name
                .ends_with("/a.ts")
        })
        .expect("a.ts is in the program");
    let statement = file
        .statements(ast)
        .into_iter()
        .next()
        .expect("a statement");
    let declaration = statement
        .declaration_list(ast)
        .declarations(ast)
        .nodes(ast)
        .into_iter()
        .next()
        .expect("a declaration");
    declaration.name(ast).text_name(ast)
}

/// A private name is looked up in each enclosing class with a text of that
/// class, which the lookup does not keep: D classes and P names ask for D * P
/// texts, and a program holds only what it declares.
#[test]
fn a_lookup_keeps_no_computed_text() {
    const DEPTH: usize = 40;
    let mut source = String::from("class A {\n");
    for i in 0..DEPTH {
        source.push_str(&format!("#p{i} = 0;\n"));
    }
    source.push_str("m(x: A) {\n");
    source.push_str(&"class B { m() {\n".repeat(DEPTH));
    for i in 0..DEPTH {
        source.push_str(&format!("x.#p{i};\n"));
    }
    source.push_str(&"} }\n".repeat(DEPTH));
    source.push_str("} }\n");
    let program = program_of("private", &source);
    let names = &program.ast().names;
    let before = names.next_sequence();
    let mut pool = crate::program::CheckerPool::new(&program);
    for file in crate::program::source_files(&program) {
        let _ = crate::program::get_semantic_diagnostics(&mut pool, file);
    }
    drop(pool);
    let added = names.next_sequence() - before;
    assert!(
        (added as usize) < DEPTH * DEPTH / 4,
        "{added} names added for {DEPTH} classes and names"
    );
}

/// Two programs in a process each keep their names: ids restart in each, so
/// one id has a text in each program, a read through its own `Ast` keeps
/// its text while the other loads and after it drops, and a load does not
/// depend on what ran before.
#[test]
fn two_programs_have_names_of_their_own() {
    let first = program_of("first", "const onlyInFirst = 1;\n");
    let name = first_declared_name(&first);
    let second = program_of("second", "const onlyInSecond = 2;\n");
    let other = first_declared_name(&second);
    assert_eq!(name.id(), other.id(), "ids restart in each program");
    assert_eq!(first.ast().names.text(&name), "onlyInFirst");
    assert_eq!(second.ast().names.text(&other), "onlyInSecond");
    drop(second);
    assert_eq!(first.ast().names.text(&name), "onlyInFirst");
    assert_eq!(first.ast().names.intern("onlyInFirst"), name);
}
