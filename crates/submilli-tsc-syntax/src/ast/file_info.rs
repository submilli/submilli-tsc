//! The fields of Go `ast.SourceFile` that the parser sets (`SourceFileInfo`,
//! the pragmas, references and directives it holds), the lazy JSDoc parse of
//! a published file, and the file info of the stores that a load or a test
//! publishes. They read the `Ast` and the parser, never a program; the
//! program crate's publish fills them for each program file.

use crate::frontend::parser::{
    ExternalModuleIndicatorOptions, ParsedSourceFile, SourceFileParseOptions,
};
use crate::frontend::tspath;
use crate::frontend::tspath::Path as TsPath;
use crate::prelude::*;
use std::cell::OnceCell;
use std::ops::Deref;
use std::rc::Rc;

/// Go `ast.PragmaArgument`.
#[derive(Clone, Debug, Default)]
pub struct PragmaArgument {
    pub name: String,
    pub value: String,
    pub range: TextRange,
}

/// Go `ast.Pragma`. `kind` is the comment kind (Go `CommentRange.Kind`).
#[derive(Clone, Debug)]
pub struct Pragma {
    pub name: String,
    pub args: IndexMap<String, PragmaArgument>,
    pub range: TextRange,
    pub kind: SyntaxKind,
}

/// Go `ast.CheckJsDirective`.
#[derive(Clone, Copy, Debug, Default)]
pub struct CheckJsDirective {
    pub enabled: bool,
    pub range: TextRange,
}

/// Go `ast.FileReference`.
#[derive(Clone, Debug, Default)]
pub struct FileReference {
    pub range: TextRange,
    pub file_name: String,
    pub resolution_mode: ResolutionMode,
    pub preserve: bool,
}

/// Go `ast.CommentDirective`.
#[derive(Clone, Copy, Debug, Default)]
pub struct CommentDirective {
    pub loc: TextRange,
    pub kind: CommentDirectiveKind,
}

/// Go `ast.SourceFileMetaData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceFileMetaData {
    pub package_json_type: String,
    pub package_json_directory: String,
    pub implied_node_format: ModuleKind,
}

/// Go `ast.SourceFile` fields set by the parser and the program.
///
/// The fields that walk the tree (external module indicator, imports, ...)
/// are in `LateSourceFileInfo`, reached through `Deref`. The Go frontend
/// sets both parts when it builds the file (`publish`).
// PORT: the program sets Go `SourceFile.Metadata` and the default library
// flag, so they are in `Program::file_meta`.
// The default value is the info of no file: what a read of a file id that
// names no published file gets after it latches an internal error
// (`loaded_file`).
#[derive(Default)]
pub struct SourceFileInfo {
    pub file_name: String,
    pub path: String,
    pub is_declaration_file: bool,
    pub script_kind: ScriptKind,
    pub pragmas: Vec<Pragma>,
    pub check_js_directive: Option<CheckJsDirective>,
    pub referenced_files: Vec<FileReference>,
    pub type_reference_directives: Vec<FileReference>,
    pub lib_reference_directives: Vec<FileReference>,
    pub comment_directives: Vec<CommentDirective>,
    // PERF: the diagnostic list is shared with the parsed file of the Go
    // frontend, not copied.
    pub diagnostics: Rc<[Diagnostic]>,
    /// True when a JSDoc cache miss means "not parsed" (Go parses lazily).
    pub has_lazy_js_doc: bool,
    /// Go `ParseOptions().ExternalModuleIndicatorOptions`. With the name,
    /// path and script kind, the parse options that a lazy JSDoc parse
    /// reads (`resolve_lazy_js_doc`).
    external_module_indicator_options: ExternalModuleIndicatorOptions,
    /// Set with the other fields: every constructor makes it.
    late: LateSourceFileInfo,
}

impl Deref for SourceFileInfo {
    type Target = LateSourceFileInfo;

    fn deref(&self) -> &LateSourceFileInfo {
        &self.late
    }
}

/// Go `ast.SourceFile` fields that need the installed tree.
#[derive(Default)]
pub struct LateSourceFileInfo {
    pub file_index: usize,
    pub external_module_indicator: Node,
    pub imports: Vec<Node>,
    pub module_augmentations: Vec<Node>,
    pub ambient_module_names: Vec<String>,
    pub uses_uri_style_node_core_modules: Tristate,
    /// Go `SourceFile.jsdocCache`: parsed JSDoc nodes by host node.
    pub jsdoc_cache: Rc<FxHashMap<Node, Vec<Node>>>,
}

// Go: ast/ast.go:2672 (*SourceFile).resolveJSDoc (slow path; the caller
// has checked the parser cache) and parser/jsdoc.go:19 parseJSDocForNode
/// The lazy JSDoc of `node` in published file `file`, whose info is
/// `info`. The caches of the `Ast` keep the result (`FileCaches::lazy_js_doc`),
/// and the JSDoc nodes belong to the `Ast`. It needs no program: like Go's
/// `SourceFile`, the file has its parser inputs.
// PORT: as in Go, the parser inputs come from the file itself: Go
// `ParseOptions()` (the name, path and module indicator options of
// `info`), `ScriptKind` and `Text()` (the store text). So every file that
// a node handle can read parses its JSDoc, with or without a program.
pub fn resolve_lazy_js_doc<'a>(
    ast: &'a Ast,
    file: Node,
    info: &SourceFileInfo,
    node: Node,
) -> NodeSlice<'a> {
    if let Some(jsdocs) = cached_lazy_js_doc(ast, node) {
        return jsdocs;
    }
    let parse_options = SourceFileParseOptions {
        file_name: info.file_name.clone(),
        path: TsPath(info.path.clone()),
        external_module_indicator_options: info.external_module_indicator_options,
        // SUBMILLI INTERVENTION (O-96): a JSDoc comment holds no `try`, so
        // the pin's grammar parses it as `submilli` mode's would; Go:
        // ast/parseoptions.go:SourceFileParseOptions
        grammar: crate::frontend::parser::Grammar::Pin,
    };
    let text = crate::ast::file_store_text(ast, file.file_index());
    let jsdocs: Rc<[Node]> = crate::frontend::parser::parse_js_doc_for_node(
        ast,
        &parse_options,
        &text,
        info.script_kind,
        node,
    )
    .into();
    let slice = NodeSlice::from_lazy_js_doc(ast, node, jsdocs.len());
    ast.caches.lazy_js_doc.insert(node, jsdocs);
    slice
}

/// The entry that `resolve_lazy_js_doc` cached for `node`, or `None`. It never
/// parses (Go `EagerJSDoc` reads `jsdocCache`, which holds such entries;
/// `Node::eager_js_doc`).
pub(crate) fn cached_lazy_js_doc(ast: &Ast, node: Node) -> Option<NodeSlice<'_>> {
    let jsdocs = ast.caches.lazy_js_doc.get(node)?;
    Some(NodeSlice::from_lazy_js_doc(ast, node, jsdocs.len()))
}

/// The Go files of the unpublished stores of `ast`, in store id order
/// (`publish_file_stores`). `parsed` holds the program files by store id.
/// A store that is not a program file is a parse that the load dropped.
pub fn loaded_files_of_unpublished_stores(
    ast: &Ast,
    parsed: &FxHashMap<usize, &Rc<ParsedSourceFile>>,
    cwd: &str,
    use_case_sensitive_file_names: bool,
) -> Vec<LoadedFile> {
    // `files[i]` is the LoadedFile of store `i`.
    let stores = unpublished_file_ids(ast);
    let mut files = Vec::with_capacity(stores.len());
    for store in stores {
        let file = parsed.get(&store).copied();
        let info = match file {
            Some(file) => program_file_info(store, file),
            None => other_store_info(ast, store, cwd, use_case_sensitive_file_names),
        };
        // PORT: a store that is not a parsed source file is never bound or
        // checked, so its root is not read.
        let root = file.map_or(Node::NIL, |file| file.root);
        files.push(LoadedFile {
            root,
            parser_flags: file_store_parser_flags(ast, store),
            info,
            node_bind: OnceCell::new(),
            file_bind: OnceCell::new(),
            flow_nodes: OnceCell::new(),
        });
    }
    files
}

/// The Go files of the stores that a test built by hand, with no program.
#[cfg(any(test, feature = "test-support"))]
pub fn loaded_files_of_built_stores(ast: &Ast) -> Vec<LoadedFile> {
    loaded_files_of_unpublished_stores(ast, &FxHashMap::default(), "/", true)
}

/// Parses `text` as the TypeScript file `file_name` into a new store of
/// `ast` and publishes the stores of `ast` as a program publishes its files
/// (`loaded_files_of_unpublished_stores`, then `publish_file_stores`), with no
/// program. Returns the root of the file. For tests of published reads in
/// this crate and the crates above that cannot load a program (ARC-007).
///
/// # Errors
///
/// `publish_file_stores`'s, when the `Ast` published before.
#[cfg(any(test, feature = "test-support"))]
pub fn publish_parsed_text(
    ast: &Ast,
    file_name: &str,
    text: impl Into<FileText>,
) -> Result<Node, submilli_tsc_core::failure::InternalError> {
    let options = SourceFileParseOptions {
        file_name: file_name.to_string(),
        path: TsPath(file_name.to_string()),
        ..Default::default()
    };
    let parsed = Rc::new(crate::frontend::parser::parse_source_file(
        ast,
        &options,
        text,
        ScriptKind::TS,
    ));
    let files: FxHashMap<usize, &Rc<ParsedSourceFile>> =
        [(parsed.store, &parsed)].into_iter().collect();
    let loaded = loaded_files_of_unpublished_stores(ast, &files, "/", true);
    publish_file_stores(ast, loaded)?;
    Ok(parsed.root)
}

/// `publish_parsed_text` for the one publish of a test of this crate.
#[cfg(test)]
#[allow(clippy::expect_used, reason = "test support")]
pub(crate) fn publish_parse(ast: &Ast, file_name: &str, text: impl Into<FileText>) -> Node {
    publish_parsed_text(ast, file_name, text).expect("the one publish of a test")
}

/// Publishes the stores that a test built by hand, with no program.
///
/// # Errors
///
/// `publish_file_stores`'s, when the `Ast` published before.
#[cfg(any(test, feature = "test-support"))]
pub fn publish_built_stores(ast: &Ast) -> Result<(), submilli_tsc_core::failure::InternalError> {
    publish_file_stores(ast, loaded_files_of_built_stores(ast))
}

/// `SourceFileInfo` of a program file, from the Go parser fields. The Go
/// program fields are in `Program::file_meta`.
// PERF: the diagnostics and the JSDoc cache are shared with the parse. The other
// lists stay copies: `source_file_parser_fields` (ast/synthetic.rs) copies them
// out as owned lists, and the program still reads the parsed file.
fn program_file_info(store: usize, file: &ParsedSourceFile) -> SourceFileInfo {
    let late = LateSourceFileInfo {
        file_index: store,
        external_module_indicator: file.external_module_indicator,
        imports: file.imports.clone(),
        module_augmentations: file.module_augmentations.clone(),
        ambient_module_names: file.ambient_module_names.clone(),
        uses_uri_style_node_core_modules: file.uses_uri_style_node_core_modules,
        jsdoc_cache: Rc::clone(&file.jsdoc_cache),
    };
    SourceFileInfo {
        file_name: file.file_name().to_string(),
        path: file.path().0.clone(),
        is_declaration_file: file.is_declaration_file,
        script_kind: file.script_kind,
        pragmas: file.pragmas.clone(),
        check_js_directive: file.check_js_directive,
        referenced_files: file.referenced_files.clone(),
        type_reference_directives: file.type_reference_directives.clone(),
        lib_reference_directives: file.lib_reference_directives.clone(),
        comment_directives: file.comment_directives.clone(),
        diagnostics: Rc::clone(&file.diagnostics),
        has_lazy_js_doc: file.has_lazy_js_doc,
        external_module_indicator_options: file.parse_options.external_module_indicator_options,
        late,
    }
}

/// `SourceFileInfo` of a store that is not a program file. Only the name and
/// the text are read, for diagnostic locations.
fn other_store_info(
    ast: &Ast,
    store: usize,
    cwd: &str,
    use_case_sensitive_file_names: bool,
) -> SourceFileInfo {
    let file_name = file_store_file_name(ast, store).to_string();
    SourceFileInfo {
        path: tspath::to_path(&file_name, cwd, use_case_sensitive_file_names).into_string(),
        file_name,
        is_declaration_file: false,
        script_kind: ScriptKind::JSON,
        pragmas: Vec::new(),
        check_js_directive: None,
        referenced_files: Vec::new(),
        type_reference_directives: Vec::new(),
        lib_reference_directives: Vec::new(),
        comment_directives: Vec::new(),
        diagnostics: Rc::default(),
        has_lazy_js_doc: false,
        external_module_indicator_options: Default::default(),
        late: LateSourceFileInfo {
            file_index: store,
            external_module_indicator: Node::NIL,
            imports: Vec::new(),
            module_augmentations: Vec::new(),
            ambient_module_names: Vec::new(),
            uses_uri_style_node_core_modules: Tristate::Unknown,
            jsdoc_cache: Rc::default(),
        },
    }
}
