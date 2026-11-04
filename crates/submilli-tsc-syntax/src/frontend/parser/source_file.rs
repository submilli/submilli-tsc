//! Port of the parser fields of Go `ast.SourceFile` (`ast/ast.go:2467`).
//!
//! The Go parser returns a `*ast.SourceFile`, which is a node with extra
//! fields. Here the node lives in the node store of the file (`root`), and
//! the extra fields live in `ParsedSourceFile`. The parser (parser.go),
//! references.go and parseoptions.go set them.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use crate::frontend::prelude::*;

/// The Go `ast.SourceFile` fields that the parser sets.
// PORT: Go keeps these fields on the `SourceFile` node data. astdata cannot
// hold them, so the parser returns them next to the root node. The binder,
// ECMA line map and language service fields of Go `SourceFile` are not here:
// the parser does not set them. The Go mutexes are not needed (one thread).
// Go setters (`SetDiagnostics`, `SetJSDocCache`, ...) are field writes.
#[derive(Debug)]
pub struct ParsedSourceFile {
    /// Node store id of the file (`new_file_store`).
    pub store: usize,
    /// The `SourceFile` node.
    pub root: Node,

    // Fields set by NewSourceFile
    pub parse_options: SourceFileParseOptions,
    /// The file text, shared with the store of the file (`FileText`).
    pub text: FileText,
    pub end_of_file_token: Node,
    /// Go `SourceFile.Hash`: set by the language server parse caches
    /// (project/parsecache.go, compilerhost.go), else `None`. Read it with
    /// `source_hash`.
    pub hash: std::cell::Cell<Option<u128>>,
    /// The identity of the `Ast` that parsed this file (`is_parse_of`).
    ast_identity: Rc<()>,

    // Fields set by parser
    pub diagnostics: Rc<[Diagnostic]>,
    pub script_kind: ScriptKind,
    pub is_declaration_file: bool,
    pub uses_uri_style_node_core_modules: Tristate,
    /// Go `int`: `i64`, as the parser's count.
    pub identifier_count: i64,
    pub imports: Vec<Node>,
    pub module_augmentations: Vec<Node>,
    pub ambient_module_names: Vec<String>,
    pub comment_directives: Vec<CommentDirective>,
    pub jsdoc_cache: Rc<FxHashMap<Node, Vec<Node>>>,
    pub has_lazy_js_doc: bool,
    pub pragmas: Vec<Pragma>,
    pub referenced_files: Vec<FileReference>,
    pub type_reference_directives: Vec<FileReference>,
    pub lib_reference_directives: Vec<FileReference>,
    pub check_js_directive: Option<CheckJsDirective>,
    pub node_count: usize,
    pub text_count: usize,
    /// If this is the SourceFile itself, then this module was "forced"
    /// to be an external module (previously "true").
    pub external_module_indicator: Node,
}

impl ParsedSourceFile {
    /// The fields that Go `NewSourceFile` sets. `root` is the node that
    /// `NodeFactory::new_source_file` made in store `store`.
    // PORT: Go `NewSourceFile` makes the node and these fields in one call.
    #[must_use]
    pub fn new(
        store: usize,
        root: Node,
        parse_options: SourceFileParseOptions,
        text: FileText,
        end_of_file_token: Node,
    ) -> Self {
        Self {
            store,
            root,
            parse_options,
            text,
            end_of_file_token,
            hash: std::cell::Cell::new(None),
            ast_identity: Rc::default(),
            diagnostics: Rc::default(),
            script_kind: ScriptKind::default(),
            is_declaration_file: false,
            uses_uri_style_node_core_modules: Tristate::Unknown,
            identifier_count: 0,
            imports: Vec::new(),
            module_augmentations: Vec::new(),
            ambient_module_names: Vec::new(),
            comment_directives: Vec::new(),
            jsdoc_cache: Rc::default(),
            has_lazy_js_doc: false,
            pragmas: Vec::new(),
            referenced_files: Vec::new(),
            type_reference_directives: Vec::new(),
            lib_reference_directives: Vec::new(),
            check_js_directive: None,
            node_count: 0,
            text_count: 0,
            external_module_indicator: Node::NIL,
        }
    }

    // Go: ast/ast.go:2539 ParseOptions
    #[must_use]
    pub fn parse_options(&self) -> &SourceFileParseOptions {
        &self.parse_options
    }

    // Go: ast/ast.go:2566 Text
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Go `file.Hash` where the language server reads it: the hash that a
    /// parse cache set (`hash`), else the xxh3-128 of the text, which is Go
    /// `fh.Hash()` for a file that the parse cache made.
    #[must_use]
    pub fn source_hash(&self) -> u128 {
        self.hash
            .get()
            .unwrap_or_else(|| xxhash_rust::xxh3::xxh3_128(self.text.as_bytes()))
    }

    // Go: ast/ast.go:2628 FileName
    #[must_use]
    pub fn file_name(&self) -> &str {
        &self.parse_options.file_name
    }

    // Go: ast/ast.go:2705 Path (at 673a5f17d713; ts#64159 renames it PathKey, ast/ast.go:2707)
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.parse_options.path
    }

    /// Makes this the parse of `ast`.
    pub(crate) fn set_parse_of(&mut self, ast: &Ast) {
        self.ast_identity = Rc::clone(ast.identity());
    }

    /// True when `ast` parsed this file. A node of this file means nothing
    /// with any other `Ast`.
    #[must_use]
    pub fn is_parse_of(&self, ast: &Ast) -> bool {
        Rc::ptr_eq(&self.ast_identity, ast.identity())
    }

    /// Go `node.Statements`.
    #[must_use]
    pub fn statements(&self, ast: &Ast) -> NodeList {
        self.root.statement_list(ast)
    }
}
