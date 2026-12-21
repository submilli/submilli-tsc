//! Go `compiler` package: the `Program` methods as free functions with the
//! program first, the bind of a program's files and the resolved modules.
//! The checker crate's `program` re-exports this module and adds the Go
//! checker pool of one checker and the tsc diagnostics pipeline; the
//! parse-side `ast.SourceFile` fields are the syntax crate's
//! (`ast::file_info`).
//!
//! The graph (files, parse trees, module resolution) comes from the Go
//! frontend loader (`frontend::compiler`, `publish`). One compilation runs on
//! one thread, the caller's (D-005): the load, the bind and the check.
//!
//! Use: `let program = Program::load(options)?;`, then
//! `let mut pool = CheckerPool::new(&program);` (the checker crate) and the
//! diagnostics functions there. A `Program` owns everything of its compilation, and its drop frees
//! what its checker made, after the pool that borrows it is gone. Each program
//! loads its own files, so programs share no file id (D-050).

pub use crate::frontend::compiler::Program;
use crate::frontend::tspath;
use crate::prelude::*;
use std::rc::Rc;
use submilli_tsc_core::hashing::KeyedHashMap;

pub mod publish;
pub(crate) use publish::publish_program;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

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
            order
                .len()
                .saturating_add(self.other_files.len())
                .saturating_sub(1)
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
        // SUBMILLI INTERVENTION (O-132): in `submilli` mode each call is a
        // flow node (`Binder::note_call`), for the walk's narrowing that a
        // call may undo; none in `pin` mode; Go: compiler/program.go:bindSourceFiles
        let call_sites = program.options().submilli_scope().is_some();
        let symbols = bind_files_last_queued_first(ast, &files, call_sites);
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
        let loaded_file = crate::ast::loaded_file(ast, file.file_index());
        let Some(bind) = loaded_file.file_bind.get() else {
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
/// are those of a serial bind in file order. A file whose bind gives no
/// output (an internal error, latched) is not installed.
fn bind_files_last_queued_first(
    ast: &Ast,
    files: &[Node],
    call_sites: bool,
) -> SymbolArena<'static> {
    let mut bound: Vec<(BoundFile<'_>, SymbolArena<'static>)> = files
        .iter()
        .rev()
        .filter_map(|&file| {
            let mut file_symbols = SymbolArena::new_file(ast.names.table_key());
            let bound = bind_source_file_detached(ast, file, &mut file_symbols, call_sites)?;
            Some((bound, file_symbols))
        })
        .collect();
    bound.reverse();
    let mut symbols = SymbolArena::new(ast.names.table_key());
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

// Go: compiler/program.go:155 GetCurrentDirectory
#[must_use]
pub fn get_current_directory(program: &Program) -> &str {
    &program.cwd
}

// Go: compiler/program.go:265 UseCaseSensitiveFileNames
#[must_use]
pub fn use_case_sensitive_file_names(program: &Program) -> bool {
    program.use_case_sensitive_file_names()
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
    let missing = SourceFileMetaData::default();
    let path = &source_file_info(program.ast(), file).path;
    let meta = file_meta_by_path(program, path).map_or(&missing, |meta| &meta.meta_data);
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
///
/// # Errors
///
/// `Program::load`'s, and the OS's when it gives no current directory.
#[cfg(any(test, feature = "test-support"))]
pub fn load_input(
    input: crate::frontend::compiler::ProgramInput,
) -> Result<Program, InternalError> {
    publish::load_input(input, false)
}

/// `load_input`, and checks the program's include processor diagnostics
/// against the frontend's when they are built (an internal error, latched,
/// otherwise). A debug build checks every program so.
///
/// # Errors
///
/// `load_input`'s.
#[cfg(any(test, feature = "test-support"))]
pub fn load_input_checked(
    input: crate::frontend::compiler::ProgramInput,
) -> Result<Program, InternalError> {
    publish::load_input(input, true)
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
        .map(|&file| crate::ast::loaded_file(ast, file).root)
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
        // Go panics: the checker passes the specifier of an import.
        ast.fail(
            "program::get_resolved_module_from_module_specifier: moduleSpecifier must be a \
             StringLiteralLike",
        );
        return None;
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
    // (checker/nodebuilderimpl.go:687): an internal error, latched, and the
    // format of no file.
    if source_file.is_nil() {
        program
            .ast()
            .fail("program::get_emit_module_format_of_file: a nil source file");
        return ModuleKind::NONE;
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
        .map_or(Node::NIL, |index| crate::ast::loaded_file(ast, index).root)
}

// Go: compiler/program.go:2111 GetSourceFileForResolvedModule
// ts#64159: a lookup by the resolution's path (`resolved_path`).
// PORT: the answer is memoized in the program by file name. The files, their
// paths and the package redirects of a program do not change after load, and
// one program's resolvers give one path for a name, so a name always gives the
// same file. The checker asks again on each alias and default-import check.
pub fn get_source_file_for_resolved_module(program: &Program, resolved: &ResolvedModule) -> Node {
    let file_name = resolved.resolved_file_name.as_str();
    if let Some(file) = program
        .resolved_module_files
        .read(|files| files.get(file_name).copied())
        .flatten()
    {
        return file;
    }
    // PORT: Go `getSourceFileWithRedirect` (program.go:2115) also tries
    // the parse file redirect of the name, a project reference's file;
    // DEL-012 deleted project references.
    let file = get_source_file_by_path(program, resolved.resolved_path.as_str());
    // A memo: a borrowed table keeps nothing, and the answer is the same.
    let _ = program
        .resolved_module_files
        .write(|files| files.insert(file_name.to_string(), file));
    file
}

// Go: compiler/program.go:679 GetPackagesMap
// PORT: made once per program, as Go `packagesMapOnce`. The checker copies it
// (`Checker::get_packages_map`).
pub fn get_packages_map(program: &Program) -> Rc<KeyedHashMap<String, bool>> {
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
fn packages_map(program: &Program) -> KeyedHashMap<String, bool> {
    let mut packages_map: KeyedHashMap<String, bool> = program.ast.keys().hash_map();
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

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod binder_tests;

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod store_tests;
