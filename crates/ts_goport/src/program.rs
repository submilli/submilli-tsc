//! Go `compiler` package (Program, checker pool, diagnostics pipeline) plus
//! the parser-side `ast.SourceFile` fields that the checker reads.
//!
//! The graph (files, parse trees, module resolution) comes from the Go
//! frontend loader (`frontend::compiler`, `go_frontend`). This file has the Go
//! `Program` methods as free functions with the program first, the Go checker
//! pool of one checker and the tsc diagnostics pipeline and non-pretty
//! formatter. One compilation runs on one thread, the caller's (D-005): the
//! load, the bind and the check.
//!
//! Use: `let program = Program::load(options)?;`, then
//! `let mut pool = CheckerPool::new(&program);` and the diagnostics functions
//! below. A `Program` owns everything of its compilation, and its drop frees
//! what its checker made, after the pool that borrows it is gone. Each program
//! loads its own files, so programs share no file id (D-050).

pub use crate::frontend::compiler::Program;
use crate::frontend::parser::ExternalModuleIndicatorOptions;
use crate::frontend::tspath;
use crate::prelude::*;
use std::borrow::Cow;
use std::ops::Deref;
use std::sync::OnceLock;

mod go_frontend;
pub(crate) use go_frontend::{cached_lazy_js_doc, publish_program};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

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

/// Go `module.PackageId`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PackageId {
    pub name: String,
    pub sub_module_name: String,
    pub version: String,
    pub peer_dependencies: String,
}

/// Go `module.ResolvedModule`.
#[derive(Clone, Default)]
pub struct ResolvedModule {
    pub resolved_file_name: String,
    /// ts#64159 (Go N' module/types.go:90 `ResolvedPath`): the path of
    /// `resolved_file_name`, made by the resolver that gave the answer.
    /// Empty when nothing resolved, as in Go: a lookup by it then misses.
    pub resolved_path: tspath::Path,
    pub original_path: String,
    pub extension: String,
    pub resolved_using_ts_extension: bool,
    /// #4712: the resolution used a content mapper extension (Go
    /// `ResolvedUsingExtraExtensions`).
    pub resolved_using_extra_extensions: bool,
    pub package_id: PackageId,
    pub is_external_library_import: bool,
    // ts#64638 (Go N' module/types.go:96): the API's module resolver
    // (static or callback) gave this resolution, not the disk layout.
    pub is_custom_resolution: bool,
    pub alternate_result: String,
    pub resolution_diagnostics: Vec<Diagnostic>,
}

impl ResolvedModule {
    // Go: module/types.go IsResolved
    #[must_use]
    pub fn is_resolved(&self) -> bool {
        !self.resolved_file_name.is_empty()
    }
}

/// Go `ast.SourceFile` fields set by the parser and the program.
///
/// The fields that walk the tree (external module indicator, imports, ...)
/// are in `LateSourceFileInfo`, reached through `Deref`. The Go frontend
/// sets both parts when it builds the file (`go_frontend`).
// PORT: the program sets Go `SourceFile.Metadata` and the default library
// flag, so they are in `Program::file_meta`.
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
    // PERF: the diagnostic list borrows the parsed file of the Go frontend
    // instead of copying it. The publish of the file keeps that parse for
    // good (see `go_files_of_unpublished_stores`).
    pub diagnostics: &'static [Diagnostic],
    /// True when a JSDoc cache miss means "not parsed" (Go parses lazily).
    pub has_lazy_js_doc: bool,
    /// Go `ParseOptions().ExternalModuleIndicatorOptions`. With the name,
    /// path and script kind, the parse options that a lazy JSDoc parse
    /// reads (`resolve_lazy_js_doc`).
    external_module_indicator_options: ExternalModuleIndicatorOptions,
    late: OnceLock<LateSourceFileInfo>,
}

impl Deref for SourceFileInfo {
    type Target = LateSourceFileInfo;

    fn deref(&self) -> &LateSourceFileInfo {
        self.late
            .get()
            .expect("SourceFileInfo tree fields read before they are set")
    }
}

/// Go `ast.SourceFile` fields that need the installed tree.
pub struct LateSourceFileInfo {
    pub file_index: usize,
    pub external_module_indicator: Node,
    pub imports: Vec<Node>,
    pub module_augmentations: Vec<Node>,
    pub ambient_module_names: Vec<String>,
    pub uses_uri_style_node_core_modules: Tristate,
    /// Go `SourceFile.jsdocCache`: parsed JSDoc nodes by host node.
    pub jsdoc_cache: &'static FxHashMap<Node, Vec<Node>>,
}

/// The JSDoc cache of a file with no eager entries.
static EMPTY_JSDOC_CACHE: FxHashMap<Node, Vec<Node>> =
    FxHashMap::with_hasher(rustc_hash::FxBuildHasher);

/// Gives the files of `ProgramFiles::by_path` their slots: a program file its
/// position in the file order, and any other file the next slot after the
/// program files.
struct SlotsBuilder<'a> {
    source_file_order: &'a [usize],
    /// The slot of each file id, made on first use.
    slots: Option<FxHashMap<usize, usize>>,
    /// `ProgramFiles::other_files`.
    other_files: Vec<usize>,
}

impl<'a> SlotsBuilder<'a> {
    fn new(source_file_order: &'a [usize]) -> Self {
        SlotsBuilder {
            source_file_order,
            slots: None,
            other_files: Vec::new(),
        }
    }

    /// The slot of file `file`.
    fn slot_of(&mut self, file: usize) -> usize {
        let order = self.source_file_order;
        let slots = self.slots.get_or_insert_with(|| {
            order
                .iter()
                .enumerate()
                .map(|(slot, &file)| (file, slot))
                .collect()
        });
        *slots.entry(file).or_insert_with(|| {
            self.other_files.push(file);
            order.len() + self.other_files.len() - 1
        })
    }
}

/// The file ids of `program` in Go `Program.SourceFiles()` order.
#[must_use]
pub fn source_file_order(program: &Program) -> &[usize] {
    program.ast.source_file_order()
}

/// Go `SourceFile.IsDefaultLibrary` (read through the program) and
/// `SourceFile.Metadata` of one program file.
pub(crate) struct FileProgramMeta {
    meta_data: SourceFileMetaData,
    is_default_library: bool,
}

// ---------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------

// Go: compiler/program.go:600 BindSourceFiles
// PORT: Go binds files into per-file symbol tables. Here the files of a
// program bind into one arena, the program's binder symbols
// (`Program::bound_symbols`). `Checker::new` uses the same initializer, so the
// first of the two to run binds. The files bind as in Go with
// `--singleThreaded`, last-queued-first (`bind_files_last_queued_first`,
// D-005). The binds give no symbol ids; the ids that Go's binds give come
// after them (`give_private_name_class_ids`).
pub fn bind_all(program: &Program) {
    bound_symbols(program);
}

/// The binder symbols of `program`, which binds at the first call (`bind_all`).
// PORT: Go symbols live with their files. Here they are in the program.
pub fn bound_symbols(program: &Program) -> &SymbolArena<'static> {
    program.bound_symbols.get_or_init(|| {
        let ast = program.ast();
        let files = source_files(program);
        let symbols = bind_files_last_queued_first(ast, &files);
        give_private_name_class_ids(ast, &symbols, &files);
        symbols
    })
}

/// Go binder.go:375: Go's bind gives each class with private names its
/// symbol id (`ast.GetSymbolId`) when it names the first private member.
/// The port's names hold a class key instead
/// (`get_symbol_name_for_private_identifier`), so this gives those ids
/// after the bind of `files`, before the checker is made: in Go's
/// `--singleThreaded` bind order, last-queued-first (core/workgroup.go:67),
/// and in binder order in each file (`FileBindData::private_name_classes`).
fn give_private_name_class_ids(ast: &Ast, symbols: &SymbolArena, files: &[Node]) {
    for file in files.iter().rev() {
        let go_file = crate::ast::go_file(ast, file.file_index());
        let Some(bind) = go_file.file_bind.get() else {
            continue;
        };
        for &class in &bind.private_name_classes {
            crate::ast::get_symbol_id(symbols, class.symbol(ast));
        }
    }
}

/// Go program.go:445 with `--singleThreaded`: `core.singleThreadedWorkGroup`
/// runs the queued binds last-queued-first (core/workgroup.go:67), so the
/// files bind, and trace, in reverse file order. Each file binds into its own
/// arena, and the arenas join the program's arena in file order, so the ids
/// are those of a serial bind in file order.
fn bind_files_last_queued_first(ast: &Ast, files: &[Node]) -> SymbolArena<'static> {
    let mut bound: Vec<(BoundFile, SymbolArena<'static>)> = files
        .iter()
        .rev()
        .map(|&file| {
            let mut file_symbols = SymbolArena::new_file();
            let bound = bind_source_file_detached(ast, file, &mut file_symbols);
            (bound, file_symbols)
        })
        .collect();
    bound.reverse();
    let mut symbols = SymbolArena::new();
    for (mut file, file_symbols) in bound {
        let offsets = symbols.append_file_arena(file_symbols);
        symbols.seal();
        file.remap(offsets);
        file.install(ast);
    }
    symbols
}

// ---------------------------------------------------------------------------
// Resolution modes (Go compiler/fileloader.go)
// ---------------------------------------------------------------------------

// Go: compiler/fileloader.go:1046 getDefaultResolutionModeForFile
fn get_default_resolution_mode_for_file_worker(
    file_name: &str,
    meta: &SourceFileMetaData,
    options: &CompilerOptions,
) -> ResolutionMode {
    if import_syntax_affects_module_resolution(options) {
        get_implied_node_format_for_emit_worker(file_name, meta)
    } else {
        RESOLUTION_MODE_NONE
    }
}

// Go: compiler/fileloader.go:1054 getModeForUsageLocation
fn get_mode_for_usage_location_worker(
    ast: &Ast,
    file_name: &str,
    meta: &SourceFileMetaData,
    usage: Node,
    options: &CompilerOptions,
) -> ResolutionMode {
    let parent = usage.parent(ast);
    if is_import_declaration(ast, parent)
        || is_export_declaration(ast, parent)
        || parent.kind(ast) == SyntaxKind::JsDocImportTag
    {
        let is_type_only = is_exclusively_type_only_import_or_export(ast, parent);
        if is_type_only {
            let (override_, ok) = parent
                .attributes(ast)
                .get_resolution_mode_override(ast, None);
            if ok {
                return override_;
            }
        }
    }
    if is_literal_type_node(ast, parent) && is_import_type_node(ast, parent.parent(ast)) {
        let (override_, ok) = parent
            .parent(ast)
            .attributes(ast)
            .get_resolution_mode_override(ast, None);
        if ok {
            return override_;
        }
    }
    if import_syntax_affects_module_resolution(options) {
        return get_emit_syntax_for_usage_location_worker(ast, file_name, meta, usage);
    }
    RESOLUTION_MODE_NONE
}

// Go: compiler/fileloader.go:1086 importSyntaxAffectsModuleResolution
fn import_syntax_affects_module_resolution(options: &CompilerOptions) -> bool {
    options.get_resolve_package_json_exports() || options.get_resolve_package_json_imports()
}

// Go: compiler/fileloader.go:1092 getEmitSyntaxForUsageLocationWorker
fn get_emit_syntax_for_usage_location_worker(
    ast: &Ast,
    file_name: &str,
    meta: &SourceFileMetaData,
    usage: Node,
) -> ResolutionMode {
    let parent = usage.parent(ast);
    if is_require_call(ast, parent, false)
        || is_external_module_reference(ast, parent)
            && is_import_equals_declaration(ast, parent.parent(ast))
    {
        return ModuleKind::COMMON_JS;
    }
    let file_emit_mode = get_emit_module_format_of_file_worker(file_name, meta);
    if is_import_call(ast, walk_up_parenthesized_expressions(ast, parent)) {
        return file_emit_mode;
    }
    file_emit_mode
}

// ---------------------------------------------------------------------------
// Program methods (Go compiler/program.go), as free functions with the
// program first: `frontend::compiler::Program` has the frontend's methods of
// the same Go names, which read a `ParsedSourceFile` where these read a node.
// PORT: Go `projectReferenceFileMapper.getCompilerOptionsForFile` returns the
// program options when there are no project references, which DEL-012
// deleted.
// ---------------------------------------------------------------------------

/// Lazy JSDoc of `node` in `file`, whose info is `info` (Go
/// `SourceFile.resolveJSDoc`). It needs no program: like Go's
/// `SourceFile`, the file has its parser inputs.
pub fn resolve_lazy_js_doc(
    ast: &Ast,
    file: Node,
    info: &SourceFileInfo,
    node: Node,
) -> &'static [Node] {
    go_frontend::resolve_lazy_js_doc(ast, file, info, node)
}

// Go: compiler/program.go:155 GetCurrentDirectory
#[must_use]
pub fn get_current_directory(program: &Program) -> &str {
    &program.cwd
}

// Go: compiler/program.go:265 UseCaseSensitiveFileNames
#[must_use]
pub fn use_case_sensitive_file_names(program: &Program) -> bool {
    program.os_use_case_sensitive_file_names
}

// Go: compiler/program.go:269 UsesUriStyleNodeCoreModules
// Go never assigns the program field (only UpdateProgram copies it), so the
// value is always unknown.
#[must_use]
pub fn uses_uri_style_node_core_modules() -> Tristate {
    Tristate::Unknown
}

// Go: compiler/projectreferencefilemapper.go:90 getCompilerOptionsForFile
// Go: compiler/program.go:1776 GetSourceFileMetaData
// Runs `f` with the program's options (Go's options of the project
// reference that owns the file went with project references, DEL-012) and
// the metadata of the file (the default metadata when it is not a program
// file). The per-file mode queries below
// use it for each import, so neither value is copied.
fn with_file_options_and_meta<R>(
    program: &Program,
    file: Node,
    f: impl FnOnce(&CompilerOptions, &SourceFileMetaData) -> R,
) -> R {
    static MISSING: std::sync::LazyLock<SourceFileMetaData> =
        std::sync::LazyLock::new(SourceFileMetaData::default);
    let path = &source_file_info(program.ast(), file).path;
    let meta = file_meta_by_path(program, path).map_or(&*MISSING, |meta| &meta.meta_data);
    f(program.options(), meta)
}

/// The program-set fields of the file at `path`, or None when `path` is not a
/// program file.
fn file_meta_by_path<'p>(program: &'p Program, path: &str) -> Option<&'p FileProgramMeta> {
    program
        .ast
        .file_slot(path)
        .and_then(|slot| program.file_meta.get(slot))
}

/// Go `compiler.NewProgram` for `input` on the OS file system (tests): the
/// program options of `input` with a cached compiler host on the process's
/// current directory.
pub fn load_input(input: crate::frontend::compiler::ProgramInput) -> Result<Program, String> {
    go_frontend::load_input(input, false)
}

/// `load_input`, and checks the program's include processor diagnostics
/// against the frontend's when they are built (a panic otherwise). A debug
/// build checks every program so.
pub fn load_input_checked(
    input: crate::frontend::compiler::ProgramInput,
) -> Result<Program, String> {
    go_frontend::load_input(input, true)
}

/// Records a source file that this thread parsed outside a program load
/// (test fixtures). When a publish reaches the file's store, the store gets
/// the file's Go file (parser fields).
pub fn note_parsed_source_file(ast: &Ast, file: &Rc<crate::frontend::parser::ParsedSourceFile>) {
    go_frontend::note_parsed_source_file(ast, file);
}

/// Publishes this thread's unpublished stores with no program: the files
/// that `note_parsed_source_file` recorded get their Go files, and other
/// stores (config files) the name only. `cwd` is the current directory of the
/// caller's host.
pub fn publish_parsed_files(ast: &Ast, cwd: &str) {
    go_frontend::publish_parsed_files(ast, cwd);
}

// Go: compiler/program.go:2157 ExplainFiles
// ts#64159: Go takes the directory that the names are relative to, and tsc
// passes `Sys.GetCurrentDirectory()` (execute/tsc/emit.go:156).
// PORT: this passes the program host's current directory, which is the
// system's in tsc.
pub fn explain_files(program: &Program, w: &mut dyn std::io::Write) {
    let current_directory = program.host().get_current_directory();
    program.explain_files(program.ast(), w, &current_directory);
}

// Go: compiler/program.go:2157 ExplainFiles (ts#64159), with the directory
// that the names are relative to.
pub fn explain_files_relative_to(
    program: &Program,
    w: &mut dyn std::io::Write,
    current_directory: &str,
) {
    program.explain_files(program.ast(), w, current_directory);
}

// Go: compiler/program.go:533 SourceFiles
#[must_use]
pub fn source_files(program: &Program) -> Vec<Node> {
    let ast = program.ast();
    source_file_order(program)
        .iter()
        .map(|&file| crate::ast::go_file(ast, file).root)
        .collect()
}

// Go: compiler/program.go:649 GetResolvedModule
// PERF: returns a borrow, and looks the name up as `&str`. A name has at most
// one entry per mode, so the mode scan finds the Go map entry.
pub fn get_resolved_module<'p>(
    program: &'p Program,
    file: Node,
    module_reference: &str,
    mode: ResolutionMode,
) -> Option<&'p ResolvedModule> {
    let info = source_file_info(program.ast(), file);
    program
        .processed_files
        .resolved_modules
        .get(info.path.as_str())?
        .get(&(module_reference, mode) as &dyn crate::frontend::module::ModeAwareKey)
        .map(|module| &**module)
}

// Go: compiler/program.go:658 GetResolvedModuleFromModuleSpecifier
pub fn get_resolved_module_from_module_specifier(
    program: &Program,
    file: Node,
    module_specifier: Node,
) -> Option<ResolvedModule> {
    let ast = program.ast();
    if !is_string_literal_like(ast, module_specifier) {
        panic!("moduleSpecifier must be a StringLiteralLike");
    }
    let mode = get_mode_for_usage_location(program, file, module_specifier);
    get_resolved_module(program, file, module_specifier.text(ast), mode).cloned()
}

// Go: compiler/program.go:1776 GetSourceFileMetaData
pub fn get_source_file_meta_data(program: &Program, path: &str) -> SourceFileMetaData {
    file_meta_by_path(program, path)
        .map(|meta| meta.meta_data.clone())
        .unwrap_or_default()
}

// Go: compiler/program.go:1780 GetEmitModuleFormatOfFile
pub fn get_emit_module_format_of_file(program: &Program, source_file: Node) -> ModuleKind {
    // PORT: Go `sourceFile.FileName()` dereferences a nil file, for example
    // the context file of a node builder with no enclosing declaration
    // (checker/nodebuilderimpl.go:687). The port's file info of nil has no
    // name.
    if source_file.is_nil() {
        // Go calls `(*SourceFile).FileName` through the `HasFileName` method
        // table (not inlined), which loads `parseOptions.FileName` (offset
        // 0x50) first: addr=0x50 (ast.go:2629).
        crate::core::go_nil_dereference_at(0x50);
    }
    let info = source_file_info(program.ast(), source_file);
    with_file_options_and_meta(program, source_file, |_, meta| {
        get_emit_module_format_of_file_worker(&info.file_name, meta)
    })
}

// Go: compiler/program.go:1784 GetEmitSyntaxForUsageLocation
pub fn get_emit_syntax_for_usage_location(
    program: &Program,
    source_file: Node,
    location: Node,
) -> ResolutionMode {
    let ast = program.ast();
    let info = source_file_info(ast, source_file);
    with_file_options_and_meta(program, source_file, |_, meta| {
        get_emit_syntax_for_usage_location_worker(ast, &info.file_name, meta, location)
    })
}

// Go: compiler/program.go:1788 GetImpliedNodeFormatForEmit
pub fn get_implied_node_format_for_emit(program: &Program, source_file: Node) -> ResolutionMode {
    let info = source_file_info(program.ast(), source_file);
    with_file_options_and_meta(program, source_file, |_, meta| {
        get_implied_node_format_for_emit_worker(&info.file_name, meta)
    })
}

// Go: compiler/program.go:1792 GetModeForUsageLocation
pub fn get_mode_for_usage_location(
    program: &Program,
    source_file: Node,
    location: Node,
) -> ResolutionMode {
    let ast = program.ast();
    let info = source_file_info(ast, source_file);
    with_file_options_and_meta(program, source_file, |options, meta| {
        get_mode_for_usage_location_worker(ast, &info.file_name, meta, location, options)
    })
}

// Go: compiler/program.go:1813 GetDefaultResolutionModeForFile
pub fn get_default_resolution_mode_for_file(
    program: &Program,
    source_file: Node,
) -> ResolutionMode {
    let info = source_file_info(program.ast(), source_file);
    with_file_options_and_meta(program, source_file, |options, meta| {
        get_default_resolution_mode_for_file_worker(&info.file_name, meta, options)
    })
}

// Go: compiler/program.go:1817 IsSourceFileDefaultLibrary
pub fn is_source_file_default_library(program: &Program, path: &str) -> bool {
    file_meta_by_path(program, path).is_some_and(|meta| meta.is_default_library)
}

/// Whether the caller named `file_name` (`lib.dom.d.ts`) as a root of the
/// program's library.
#[must_use]
pub fn library_includes(program: &Program, file_name: &str) -> bool {
    program
        .opts
        .config
        .library
        .as_ref()
        .is_some_and(|library| library.iter().any(|name| name == file_name))
}

// Go: compiler/program.go:2237 IsSourceFileFromExternalLibrary
pub fn is_source_file_from_external_library(program: &Program, file: Node) -> bool {
    let path = &source_file_info(program.ast(), file).path;
    program
        .processed_files
        .source_files_found_searching_node_modules
        .contains(path.as_str())
}

// Go: compiler/program.go:2107 GetSourceFile
pub fn get_source_file(program: &Program, file_name: &str) -> Node {
    let path = tspath::to_path(
        file_name,
        get_current_directory(program),
        use_case_sensitive_file_names(program),
    );
    get_source_file_by_path(program, path.as_str())
}

// Go: compiler/program.go:2130 GetSourceFileByPath
pub fn get_source_file_by_path(program: &Program, path: &str) -> Node {
    let ast = program.ast();
    ast.file_at_path(path)
        .map_or(Node::NIL, |index| crate::ast::go_file(ast, index).root)
}

// Go: compiler/program.go:2111 GetSourceFileForResolvedModule
// ts#64159: a lookup by the resolution's path (`resolved_path`).
// PORT: the answer is memoized in the program by file name. The files, their
// paths and the package redirects of a program do not change after load, and
// one program's resolvers give one path for a name, so a name always gives the
// same file. The checker asks again on each alias and default-import check.
pub fn get_source_file_for_resolved_module(program: &Program, resolved: &ResolvedModule) -> Node {
    let file_name = resolved.resolved_file_name.as_str();
    if let Some(&file) = program.resolved_module_files.borrow().get(file_name) {
        return file;
    }
    // PORT: Go `getSourceFileWithRedirect` (program.go:2115) also tries
    // the parse file redirect of the name, a project reference's file;
    // DEL-012 deleted project references.
    let file = get_source_file_by_path(program, resolved.resolved_path.as_str());
    program
        .resolved_module_files
        .borrow_mut()
        .insert(file_name.to_string(), file);
    file
}

// Go: compiler/program.go:679 GetPackagesMap
// PORT: made once per program, as Go `packagesMapOnce`. The checker copies it
// (`Checker::get_packages_map`).
pub fn get_packages_map(program: &Program) -> Rc<FxHashMap<String, bool>> {
    Rc::clone(
        program
            .packages_map
            .get_or_init(|| Rc::new(packages_map(program))),
    )
}

// Go: compiler/program.go:680 packagesMapOnce (the func it runs)
// Go: checker/utilities.go:1801 getPackagesMap (the same body)
// PORT: Go ranges over `GetResolvedModules()`, the program's own map, here
// borrowed, so no owned copy of every resolution stays with the program. The
// result does not depend on the order: each value is an OR.
fn packages_map(program: &Program) -> FxHashMap<String, bool> {
    let mut packages_map: FxHashMap<String, bool> = FxHashMap::default();
    let resolved_modules = program
        .processed_files
        .resolved_modules
        .values()
        .flat_map(|cache| cache.values());
    for module in resolved_modules {
        if !module.package_id.name.is_empty() {
            let previous = packages_map
                .get(&module.package_id.name)
                .copied()
                .unwrap_or(false);
            packages_map.insert(
                module.package_id.name.clone(),
                previous || module.extension == ".d.ts",
            );
        }
    }
    packages_map
}

/// The stack size that a host gives the thread that compiles a program
/// (D-005): the loader, the binder and the checker all run on the caller's
/// thread. 1 GiB, the Go maximum goroutine stack, which the corpus is
/// checked at; a Rust stack does not grow, so it is reserved at the start.
/// It becomes the documented size of the API (the runtime's 16 MiB
/// `COMPILER_STACK_BYTES`) once every recursion is bounded for it (D-043).
pub const COMPILE_STACK_BYTES: usize = 1 << 30;

// ---------------------------------------------------------------------------
// The checker (Go compiler/checkerpool.go with one checker)
// PORT: one program is checked by one checker on the caller's thread
// (D-005): Go's pool of a `--singleThreaded` program (`checkerCount = 1`,
// checkerpool.go:310), whose work groups run on the calling goroutine. Every
// file is associated with that checker (Go `fileAssociations`), and Go's
// association split (checkerpool.go:383, only for two checkers or more) is
// not needed.
// ---------------------------------------------------------------------------

/// Go `checkerPool` with its one checker, which the caller holds next to the
/// `Program` it borrows: a `Program` that held it would borrow itself. Go makes
/// the checkers at their first use, so a program with syntactic errors never
/// binds; the pool keeps that order.
pub struct CheckerPool<'a> {
    program: &'a Program,
    // PERF: boxed, as `Checker` is large and the pool moves with its holder.
    checker: Option<Box<Checker<'a>>>,
}

impl<'a> CheckerPool<'a> {
    /// A pool with no checker yet.
    #[must_use]
    pub fn new(program: &'a Program) -> Self {
        CheckerPool {
            program,
            checker: None,
        }
    }

    /// The program of the pool.
    #[must_use]
    pub fn program(&self) -> &'a Program {
        self.program
    }

    // Go: compiler/checkerpool.go:367 createCheckers (one `checker.NewChecker`)
    /// The checker of the program, made first when it has none: the program
    /// binds (Go `NewChecker` binds the program), the include processor
    /// diagnostics are built (Go builds them at their first read, which comes
    /// after that bind), and the checker is made. The program owns the
    /// synthetic nodes that its checker makes from then on, so its drop frees
    /// them.
    pub fn checker(&mut self) -> &mut Checker<'a> {
        let program = self.program;
        self.checker.get_or_insert_with(|| {
            bind_all(program);
            go_frontend::fill_include_diagnostics(program);
            crate::ast::open_program_synthetic_owner(program.ast());
            Box::new(Checker::new(program, 0))
        })
    }
}

// PORT: replaces Go's checker mutex. Lends the checker of the pool to `f`.
pub fn with_checker<'a, R>(pool: &mut CheckerPool<'a>, f: impl FnOnce(&mut Checker<'a>) -> R) -> R {
    f(pool.checker())
}

// Go: compiler/checkerpool.go:346 getCheckerForFileNonExclusive
// PORT: Go returns the checker and a release function. Here the checker is
// lent to `f` for the call (`with_checker`); every file has the one
// checker.
pub fn with_type_checker_for_file<'a, R>(
    pool: &mut CheckerPool<'a>,
    file: Node,
    f: impl FnOnce(&mut Checker<'a>) -> R,
) -> R {
    let _ = file;
    with_checker(pool, f)
}

// Go: compiler/checkerpool.go:451 forEachCheckerParallel
pub fn for_each_checker_parallel<'a, R>(
    pool: &mut CheckerPool<'a>,
    cb: fn(usize, &mut Checker<'a>) -> R,
) -> Vec<R> {
    vec![with_checker(pool, |checker| cb(0, checker))]
}

// Go: compiler/checkerpool.go:464 GetGlobalDiagnostics
fn pool_get_global_diagnostics(pool: &mut CheckerPool<'_>) -> Vec<Diagnostic> {
    let ast = pool.program().ast();
    sort_and_deduplicate_diagnostics(
        ast,
        with_checker(pool, |checker| checker.get_global_diagnostics()),
    )
}

// Go: compiler/checkerpool.go:476 forEachCheckerGroupDo
// PORT: returns the results of `cb` by file position instead of passing the
// position to `cb`. The one checker visits the files in their order.
fn for_each_checker_group_do<'a>(
    pool: &mut CheckerPool<'a>,
    files: &[Node],
    cb: fn(&'a Program, &mut Checker<'a>, Node) -> Vec<Diagnostic>,
) -> Vec<Vec<Diagnostic>> {
    let program = pool.program();
    with_checker(pool, |checker| {
        files
            .iter()
            .map(|&file| cb(program, checker, file))
            .collect()
    })
}

// ---------------------------------------------------------------------------
// Diagnostics (Go compiler/program.go)
// ---------------------------------------------------------------------------

// Go: compiler/program.go:696 collectDiagnostics
// PORT: the per-file work runs serially (D-005).
fn collect_diagnostics(
    program: &Program,
    file: Node,
    collect: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    let result = if file.is_some() {
        collect(file)
    } else {
        source_files(program)
            .into_iter()
            .flat_map(&mut *collect)
            .collect()
    };
    // #4712
    filter_and_sort_diagnostics(program.ast(), result)
}

// Go: compiler/program.go:724 collectCheckerDiagnostics
/// Collects diagnostics for one file (or all files when `file` is nil) with
/// the checker that owns each file. The bin uses this to guard each file.
pub fn collect_checker_diagnostics_with<'a>(
    pool: &mut CheckerPool<'a>,
    file: Node,
    collect: fn(&'a Program, &mut Checker<'a>, Node) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    let program = pool.program();
    let ast = program.ast();
    if file.is_some() {
        if skip_type_checking(program, file, false) {
            return Vec::new();
        }
        let result = with_type_checker_for_file(pool, file, move |c| collect(program, c, file));
        // #4712
        return filter_and_sort_diagnostics(ast, result);
    }
    let files = source_files(program);
    let diagnostics = collect_checker_diagnostics_from_files(pool, &files, collect);
    filter_and_sort_diagnostics(ast, diagnostics.into_iter().flatten().collect())
}

// Go: compiler/program.go:732 filterAndSortDiagnostics (#4712)
// PORT: Go first drops a "reports unnecessary" diagnostic that lies in the
// synthesized code of a content-mapped file; DEL-001 deleted the content
// mappers, so no diagnostic is dropped.
fn filter_and_sort_diagnostics(ast: &Ast, diags: Vec<Diagnostic>) -> Vec<Diagnostic> {
    sort_and_deduplicate_diagnostics(ast, diags)
}

// Go: compiler/program.go:749 collectCheckerDiagnosticsFromFiles
fn collect_checker_diagnostics_from_files<'a>(
    pool: &mut CheckerPool<'a>,
    source_files: &[Node],
    collect: fn(&'a Program, &mut Checker<'a>, Node) -> Vec<Diagnostic>,
) -> Vec<Vec<Diagnostic>> {
    for_each_checker_group_do(pool, source_files, collect)
}

// Go: compiler/program.go:772 GetSyntacticDiagnostics
pub fn get_syntactic_diagnostics(program: &Program, source_file: Node) -> Vec<Diagnostic> {
    let ast = program.ast();
    collect_diagnostics(program, source_file, &mut |file| {
        let info = source_file_info(ast, file);
        info.diagnostics.iter().cloned().collect()
    })
}

// Go: compiler/program.go:816 GetBindDiagnostics
// PORT: Go binds one file when given one. The Rust binder binds every file
// of the program into one arena, so this always binds all files.
pub fn get_bind_diagnostics(program: &Program, source_file: Node) -> Vec<Diagnostic> {
    bind_all(program);
    let ast = program.ast();
    collect_diagnostics(program, source_file, &mut |file| {
        file_bind_data(ast, file).bind_diagnostics.clone()
    })
}

// Go: compiler/program.go:827 GetSemanticDiagnostics
// PORT: Go's context argument went with the threads (DEL-006); Go tsc
// passes context.Background() (execute/tsc/emit.go:76).
pub fn get_semantic_diagnostics(pool: &mut CheckerPool<'_>, source_file: Node) -> Vec<Diagnostic> {
    collect_checker_diagnostics_with(pool, source_file, get_semantic_diagnostics_with_checker)
}

// PORT: Go `GetSemanticDiagnosticsForIncremental` (program.go:833) served
// the incremental program, which went with the command line (DEL-004).

// Go: compiler/program.go:844 GetSuggestionDiagnostics
pub fn get_suggestion_diagnostics(
    pool: &mut CheckerPool<'_>,
    source_file: Node,
) -> Vec<Diagnostic> {
    collect_checker_diagnostics_with(pool, source_file, get_suggestion_diagnostics_with_checker)
}

// Go: compiler/program.go:848 GetProgramDiagnostics
pub fn get_program_diagnostics(program: &Program) -> Vec<Diagnostic> {
    let ast = program.ast();
    // Go builds the include processor diagnostics here.
    program.include_processor.mark_diagnostics_read();
    go_frontend::fill_include_diagnostics(program);
    let mut diagnostics = program.program_diagnostics.clone();
    // PORT: Go adds the content mapper diagnostics here (#4712); DEL-001
    // deleted the content mappers.
    diagnostics.extend(
        program
            .include_processor
            .get_diagnostics(ast, program)
            .borrow_mut()
            .get_global_diagnostics(ast),
    );
    sort_and_deduplicate_diagnostics(ast, diagnostics)
}

// Go: compiler/program.go:869 GetIncludeProcessorDiagnostics
pub fn get_include_processor_diagnostics(program: &Program, source_file: Node) -> Vec<Diagnostic> {
    if skip_type_checking(program, source_file, false) {
        return Vec::new();
    }
    let diagnostics = go_frontend::get_include_processor_diagnostics(program, source_file);
    let (filtered, _) =
        get_diagnostics_with_preceding_directives(program.ast(), source_file, diagnostics);
    filtered
}

// Go: compiler/program.go:877 SkipTypeChecking
// PORT: Go also skips a source file of a project reference
// (`IsSourceFromProjectReference`); DEL-012 deleted project references.
pub fn skip_type_checking(program: &Program, source_file: Node, ignore_no_check: bool) -> bool {
    let ast = program.ast();
    let options = program.options();
    let info = source_file_info(ast, source_file);
    (!ignore_no_check && options.no_check.is_true())
        || options.skip_lib_check.is_true() && info.is_declaration_file
        || options.skip_default_lib_check.is_true()
            && is_source_file_default_library(program, &info.path)
        || !can_include_bind_and_check_diagnostics(ast, source_file)
}

// Go: compiler/program.go:885 canIncludeBindAndCheckDiagnostics
fn can_include_bind_and_check_diagnostics(ast: &Ast, source_file: Node) -> bool {
    let info = source_file_info(ast, source_file);
    if info.check_js_directive.is_some_and(|d| !d.enabled) {
        return false;
    }
    // #4712: no ScriptKindExternal, no ScriptKindDeferred.
    info.script_kind == ScriptKind::TS
}

// Go: compiler/program.go:1492 GetGlobalDiagnostics
/// Sends one job to each checker of the program and waits for them.
/// Each checker runs it after the jobs sent to it before, so the read sees
/// what those jobs added.
pub fn get_global_diagnostics(pool: &mut CheckerPool<'_>) -> Vec<Diagnostic> {
    if source_file_order(pool.program()).is_empty() {
        return Vec::new();
    }
    pool_get_global_diagnostics(pool)
}

// PORT: Go `GetDeclarationDiagnostics` and `getDeclarationDiagnosticsForFile`
// (program.go:1504, :1655) run the declaration emit transform, which went
// with emit (DEL-003).

// Go: compiler/emitter.go:549 isSourceFileNotJson
fn is_source_file_not_json(ast: &Ast, file: Node) -> bool {
    !is_json_source_file(ast, file)
}

// PORT: Go `getDeclarationDiagnostics` (emitter.go:553) and `emitHost`
// (emitHost.go) went with emit (DEL-003).

// Go: compiler/program.go:1517 getSemanticDiagnosticsWithChecker
// PORT: Go's context argument went with the threads (DEL-006), here and
// in the two functions below.
pub fn get_semantic_diagnostics_with_checker(
    program: &Program,
    c: &mut Checker<'_>,
    source_file: Node,
) -> Vec<Diagnostic> {
    let mut diags = get_bind_and_check_diagnostics_with_checker(
        program,
        c,
        source_file,
        false, /*includeDeferredGlobals*/
    );
    diags.extend(get_include_processor_diagnostics(program, source_file));
    diags
}

// Go: compiler/program.go:1527 getBindAndCheckDiagnosticsWithChecker
// getBindAndCheckDiagnosticsWithChecker gets semantic diagnostics for a single file using a
// caller-provided checker, including bind diagnostics, checker diagnostics, and handling
// of @ts-ignore/@ts-expect-error directives.
pub fn get_bind_and_check_diagnostics_with_checker(
    program: &Program,
    file_checker: &mut Checker<'_>,
    source_file: Node,
    include_deferred_globals: bool,
) -> Vec<Diagnostic> {
    let ast = program.ast();
    if skip_type_checking(program, source_file, false) {
        return Vec::new();
    }
    let previous_globals = if include_deferred_globals {
        file_checker.get_global_diagnostics()
    } else {
        Vec::new()
    };

    // Checker creation forces binding, so bind diagnostics will be populated.
    bind_all(program);
    let mut diags = file_bind_data(ast, source_file).bind_diagnostics.clone();
    diags.extend(file_checker.get_diagnostics_exported(source_file));

    if include_deferred_globals {
        let current_globals = file_checker.get_global_diagnostics();
        if current_globals.len() > previous_globals.len() {
            for diagnostic in current_globals {
                let (_, found) = crate::gostd::slices::binary_search_func(
                    &previous_globals,
                    &diagnostic,
                    |previous: &Diagnostic, diagnostic: &&Diagnostic| {
                        compare_diagnostics(ast, previous, diagnostic)
                    },
                );
                if !found {
                    diags.push(diagnostic);
                }
            }
        }
    }

    let (mut filtered, directives_by_line) =
        get_diagnostics_with_preceding_directives(ast, source_file, diags);
    for directive in directives_by_line.values() {
        // Above we changed all used directive kinds to @ts-ignore, so any @ts-expect-error directives that
        // remain are unused and thus errors.
        if directive.kind == CommentDirectiveKind::EXPECT_ERROR {
            filtered.push(new_diagnostic(
                source_file,
                directive.loc,
                diag::Unused_ts_expect_error_directive,
                Vec::new(),
            ));
        }
    }
    // PORT: Go applies the content mapper diagnostic directives here
    // (#4712); DEL-001 deleted the content mappers.
    filtered
}

// Go: compiler/program.go:1616 getDiagnosticsWithPrecedingDirectives
// PORT: Go returns a map by line; its iteration order is random and the
// caller sorts the result later. A BTreeMap gives a fixed order.
fn get_diagnostics_with_preceding_directives(
    ast: &Ast,
    source_file: Node,
    diags: Vec<Diagnostic>,
) -> (
    Vec<Diagnostic>,
    std::collections::BTreeMap<i32, CommentDirective>,
) {
    let mut directives_by_line = std::collections::BTreeMap::new();
    let info = source_file_info(ast, source_file);
    if info.comment_directives.is_empty() {
        return (diags, directives_by_line);
    }
    // Build map of directives by line number
    for directive in &info.comment_directives {
        let line = get_ecma_line_of_position(ast, source_file, directive.loc.pos());
        directives_by_line.insert(line, *directive);
    }
    let line_starts = &*get_ecma_line_starts(ast, source_file);
    let text = source_file_text(ast, source_file);
    let mut filtered = Vec::with_capacity(diags.len());
    for diagnostic in diags {
        let mut ignore_diagnostic = false;
        if diagnostic.file != source_file {
            filtered.push(diagnostic);
            continue;
        }
        let mut line = compute_line_of_position(line_starts, diagnostic.pos) - 1;
        while line >= 0 {
            // If line contains a @ts-ignore or @ts-expect-error directive, ignore this diagnostic and change
            // the directive kind to @ts-ignore to indicate it was used.
            if let Some(directive) = directives_by_line.get_mut(&line) {
                ignore_diagnostic = true;
                directive.kind = CommentDirectiveKind::IGNORE;
                break;
            }
            // Stop searching backwards when we encounter a line that isn't blank or a comment.
            if !is_comment_or_blank_line(&text, line_starts[line as usize] as usize) {
                break;
            }
            line -= 1;
        }
        if !ignore_diagnostic {
            filtered.push(diagnostic);
        }
    }
    (filtered, directives_by_line)
}

// Go: compiler/program.go:1671 getSuggestionDiagnosticsWithChecker
fn get_suggestion_diagnostics_with_checker(
    program: &Program,
    file_checker: &mut Checker<'_>,
    source_file: Node,
) -> Vec<Diagnostic> {
    if skip_type_checking(program, source_file, false) {
        return Vec::new();
    }

    // #4776: no bind suggestion diagnostics.
    file_checker.get_suggestion_diagnostics(source_file)
}

// Go: compiler/program.go:1679 isCommentOrBlankLine
fn is_comment_or_blank_line(text: &str, mut pos: usize) -> bool {
    let text = text.as_bytes();
    while pos < text.len() && (text[pos] == b' ' || text[pos] == b'\t') {
        pos += 1;
    }
    pos == text.len()
        || pos < text.len() && (text[pos] == b'\r' || text[pos] == b'\n')
        || pos + 1 < text.len() && text[pos] == b'/' && text[pos + 1] == b'/'
}

// Go: compiler/program.go:1688 SortAndDeduplicateDiagnostics
// PERF (startexit1): Go sorts pointers, and each compare reads the two file
// names. The port sorts the indexes of the diagnostics with each file name
// ranked once (`DiagnosticPaths`), so a compare reads no file name and moves
// no diagnostic, and the merge moves each diagnostic where it cloned each
// one. The sort makes the same compares and swaps on the indexes as on the
// diagnostics, so the order is Go's (`gostd::slices`, `by_index`). midway
// (10,572 diagnostic lines) sorted 7x slower than Go (perfmeas1/phase).
pub fn sort_and_deduplicate_diagnostics(
    ast: &Ast,
    diagnostics: Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    let paths = DiagnosticPaths::new(ast, &diagnostics);
    let len = u32::try_from(diagnostics.len()).expect("under 4G diagnostics");
    let mut order: Vec<u32> = (0..len).collect();
    // Go: compiler/program.go:1690 slices.SortFunc(diagnostics, ast.CompareDiagnostics)
    crate::gostd::slices::sort_func(&mut order, |&a, &b| {
        let (a, b) = (a as usize, b as usize);
        if a == b {
            return 0;
        }
        match paths.rank(a).cmp(&paths.rank(b)) {
            std::cmp::Ordering::Equal => {
                compare_diagnostics_after_path(ast, &diagnostics[a], &diagnostics[b])
            }
            order => order as i32,
        }
    });
    compact_and_merge_related_infos(ast, diagnostics, &order, &paths)
}

/// The Go path of each diagnostic of a list (`get_diagnostic_path`), read
/// once per file, as an index into the distinct paths, and the rank of each
/// distinct path in Go byte order (`compare_go_bytes`; paths with the same
/// Go bytes have the same rank). For `sort_and_deduplicate_diagnostics`.
struct DiagnosticPaths {
    /// Per diagnostic: its path, as an index into `names` and `ranks`.
    path: Vec<u32>,
    names: Vec<&'static str>,
    ranks: Vec<u32>,
}

impl DiagnosticPaths {
    fn new(ast: &Ast, diagnostics: &[Diagnostic]) -> Self {
        let mut by_file: FxHashMap<Node, u32> = FxHashMap::default();
        let mut by_name: FxHashMap<&'static str, u32> = FxHashMap::default();
        let mut names = Vec::new();
        let mut last: Option<(Node, u32)> = None;
        let path = diagnostics
            .iter()
            .map(|d| {
                let file = d.file();
                if let Some((last_file, index)) = last
                    && last_file == file
                {
                    return index;
                }
                let index = *by_file.entry(file).or_insert_with(|| {
                    let name = get_diagnostic_path(ast, d);
                    *by_name.entry(name).or_insert_with(|| {
                        names.push(name);
                        (names.len() - 1) as u32
                    })
                });
                last = Some((file, index));
                index
            })
            .collect();
        let mut sorted: Vec<u32> = (0..names.len() as u32).collect();
        crate::gostd::slices::stable_sort_by(&mut sorted, |&a, &b| {
            compare_go_bytes(names[a as usize], names[b as usize])
        });
        let mut ranks = vec![0; names.len()];
        let mut rank = 0;
        for (i, &index) in sorted.iter().enumerate() {
            if i > 0
                && compare_go_bytes(names[sorted[i - 1] as usize], names[index as usize]).is_ne()
            {
                rank += 1;
            }
            ranks[index as usize] = rank;
        }
        Self { path, names, ranks }
    }

    /// The rank of the path of diagnostic `i`.
    fn rank(&self, i: usize) -> u32 {
        self.ranks[self.path[i] as usize]
    }

    /// Whether diagnostics `a` and `b` have the same path (Go `==` of the
    /// paths in `equal_diagnostics_no_related_info`).
    fn same(&self, a: usize, b: usize) -> bool {
        self.names[self.path[a] as usize] == self.names[self.path[b] as usize]
    }
}

// Go: compiler/program.go:1696 compactAndMergeRelatedInfos
// Remove duplicate diagnostics and, for sequences of diagnostics that differ only by related information,
// create a single diagnostic with sorted and deduplicated related information.
// PORT: `order` is the sorted order of `diagnostics` (see
// `sort_and_deduplicate_diagnostics`). Each kept diagnostic moves to the
// result; Go keeps the pointer, or a clone with the merged related
// information.
fn compact_and_merge_related_infos(
    ast: &Ast,
    diagnostics: Vec<Diagnostic>,
    order: &[u32],
    paths: &DiagnosticPaths,
) -> Vec<Diagnostic> {
    let mut slots: Vec<Option<Diagnostic>> = diagnostics.into_iter().map(Some).collect();
    let mut result = Vec::with_capacity(order.len());
    let mut i = 0;
    while i < order.len() {
        let first = order[i] as usize;
        let mut n = 1;
        while let Some(&next) = order.get(i + n)
            && paths.same(first, next as usize)
            && equal_diagnostics_no_related_info_after_path(
                slots[first].as_ref().expect("a diagnostic not taken yet"),
                slots[next as usize].as_ref().expect("a later diagnostic"),
            )
        {
            n += 1;
        }
        let mut d = slots[first].take().expect("each diagnostic is kept once");
        if n > 1 {
            let mut related_infos: Vec<Diagnostic> = std::mem::take(&mut d.related_information);
            for &other in &order[i + 1..i + n] {
                let other = slots[other as usize].take().expect("a merged diagnostic");
                related_infos.extend(other.related_information);
            }
            // PORT: Go tests `relatedInfos != nil`; appending empty slices
            // keeps it nil, so an empty list means "leave d alone".
            if !related_infos.is_empty() {
                // Go: compiler/program.go:1714 slices.SortFunc(relatedInfos, ast.CompareDiagnostics)
                crate::gostd::slices::sort_func(&mut related_infos, |a, b| {
                    compare_diagnostics(ast, a, b)
                });
                related_infos.dedup_by(|b, a| equal_diagnostics(ast, a, b));
            }
            d.set_related_info(related_infos);
        }
        result.push(d);
        i += n;
    }
    result
}

// Go: compiler/program.go:1727 LineCount
pub fn line_count(program: &Program) -> i32 {
    let ast = program.ast();
    let mut count: i32 = 0;
    for file in source_files(program) {
        let lines = get_ecma_line_starts(ast, file).len();
        count = count.wrapping_add(i32::try_from(lines).unwrap_or(i32::MAX));
    }
    count
}

// Go: compiler/program.go:1735 IdentifierCount
// PORT: Go `int`, so `i64`: the sum can pass 2^31 (idcount64). Go's `int`
// wraps past 2^63, so the adds wrap too: a debug build gives the release
// result and does not panic.
#[must_use]
pub fn identifier_count(program: &Program) -> i64 {
    let mut count: i64 = 0;
    for file in program.source_files() {
        count = count.wrapping_add(file.identifier_count);
    }
    count
}

// Go: compiler/program.go:1743 SymbolCount
// PORT: an unbound file (the program had syntactic errors) has the Go zero
// value.
pub fn symbol_count(pool: &mut CheckerPool<'_>) -> i32 {
    let ast = pool.program().ast();
    let mut count: u32 = 0;
    for &file in source_file_order(pool.program()) {
        let bound = crate::ast::go_file(ast, file)
            .file_bind
            .get()
            .map_or(0, |data| data.symbol_count.cast_unsigned());
        count = count.wrapping_add(bound);
    }
    for value in for_each_checker_parallel(pool, |_, c| c.symbol_count) {
        count = count.wrapping_add(value);
    }
    count as i32
}

// Go: compiler/program.go:1756 TypeCount
pub fn type_count(pool: &mut CheckerPool<'_>) -> i32 {
    let mut val: u32 = 0;
    for value in for_each_checker_parallel(pool, |_, c| c.type_count) {
        val = val.wrapping_add(value);
    }
    val as i32
}

// Go: compiler/program.go:1764 InstantiationCount
pub fn instantiation_count(pool: &mut CheckerPool<'_>) -> i32 {
    let mut val: u32 = 0;
    for value in for_each_checker_parallel(pool, |_, c| c.total_instantiation_count) {
        val = val.wrapping_add(value);
    }
    val as i32
}

// Go: compiler/program.go:2046 GetDiagnosticsOfAnyProgram
// PORT: Go calls `program.GetGlobalDiagnostics` directly. It is a callback
// here so a caller can guard it the same way as the bind and semantic
// callbacks. Go's last step, the declaration diagnostics of a `noEmit` (or
// `skipNoEmitCheckForDtsDiagnostics`) program with declarations on, went
// with declaration emit (DEL-003), and with it that parameter.
// Go nil `files` is `None` (#4699). `is_compiler_program` is the Go type
// assertion `program.(*Program)`: true for a plain program, false for an
// incremental one.
pub fn get_diagnostics_of_any_program(
    program: &Program,
    files: Option<&[Node]>,
    get_bind_diagnostics: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
    get_semantic_diagnostics: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
    get_global_diagnostics: &mut dyn FnMut() -> Vec<Diagnostic>,
    is_compiler_program: bool,
) -> Vec<Diagnostic> {
    // Go `appendDiagnosticsForAllFiles` (a closure over `files`).
    fn append_diagnostics_for_all_files(
        files: Option<&[Node]>,
        diagnostics: &mut Vec<Diagnostic>,
        get_diagnostics: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
    ) {
        match files {
            None => diagnostics.extend(get_diagnostics(Node::NIL)),
            Some(files) => {
                for &file in files {
                    diagnostics.extend(get_diagnostics(file));
                }
            }
        }
    }

    let mut all_diagnostics: Vec<Diagnostic> = Vec::new();

    // #4712
    let mut syntactic_diagnostics = Vec::new();
    append_diagnostics_for_all_files(files, &mut syntactic_diagnostics, &mut |file| {
        get_syntactic_diagnostics(program, file)
    });
    // PORT: with syntactic diagnostics, Go also reports the content mapper
    // diagnostics here (#4712); DEL-001 deleted the content mappers.
    all_diagnostics.extend(syntactic_diagnostics);

    // If we didn't have any syntactic errors, then also try getting the program (options),
    // global and semantic errors.
    if all_diagnostics.is_empty() {
        all_diagnostics.extend(get_program_diagnostics(program));

        // Do binding early so we can track the time.
        append_diagnostics_for_all_files(files, &mut Vec::new(), get_bind_diagnostics);

        all_diagnostics.extend(get_global_diagnostics());

        if all_diagnostics.is_empty() {
            append_diagnostics_for_all_files(files, &mut all_diagnostics, get_semantic_diagnostics);
            if is_compiler_program {
                // Incremental programs cache checking globals with file diagnostics;
                // a late sweep would also collect incidental signature-generation globals.
                all_diagnostics.extend(get_global_diagnostics());
            }
        }
    }
    all_diagnostics
}

// ---------------------------------------------------------------------------
// Output (Go diagnosticwriter/diagnosticwriter.go, non-pretty)
// ---------------------------------------------------------------------------

// Go: diagnosticwriter/diagnosticwriter.go:576 WriteFormatDiagnostic
// PORT: Go writes to an io.Writer; this returns the text.
// PORT: Go wraps the diagnostic in `ASTDiagnostic`, whose `File` and `Pos`
// go through `resolve` (#4712), which maps a content-mapped file's virtual
// range to its original text. DEL-001 deleted the content mappers, so the
// original text is the file's text and the range stays.
pub fn format_diagnostic(program: &Program, diagnostic: &Diagnostic) -> String {
    let ast = program.ast();
    let mut output = String::new();
    if diagnostic.file.is_some() {
        let (line, character) =
            get_ecma_line_and_utf16_character_of_position(ast, diagnostic.file, diagnostic.pos);
        let file_name = &source_file_info(ast, diagnostic.file).file_name;
        let compare_options = tspath::ComparePathsOptions {
            use_case_sensitive_file_names: use_case_sensitive_file_names(program),
            current_directory: get_current_directory(program).to_string(),
        };
        output.push_str(&format!(
            "{}({},{}): ",
            tspath::convert_to_relative_path(file_name, &compare_options),
            line + 1,
            character + 1
        ));
    }
    output.push_str(&format!(
        "{} {}{}: ",
        diagnostic.category.name(),
        diagnostic_prefix(diagnostic),
        diagnostic.code
    ));
    write_flattened_diagnostic_message(&mut output, diagnostic, "\n");
    output.push('\n');
    output
}

// Go: diagnosticwriter/diagnosticwriter.go:388 diagnosticPrefix (#4712)
// diagnosticPrefix returns the prefix shown before a diagnostic's code, e.g. "TS" for compiler
// diagnostics or a content mapper's custom source for its diagnostics.
fn diagnostic_prefix(diagnostic: &Diagnostic) -> &str {
    let source = diagnostic.source();
    if !source.is_empty() {
        return source;
    }
    "TS"
}

// Go: diagnosticwriter/diagnosticwriter.go:570 WriteFormatDiagnostics
pub fn write_format_diagnostics(
    program: &Program,
    output: &mut String,
    diagnostics: &[Diagnostic],
) {
    for diagnostic in diagnostics {
        output.push_str(&format_diagnostic(program, diagnostic));
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:366 WriteFlattenedDiagnosticMessage
// PORT: this writer has no Go `FormattingOptions`; the text is English, Go's
// `locale.Default` (the messages are English only, D-045).
fn write_flattened_diagnostic_message(writer: &mut String, diagnostic: &Diagnostic, newline: &str) {
    writer.push_str(&diagnostic.formatted_text());
    for chain in &diagnostic.message_chain {
        flatten_diagnostic_message_chain(writer, chain, newline, 1);
    }
}

// PORT: Go's `(*ASTDiagnostic).MessageChain` (#4712) adds a note to the
// chain of a diagnostic in the synthesized code of a content-mapped file;
// DEL-001 deleted the content mappers, so the chain is the diagnostic's.

// Go: diagnosticwriter/diagnosticwriter.go:374 flattenDiagnosticMessageChain
fn flatten_diagnostic_message_chain(
    writer: &mut String,
    chain: &Diagnostic,
    new_line: &str,
    level: usize,
) {
    writer.push_str(new_line);
    for _ in 0..level {
        writer.push_str("  ");
    }
    writer.push_str(&chain.formatted_text());
    for child in &chain.message_chain {
        flatten_diagnostic_message_chain(writer, child, new_line, level + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // startexit1: the index sort with ranked file names gives the order and
    // the merges of Go's `SortAndDeduplicateDiagnostics` (compiler/program.go:
    // 1651): a sort of the diagnostics with `ast.CompareDiagnostics` and
    // `compactAndMergeRelatedInfos`, as the port did before (`reference`).
    // The files include two parses with one name, so diagnostics that compare
    // equal but keep different file nodes show the tie order of the sort.
    #[test]
    fn sort_and_deduplicate_matches_the_value_sort() {
        let ast = &Ast::new();
        use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
        fn reference(ast: &Ast, mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
            crate::gostd::slices::sort_func(&mut diagnostics, |a, b| {
                compare_diagnostics(ast, a, b)
            });
            let mut result = Vec::new();
            let mut i = 0;
            while i < diagnostics.len() {
                let d = &diagnostics[i];
                let mut n = 1;
                while i + n < diagnostics.len()
                    && equal_diagnostics_no_related_info(ast, d, &diagnostics[i + n])
                {
                    n += 1;
                }
                let mut merged = d.clone();
                if n > 1 {
                    let mut related: Vec<Diagnostic> = diagnostics[i..i + n]
                        .iter()
                        .flat_map(|x| x.related_information.iter().cloned())
                        .collect();
                    if !related.is_empty() {
                        crate::gostd::slices::sort_func(&mut related, |a, b| {
                            compare_diagnostics(ast, a, b)
                        });
                        related.dedup_by(|b, a| equal_diagnostics(ast, a, b));
                        merged.set_related_info(related);
                    }
                }
                result.push(merged);
                i += n;
            }
            result
        }
        // The parsed files stay unpublished: the test reads them to its end
        // (this thread holds the store build lock, `crate::test_lock`).
        let parse = |name: &str| {
            let opts = SourceFileParseOptions {
                file_name: name.to_string(),
                ..Default::default()
            };
            parse_source_file(ast, &opts, "let a = 1;\n", ScriptKind::TS).root
        };
        // "/B.ts" < "/a.ts" < "/a.ts" (another parse) < "/b.ts" < "/\u{e4}.ts" by bytes.
        let files = [
            Node::NIL,
            parse("/b.ts"),
            parse("/a.ts"),
            parse("/\u{e4}.ts"),
            parse("/B.ts"),
            parse("/a.ts"),
        ];
        let messages = [
            diag::Cannot_find_name_0,
            diag::Cannot_redeclare_block_scoped_variable_0,
            diag::Unused_ts_expect_error_directive,
        ];
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = |bound: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % bound
        };
        let mut make = |next: &mut dyn FnMut(u64) -> u64| {
            let file = files[next(files.len() as u64) as usize];
            let pos = next(4) as i32;
            let message = messages[next(messages.len() as u64) as usize];
            let args = vec![["x", "y"][next(2) as usize].to_string()];
            new_diagnostic(
                file,
                TextRange::new(pos, pos + next(2) as i32),
                message,
                args,
            )
        };
        let mut diagnostics = Vec::new();
        for _ in 0..3000 {
            let mut d = make(&mut next);
            for _ in 0..next(3).saturating_sub(1) {
                let related = make(&mut next);
                d.add_related_info(Some(related));
            }
            diagnostics.push(d);
        }
        let expected = reference(ast, diagnostics.clone());
        let got = sort_and_deduplicate_diagnostics(ast, diagnostics);
        assert!(expected.len() < 1000, "the list has duplicates to merge");
        assert!(
            expected.iter().any(|d| d.related_information.len() > 2),
            "some merges join related information"
        );
        let text = |list: &[Diagnostic]| list.iter().map(|d| format!("{d:?}")).collect::<Vec<_>>();
        assert_eq!(text(&got), text(&expected));
        assert!(sort_and_deduplicate_diagnostics(ast, Vec::new()).is_empty());
    }

    // followups63 (R214 reviewer item 2): the binder names a pattern
    // ambient module with import attributes after the node id of the
    // attributes (Go binder.go:311 getDeclarationName, `ast.GetNodeId`). The
    // bind thread that lost such an id went with the threads (DEL-006).
    #[test]
    fn a_bind_names_pattern_modules_after_node_ids() {
        let dir = std::env::temp_dir().join(format!("goport-bind-node-id-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files = [
            ("a.d.ts", "declare const a: number;\n"),
            (
                "b.d.ts",
                "declare module \"*.b\" with { type: \"b\" } {\n    export const b: number;\n}\n",
            ),
            ("c.d.ts", "declare const c: number;\n"),
            (
                "d.d.ts",
                "declare module \"*.d\" with { type: \"d\" } {\n    export const d: number;\n}\n",
            ),
            ("e.d.ts", "declare const e: number;\n"),
        ];
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] },
                 "files": ["a.d.ts", "b.d.ts", "c.d.ts", "d.d.ts", "e.d.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        let names: Vec<String> = std::thread::spawn(move || {
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let ast = program.ast();
            bind_all(&program);
            let symbols = bound_symbols(&program);
            let names = source_files(&program)
                .into_iter()
                .flat_map(|file| {
                    symbols
                        .iter(file.locals(ast))
                        .map(|(name, _)| name.to_string())
                        .collect::<Vec<_>>()
                })
                .collect();
            names
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            names
                .iter()
                .filter(|name| name.contains("pattern@"))
                .count(),
            2,
            "the pattern modules are named after node ids: {names:?}"
        );
    }

    // DEL-006: a checker owns its synthetic flow nodes, and its program owns
    // the synthetic nodes that it makes (`CheckerPool::checker`); the drops
    // free them, and the entries of the thread stay. A type predicate inferred from
    // `typeof` and used to narrow makes flow nodes
    // (`check_if_expression_refines_parameter`), and the spread calls make
    // synthetic nodes.
    #[test]
    fn a_release_frees_what_the_checker_made() {
        let dir = std::env::temp_dir().join(format!("goport-release-owns-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text: String = (0..10)
            .map(|i| {
                format!(
                    "export function f{i}(x: string | number) {{ return typeof x === \"string\"; }}\n\
                     declare const z{i}: string | number;\n\
                     if (f{i}(z{i})) {{ const s{i}: number = z{i}; }}\n\
                     declare function g{i}(a: number, b: string, ...c: boolean[]): void;\n\
                     const t{i}: [number, string, boolean] = [1, \"a\", true];\n\
                     g{i}(...t{i});\n\
                     const o{i}: {{ a: {{ b: number }} }} = {{ a: {{ b: \"s\" }} }};\n"
                )
            })
            .collect();
        // A list of two declarations with chunks of symbols on both sides (an
        // interface, as a bind takes functions first): it comes to the binder
        // array in a chunk that moves whole.
        let fill = |range: std::ops::Range<usize>| {
            range
                .map(|i| format!("declare const c{i}: number;\n"))
                .collect::<String>()
        };
        let text = format!(
            "{}interface Over {{ a: number }}\ninterface Over {{ b: string }}\n{}{text}",
            fill(0..1000),
            fill(1000..2000)
        );
        std::fs::write(dir.join("a.ts"), text).unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [], "strict": true }, "files": ["a.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        std::thread::spawn(move || {
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            // Made with no program: an entry of the thread.
            let thread_ast = Ast::new();
            let kept = crate::ast::NodeFactory::new(&thread_ast).new_identifier("kept");
            let slots = crate::ast::synthetic_live_slot_count();
            let mut pool = CheckerPool::new(&program);
            let messages: usize = source_files(&program)
                .into_iter()
                .map(|file| get_semantic_diagnostics(&mut pool, file).len())
                .sum();
            let flow = with_checker(&mut pool, |checker| {
                Rc::downgrade(&checker.synthetic_flows[0])
            });
            let binder_key = bound_symbols(&program).binder_key();
            let arena = bound_symbols(&program).id_counters_of_arena();
            let ast = program.ast();
            let list = source_files(&program)
                .into_iter()
                .filter_map(|file| {
                    let symbols = bound_symbols(&program);
                    let locals = file.locals(ast);
                    locals.is_some().then(|| symbols.get(locals, "Over"))
                })
                .find(|symbol| symbol.is_some())
                .map(|symbol| bound_symbols(&program).declaration_list_of_arena(symbol))
                .expect("a.ts declares `Over`");
            assert!(list.upgrade().is_some(), "`Over` has a list");
            assert!(messages > 0, "the check reports the object literals");
            assert!(
                crate::ast::has_binder_symbol_ids(binder_key),
                "the check gave binder symbols ids"
            );
            let checked = crate::ast::synthetic_live_slot_count();
            assert!(checked > slots, "the check made synthetic nodes");
            drop(pool);
            drop(program);
            // The entries that the arena gives the thread stay: aliases of
            // static parsed nodes and node slices (`ast/synthetic.rs`
            // "Owners").
            let released = crate::ast::synthetic_live_slot_count();
            assert!(
                released < checked,
                "the release frees the checker's nodes: {slots}, {checked}, {released}"
            );
            assert!(flow.upgrade().is_none(), "the release frees the flow nodes");
            assert!(arena.upgrade().is_none(), "the drop frees the binder arena");
            assert!(list.upgrade().is_none(), "the drop frees the lists");
            assert!(
                !crate::ast::has_binder_symbol_ids(binder_key),
                "the release frees the ids of the binder symbols"
            );
            assert_eq!(
                kept.text(&thread_ast),
                "kept",
                "the thread keeps its own entries"
            );
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A factory SourceFile reads the parsed file at its path (Go
    // SourceFile.copyFrom), for each file of a loaded program.
    #[test]
    fn a_factory_source_file_reads_the_file_at_its_path() {
        let dir = std::env::temp_dir().join(format!("goport-factory-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.ts", "b.ts"] {
            std::fs::write(dir.join(name), "export const a = 1;\n").unwrap();
        }
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.ts", "b.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        std::thread::spawn(move || {
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let ast = program.ast();
            let factory = crate::ast::NodeFactory::new(ast);
            let files = source_files(&program);
            assert_eq!(files.len(), 2);
            for file in files {
                let info = crate::ast::source_file_info(ast, file);
                let statements = factory.new_node_list(&[]);
                let end = factory.new_token(SyntaxKind::EndOfFile);
                let copy = factory.new_source_file("/factory.ts", &info.path, "", statements, end);
                assert_eq!(
                    crate::ast::source_file_info(ast, copy).file_name,
                    info.file_name
                );
            }
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Each program of a thread owns the nodes that its checker makes, whichever
    // opened first: a drop frees its own and leaves the other's.
    #[test]
    fn a_drop_leaves_the_nodes_of_another_program() {
        let dir = std::env::temp_dir().join(format!("goport-two-owners-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.ts"), "export const a = 1;\n").unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        std::thread::spawn(move || {
            let load = || {
                crate::program::load_input(crate::frontend::compiler::test_config::input_of(
                    &config.to_string_lossy(),
                ))
                .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()))
            };
            let freed = |node: Node| {
                let ast = Ast::new();
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    node.text(&ast).to_string()
                }))
                .is_err()
            };
            for first_goes in [true, false] {
                let (first, second) = (load(), load());
                let (mut first_pool, mut second_pool) =
                    (CheckerPool::new(&first), CheckerPool::new(&second));
                // Both owners are open before either node.
                with_checker(&mut first_pool, |_| ());
                with_checker(&mut second_pool, |_| ());
                let node_of = |pool: &mut CheckerPool, text: &str| {
                    with_checker(pool, |checker| {
                        crate::ast::NodeFactory::new(checker.ast).new_identifier(text)
                    })
                };
                let first_node = node_of(&mut first_pool, "first");
                let second_node = node_of(&mut second_pool, "second");
                if first_goes {
                    drop(first_pool);
                    drop(first);
                    assert_eq!(second_node.text(second.ast()), "second");
                    assert!(freed(first_node), "the drop frees its program's node");
                } else {
                    drop(second_pool);
                    drop(second);
                    assert_eq!(first_node.text(first.ast()), "first");
                    assert!(freed(second_node), "the drop frees its program's node");
                }
            }
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A symbol name can hold an id: a pattern module with attributes a node
    // id, a late-bound name a block id. No report prints them (the names are
    // cut first), but a name is a key, and the length of a late-bound name
    // counts toward truncation (`late_bound_names_hold_block_ids`). Each
    // program counts its own ids, so two programs on one thread give each
    // symbol one name.
    #[test]
    fn programs_on_a_thread_give_their_symbols_one_name() {
        let dir = std::env::temp_dir().join(format!("goport-id-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.d.ts"),
            "declare module \"*.x\" with { type: \"x\" } {\n    export const v: number;\n}\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("b.ts"),
            "declare const k: unique symbol;\ndeclare const u: { [k]: number };\n\
             const o: string = u;\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.d.ts", "b.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        let names = move || {
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let ast = program.ast();
            let mut pool = CheckerPool::new(&program);
            for file in source_files(&program) {
                get_semantic_diagnostics(&mut pool, file);
            }
            let symbols = bound_symbols(&program);
            let mut names: Vec<String> = source_files(&program)
                .into_iter()
                .flat_map(|file| symbols.iter(file.locals(ast)))
                .map(|(name, _)| name.to_string())
                .collect();
            names.extend(with_checker(&mut pool, |checker| {
                checker
                    .symbols
                    .own_symbols()
                    .map(|symbol| checker.symbols.sym(symbol).name.to_string())
                    .collect::<Vec<_>>()
            }));
            names.retain(|name| name.contains('@'));
            names
        };
        let [first, second] = std::thread::spawn(move || [names(), names()])
            .join()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        for mark in ["pattern@", "@k@"] {
            assert!(
                first.iter().any(|name| name.contains(mark)),
                "{mark} in {first:?}"
            );
        }
        assert_eq!(first, second);
    }

    // privname1 (Bun corpus case 05-P4): Go's bind gives each class with
    // private names its symbol id when it names the first private member
    // (binder.go:375), and the node builder prints that id in the name
    // (`typeof D.\u{FFFD}#1@#d`). `bind_all` gives the ids after the bind,
    // in Go's `--singleThreaded` order: b.ts first, then a.ts in binder
    // order (function declarations first). With or without
    // `--singleThreaded` the port gives the same ids. Go with
    // `--singleThreaded` prints the two lines below with ids 1 and 4. Go's
    // default parallel bind races: it printed other ids (B=3, D=4) in 6 of
    // 120 runs (R227 reviewer).
    #[test]
    fn bind_all_gives_private_name_classes_go_bind_ids() {
        let dir = std::env::temp_dir().join(format!("goport-private-ids-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let globals = "interface Array<T> {}\ninterface Boolean {}\ninterface CallableFunction {}\n\
                       interface Function {}\ninterface IArguments {}\ninterface NewableFunction {}\n\
                       interface Number {}\ninterface Object {}\ninterface RegExp {}\n\
                       interface String {}\n";
        let files = [
            ("globals.d.ts", globals),
            (
                "a.ts",
                "class A { #a = 1; x = class B { static readonly #b: unique symbol; \
                 static t() { const n: number = B.#b; } }; }\n\
                 function f() { class C { #c = 1; } }\n",
            ),
            (
                "b.ts",
                "class D { static readonly #d: unique symbol; \
                 static t() { const n: number = D.#d; } }\n",
            ),
        ];
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        // Loads, binds and checks the program on a new thread, with
        // `singleThreaded` as given (it changes nothing since DEL-006).
        // Returns the classes of each file with their ids, which each
        // program counts from its first, and the TS2322 messages.
        let run = |name: &str, single_threaded: bool| {
            let config = dir.join(format!("{name}.json"));
            std::fs::write(
                &config,
                format!(
                    r#"{{ "compilerOptions": {{ "noLib": true, "types": [], "noEmit": true,
                         "singleThreaded": {single_threaded} }},
                         "files": ["globals.d.ts", "a.ts", "b.ts"] }}"#
                ),
            )
            .unwrap();
            std::thread::spawn(move || {
                let program = crate::program::load_input(
                    crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
                )
                .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
                let ast = program.ast();
                let mut pool = CheckerPool::new(&program);
                bind_all(&program);
                let symbols = bound_symbols(&program);
                let classes: Vec<Vec<(String, u64)>> = source_files(&program)
                    .into_iter()
                    .map(|file| {
                        let go_file = crate::ast::go_file(ast, file.file_index());
                        let bind = go_file.file_bind.get().expect("file is bound");
                        bind.private_name_classes
                            .iter()
                            .map(|class| {
                                let id = crate::ast::get_symbol_id(symbols, class.symbol(ast));
                                (class.name(ast).text(ast).to_string(), id)
                            })
                            .collect()
                    })
                    .collect();
                let messages: Vec<String> = source_files(&program)
                    .into_iter()
                    .flat_map(|file| get_semantic_diagnostics(&mut pool, file))
                    .map(|d| format_diagnostic(&program, &d))
                    .collect();
                (classes, messages)
            })
            .join()
            .unwrap()
        };
        let serial = run("serial", false);
        let single = run("single", true);
        let _ = std::fs::remove_dir_all(&dir);
        let named = |names: &[(&str, u64)]| -> Vec<(String, u64)> {
            names.iter().map(|&(n, id)| (n.to_string(), id)).collect()
        };
        assert_eq!(
            serial.0,
            [
                vec![],
                named(&[("C", 2), ("A", 3), ("B", 4)]),
                named(&[("D", 1)])
            ],
            "the classes in binder order, with Go's ids"
        );
        assert_eq!(
            single.0, serial.0,
            "a --singleThreaded bind gives the same ids"
        );
        for messages in [&serial.1, &single.1] {
            // The output writes the internal prefix as U+FFFD, as Go's does.
            let (b, d) = (4, 1);
            assert!(
                messages.len() == 2
                    && messages[0].contains(&format!(
                        "Type 'typeof B.\u{FFFD}#{b}@#b' is not assignable"
                    ))
                    && messages[1].contains(&format!(
                        "Type 'typeof D.\u{FFFD}#{d}@#d' is not assignable"
                    )),
                "the node builder prints Go's ids: {messages:?}"
            );
        }
    }

    // TS2783 prints `left.Name()` (checker.go:13626). For a private name Go
    // holds the class's symbol id there, which Go's bind gives (binder.go:375):
    // at pin 3e9236361fa9 Go prints `'\u{FFFD}#1@#x'` and `'\u{FFFD}#2@#y'`
    // for this file. The port's name holds a class key, so the message must
    // print Go's id, not the key.
    #[test]
    fn spread_override_prints_go_private_name_ids() {
        let dir = std::env::temp_dir().join(format!("goport-ts2783-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let globals = "interface Array<T> {}\ninterface Boolean {}\ninterface CallableFunction {}\n\
                       interface Function {}\ninterface IArguments {}\ninterface NewableFunction {}\n\
                       interface Number {}\ninterface Object {}\ninterface RegExp {}\n\
                       interface String {}\n";
        let a = "class K { m() { return { #x: 1, ...{ #x: 2 } }; } }\n\
                 class L { #y = 1; n() { return { #y: 1, a: 1, ...{ #y: 2, a: 2 } }; } }\n";
        std::fs::write(dir.join("globals.d.ts"), globals).unwrap();
        std::fs::write(dir.join("a.ts"), a).unwrap();
        let config = dir.join("tsconfig.json");
        std::fs::write(
            &config,
            r#"{ "compilerOptions": { "noLib": true, "types": [], "noEmit": true },
                 "files": ["globals.d.ts", "a.ts"] }"#,
        )
        .unwrap();
        let messages = std::thread::spawn(move || {
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let mut pool = CheckerPool::new(&program);
            bind_all(&program);
            let messages: Vec<String> = source_files(&program)
                .into_iter()
                .flat_map(|file| get_semantic_diagnostics(&mut pool, file))
                .filter(|d| d.code() == 2783)
                .map(|d| format_diagnostic(&program, &d))
                .collect();
            messages
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (k, l) = (1, 2);
        assert!(
            messages.len() == 3
                && messages[0].contains(&format!("'\u{FFFD}#{k}@#x' is specified more than once"))
                && messages[1].contains(&format!("'\u{FFFD}#{l}@#y' is specified more than once"))
                && messages[2].contains("'a' is specified more than once"),
            "TS2783 prints Go's private name ids: {messages:?}"
        );
    }
}
