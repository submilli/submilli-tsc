//! Port of the parser fields of Go `ast.SourceFile` (`ast/ast.go:2467`).
//!
//! The Go parser returns a `*ast.SourceFile`, which is a node with extra
//! fields. Here the node lives in the node store of the file (`root`), and
//! the extra fields live in `ParsedSourceFile`. The parser (parser.go),
//! references.go and parseoptions.go set them.

use crate::frontend::prelude::*;

/// The Go `ast.SourceFile` fields that the parser sets.
// PORT: Go keeps these fields on the `SourceFile` node data. astdata cannot
// hold them, so the parser returns them next to the root node. The binder,
// ECMA line map and language service fields of Go `SourceFile` are not here:
// the parser does not set them. The Go mutexes are not needed (one thread).
// Go setters (`SetDiagnostics`, `SetJSDocCache`, ...) are field writes.
#[derive(Clone, Debug)]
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

    // Fields set by parser
    pub diagnostics: Vec<Diagnostic>,
    pub js_diagnostics: Vec<Diagnostic>,
    pub jsdoc_diagnostics: Vec<Diagnostic>,
    pub language_variant: LanguageVariant,
    pub script_kind: ScriptKind,
    pub is_declaration_file: bool,
    pub uses_uri_style_node_core_modules: Tristate,
    /// Go `int`: `i64`, as the parser's count.
    pub identifier_count: i64,
    pub imports: Vec<Node>,
    pub module_augmentations: Vec<Node>,
    pub ambient_module_names: Vec<String>,
    pub comment_directives: Vec<CommentDirective>,
    pub jsdoc_cache: FxHashMap<Node, Vec<Node>>,
    pub has_lazy_js_doc: bool,
    pub reparsed_clones: Vec<Node>,
    pub pragmas: Vec<Pragma>,
    pub referenced_files: Vec<FileReference>,
    pub type_reference_directives: Vec<FileReference>,
    pub lib_reference_directives: Vec<FileReference>,
    pub check_js_directive: Option<CheckJsDirective>,
    pub node_count: usize,
    pub text_count: usize,
    pub common_js_module_indicator: Node,
    /// If this is the SourceFile itself, then this module was "forced"
    /// to be an external module (previously "true").
    pub external_module_indicator: Node,
    /// True when the parse made a parameter with a decorator. When false, Go
    /// `getAdditionalJSSyntacticDiagnostics` finds nothing in the file, as it
    /// reports only decorated parameters (`program::has_syntactic_diagnostics`).
    // PORT: no Go field (bindgapcost1). It can be true where that walk finds
    // nothing (a decorated parameter under type syntax, a speculative parse
    // that was not kept); then the walk decides.
    pub has_decorated_parameter: bool,
    /// The owner of this file version when it can be freed: set by the
    /// language server parse cache for a path that was published before
    /// (`ast::freeable_path`). Every holder of the parse keeps the version
    /// alive (lsshells M3a).
    // PORT: no Go field. Go's GC frees the `SourceFile` when no program and
    // no parse cache entry holds it.
    pub version: std::cell::OnceCell<std::sync::Arc<crate::ast::FileVersion>>,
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
            diagnostics: Vec::new(),
            js_diagnostics: Vec::new(),
            jsdoc_diagnostics: Vec::new(),
            language_variant: LanguageVariant::default(),
            script_kind: ScriptKind::default(),
            is_declaration_file: false,
            uses_uri_style_node_core_modules: Tristate::Unknown,
            identifier_count: 0,
            imports: Vec::new(),
            module_augmentations: Vec::new(),
            ambient_module_names: Vec::new(),
            comment_directives: Vec::new(),
            jsdoc_cache: FxHashMap::default(),
            has_lazy_js_doc: false,
            reparsed_clones: Vec::new(),
            pragmas: Vec::new(),
            referenced_files: Vec::new(),
            type_reference_directives: Vec::new(),
            lib_reference_directives: Vec::new(),
            check_js_directive: None,
            node_count: 0,
            text_count: 0,
            common_js_module_indicator: Node::NIL,
            external_module_indicator: Node::NIL,
            has_decorated_parameter: false,
            version: std::cell::OnceCell::new(),
        }
    }

    /// Moves the node handles of a detached parse to the real store id
    /// (`adopt_detached_parse`).
    pub fn remap_store(&mut self, remap: StoreRemap) {
        let node = |n: &mut Node| *n = remap.node(*n);
        self.store = remap.store();
        node(&mut self.root);
        node(&mut self.end_of_file_token);
        node(&mut self.common_js_module_indicator);
        node(&mut self.external_module_indicator);
        self.imports.iter_mut().for_each(node);
        self.module_augmentations.iter_mut().for_each(node);
        self.reparsed_clones.iter_mut().for_each(node);
        for diagnostics in [
            &mut self.diagnostics,
            &mut self.js_diagnostics,
            &mut self.jsdoc_diagnostics,
        ] {
            for d in diagnostics {
                remap_diagnostic(d, remap);
            }
        }
        self.jsdoc_cache = std::mem::take(&mut self.jsdoc_cache)
            .into_iter()
            .map(|(key, mut jsdocs)| {
                jsdocs.iter_mut().for_each(node);
                (remap.node(key), jsdocs)
            })
            .collect();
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

    /// Go `node.Statements`.
    #[must_use]
    pub fn statements(&self) -> NodeList {
        self.root.statement_list()
    }

    // Go: ast/ast.go:2788 IsJS (IsSourceFileJS, ast/utilities.go:1294)
    // Go tests the script kind, not the JAVA_SCRIPT_FILE flag: the parser
    // also sets that flag on JSON files (parser.go:309), and a JSON file
    // must not get the implicit jsx-runtime and tslib imports.
    #[must_use]
    pub fn is_js(&self) -> bool {
        self.script_kind == ScriptKind::JS || self.script_kind == ScriptKind::JSX
    }
}

fn remap_diagnostic(d: &mut Diagnostic, remap: StoreRemap) {
    d.file = remap.node(d.file);
    for d in d
        .message_chain
        .iter_mut()
        .chain(d.related_information.iter_mut())
    {
        remap_diagnostic(d, remap);
    }
}

// PORT: Go `(*SourceFile).Diagnostics()` and `SetDiagnostics` read the
// node itself. Code that only holds the `SourceFile` node of a parsed store
// file (the tsconfig parser) reads the diagnostics from this table, keyed by
// store id. `parse_source_file` fills it.
thread_local! {
    static PARSED_FILE_DIAGNOSTICS: RefCell<FxHashMap<usize, &'static [Diagnostic]>> =
        RefCell::new(FxHashMap::default());
}

// Go: ast.go (*SourceFile).SetDiagnostics
pub fn set_source_file_diagnostics(file: Node, diagnostics: Vec<Diagnostic>) {
    let diagnostics: &'static [Diagnostic] = Box::leak(diagnostics.into_boxed_slice());
    PARSED_FILE_DIAGNOSTICS.with(|m| m.borrow_mut().insert(file.file_index(), diagnostics));
}

// Go: ast.go (*SourceFile).Diagnostics, for a parsed store file.
#[must_use]
pub fn parsed_source_file_diagnostics(file: Node) -> &'static [Diagnostic] {
    PARSED_FILE_DIAGNOSTICS.with(|m| m.borrow().get(&file.file_index()).copied().unwrap_or(&[]))
}
