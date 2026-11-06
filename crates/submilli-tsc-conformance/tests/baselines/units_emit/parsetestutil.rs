//! Port of internal/testutil/parsetestutil/parsetestutil.go.

use crate::support::vfstest::{MapFile, MapFs};
use submilli_tsc::ast::{
    NodeVisitorHooks, new_node_visitor, set_node_loc, source_file_diagnostics,
};
use submilli_tsc::frontend::compiler::{
    Program, ProgramInput, ProgramOptions, new_cached_fs_compiler_host,
};
use submilli_tsc::frontend::core_ext::get_script_kind_from_file_name;
use submilli_tsc::frontend::parser::{ParsedSourceFile, SourceFileParseOptions, parse_source_file};
use submilli_tsc::frontend::tspath::Path;
use submilli_tsc::prelude::*;

// Go: testutil/parsetestutil/parsetestutil.go:15 ParseTypeScript
/// Simplifies parsing an input string into a SourceFile for testing purposes.
// PORT: the file is not published (see `load_type_script`).
// Its parse diagnostics, tokens and syntax can be read.
// PORT: no `jsx` parameter: JSX is deleted (R-11), so the file is always
// `/main.ts` (Go `/main.tsx` for `jsx` true).
pub(crate) fn parse_type_script(ast: &Ast, text: &str) -> Node {
    parse_type_script_file(ast, text).root
}

/// `parse_type_script` with the whole parse result (Go reads fields such as
/// `ExternalModuleIndicator` from the returned `*ast.SourceFile`).
pub(crate) fn parse_type_script_file(ast: &Ast, text: &str) -> ParsedSourceFile {
    let file_name = "/main.ts";
    parse_source_file(
        ast,
        &SourceFileParseOptions {
            file_name: file_name.to_string(),
            path: Path(file_name.to_string()),
            ..Default::default()
        },
        FileText::new(text.to_string()),
        get_script_kind_from_file_name(file_name),
    )
}

/// Go `ParseTypeScript` for a file that a test prints, clones or
/// transforms: the program of `text` as `/main.ts`, with no library, and its
/// SourceFile node.
// PORT: the printer and the node clone read the Go file data of a parsed
// file, which a program publishes (a Go file needs no such step).
pub(crate) fn load_type_script(text: &str) -> (Program, Node) {
    let file_name = "/main.ts";
    let fs = MapFs::from_map(vec![(file_name.to_string(), MapFile::from(text))], true).fs();
    let host = new_cached_fs_compiler_host(
        "/",
        fs,
        "/lib",
        None,
        &submilli_tsc::hashing::KeyedState::for_tests(),
    );
    let config = Rc::new(ProgramInput::new(
        Rc::default(),
        vec![file_name.to_string()],
        None,
        "/".to_string(),
    ));
    let program = Program::load(ProgramOptions {
        host,
        config,
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: None,
        skip_module_resolution: false,
    })
    .unwrap_or_else(|message| panic!("cannot load the program: {message}"));
    submilli_tsc_conformance::assert_no_failure(&program, "the load");
    let ast = program.ast();
    let file = ast
        .file_at_path(file_name)
        .map(|file| submilli_tsc::ast::loaded_file(ast, file).root)
        .expect("the program has its one file");
    (program, file)
}

/// Go `diagnosticwriter.WriteFormatDiagnostics(&b, ..., &FormattingOptions{NewLine: "\n"})`
/// of the parse diagnostics of `file`, or None when there are none.
// PORT: the text is only a failure message, so `Debug` of the diagnostics.
fn format_parse_diagnostics(ast: &Ast, file: Node) -> Option<String> {
    let diagnostics = source_file_diagnostics(ast, file);
    if diagnostics.is_empty() {
        return None;
    }
    Some(format!("{:?}", &*diagnostics))
}

// Go: testutil/parsetestutil/parsetestutil.go:25 CheckDiagnostics
/// Asserts that the given file has no parse diagnostics.
pub(crate) fn check_diagnostics(ast: &Ast, file: Node) -> Result<(), String> {
    match format_parse_diagnostics(ast, file) {
        Some(text) => Err(text),
        None => Ok(()),
    }
}

// Go: testutil/parsetestutil/parsetestutil.go:37 CheckDiagnosticsMessage
/// Asserts that the given file has no parse diagnostics and asserts the given message.
pub(crate) fn check_diagnostics_message(
    ast: &Ast,
    file: Node,
    message: &str,
) -> Result<(), String> {
    match format_parse_diagnostics(ast, file) {
        Some(text) => Err(format!("{message}{text}")),
        None => Ok(()),
    }
}

// Go: testutil/parsetestutil/parsetestutil.go:48 newSyntheticRecursiveVisitor
// Go: testutil/parsetestutil/parsetestutil.go:86 MarkSyntheticRecursive
/// Sets the Loc of the given node and every Node in its subtree to an undefined TextRange (-1,-1).
// PORT: a Rust node list or modifier list gets its `Loc` when it is made
// (see `ast::factory::new_node_list_with_loc`), so the list hooks cannot
// write it. The Go tests call this only on factory trees, whose lists
// already have an undefined `Loc`.
pub(crate) fn mark_synthetic_recursive(ast: &Ast, node: Node) {
    let hooks = NodeVisitorHooks::<()> {
        visit_node: Some(Rc::new(|node: Node, v: &mut _| {
            if node.is_some() {
                set_node_loc(ast, node, TextRange::undefined());
            }
            v.visit_node(node)
        })),
        visit_token: Some(Rc::new(|node: Node, v: &mut _| {
            if node.is_some() {
                set_node_loc(ast, node, TextRange::undefined());
            }
            v.visit_node(node)
        })),
        ..Default::default()
    };
    let mut v = new_node_visitor(
        ast,
        |node: Node, v: &mut _| v.visit_each_child(node),
        None,
        hooks,
        (),
    );
    v.visit_node(node);
}
