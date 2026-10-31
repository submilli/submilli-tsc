//! Go `compiler` package (Program, checker pool, diagnostics pipeline) plus
//! the parser-side `ast.SourceFile` fields that the checker reads.
//!
//! The graph (files, parse trees, module resolution) comes from the Go
//! frontend loader (`go_frontend`). This file has the Go `Program` methods
//! as free functions, the Go checker pool of one checker and the tsc
//! diagnostics pipeline and non-pretty formatter. One compilation runs on
//! one thread, the caller's (D-005): the load, the bind and the check.
//!
//! Use: `install_new_program(options)?; bind_all();` then the diagnostics
//! functions below. `install_new_program` installs the program for the
//! process; the loading thread also keeps the frontend program and the
//! checker.
//!
//! A multi-program process (tests) loads program versions with
//! `try_load_version`, reads one inside `core::enter_program`, and frees its
//! checker with `release_program`. The loading thread keeps the frontend
//! program and the checker of each version, by program id. Each program loads
//! its own files, so programs share no file id (D-050).

use crate::frontend::compiler::ProgramInput;
use crate::frontend::parser::ExternalModuleIndicatorOptions;
use crate::frontend::tspath;
use crate::prelude::*;
use std::borrow::Cow;
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

mod go_frontend;
pub(crate) use go_frontend::cached_lazy_js_doc;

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
// flag, so they are in `VersionTables::file_meta`.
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

/// Program-level state that `GoProgram` does not hold. One per program
/// version, in `GoProgram::state`; read it with `state()`. It is leaked with
/// its `GoProgram`. The per-version tables are in `VersionTables`
/// (`with_tables`).
pub(crate) struct ProgramState {
    cwd: &'static str,
    use_case_sensitive_file_names: bool,
    tables: &'static VersionTables,
    /// True for the program of a one-program process
    /// (`install_new_program`), which is never released.
    one_program: bool,
}

/// The per-version program tables. Read the ones of the current program
/// with `with_tables`.
// PORT: Go frees them with the program. `GoProgram` and `ProgramState` stay
// leaked (checker code holds `&'static` borrows of them), and so do the
// tables, until an owned `Program` replaces the three (ARC-002).
pub(crate) struct VersionTables {
    /// File ids in Go `Program.SourceFiles()` order
    /// (`GoProgram::source_file_order`). The slot of a program file is its
    /// position here.
    source_file_order: Vec<usize>,
    /// The ids of the files that `file_by_path` names and that are not
    /// program files: slot `source_file_order.len() + i` is file
    /// `other_files[i]`.
    other_files: Vec<usize>,
    /// The slot of the file at each path (`file_at_path`).
    file_by_path: FxHashMap<String, usize>,
    /// The Go `SourceFile` fields that the program sets, for each program
    /// file, by slot.
    file_meta: Vec<FileProgramMeta>,
    /// The file system answers of Go `p.Host().FS()`, a `cachedvfs.FS`
    /// (compiler/host.go:52), for a program with no frontend program on this
    /// thread (`go_frontend::file_exists`). Only its `file_exists` part is used.
    host_fs_cache: crate::modulespecifiers::host::HostFsCache,
    /// The entries of the resolver's package.json cache that module
    /// specifier generation reads and fills on any thread
    /// (`with_host_fs_cache`). Only its package.json part is used.
    // PORT: two `HostFsCache`s, so the package.json entries and the
    // `file_exists` answers stay apart.
    package_json_cache: crate::modulespecifiers::host::HostFsCache,
    /// The thread-safe copy of the Go frontend data that the checker reads.
    /// None for a program without a Go frontend. The frontend program itself is
    /// in `FRONTENDS`, on the loading thread only.
    go: Option<go_frontend::GoSharedState>,
    /// The binder symbols of the program (`bind_all`, `bound_symbols`). Each
    /// checker copies them.
    bound_symbols: OnceLock<SymbolArena>,
    /// Go `Program.packagesMap`, made on first use (`get_packages_map`).
    packages_map: OnceLock<Arc<FxHashMap<String, bool>>>,
}

impl VersionTables {
    /// Tables with the file order, the files by path and the program-set
    /// fields set (see the fields).
    fn from_parts(
        source_file_order: Vec<usize>,
        other_files: Vec<usize>,
        file_by_path: FxHashMap<String, usize>,
        file_meta: Vec<FileProgramMeta>,
    ) -> Self {
        VersionTables {
            source_file_order,
            other_files,
            file_by_path,
            file_meta,
            host_fs_cache: Default::default(),
            package_json_cache: Default::default(),
            go: None,
            bound_symbols: OnceLock::new(),
            packages_map: OnceLock::new(),
        }
    }

    /// The id of the file in `slot` of `file_by_path`.
    fn file_at_slot(&self, slot: usize) -> usize {
        match self.source_file_order.get(slot) {
            Some(&file) => file,
            None => self.other_files[slot - self.source_file_order.len()],
        }
    }

    /// The id of the file at `path` (Go `filesByPath`), or None.
    fn file_at_path(&self, path: &str) -> Option<usize> {
        self.file_by_path
            .get(path)
            .map(|&slot| self.file_at_slot(slot))
    }

    /// The program-set fields of the file at `path`, or None when `path` is
    /// not a program file.
    fn file_meta_by_path(&self, path: &str) -> Option<&FileProgramMeta> {
        self.file_by_path
            .get(path)
            .and_then(|&slot| self.file_meta.get(slot))
    }
}

/// Gives the files of `VersionTables::file_by_path` their slots: a program
/// file its position in the file order, and any other file the next slot
/// after the program files.
struct SlotsBuilder<'a> {
    source_file_order: &'a [usize],
    /// The slot of each file id, made on first use.
    slots: Option<FxHashMap<usize, usize>>,
    /// `VersionTables::other_files`.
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

/// Runs `f` with the tables of the current program (`prog()`).
fn with_tables<R>(f: impl FnOnce(&'static VersionTables) -> R) -> R {
    f(state().tables)
}

impl GoProgram {
    /// Go `Program.SourceFiles()`: the program files in Go order. Each guard
    /// pins a freeable file version while it lives (see `ast::go_file`).
    pub fn source_files(
        &'static self,
        ast: &Ast,
    ) -> impl Iterator<Item = crate::ast::FileRef<GoFile>> {
        let order = self.source_file_order();
        (0..order.len()).map(move |i| crate::ast::go_file(ast, order[i]))
    }

    /// The file ids of the program in Go `Program.SourceFiles()` order.
    #[must_use]
    pub fn source_file_order(&'static self) -> &'static [usize] {
        &state_of(self).tables.source_file_order
    }
}

/// `text` interned (`Name`): a program string that is leaked with the
/// program shell, once per distinct value.
fn intern_program_str(text: &str) -> &'static str {
    crate::core::Name::from(text).as_str()
}

/// The binder symbols of the current program (`prog()`). Panics when it is
/// not bound (`bind_all`).
// PORT: Go symbols live with their files. Here they are in the program's
// `VersionTables`.
#[must_use]
pub fn bound_symbols() -> &'static SymbolArena {
    bound_symbols_of(prog()).expect("program is not bound")
}

/// The binder symbols of `program`, or None when it is not bound
/// (`bind_all`).
#[must_use]
pub fn bound_symbols_of(program: &'static GoProgram) -> Option<&'static SymbolArena> {
    state_of(program).tables.bound_symbols.get()
}

/// Go `SourceFile.IsDefaultLibrary` (read through the program) and
/// `SourceFile.Metadata` of one program file.
struct FileProgramMeta {
    meta_data: SourceFileMetaData,
    is_default_library: bool,
}

thread_local! {
    /// The Go frontend program of each program version, by `GoProgram::id`.
    /// Only the thread that loaded a program has it: the frontend data is
    /// not thread-safe. The checker reads `GoSharedState`.
    static FRONTENDS: RefCell<FxHashMap<u32, Rc<crate::frontend::compiler::NewProgram>>> =
        RefCell::new(FxHashMap::default());
}

/// The state of the current program (`prog()`).
fn state() -> &'static ProgramState {
    state_of(prog())
}

/// The state of `program`.
fn state_of(program: &'static GoProgram) -> &'static ProgramState {
    program.state.get().expect("program not loaded")
}

/// The Go frontend program of the current program when this thread loaded
/// it, else None (another thread, no current program, or an alias
/// resolver program). It never panics.
pub(crate) fn loading_thread_frontend() -> Option<Rc<crate::frontend::compiler::NewProgram>> {
    let id = try_prog()?.id;
    FRONTENDS.with(|frontends| frontends.borrow().get(&id).cloned())
}

/// The Go frontend program of the current program on this thread, or None
/// for a program without one. Checker code reads the copies in
/// `VersionTables::go`.
fn go_frontend() -> Option<Rc<crate::frontend::compiler::NewProgram>> {
    let id = prog().id;
    let frontend = FRONTENDS.with(|frontends| frontends.borrow().get(&id).cloned());
    if frontend.is_none() && with_tables(|tables| tables.go.is_some()) {
        panic!("the Go frontend program is read on the loading thread only, before its release");
    }
    frontend
}

/// Runs `f` with the Go frontend data of the current program
/// (`VersionTables::go`). Panics for a program without a Go frontend, which has
/// none.
fn with_go<R>(f: impl FnOnce(&'static go_frontend::GoSharedState) -> R) -> R {
    with_tables(|tables| {
        f(tables
            .go
            .as_ref()
            .expect("Go frontend data of a program without a Go frontend"))
    })
}

// PORT: Go's autoimport alias resolver programs (ls/autoimport/aliasresolver.go)
// went with the language service (DEL-001). `VersionTables::go` is still
// an `Option` whose `None`
// only such a program had ("a program without a Go frontend" below);
// ARC-002 makes them plain.

// ---------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------

// Go: compiler/program.go:600 BindSourceFiles
// PORT: Go binds files into per-file symbol tables. Here the files of a
// program bind into one arena, the program's binder symbols (`bound_symbols`,
// in its `VersionTables`). `Checker::new` uses the same initializer, so the
// first of the two to run binds. The files bind as in Go with
// `--singleThreaded`, last-queued-first (`bind_files_last_queued_first`,
// D-005). The binds give no symbol ids; the ids that Go's binds give come
// after them (`give_private_name_class_ids`).
pub fn bind_all(ast: &'static Ast) {
    let program = prog();
    state_of(program).tables.bound_symbols.get_or_init(|| {
        let files: Vec<Node> = program.source_files(ast).map(|file| file.root).collect();
        let symbols = bind_files_last_queued_first(ast, &files);
        give_private_name_class_ids(ast, &symbols, &files);
        symbols
    });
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
fn bind_files_last_queued_first(ast: &'static Ast, files: &[Node]) -> SymbolArena {
    let mut bound: Vec<(BoundFile, SymbolArena)> = files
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
        // Checkers copy the arena; publish what the file added, so they share
        // it (`SymbolArena::freeze_since`).
        let mark = symbols.mark();
        let offsets = symbols.append_file_arena(file_symbols);
        symbols.freeze_since(mark);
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
// Program methods (Go compiler/program.go). The program is the current
// `prog()`; these are free functions.
// PORT: Go `projectReferenceFileMapper.getCompilerOptionsForFile` returns the
// program options when there are no project references, which DEL-012
// deleted.
// ---------------------------------------------------------------------------

/// Lazy JSDoc of `node` in `file`, whose info is `info` (Go
/// `SourceFile.resolveJSDoc`). It needs no program: like Go's
/// `SourceFile`, the file has its parser inputs. The api, for example,
/// encodes a leased source file (api/session.go encodeLeasedSourceFile,
/// ts#64434) outside any program.
pub fn resolve_lazy_js_doc(
    ast: &'static Ast,
    file: Node,
    info: &SourceFileInfo,
    node: Node,
) -> &'static [Node] {
    go_frontend::resolve_lazy_js_doc(ast, file, info, node)
}

// Go: compiler/program.go:146 FileExists
pub fn file_exists(path: &str) -> bool {
    go_frontend::file_exists(path)
}

/// Runs `f` with the package.json cache of module specifier generation of
/// the current program (`prog()`, `VersionTables::package_json_cache`),
/// which every thread of the program shares.
pub(crate) fn with_host_fs_cache<R>(
    f: impl FnOnce(&crate::modulespecifiers::host::HostFsCache) -> R,
) -> R {
    with_tables(|tables| f(&tables.package_json_cache))
}

// Go: compiler/program.go:155 GetCurrentDirectory
pub fn get_current_directory() -> &'static str {
    state().cwd
}

// Go: compiler/program.go:265 UseCaseSensitiveFileNames
pub fn use_case_sensitive_file_names() -> bool {
    state().use_case_sensitive_file_names
}

// Go: compiler/program.go:269 UsesUriStyleNodeCoreModules
// Go never assigns the program field (only UpdateProgram copies it), so the
// value is always unknown.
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
    ast: &Ast,
    file: Node,
    f: impl FnOnce(&CompilerOptions, &SourceFileMetaData) -> R,
) -> R {
    static MISSING: std::sync::LazyLock<SourceFileMetaData> =
        std::sync::LazyLock::new(SourceFileMetaData::default);
    let path = &source_file_info(ast, file).path;
    with_tables(|tables| {
        let options = &prog().options;
        let meta = tables
            .file_meta_by_path(path)
            .map_or(&*MISSING, |meta| &meta.meta_data);
        f(options, meta)
    })
}

// Go: compiler/program.go:2343 GetSymlinkCache
// PORT: the Go frontend program has the port, and this is a copy of its
// value, built on first use (`go_frontend::known_symlinks`).
pub fn get_go_symlink_cache() -> Option<Arc<crate::modulespecifiers::symlinks::KnownSymlinks>> {
    go_frontend::known_symlinks()
}

/// Go `compiler.NewProgram` for a config that is already parsed, in a
/// one-program process (`submilli-tsc`). It installs the program for the
/// process, so call it once. `opts.host` carries the trace writer.
pub fn install_new_program(
    ast: &'static Ast,
    opts: crate::frontend::compiler::ProgramOptions,
) -> Result<&'static GoProgram, String> {
    go_frontend::install_new_program(ast, opts)
}

/// Go `compiler.NewProgram` for a multi-program process (tests), with the Go
/// frontend. It loads a new program version and does not make it current:
/// read it inside `core::enter_program`. Call it on the loading thread, which
/// keeps the frontend and the checker of the version. The version is leaked;
/// `release_program` frees its checker.
pub fn try_load_version(
    ast: &'static Ast,
    input: ProgramInput,
) -> Result<&'static GoProgram, String> {
    go_frontend::try_load_version(ast, input, false)
}

/// `try_load_version`, and checks the version's include processor
/// diagnostics against the frontend's when they are built (a panic
/// otherwise). A debug build checks every version so.
pub fn try_load_version_checked(
    ast: &'static Ast,
    input: ProgramInput,
) -> Result<&'static GoProgram, String> {
    go_frontend::try_load_version(ast, input, true)
}

/// Go `compiler.NewProgram` for a multi-program process whose caller builds
/// the frontend program `np` itself (the test harness). It builds the Go
/// files of the stores that `np` parsed, publishes them and makes the program
/// version of `np`. It does not make it current: read it inside
/// `core::enter_program`. Call it once for `np`, on the loading thread, after
/// `np` is built with no current program. `Err` when a file of `np` is
/// already published: each program loads its own files (D-052).
pub fn new_program_version(
    ast: &Ast,
    np: &Rc<crate::frontend::compiler::NewProgram>,
) -> Result<&'static GoProgram, String> {
    go_frontend::new_program_version(ast, np)
}

/// Records a source file that this thread parsed outside a program load
/// (test fixtures). When a publish reaches the file's store, the store gets
/// the file's Go file (parser fields).
pub fn note_parsed_source_file(ast: &Ast, file: &Rc<crate::frontend::parser::ParsedSourceFile>) {
    go_frontend::note_parsed_source_file(ast, file);
}

/// Publishes this thread's unpublished stores with no program: the files
/// that `note_parsed_source_file` recorded get their Go files, and other
/// stores (config files) the name only. Then their nodes could be bound
/// (`bind_file_outside_program`, deleted with the API by DEL-001). `cwd` is
/// the current directory of the caller's host.
pub fn publish_parsed_files(ast: &Ast, cwd: &str) {
    go_frontend::publish_parsed_files(ast, cwd);
}

/// Frees what the loading thread keeps for `program`: it drops the checker,
/// with its synthetic flow nodes, frees the synthetic nodes that this thread
/// made while the program was current (`program_checker`), removes the
/// frontend program from this thread and frees this thread's ids of the
/// binder symbols. Do not use `program` after this. The frontend program is
/// freed with its last `Rc` holder. The `GoProgram`, its tables and the
/// static file versions stay leaked. Panics when `program` is current on this
/// thread.
pub fn release_program(program: &'static GoProgram) {
    assert!(
        !try_prog().is_some_and(|current| std::ptr::eq(current, program)),
        "program {} is released while it is current",
        program.id
    );
    drop(CHECKERS.with(|checkers| checkers.borrow_mut().remove(&program.id)));
    crate::ast::free_synthetic_owner(program.id);
    // The map borrow ends before the frontend program can be freed.
    drop(FRONTENDS.with(|frontends| frontends.borrow_mut().remove(&program.id)));
    let symbols = program
        .state
        .get()
        .and_then(|state| state.tables.bound_symbols.get());
    if let Some(symbols) = symbols {
        crate::ast::forget_binder_symbol_ids(symbols.binder_key());
    }
}

/// The Go frontend program, or None for a program without one. Loading
/// thread only.
pub fn go_frontend_program() -> Option<Rc<crate::frontend::compiler::NewProgram>> {
    go_frontend()
}

// Go: compiler/program.go:2157 ExplainFiles
// ts#64159: Go takes the directory that the names are relative to, and tsc
// passes `Sys.GetCurrentDirectory()` (execute/tsc/emit.go:156).
// PORT: this passes the program host's current directory, which is the
// system's in tsc, so the build lane's caller (`execute/tsc/emit.rs`) keeps
// its call. `explain_files_relative_to` takes the directory.
pub fn explain_files(ast: &Ast, w: &mut dyn std::io::Write) {
    let program = go_frontend().expect("explain files of a program without a Go frontend");
    let current_directory = program.host().get_current_directory();
    program.explain_files(ast, w, &current_directory);
}

// Go: compiler/program.go:2157 ExplainFiles (ts#64159), with the directory
// that the names are relative to.
pub fn explain_files_relative_to(ast: &Ast, w: &mut dyn std::io::Write, current_directory: &str) {
    go_frontend()
        .expect("explain files of a program without a Go frontend")
        .explain_files(ast, w, current_directory);
}

// Go: compiler/program.go:533 SourceFiles
pub fn source_files(ast: &Ast) -> Vec<Node> {
    prog().source_files(ast).map(|file| file.root).collect()
}

// Go: compiler/program.go:535 Options
pub fn options() -> Arc<CompilerOptions> {
    Arc::clone(&prog().options)
}

// Go: compiler/program.go:649 GetResolvedModule
// PERF: the stored resolution is shared, not copied.
pub fn get_resolved_module(
    ast: &Ast,
    file: Node,
    module_reference: &str,
    mode: ResolutionMode,
) -> Option<&'static ResolvedModule> {
    with_go(|go| go.get_resolved_module(ast, file, module_reference, mode)).map(|module| &**module)
}

// Go: compiler/program.go:658 GetResolvedModuleFromModuleSpecifier
pub fn get_resolved_module_from_module_specifier(
    ast: &Ast,
    file: Node,
    module_specifier: Node,
) -> Option<ResolvedModule> {
    if !is_string_literal_like(ast, module_specifier) {
        panic!("moduleSpecifier must be a StringLiteralLike");
    }
    let mode = get_mode_for_usage_location(ast, file, module_specifier);
    get_resolved_module(ast, file, module_specifier.text(ast), mode).cloned()
}

// Go: compiler/program.go:1776 GetSourceFileMetaData
pub fn get_source_file_meta_data(path: &str) -> SourceFileMetaData {
    with_tables(|tables| {
        tables
            .file_meta_by_path(path)
            .map(|meta| meta.meta_data.clone())
            .unwrap_or_default()
    })
}

// Go: compiler/program.go:1780 GetEmitModuleFormatOfFile
pub fn get_emit_module_format_of_file(ast: &Ast, source_file: Node) -> ModuleKind {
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
    let info = source_file_info(ast, source_file);
    with_file_options_and_meta(ast, source_file, |_, meta| {
        get_emit_module_format_of_file_worker(&info.file_name, meta)
    })
}

// Go: compiler/program.go:1784 GetEmitSyntaxForUsageLocation
pub fn get_emit_syntax_for_usage_location(
    ast: &Ast,
    source_file: Node,
    location: Node,
) -> ResolutionMode {
    let info = source_file_info(ast, source_file);
    with_file_options_and_meta(ast, source_file, |_, meta| {
        get_emit_syntax_for_usage_location_worker(ast, &info.file_name, meta, location)
    })
}

// Go: compiler/program.go:1788 GetImpliedNodeFormatForEmit
pub fn get_implied_node_format_for_emit(ast: &Ast, source_file: Node) -> ResolutionMode {
    let info = source_file_info(ast, source_file);
    with_file_options_and_meta(ast, source_file, |_, meta| {
        get_implied_node_format_for_emit_worker(&info.file_name, meta)
    })
}

// Go: compiler/program.go:1792 GetModeForUsageLocation
pub fn get_mode_for_usage_location(ast: &Ast, source_file: Node, location: Node) -> ResolutionMode {
    let info = source_file_info(ast, source_file);
    with_file_options_and_meta(ast, source_file, |options, meta| {
        get_mode_for_usage_location_worker(ast, &info.file_name, meta, location, options)
    })
}

// Go: compiler/program.go:1813 GetDefaultResolutionModeForFile
pub fn get_default_resolution_mode_for_file(ast: &Ast, source_file: Node) -> ResolutionMode {
    let info = source_file_info(ast, source_file);
    with_file_options_and_meta(ast, source_file, |options, meta| {
        get_default_resolution_mode_for_file_worker(&info.file_name, meta, options)
    })
}

// Go: compiler/program.go:1817 IsSourceFileDefaultLibrary
pub fn is_source_file_default_library(path: &str) -> bool {
    with_tables(|tables| {
        tables
            .file_meta_by_path(path)
            .is_some_and(|meta| meta.is_default_library)
    })
}

/// Whether the caller named `file_name` (`lib.dom.d.ts`) as a root of the
/// program's library.
pub fn library_includes(file_name: &str) -> bool {
    with_tables(|tables| {
        tables
            .go
            .as_ref()
            .is_some_and(|go| go.library_includes(file_name))
    })
}

// Go: compiler/program.go:2237 IsSourceFileFromExternalLibrary
pub fn is_source_file_from_external_library(ast: &Ast, file: Node) -> bool {
    let path = &source_file_info(ast, file).path;
    with_go(|go| go.is_source_file_from_external_library(path))
}

// Go: compiler/program.go:2107 GetSourceFile
pub fn get_source_file(ast: &Ast, file_name: &str) -> Node {
    let path = tspath::to_path(
        file_name,
        get_current_directory(),
        use_case_sensitive_file_names(),
    );
    get_source_file_by_path(ast, path.as_str())
}

// Go: compiler/program.go:2130 GetSourceFileByPath
pub fn get_source_file_by_path(ast: &Ast, path: &str) -> Node {
    with_tables(|tables| tables.file_at_path(path))
        .map_or(Node::NIL, |index| crate::ast::go_file(ast, index).root)
}

/// A memo of `get_source_file_for_resolved_module` by file name, for the
/// program with id `program`.
struct ResolvedModuleFiles {
    program: u32,
    files: FxHashMap<String, Node>,
}

thread_local! {
    /// Memo of `get_source_file_for_resolved_module` for the current program
    /// of this thread. Program ids start at 1, so 0 is no program.
    static RESOLVED_MODULE_FILES: RefCell<ResolvedModuleFiles> = const {
        RefCell::new(ResolvedModuleFiles {
            program: 0,
            files: FxHashMap::with_hasher(rustc_hash::FxBuildHasher),
        })
    };
}

// Go: compiler/program.go:2111 GetSourceFileForResolvedModule
// ts#64159: a lookup by the resolution's path (`resolved_path`).
// PORT: the answer is memoized per thread and program by file name. The
// files, their paths and the package redirects of a program do not change after
// load, and one program's resolvers give one path for a name, so a name
// always gives the same file. The checker asks again on each alias and
// default-import check. Another program gives another file, so the memo is
// emptied when the current program changes.
pub fn get_source_file_for_resolved_module(ast: &Ast, resolved: &ResolvedModule) -> Node {
    let file_name = resolved.resolved_file_name.as_str();
    let program = prog().id;
    let hit = RESOLVED_MODULE_FILES.with_borrow_mut(|memo| {
        if memo.program != program {
            memo.program = program;
            memo.files.clear();
            return None;
        }
        memo.files.get(file_name).copied()
    });
    if let Some(file) = hit {
        return file;
    }
    // PORT: Go `getSourceFileWithRedirect` (program.go:2115) also tries
    // the parse file redirect of the name, a project reference's file;
    // DEL-012 deleted project references.
    let file = get_source_file_by_path(ast, resolved.resolved_path.as_str());
    RESOLVED_MODULE_FILES.with_borrow_mut(|memo| memo.files.insert(file_name.to_string(), file));
    file
}

// Go: compiler/program.go:199 GetRedirectTargets
pub fn get_redirect_targets(path: &crate::frontend::tspath::Path) -> Vec<String> {
    with_go(|go| go.get_redirect_targets(&path.0))
}

// Go: compiler/program.go:276 GetSourceFileFromReference
// PORT: the Go frontend program has the port, and its answers for the
// preserved references are copied. Go has no such method on the alias
// resolver.
pub fn get_source_file_from_reference(origin: Node, r: &FileReference) -> Node {
    with_go(|go| go.get_source_file_from_reference(origin, r))
}

// Go: compiler/program.go:679 GetPackagesMap
// PORT: made once per program version, as Go `packagesMapOnce`, and kept
// in its tables. The checker copies it (`Checker::get_packages_map`).
pub fn get_packages_map() -> Arc<FxHashMap<String, bool>> {
    with_tables(|tables| {
        Arc::clone(
            tables
                .packages_map
                .get_or_init(|| Arc::new(packages_map(tables))),
        )
    })
}

// Go: compiler/program.go:680 packagesMapOnce (the func it runs)
// Go: checker/utilities.go:1801 getPackagesMap (the same body)
// PORT: Go ranges over `GetResolvedModules()`, the program's own map. With
// the Go frontend that is the map in `GoSharedState`, borrowed, so no owned
// copy of every resolution stays with the program. An alias
// resolver program (no resolutions) uses `get_resolved_modules`. The result
// does not depend on the order: each value is an OR.
fn packages_map(tables: &VersionTables) -> FxHashMap<String, bool> {
    let mut packages_map: FxHashMap<String, bool> = FxHashMap::default();
    let mut add = |module: &ResolvedModule| {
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
    };
    // PORT: Go's alias resolver program had no resolved modules
    // (`GetResolvedModules` is nil); DEL-001 deleted it.
    if let Some(go) = tables.go.as_ref() {
        go.resolved_modules().for_each(&mut add);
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
// not needed. The loading thread keeps the checker of each program version
// (`CHECKERS`); `release_program` drops it.
// ---------------------------------------------------------------------------

thread_local! {
    /// The checker of each program version of this thread, by
    /// `GoProgram::id`, made at its first use (`program_checker`).
    static CHECKERS: RefCell<FxHashMap<u32, Rc<RefCell<Checker>>>> =
        RefCell::new(FxHashMap::default());
}

// Go: compiler/checkerpool.go:367 createCheckers (one `checker.NewChecker`)
/// The checker of the current program, made first when it has none: the
/// program binds (Go `NewChecker` binds the program), the include processor
/// diagnostics are built (Go builds them at their first read, which comes
/// after that bind), and the checker is made. A program version owns the
/// synthetic nodes that this thread makes while it is current from then on,
/// so the release frees them (`release_program`); the program of a
/// one-program process is never released.
fn program_checker(ast: &'static Ast) -> Rc<RefCell<Checker>> {
    let program = prog();
    if let Some(checker) = CHECKERS.with(|checkers| checkers.borrow().get(&program.id).cloned()) {
        return checker;
    }
    // Outside the `CHECKERS` borrow: the bind and the checker read the
    // program.
    bind_all(ast);
    if let Some(np) = go_frontend_program() {
        go_frontend::fill_include_diagnostics(ast, &np);
    }
    if is_releasable(program) {
        crate::ast::open_synthetic_owner_once(program.id);
    }
    let checker = Rc::new(RefCell::new(Checker::new(ast, 0)));
    CHECKERS.with(|checkers| {
        checkers
            .borrow_mut()
            .insert(program.id, Rc::clone(&checker));
    });
    checker
}

/// True for a program version that `release_program` can free: not the
/// program of a one-program process (`install_new_program`).
fn is_releasable(program: &'static GoProgram) -> bool {
    program.state.get().is_some_and(|state| !state.one_program)
}

// PORT: replaces Go's checker mutex. Lends the checker of the current
// program to `f`. The checker is borrowed for the call, so `f` must not ask
// for it again (Go would deadlock on the mutex; the borrow panics).
pub fn with_checker<R>(ast: &'static Ast, f: impl FnOnce(&mut Checker) -> R) -> R {
    let checker = program_checker(ast);
    let mut checker = checker.borrow_mut();
    f(&mut checker)
}

// Go: compiler/checkerpool.go:346 getCheckerForFileNonExclusive
// PORT: Go returns the checker and a release function. Here the checker is
// lent to `f` for the call (`with_checker`); every file has the one
// checker.
pub fn with_type_checker_for_file<R>(
    ast: &'static Ast,
    file: Node,
    f: impl FnOnce(&mut Checker) -> R,
) -> R {
    let _ = file;
    with_checker(ast, f)
}

// Go: compiler/checkerpool.go:451 forEachCheckerParallel
pub fn for_each_checker_parallel<R>(ast: &'static Ast, cb: fn(usize, &mut Checker) -> R) -> Vec<R> {
    vec![with_checker(ast, |checker| cb(0, checker))]
}

// Go: compiler/checkerpool.go:464 GetGlobalDiagnostics
fn pool_get_global_diagnostics(ast: &'static Ast) -> Vec<Diagnostic> {
    sort_and_deduplicate_diagnostics(
        ast,
        with_checker(ast, |checker| checker.get_global_diagnostics()),
    )
}

// Go: compiler/checkerpool.go:476 forEachCheckerGroupDo
// PORT: returns the results of `cb` by file position instead of passing the
// position to `cb`. The one checker visits the files in their order.
fn for_each_checker_group_do(
    ast: &'static Ast,
    files: &[Node],
    cb: fn(&'static Ast, &mut Checker, Node) -> Vec<Diagnostic>,
) -> Vec<Vec<Diagnostic>> {
    with_checker(ast, |checker| {
        files.iter().map(|&file| cb(ast, checker, file)).collect()
    })
}

// ---------------------------------------------------------------------------
// Diagnostics (Go compiler/program.go)
// ---------------------------------------------------------------------------

// Go: compiler/program.go:696 collectDiagnostics
// PORT: the per-file work runs serially (D-005).
fn collect_diagnostics(
    ast: &Ast,
    file: Node,
    collect: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    let result = if file.is_some() {
        collect(file)
    } else {
        prog()
            .source_files(ast)
            .flat_map(|f| collect(f.root))
            .collect()
    };
    // #4712
    filter_and_sort_diagnostics(ast, result)
}

// Go: compiler/program.go:724 collectCheckerDiagnostics
/// Collects diagnostics for one file (or all files when `file` is nil) with
/// the checker that owns each file. The bin uses this to guard each file.
pub fn collect_checker_diagnostics_with(
    ast: &'static Ast,
    file: Node,
    collect: fn(&'static Ast, &mut Checker, Node) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    if file.is_some() {
        if skip_type_checking(ast, file, false) {
            return Vec::new();
        }
        let result = with_type_checker_for_file(ast, file, move |c| collect(ast, c, file));
        // #4712
        return filter_and_sort_diagnostics(ast, result);
    }
    let files = source_files(ast);
    let diagnostics = collect_checker_diagnostics_from_files(ast, &files, collect);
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
fn collect_checker_diagnostics_from_files(
    ast: &'static Ast,
    source_files: &[Node],
    collect: fn(&'static Ast, &mut Checker, Node) -> Vec<Diagnostic>,
) -> Vec<Vec<Diagnostic>> {
    for_each_checker_group_do(ast, source_files, collect)
}

// Go: compiler/program.go:772 GetSyntacticDiagnostics
pub fn get_syntactic_diagnostics(ast: &Ast, source_file: Node) -> Vec<Diagnostic> {
    collect_diagnostics(ast, source_file, &mut |file| {
        let info = source_file_info(ast, file);
        info.diagnostics.iter().cloned().collect()
    })
}

// Go: compiler/program.go:816 GetBindDiagnostics
// PORT: Go binds one file when given one. The Rust binder binds every file
// of the program into one arena, so this always binds all files.
pub fn get_bind_diagnostics(ast: &'static Ast, source_file: Node) -> Vec<Diagnostic> {
    bind_all(ast);
    collect_diagnostics(ast, source_file, &mut |file| {
        file_bind_data(ast, file).bind_diagnostics.clone()
    })
}

// Go: compiler/program.go:827 GetSemanticDiagnostics
// PORT: Go's context argument went with the threads (DEL-006); Go tsc
// passes context.Background() (execute/tsc/emit.go:76).
pub fn get_semantic_diagnostics(ast: &'static Ast, source_file: Node) -> Vec<Diagnostic> {
    collect_checker_diagnostics_with(ast, source_file, get_semantic_diagnostics_with_checker)
}

// PORT: Go `GetSemanticDiagnosticsForIncremental` (program.go:833) served
// the incremental program, which went with the command line (DEL-004).

// Go: compiler/program.go:844 GetSuggestionDiagnostics
pub fn get_suggestion_diagnostics(ast: &'static Ast, source_file: Node) -> Vec<Diagnostic> {
    collect_checker_diagnostics_with(ast, source_file, get_suggestion_diagnostics_with_checker)
}

// Go: compiler/program.go:848 GetProgramDiagnostics
// PORT: a program without a Go frontend has an empty list.
pub fn get_program_diagnostics(ast: &Ast) -> Vec<Diagnostic> {
    let Some(go) = go_frontend() else {
        return Vec::new();
    };
    // Go builds the include processor diagnostics here.
    go.include_processor.mark_diagnostics_read();
    go_frontend::fill_include_diagnostics(ast, &go);
    let mut diagnostics = go.program_diagnostics.clone();
    // PORT: Go adds the content mapper diagnostics here (#4712); DEL-001
    // deleted the content mappers.
    diagnostics.extend(
        go.include_processor
            .get_diagnostics(ast, &go)
            .borrow_mut()
            .get_global_diagnostics(ast),
    );
    sort_and_deduplicate_diagnostics(ast, diagnostics)
}

// Go: compiler/program.go:869 GetIncludeProcessorDiagnostics
// PORT: a program without a Go frontend has no include diagnostics.
pub fn get_include_processor_diagnostics(ast: &Ast, source_file: Node) -> Vec<Diagnostic> {
    if skip_type_checking(ast, source_file, false) {
        return Vec::new();
    }
    let diagnostics = with_tables(|tables| match &tables.go {
        Some(go) => go.get_include_processor_diagnostics(ast, source_file),
        None => Vec::new(),
    });
    let (filtered, _) = get_diagnostics_with_preceding_directives(ast, source_file, diagnostics);
    filtered
}

// Go: compiler/program.go:877 SkipTypeChecking
// PORT: Go also skips a source file of a project reference
// (`IsSourceFromProjectReference`); DEL-012 deleted project references.
pub fn skip_type_checking(ast: &Ast, source_file: Node, ignore_no_check: bool) -> bool {
    let options = &prog().options;
    let info = source_file_info(ast, source_file);
    (!ignore_no_check && options.no_check.is_true())
        || options.skip_lib_check.is_true() && info.is_declaration_file
        || options.skip_default_lib_check.is_true() && is_source_file_default_library(&info.path)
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
/// Sends one job to each checker of the current program and waits for them.
/// Each checker runs it after the jobs sent to it before, so the read sees
/// what those jobs added. Loading thread only.
pub fn get_global_diagnostics(ast: &'static Ast) -> Vec<Diagnostic> {
    if prog().source_file_order().is_empty() {
        return Vec::new();
    }
    pool_get_global_diagnostics(ast)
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
    ast: &'static Ast,
    c: &mut Checker,
    source_file: Node,
) -> Vec<Diagnostic> {
    let mut diags = get_bind_and_check_diagnostics_with_checker(
        ast,
        c,
        source_file,
        false, /*includeDeferredGlobals*/
    );
    diags.extend(get_include_processor_diagnostics(ast, source_file));
    diags
}

// Go: compiler/program.go:1527 getBindAndCheckDiagnosticsWithChecker
// getBindAndCheckDiagnosticsWithChecker gets semantic diagnostics for a single file using a
// caller-provided checker, including bind diagnostics, checker diagnostics, and handling
// of @ts-ignore/@ts-expect-error directives.
pub fn get_bind_and_check_diagnostics_with_checker(
    ast: &'static Ast,
    file_checker: &mut Checker,
    source_file: Node,
    include_deferred_globals: bool,
) -> Vec<Diagnostic> {
    if skip_type_checking(ast, source_file, false) {
        return Vec::new();
    }
    let previous_globals = if include_deferred_globals {
        file_checker.get_global_diagnostics()
    } else {
        Vec::new()
    };

    // Checker creation forces binding, so bind diagnostics will be populated.
    bind_all(ast);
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
    ast: &Ast,
    file_checker: &mut Checker,
    source_file: Node,
) -> Vec<Diagnostic> {
    if skip_type_checking(ast, source_file, false) {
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
pub fn line_count(ast: &Ast) -> i32 {
    let mut count = 0;
    for file in prog().source_files(ast) {
        count += get_ecma_line_starts(ast, file.root).len() as i32;
    }
    count
}

// Go: compiler/program.go:1735 IdentifierCount
// PORT: Go `int`, so `i64`: the sum can pass 2^31 (idcount64). Go's `int`
// wraps past 2^63, so the adds wrap too: a debug build gives the release
// result and does not panic.
pub fn identifier_count() -> i64 {
    let go = go_frontend().expect("identifier count of a program without a Go frontend");
    let mut count: i64 = 0;
    for file in go.source_files() {
        count = count.wrapping_add(file.identifier_count);
    }
    count
}

// Go: compiler/program.go:1743 SymbolCount
// PORT: an unbound file (the program had syntactic errors) has the Go zero
// value.
pub fn symbol_count(ast: &'static Ast) -> i32 {
    let mut count: u32 = 0;
    for file in prog().source_files(ast) {
        count += file
            .file_bind
            .get()
            .map_or(0, |data| data.symbol_count as u32);
    }
    for value in for_each_checker_parallel(ast, |_, c| c.symbol_count) {
        count = count.wrapping_add(value);
    }
    count as i32
}

// Go: compiler/program.go:1756 TypeCount
pub fn type_count(ast: &'static Ast) -> i32 {
    let mut val: u32 = 0;
    for value in for_each_checker_parallel(ast, |_, c| c.type_count) {
        val = val.wrapping_add(value);
    }
    val as i32
}

// Go: compiler/program.go:1764 InstantiationCount
pub fn instantiation_count(ast: &'static Ast) -> i32 {
    let mut val: u32 = 0;
    for value in for_each_checker_parallel(ast, |_, c| c.total_instantiation_count) {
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
    ast: &Ast,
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
        get_syntactic_diagnostics(ast, file)
    });
    // PORT: with syntactic diagnostics, Go also reports the content mapper
    // diagnostics here (#4712); DEL-001 deleted the content mappers.
    all_diagnostics.extend(syntactic_diagnostics);

    // If we didn't have any syntactic errors, then also try getting the program (options),
    // global and semantic errors.
    if all_diagnostics.is_empty() {
        all_diagnostics.extend(get_program_diagnostics(ast));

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
pub fn format_diagnostic(ast: &Ast, diagnostic: &Diagnostic) -> String {
    let mut output = String::new();
    if diagnostic.file.is_some() {
        let (line, character) =
            get_ecma_line_and_utf16_character_of_position(ast, diagnostic.file, diagnostic.pos);
        let file_name = &source_file_info(ast, diagnostic.file).file_name;
        let compare_options = tspath::ComparePathsOptions {
            use_case_sensitive_file_names: use_case_sensitive_file_names(),
            current_directory: get_current_directory().to_string(),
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
pub fn write_format_diagnostics(ast: &Ast, output: &mut String, diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        output.push_str(&format_diagnostic(ast, diagnostic));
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
        let ast = Ast::registry();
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
    // bind thread that lost such an id went with the threads (DEL-006); the
    // bind gives the ids on the loading thread.
    #[test]
    fn a_bind_names_pattern_modules_after_node_ids() {
        let ast = Ast::registry();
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
            let program = try_load_version(
                ast,
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let scope = crate::core::enter_program(Some(program));
            bind_all(ast);
            let symbols = bound_symbols();
            let names = program
                .source_files(ast)
                .flat_map(|file| {
                    symbols
                        .iter(file.root.locals(ast))
                        .map(|(name, _)| name.to_string())
                        .collect::<Vec<_>>()
                })
                .collect();
            drop(scope);
            release_program(program);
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

    // DEL-006: the checker of a program version that a release can free is
    // on the loading thread. It owns its synthetic flow nodes, and its
    // version owns the synthetic nodes that it makes (`program_checker`);
    // the release frees them, and the entries of the thread stay. A type predicate inferred from
    // `typeof` and used to narrow makes flow nodes
    // (`check_if_expression_refines_parameter`), and the spread calls make
    // synthetic nodes.
    #[test]
    fn a_release_frees_what_the_checker_made() {
        let ast = Ast::registry();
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
        std::fs::write(dir.join("a.ts"), text).unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [], "strict": true }, "files": ["a.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        std::thread::spawn(move || {
            let program = try_load_version(
                ast,
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            assert!(is_releasable(program), "a program version can be released");
            // Made with no current program: an entry of the thread.
            let kept = crate::ast::NodeFactory::new(ast).new_identifier("kept");
            let slots = crate::ast::synthetic_live_slot_count();
            let scope = crate::core::enter_program(Some(program));
            let messages: usize = program
                .source_files(ast)
                .map(|file| get_semantic_diagnostics(ast, file.root).len())
                .sum();
            let flow = with_checker(ast, |checker| Rc::downgrade(&checker.synthetic_flows[0]));
            let binder_key = bound_symbols().binder_key();
            drop(scope);
            assert!(messages > 0, "the check reports the object literals");
            assert!(
                crate::ast::has_binder_symbol_ids(binder_key),
                "the check gave binder symbols ids"
            );
            let checked = crate::ast::synthetic_live_slot_count();
            assert!(checked > slots, "the check made synthetic nodes");
            release_program(program);
            // The entries that the arena gives the thread stay: aliases of
            // static parsed nodes and node slices (`ast/synthetic.rs`
            // "Owners").
            let released = crate::ast::synthetic_live_slot_count();
            assert!(
                released < checked,
                "the release frees the checker's nodes: {slots}, {checked}, {released}"
            );
            assert!(flow.upgrade().is_none(), "the release frees the flow nodes");
            assert!(
                !crate::ast::has_binder_symbol_ids(binder_key),
                "the release frees the ids of the binder symbols"
            );
            assert_eq!(kept.text(ast), "kept", "the thread keeps its own entries");
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // DEL-006: the program of a one-program process is never released, so
    // its checker opens no owner (`is_releasable`).
    #[test]
    fn a_one_program_process_program_is_not_releasable() {
        let shell = |one_program: bool| -> &'static GoProgram {
            let program: &'static GoProgram = Box::leak(Box::new(GoProgram {
                id: crate::core::next_program_id(),
                options: Arc::default(),
                state: OnceLock::new(),
            }));
            let state = ProgramState {
                cwd: "/",
                use_case_sensitive_file_names: true,
                tables: Box::leak(Box::new(VersionTables::from_parts(
                    Vec::new(),
                    Vec::new(),
                    FxHashMap::default(),
                    Vec::new(),
                ))),
                one_program,
            };
            assert!(program.state.set(state).is_ok());
            program
        };
        assert!(!is_releasable(shell(true)), "the one-program process");
        assert!(is_releasable(shell(false)), "a program version");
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
        let ast = Ast::registry();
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
        // Returns the classes of each file with their ids from the thread's
        // first id, and the TS2322 messages.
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
                let program = try_load_version(
                    ast,
                    crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
                )
                .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
                let scope = crate::core::enter_program(Some(program));
                let start = next_ids().1;
                bind_all(ast);
                let symbols = bound_symbols();
                let classes: Vec<Vec<(String, u64)>> = program
                    .source_files(ast)
                    .map(|file| {
                        let bind = file.file_bind.get().expect("file is bound");
                        bind.private_name_classes
                            .iter()
                            .map(|class| {
                                let id = crate::ast::get_symbol_id(&symbols, class.symbol(ast));
                                (class.name(ast).text(ast).to_string(), id - start)
                            })
                            .collect()
                    })
                    .collect();
                let messages: Vec<String> = program
                    .source_files(ast)
                    .flat_map(|file| get_semantic_diagnostics(ast, file.root))
                    .map(|d| format_diagnostic(ast, &d))
                    .collect();
                drop(scope);
                release_program(program);
                (classes, messages, start)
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
        for (start, messages) in [serial.2, single.2].into_iter().zip([&serial.1, &single.1]) {
            // The output writes the internal prefix as U+FFFD, as Go's does.
            let (b, d) = (start + 4, start + 1);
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
        let ast = Ast::registry();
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
        let (messages, start) = std::thread::spawn(move || {
            let program = try_load_version(
                ast,
                crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
            )
            .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let scope = crate::core::enter_program(Some(program));
            let start = next_ids().1;
            bind_all(ast);
            let messages: Vec<String> = program
                .source_files(ast)
                .flat_map(|file| get_semantic_diagnostics(ast, file.root))
                .filter(|d| d.code() == 2783)
                .map(|d| format_diagnostic(ast, &d))
                .collect();
            drop(scope);
            release_program(program);
            (messages, start)
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let (k, l) = (start + 1, start + 2);
        assert!(
            messages.len() == 3
                && messages[0].contains(&format!("'\u{FFFD}#{k}@#x' is specified more than once"))
                && messages[1].contains(&format!("'\u{FFFD}#{l}@#y' is specified more than once"))
                && messages[2].contains("'a' is specified more than once"),
            "TS2783 prints Go's private name ids: {messages:?}"
        );
    }
}
