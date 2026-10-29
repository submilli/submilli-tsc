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
//! `try_load_version` and `update_program_version`, reads one inside
//! `core::enter_program`, and frees its checker with `release_program`. The
//! loading thread keeps the frontend program and the checker of each
//! version, by program id.

use crate::frontend::parser::ExternalModuleIndicatorOptions;
use crate::frontend::tspath;
use crate::prelude::*;
use std::borrow::Cow;
use std::ops::Deref;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

mod go_frontend;
pub(crate) use go_frontend::cached_lazy_js_doc;
pub mod emit_result;
pub mod ls_program;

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
// flag, and program versions that share a file version can differ in them,
// so they are in `VersionTables::file_meta`.
pub struct SourceFileInfo {
    pub file_name: String,
    pub path: String,
    pub is_declaration_file: bool,
    pub language_variant: LanguageVariant,
    pub script_kind: ScriptKind,
    pub pragmas: Vec<Pragma>,
    pub check_js_directive: Option<CheckJsDirective>,
    pub referenced_files: Vec<FileReference>,
    pub type_reference_directives: Vec<FileReference>,
    pub lib_reference_directives: Vec<FileReference>,
    pub comment_directives: Vec<CommentDirective>,
    // PERF: the diagnostic lists of a static file borrow the parsed file of
    // the Go frontend instead of copying it. The publish of the file keeps
    // that parse for good (see `go_files_of_unpublished_stores`). A freeable
    // file version (lsshells M3b) keeps no parse and owns copies, which are
    // freed with it.
    pub diagnostics: KeptData<[Diagnostic]>,
    pub js_diagnostics: KeptData<[Diagnostic]>,
    pub jsdoc_diagnostics: KeptData<[Diagnostic]>,
    /// True when a JSDoc cache miss means "not parsed" (Go parses lazily).
    pub has_lazy_js_doc: bool,
    /// Go `ParseOptions().ExternalModuleIndicatorOptions`. With the name,
    /// path and script kind, the parse options that a lazy JSDoc parse
    /// reads (`resolve_lazy_js_doc`).
    external_module_indicator_options: ExternalModuleIndicatorOptions,
    late: OnceLock<LateSourceFileInfo>,
}

/// A parse list that a `SourceFileInfo` keeps (lsshells M3b): borrowed for
/// good from the parse that a static publish keeps (or leaked), or owned by
/// the `GoFile` of a freeable file version. It derefs to the list.
pub enum KeptData<T: ?Sized + 'static> {
    Borrowed(&'static T),
    Owned(Box<T>),
}

impl<T: ?Sized + 'static> Deref for KeptData<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        match self {
            KeptData::Borrowed(value) => value,
            KeptData::Owned(value) => value,
        }
    }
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
    // PERF: like the diagnostic lists, `reparsed_clones` and `jsdoc_cache`
    // of a static file borrow the kept parse; a freeable file version owns
    // copies. The JSDoc cache has one list per host node, so a copy costs
    // one allocation per entry.
    pub reparsed_clones: KeptData<[Node]>,
    pub imports: Vec<Node>,
    pub module_augmentations: Vec<Node>,
    pub ambient_module_names: Vec<String>,
    pub uses_uri_style_node_core_modules: Tristate,
    /// Go `SourceFile.jsdocCache`: parsed JSDoc nodes by host node.
    pub jsdoc_cache: KeptData<FxHashMap<Node, Vec<Node>>>,
    post_bind: OnceLock<PostBindInfo>,
}

/// The JSDoc cache of a file with no eager entries.
static EMPTY_JSDOC_CACHE: FxHashMap<Node, Vec<Node>> =
    FxHashMap::with_hasher(rustc_hash::FxBuildHasher);

/// Go `ast.SourceFile` fields that the binder sets but that live on the
/// SourceFile in Go.
pub struct PostBindInfo {
    pub common_js_module_indicator: Node,
}

static NOT_BOUND: PostBindInfo = PostBindInfo {
    common_js_module_indicator: Node::NIL,
};

impl Deref for LateSourceFileInfo {
    type Target = PostBindInfo;

    // PORT: Go `SourceFile.CommonJSModuleIndicator` is set by the binder
    // (binder.go:924-943). The Rust binder stores it in `FileBindData`.
    // Before the file is bound the value is nil and not cached.
    fn deref(&self) -> &PostBindInfo {
        if let Some(info) = self.post_bind.get() {
            return info;
        }
        let indicator = crate::ast::with_go_file(self.file_index, |file| {
            file.file_bind
                .get()
                .map(|file_bind| file_bind.common_js_module_indicator)
        });
        let Some(common_js_module_indicator) = indicator else {
            return &NOT_BOUND;
        };
        self.post_bind.get_or_init(|| PostBindInfo {
            common_js_module_indicator,
        })
    }
}

/// Program-level state that `GoProgram` does not hold. One per program
/// version, in `GoProgram::state`; read it with `state()`. It is leaked with
/// its `GoProgram`, so it holds only small values: its strings are interned
/// (`Name`), one copy per distinct value. The per-version tables are in
/// `VersionTables` (`with_tables`), which a release frees.
pub(crate) struct ProgramState {
    cwd: &'static str,
    use_case_sensitive_file_names: bool,
    /// Go `Program.CommonSourceDirectory`. The Go frontend sets it when it
    /// builds the program; a program without a Go frontend has none.
    common_source_directory: Option<&'static str>,
    tables: TablesSlot,
}

/// The per-version program tables. Read the ones of the current program
/// with `with_tables`.
// PORT: Go frees them with the program. `GoProgram` and `ProgramState`
// stay leaked (checker code holds `&'static` borrows of them), so the
// tables are behind an `Arc` that `release_program` drops.
// PERF: a version that replaces files of the version it was updated from
// in place (Go `ReuseProgram`) starts from that version's tables and
// changes only the entries of the replaced files (`build_program` in
// `go_frontend`). So the tables that hold paths are by slot, and the slot
// of a replaced file does not change (editfast1).
pub(crate) struct VersionTables {
    /// File ids in Go `Program.SourceFiles()` order
    /// (`GoProgram::source_file_order`). The slot of a program file is its
    /// position here.
    source_file_order: Vec<usize>,
    /// The ids of the files that `file_by_path` names and that are not
    /// program files: slot `source_file_order.len() + i` is file
    /// `other_files[i]`.
    other_files: Vec<usize>,
    /// The slot of the file at each path (`file_at_path`). Versions with
    /// the same paths in the same slots share it.
    file_by_path: Arc<FxHashMap<String, usize>>,
    /// The Go `SourceFile` fields that the program sets, for each program
    /// file, by slot. Versions share it while it is equal.
    file_meta: Arc<Vec<FileProgramMeta>>,
    /// The file system answers of Go `p.Host().FS()`, a `cachedvfs.FS`
    /// (compiler/host.go:52), for a program with no frontend program on this
    /// thread (`go_frontend::file_exists`). Only its `file_exists` part is used.
    /// Each version has its own: Go watch gives each build a new host cache
    /// (execute/watcher.go:431 and :462 `cachedvfs.From`).
    host_fs_cache: crate::modulespecifiers::host::HostFsCache,
    /// The entries of the resolver's package.json cache that module
    /// specifier generation reads and fills on any thread
    /// (`with_host_fs_cache`). Only its package.json part is used. A version
    /// that keeps the frontend resolver of the version it was updated from
    /// shares it (`go_frontend::build_program`): Go `ReuseProgram` keeps
    /// `processedFiles` (compiler/program.go:408), so the new program keeps
    /// the resolver and its cache (compiler/program.go:147-169).
    // PORT: two `HostFsCache`s, so a version can share the package.json
    // entries without the `file_exists` answers.
    package_json_cache: Arc<crate::modulespecifiers::host::HostFsCache>,
    /// The thread-safe copy of the Go frontend data that the checker reads.
    /// None for a program without a Go frontend. The frontend program itself is
    /// in `FRONTENDS`, on the loading thread only.
    go: Option<go_frontend::GoSharedState>,
    /// The freeable file versions of the program files (lsshells M3a), in
    /// no order. A holder of the tables keeps them alive, so the program
    /// files can be read after the frontend program is freed.
    file_versions: Vec<Arc<crate::ast::FileVersion>>,
    /// The binder symbols of the program (`bind_all`, `bound_symbols`): the
    /// binder lineage arena after the program files are bound, shared until
    /// the lineage changes (`Lineage::symbols_mut`). Each checker copies it.
    /// It shares the lineage chunks, so it keeps the chunks of a dead file
    /// version until the release frees it (lsshells M2c, M3d).
    bound_symbols: OnceLock<Arc<SymbolArena>>,
    /// Go `Program.packagesMap`, made on first use (`get_packages_map`).
    packages_map: OnceLock<Arc<FxHashMap<String, bool>>>,
}

impl VersionTables {
    /// Tables with only the file order and the files by path set.
    /// `file_by_path` gives the file id at each path; a later entry for a
    /// path replaces an earlier one.
    fn new(
        source_file_order: Vec<usize>,
        file_by_path: impl IntoIterator<Item = (String, usize)>,
    ) -> Self {
        let mut slots = SlotsBuilder::new(&source_file_order);
        let file_by_path = file_by_path
            .into_iter()
            .map(|(path, file)| (path, slots.slot_of(file)))
            .collect();
        let other_files = slots.other_files;
        Self::from_parts(
            source_file_order,
            other_files,
            Arc::new(file_by_path),
            Arc::default(),
        )
    }

    /// Tables with the file order, the files by path and the program-set
    /// fields set (see the fields).
    fn from_parts(
        source_file_order: Vec<usize>,
        other_files: Vec<usize>,
        file_by_path: Arc<FxHashMap<String, usize>>,
        file_meta: Arc<Vec<FileProgramMeta>>,
    ) -> Self {
        VersionTables {
            source_file_order,
            other_files,
            file_by_path,
            file_meta,
            host_fs_cache: Default::default(),
            package_json_cache: Arc::default(),
            go: None,
            file_versions: Vec::new(),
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

/// Where a program keeps its `VersionTables`.
enum TablesSlot {
    /// The program of a one-program process. It is never released, so its
    /// tables are leaked and read with no lock.
    Leaked(&'static VersionTables),
    /// A program version of a multi-program process. `release_program`
    /// takes the tables; they are freed when no thread holds a copy.
    Version(Mutex<Option<Arc<VersionTables>>>),
}

impl TablesSlot {
    /// `Leaked` for the program of a one-program process, else `Version`.
    fn new(tables: VersionTables, one_program: bool) -> Self {
        if one_program {
            TablesSlot::Leaked(Box::leak(Box::new(tables)))
        } else {
            TablesSlot::Version(Mutex::new(Some(Arc::new(tables))))
        }
    }
}

thread_local! {
    /// This thread's copy of the tables of the program version it read
    /// last. It keeps the tables of a released version alive until the
    /// next read of another version replaces it.
    static TABLES: RefCell<Option<(u32, Arc<VersionTables>)>> = const { RefCell::new(None) };
}

/// Runs `f` with the tables of the current program (`prog()`). Panics when
/// the program is released and this thread holds no copy of its tables:
/// a stale read panics and never reads other data.
// PERF: a hit is a thread-local borrow and an id compare. `f` must not
// enter another program: a read of another program inside `f` locks that
// program's slot, because the cache is borrowed.
fn with_tables<R>(f: impl FnOnce(&VersionTables) -> R) -> R {
    let program = prog();
    let slot = match &state_of(program).tables {
        TablesSlot::Leaked(tables) => return f(tables),
        TablesSlot::Version(slot) => slot,
    };
    TABLES.with(|cache| {
        if let Ok(cached) = cache.try_borrow()
            && let Some((id, tables)) = &*cached
            && *id == program.id
        {
            return f(tables);
        }
        let tables = slot_tables(program.id, slot);
        if let Ok(mut cached) = cache.try_borrow_mut() {
            *cached = Some((program.id, Arc::clone(&tables)));
        }
        f(&tables)
    })
}

/// The tables in `slot` of program version `id`. Panics when the version
/// is released.
fn slot_tables(id: u32, slot: &Mutex<Option<Arc<VersionTables>>>) -> Arc<VersionTables> {
    slot.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_else(|| panic!("program version {id} is released"))
}

/// The tables of one program version, held: the leaked tables of a
/// one-program process, or a copy of the `Arc` of a program version.
enum HeldTables {
    Leaked(&'static VersionTables),
    Version(Arc<VersionTables>),
}

impl Deref for HeldTables {
    type Target = VersionTables;

    fn deref(&self) -> &VersionTables {
        match self {
            HeldTables::Leaked(tables) => tables,
            HeldTables::Version(tables) => tables,
        }
    }
}

/// The tables of `program`: this thread's copy when it holds one, else the
/// ones in its slot. Panics when the program is released and this thread
/// holds no copy, as `with_tables`.
fn held_tables(program: &'static GoProgram) -> HeldTables {
    let slot = match &state_of(program).tables {
        TablesSlot::Leaked(tables) => return HeldTables::Leaked(tables),
        TablesSlot::Version(slot) => slot,
    };
    let cached = TABLES.with(|cache| {
        cache
            .try_borrow()
            .ok()?
            .as_ref()
            .filter(|(id, _)| *id == program.id)
            .map(|(_, tables)| Arc::clone(tables))
    });
    HeldTables::Version(cached.unwrap_or_else(|| slot_tables(program.id, slot)))
}

impl GoProgram {
    /// Go `Program.SourceFiles()`: the program files in Go order. Each guard
    /// pins a freeable file version while it lives (see `ast::go_file`).
    /// The iterator holds the program tables (`source_file_order`).
    pub fn source_files(&'static self) -> impl Iterator<Item = crate::ast::FileRef<GoFile>> {
        let order = self.source_file_order();
        (0..order.len()).map(move |i| crate::ast::go_file(order[i]))
    }

    /// The file ids of the program in Go `Program.SourceFiles()` order. They
    /// are in the program tables, which a release frees (lsshells M2c), so
    /// this panics when the program is released and this thread holds no
    /// copy of its tables, as `with_tables`.
    #[must_use]
    pub fn source_file_order(&'static self) -> SourceFileOrder {
        SourceFileOrder(held_tables(self))
    }
}

/// The file ids of a program in Go order (`GoProgram::source_file_order`).
/// The guard holds the program tables while it lives.
pub struct SourceFileOrder(HeldTables);

impl Deref for SourceFileOrder {
    type Target = [usize];

    #[inline]
    fn deref(&self) -> &[usize] {
        &self.0.source_file_order
    }
}

/// The leaked copy of `options` that `GoProgram::options` keeps: one per
/// distinct value in the process, so the program versions of a language
/// server session share one copy. Two values are the same only when
/// `deep_equal` says so, so a copy keeps the `paths` order of its program.
// PERF: a linear search, once per program and once per build info read
// (`build_info_to_snapshot`). A process has about two values per project
// config: its program options and its build info options.
pub(crate) fn intern_compiler_options(options: &CompilerOptions) -> &'static CompilerOptions {
    static INTERNED: Mutex<Vec<&'static CompilerOptions>> = Mutex::new(Vec::new());
    let mut interned = INTERNED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&found) = interned.iter().find(|found| found.deep_equal(options)) {
        return found;
    }
    let leaked: &'static CompilerOptions = Box::leak(Box::new(options.clone()));
    interned.push(leaked);
    leaked
}

/// `text` interned (`Name`): a program string that is leaked with the
/// program shell, once per distinct value.
fn intern_program_str(text: &str) -> &'static str {
    crate::core::Name::from(text).as_str()
}

/// The binder symbols of a program version (Go: the symbols that the bound
/// files of the program point to): the binder lineage arena after the
/// program files are bound (`bind_all`), shared until the lineage changes.
/// It derefs to the arena.
// PORT: Go symbols live with their files. Here they are in the program's
// `VersionTables` (lsshells M2c), so a release frees the copy with the
// tables, and the lineage chunks of a dead file version go when the last
// copy lets go (M3d). The guard holds the tables while it lives: keep it
// only as long as the symbols are read.
pub struct BoundSymbols(HeldTables);

impl Deref for BoundSymbols {
    type Target = SymbolArena;

    #[inline]
    fn deref(&self) -> &SymbolArena {
        self.0.bound_symbols.get().expect("program is not bound")
    }
}

/// The binder symbols of the current program (`prog()`). Panics when it is
/// not bound (`bind_all`) or released.
#[must_use]
pub fn bound_symbols() -> BoundSymbols {
    bound_symbols_of(prog()).expect("program is not bound")
}

/// The binder symbols of `program`, or None when it is not bound
/// (`bind_all`). Panics when it is released and this thread holds no copy
/// of its tables.
#[must_use]
pub fn bound_symbols_of(program: &'static GoProgram) -> Option<BoundSymbols> {
    let tables = held_tables(program);
    tables.bound_symbols.get()?;
    Some(BoundSymbols(tables))
}

/// Frees the tables of program `id` when no other thread holds them: takes
/// them from the slot and from this thread's copy.
/// Takes the tables of program `id` out of its slot and out of this
/// thread's cache. The caller frees them when it drops the result (other
/// threads can still hold them).
fn release_tables(id: u32, state: &ProgramState) -> Option<Arc<VersionTables>> {
    let slot = match &state.tables {
        TablesSlot::Version(slot) => slot,
        TablesSlot::Leaked(_) => return None,
    };
    let taken = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
    let cached = TABLES.with(|cache| {
        let mut cache = cache.try_borrow_mut().ok()?;
        cache.as_ref().filter(|(cached, _)| *cached == id)?;
        cache.take()
    });
    // Dropped after the lock and the borrow end.
    drop(cached);
    taken
}

/// A weak handle to the tables of a program version. Tests use it to see
/// that a release frees them.
pub struct VersionTablesProbe(std::sync::Weak<VersionTables>);

impl VersionTablesProbe {
    /// True once no thread holds the tables.
    #[must_use]
    pub fn is_freed(&self) -> bool {
        self.0.strong_count() == 0
    }
}

/// A probe of the tables of `program`. None for the program of a
/// one-program process, or when `program` is released.
#[must_use]
pub fn version_tables_probe(program: &'static GoProgram) -> Option<VersionTablesProbe> {
    let TablesSlot::Version(slot) = &state_of(program).tables else {
        return None;
    };
    let tables = slot.lock().unwrap_or_else(PoisonError::into_inner);
    Some(VersionTablesProbe(Arc::downgrade(tables.as_ref()?)))
}

/// Go `SourceFile.IsDefaultLibrary` (read through the program) and
/// `SourceFile.Metadata` of one program file.
#[derive(Clone, Debug, PartialEq)]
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
        panic!("the Go frontend program is read on the loading thread only");
    }
    frontend
}

/// Runs `f` with the Go frontend data of the current program
/// (`VersionTables::go`). Panics for a program without a Go frontend, which has
/// none.
fn with_go<R>(f: impl FnOnce(&go_frontend::GoSharedState) -> R) -> R {
    with_tables(|tables| {
        f(tables
            .go
            .as_ref()
            .expect("Go frontend data of a program without a Go frontend"))
    })
}

// PORT: Go's autoimport alias resolver programs (ls/autoimport/aliasresolver.go)
// went with the language service (DEL-001). `VersionTables::go` and
// `ProgramState::common_source_directory` are still `Option`s whose `None`
// only such a program had ("a program without a Go frontend" below);
// ARC-002 makes them plain.

// ---------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------

/// The binder lineage: the symbol arena of every file version bound so
/// far, in any program version. Ids only grow and are never used again, so
/// the symbol ids of a file version stay valid in every program that shares
/// the file (Go `SourceFile.BindOnce`).
///
/// lsshells M3d: a freeable file version (`ast::FileVersion`) binds into
/// whole chunks of its own (`add_file`), and the lineage keeps their range.
/// After the version dies, the next use of the lineage frees those chunks
/// (`free_dead`): its ids become holes, and a read of one panics. Each
/// thread then frees its `get_symbol_id` ids of those chunks
/// (`ast::free_lineage_symbol_ids`). A static file keeps its symbols until
/// exit. The program copies (`VersionTables::bound_symbols`) and checker
/// arenas that share a freed chunk keep it until they drop. (The API's
/// checkers caught up, `catch_up_checker`; DEL-001 deleted it with the API.)
///
/// apisym1c: each bind and free makes a new generation
/// (`SymbolArena::lineage_seen`), so a checker can tell when its copy is
/// older.
///
/// edleak3: a program's copy is the lineage arena itself, shared
/// (`bind_all`); the next change of the lineage copies it first
/// (`symbols_mut`, `Arc::make_mut`). So the lineage and its newest program
/// keep one chunk list between edits, not two.
struct Lineage {
    symbols: Arc<SymbolArena>,
    /// The arena range of each freeable file version bound here, by file
    /// id, until the version dies, with its symbol indexes.
    freeable: FxHashMap<usize, (ArenaMark, ArenaMark, std::ops::Range<usize>)>,
    /// `ast::dead_file_versions` when `free_dead` last looked.
    seen_dead: usize,
    /// The ranges freed so far, in order (`LineageSeen::freed`).
    // PERF: one entry per dead file version (32 bytes), as
    // `ast::free_lineage_symbol_ids` keeps one per edit.
    freed: Vec<(ArenaMark, ArenaMark)>,
}

static LINEAGE: Mutex<Option<Lineage>> = Mutex::new(None);

/// Runs `f` with the binder lineage locked, after it frees the chunks of
/// the file versions that died since its last use.
// PORT: a dying `FileVersion` does not lock the lineage: it can drop on a
// thread that holds the lock (the last pin of a dead version can drop in a
// bind). So the lineage frees its chunks here, at the next bind, and they
// stay one edit longer.
fn with_lineage<R>(f: impl FnOnce(&mut Lineage) -> R) -> R {
    let mut lineage = LINEAGE.lock().unwrap_or_else(PoisonError::into_inner);
    let lineage = lineage.get_or_insert_with(|| Lineage {
        symbols: Arc::new(SymbolArena::new()),
        freeable: FxHashMap::default(),
        seen_dead: 0,
        freed: Vec::new(),
    });
    lineage.free_dead();
    f(lineage)
}

impl Lineage {
    /// The lineage arena to change: a copy of it when a program still
    /// shares it (`bind_all`).
    fn symbols_mut(&mut self) -> &mut SymbolArena {
        Arc::make_mut(&mut self.symbols)
    }

    /// Frees the chunks of the freeable versions that died since the last
    /// call.
    // PERF: one atomic load when no version died.
    fn free_dead(&mut self) {
        if crate::ast::dead_file_versions() == self.seen_dead {
            return;
        }
        let (dead, seen) = crate::ast::dead_files_since(self.seen_dead);
        self.seen_dead = seen;
        let freed = self.freed.len();
        for file in dead {
            if let Some((start, end, symbols)) = self.freeable.remove(&file) {
                self.symbols_mut().free_range(start, end);
                self.freed.push((start, end));
                crate::ast::free_lineage_symbol_ids(file, symbols);
            }
        }
        if self.freed.len() != freed {
            self.changed();
        }
    }

    /// Starts a new generation after a bind or a free; copies made from now
    /// on keep it.
    fn changed(&mut self) {
        let generation = self.symbols.lineage_seen().generation + 1;
        let freed = self.freed.len();
        self.symbols_mut()
            .set_lineage_seen(LineageSeen { generation, freed });
    }

    /// Runs `add`, which adds the symbols and tables of file `file` to the
    /// lineage. A freeable version (`freeable`) starts and ends on chunk
    /// starts (`SymbolArena::end_chunk`), so its chunks hold no other
    /// symbols, and its range is kept for `free_dead`. Its ids and the ids
    /// of the files after it move to the chunk start; a static file binds
    /// as before.
    fn add_file<R>(
        &mut self,
        file: usize,
        freeable: bool,
        add: impl FnOnce(&mut SymbolArena) -> R,
    ) -> R {
        // Checkers copy the lineage; publish what the file added, so they
        // share it (`SymbolArena::freeze_since` and `share_since`).
        let arena = self.symbols_mut();
        if !freeable {
            let mark = arena.mark();
            let result = add(arena);
            arena.freeze_since(mark);
            self.changed();
            return result;
        }
        arena.end_chunk();
        let start = arena.mark();
        let first = arena.symbol_count();
        let result = add(arena);
        arena.end_chunk();
        arena.share_since(start);
        let entry = (start, arena.mark(), first..arena.symbol_count());
        self.freeable.insert(file, entry);
        self.changed();
        result
    }

    /// Go `binder.BindSourceFile` into the lineage (`bind_source_file`),
    /// with the chunks of a freeable version kept apart (`add_file`). A
    /// file that is bound already is skipped.
    fn bind(&mut self, file: Node) {
        let freeable = {
            let go_file = crate::ast::go_file(file.file_index());
            if go_file.file_bind.get().is_some() {
                return;
            }
            go_file.version().is_some()
        };
        self.add_file(file.file_index(), freeable, |symbols| {
            bind_source_file(file, symbols);
        });
    }
}

/// The lineage chunks that hold symbols or tables, after the chunks of the
/// dead file versions are freed. Tests use it (lsshells M3d).
#[must_use]
pub fn lineage_live_chunks() -> usize {
    with_lineage(|lineage| lineage.symbols.live_chunk_count())
}

// Go: compiler/program.go:600 BindSourceFiles
// PORT: Go binds files into per-file symbol tables. Here every file binds
// into the shared `LINEAGE` arena, and the program's binder symbols
// (`bound_symbols`, in its `VersionTables`) are that arena after the
// program files are bound (shared until the lineage changes).
// `Checker::new` uses the same initializer, so the first of the two to run
// binds. The files bind as in Go with `--singleThreaded`, last-queued-first
// (`bind_files_last_queued_first`, D-005). A file that an earlier program
// version bound is not bound again. The binds give no symbol ids; the ids
// that Go's binds give come after them (`give_private_name_class_ids`).
pub fn bind_all() {
    let program = prog();
    let tables = held_tables(program);
    tables.bound_symbols.get_or_init(|| {
        let unbound: Vec<Node> = program
            .source_files()
            .filter(|file| file.file_bind.get().is_none())
            .map(|file| file.root)
            .collect();
        let symbols = with_lineage(|lineage| {
            bind_files_last_queued_first(lineage);
            for file in program.source_files() {
                lineage.bind(file.root);
            }
            // Checkers clone the arena. Each file published what it added
            // (`Lineage::add_file`).
            Arc::clone(&lineage.symbols)
        });
        give_private_name_class_ids(&symbols, &unbound);
        // Every program file is bound now, by this program or an earlier
        // one (a kept parse): mark the program bound, so its include
        // processor reads the bound CommonJS indicator from here on
        // (`GoSharedState::mark_program_bound`).
        if let Some(go) = &tables.go {
            go.mark_program_bound();
        }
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
fn give_private_name_class_ids(symbols: &SymbolArena, files: &[Node]) {
    for file in files.iter().rev() {
        let go_file = crate::ast::go_file(file.file_index());
        let Some(bind) = go_file.file_bind.get() else {
            continue;
        };
        for &class in &bind.private_name_classes {
            crate::ast::get_symbol_id(symbols, class.symbol());
        }
    }
}

/// Go program.go:445 with `--singleThreaded`: `core.singleThreadedWorkGroup`
/// runs the queued binds last-queued-first (core/workgroup.go:67), so the
/// files that are not bound yet bind, and trace, in reverse file order. Each
/// file binds into its own arena, and the arenas join the lineage arena in
/// file order, so the ids are those of a serial bind in file order.
fn bind_files_last_queued_first(lineage: &mut Lineage) {
    let queued: Vec<(Node, bool)> = prog()
        .source_files()
        .filter(|file| file.file_bind.get().is_none())
        .map(|file| (file.root, file.version().is_some()))
        .collect();
    let mut bound: Vec<(BoundFile, SymbolArena, bool)> = queued
        .into_iter()
        .rev()
        .map(|(file, freeable)| {
            let mut file_symbols = SymbolArena::new_file();
            let bound = bind_source_file_detached(file, &mut file_symbols);
            (bound, file_symbols, freeable)
        })
        .collect();
    bound.reverse();
    for (mut file, file_symbols, freeable) in bound {
        let offsets = lineage.add_file(file.file.file_index(), freeable, |symbols| {
            symbols.append_file_arena(file_symbols, freeable)
        });
        file.remap(offsets);
        file.install();
    }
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
        get_implied_node_format_for_emit_worker(file_name, options.get_emit_module_kind(), meta)
    } else {
        RESOLUTION_MODE_NONE
    }
}

// Go: compiler/fileloader.go:1054 getModeForUsageLocation
fn get_mode_for_usage_location_worker(
    file_name: &str,
    meta: &SourceFileMetaData,
    usage: Node,
    options: &CompilerOptions,
) -> ResolutionMode {
    let parent = usage.parent();
    if is_import_declaration(parent)
        || parent.kind() == SyntaxKind::JsImportDeclaration
        || is_export_declaration(parent)
        || parent.kind() == SyntaxKind::JsDocImportTag
    {
        let is_type_only = is_exclusively_type_only_import_or_export(parent);
        if is_type_only {
            let (override_, ok) = parent.attributes().get_resolution_mode_override(None);
            if ok {
                return override_;
            }
        }
    }
    if is_literal_type_node(parent) && is_import_type_node(parent.parent()) {
        let (override_, ok) = parent
            .parent()
            .attributes()
            .get_resolution_mode_override(None);
        if ok {
            return override_;
        }
    }
    if import_syntax_affects_module_resolution(options) {
        return get_emit_syntax_for_usage_location_worker(file_name, meta, usage, options);
    }
    RESOLUTION_MODE_NONE
}

// Go: compiler/fileloader.go:1086 importSyntaxAffectsModuleResolution
fn import_syntax_affects_module_resolution(options: &CompilerOptions) -> bool {
    let module_resolution = options.get_module_resolution_kind();
    ModuleResolutionKind::NODE16 <= module_resolution
        && module_resolution <= ModuleResolutionKind::NODE_NEXT
        || options.get_resolve_package_json_exports()
        || options.get_resolve_package_json_imports()
}

// Go: compiler/fileloader.go:1092 getEmitSyntaxForUsageLocationWorker
fn get_emit_syntax_for_usage_location_worker(
    file_name: &str,
    meta: &SourceFileMetaData,
    usage: Node,
    options: &CompilerOptions,
) -> ResolutionMode {
    let parent = usage.parent();
    if is_require_call(parent, false)
        || is_external_module_reference(parent) && is_import_equals_declaration(parent.parent())
    {
        return ModuleKind::COMMON_JS;
    }
    let file_emit_mode = get_emit_module_format_of_file_worker(file_name, options, meta);
    if is_import_call(walk_up_parenthesized_expressions(parent)) {
        return if should_transform_import_call(file_name, options, file_emit_mode) {
            ModuleKind::COMMON_JS
        } else {
            ModuleKind::ES_NEXT
        };
    }
    // If we're in --module preserve on an input file, we know that an import
    // is an import. But if this is a declaration file, we'd prefer to use the
    // impliedNodeFormat. Since we want things to be consistent between the two,
    // we need to issue errors when the user writes ESM syntax in a definitely-CJS
    // file, until/unless declaration emit can indicate a true ESM import. On the
    // other hand, writing CJS syntax in a definitely-ESM file is fine, since declaration
    // emit preserves the CJS syntax.
    if file_emit_mode == ModuleKind::COMMON_JS {
        return ModuleKind::COMMON_JS;
    }
    if file_emit_mode.is_non_node_esm() || file_emit_mode == ModuleKind::PRESERVE {
        return ModuleKind::ES_NEXT;
    }
    ModuleKind::NONE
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
pub fn resolve_lazy_js_doc(file: Node, info: &SourceFileInfo, node: Node) -> &'static [Node] {
    go_frontend::resolve_lazy_js_doc(file, info, node)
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
    file: Node,
    f: impl FnOnce(&CompilerOptions, &SourceFileMetaData) -> R,
) -> R {
    static MISSING: std::sync::LazyLock<SourceFileMetaData> =
        std::sync::LazyLock::new(SourceFileMetaData::default);
    let path = &source_file_info(file).path;
    with_tables(|tables| {
        let options = prog().options;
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
    opts: crate::frontend::compiler::ProgramOptions,
) -> Result<&'static GoProgram, String> {
    go_frontend::install_new_program(opts)
}

/// Go `compiler.NewProgram` for a multi-program process (watch, language
/// server, tests), with the Go frontend. It loads a new program version and
/// does not make it current: read it inside `core::enter_program`. Call it
/// on the loading thread, which keeps the frontend and the checker of the
/// version. `edit_options` edits the command line options of the config
/// (for example `--noEmit`) before the files are built. The version is
/// leaked; `release_program` frees its checker.
pub fn try_load_version(
    config_path: &str,
    edit_options: impl FnOnce(&mut CompilerOptions),
) -> Result<&'static GoProgram, String> {
    go_frontend::try_load_version(config_path, edit_options, false)
}

/// `try_load_version`, and checks the version's include processor
/// diagnostics against the frontend's when they are built (a panic
/// otherwise), as `update_program_version_checked` does. A debug build
/// checks every version so.
pub fn try_load_version_checked(
    config_path: &str,
    edit_options: impl FnOnce(&mut CompilerOptions),
) -> Result<&'static GoProgram, String> {
    go_frontend::try_load_version(config_path, edit_options, true)
}

/// Go `Program.UpdateProgram`: a new version of `old` after an edit of
/// `changed_file` (a file name, relative to the current directory or
/// absolute). It reads `changed_file` from disk again. When the edit keeps
/// the imports and references, the new version shares every other file
/// version with `old` and the second value is true. Else every file is
/// parsed again. `old` stays usable. Loading thread only. In a process that
/// frees file versions (`ast::set_editor_process`), each new parse of a path
/// that was published before is a freeable file version (lsshells M3b), as
/// in the language server and `tsc --watch`.
pub fn update_program_version(
    old: &'static GoProgram,
    changed_file: &str,
) -> (&'static GoProgram, bool) {
    go_frontend::update_program_version(old, changed_file, false)
}

/// `update_program_version`, and checks the new version: when it replaces
/// files of `old` in place, its tables are built again from its files alone
/// and must equal the reused ones, and its include processor diagnostics
/// must equal the frontend's when they are built (a panic otherwise). A
/// debug build checks every version so; the `multiprog` test driver asks
/// for it with `--check-version-tables`.
pub fn update_program_version_checked(
    old: &'static GoProgram,
    changed_file: &str,
) -> (&'static GoProgram, bool) {
    go_frontend::update_program_version(old, changed_file, true)
}

/// Go `compiler.NewProgram` and `Program.UpdateProgram` for a
/// multi-program process whose caller builds the frontend program `np`
/// itself (the language server, watch mode). It builds the Go files of the
/// stores that `np` parsed, publishes them and makes the program version of
/// `np`. It does not make it current: read it inside `core::enter_program`.
/// `previous` is the version that `np` was updated from, if it is still
/// loaded; the new version shares its copies of unchanged frontend data.
/// Call it on the loading thread, after `np` is built with no current
/// program.
pub fn new_program_version(
    np: &Rc<crate::frontend::compiler::NewProgram>,
    previous: Option<&'static GoProgram>,
) -> &'static GoProgram {
    go_frontend::new_program_version(np, previous)
}

/// Gives each new parse of `np` of a path that this thread published
/// before a `FileVersion` (`ast::freeable_path`), so the publish of its
/// program version makes it a freeable file version, freed with its last
/// holder (`ast/file_version.rs`). Call it on the loading thread before
/// `new_program_version(np, ..)`. Does nothing while
/// `ast::free_file_versions` is off. `tsc --watch` calls it for each build.
pub(crate) fn mark_freeable_parses(np: &crate::frontend::compiler::NewProgram) {
    go_frontend::mark_freeable_parses(np);
}

/// Records a source file that this thread parsed outside a program load
/// (the language server parse cache). When a program version publishes
/// the file's store but does not include the file, the store still gets
/// the file's Go file (parser fields), so a later version can share it.
pub fn note_parsed_source_file(file: &Rc<crate::frontend::parser::ParsedSourceFile>) {
    go_frontend::note_parsed_source_file(file);
}

/// Publishes this thread's unpublished stores with no program: the files
/// that `note_parsed_source_file` recorded get their Go files, and other
/// stores (config files) the name only. Then their nodes could be bound
/// (`bind_file_outside_program`, deleted with the API by DEL-001). `cwd` is
/// the current directory of the caller's host.
pub fn publish_parsed_files(cwd: &str) {
    go_frontend::publish_parsed_files(cwd);
}

/// Frees what the loading thread keeps for `program`: it drops the checker
/// and frees the synthetic nodes and synthetic flow nodes that this thread
/// made while the program was current (`program_checker`), removes the
/// frontend program from this thread and takes the program tables
/// (`VersionTables`), which are freed when nothing else holds them. Do not
/// use `program` after this: a read of its tables panics. The frontend
/// program is freed with its last `Rc` holder. The `GoProgram` and the
/// static file versions stay leaked; a freeable file version is freed with
/// its last holder (`ast/file_version.rs`). Panics when `program` is current
/// on this thread.
pub fn release_program(program: &'static GoProgram) {
    drop(release_program_later(program));
}

/// `release_program` that frees the frontend program and the tables only
/// when the result drops. The language server kept the result until it had
/// sent the answer (`ls_program::release_now`), so these frees were not in
/// the answer time. The checker and its synthetic nodes go at once, as in
/// `release_program`.
pub fn release_program_later(program: &'static GoProgram) -> ReleasedProgram {
    assert!(
        !try_prog().is_some_and(|current| std::ptr::eq(current, program)),
        "program {} is released while it is current",
        program.id
    );
    drop(CHECKERS.with(|checkers| checkers.borrow_mut().remove(&program.id)));
    crate::ast::free_synthetic_owner(program.id);
    crate::checker::free_synthetic_flow_owner(program.id);
    // The map borrow ends before the frontend program can be freed.
    let frontend = FRONTENDS.with(|frontends| frontends.borrow_mut().remove(&program.id));
    let tables = program
        .state
        .get()
        .and_then(|state| release_tables(program.id, state));
    ReleasedProgram {
        _frontend: frontend,
        _tables: tables,
    }
}

/// What a released program version keeps until it drops: its frontend
/// program (freed here when no other holder has it) and its tables (freed
/// when nothing else holds them). The version cannot be read in the
/// meantime: its slot is empty.
#[must_use = "dropping it frees the released program at once"]
pub struct ReleasedProgram {
    _frontend: Option<Rc<crate::frontend::compiler::NewProgram>>,
    _tables: Option<Arc<VersionTables>>,
}

impl Drop for ReleasedProgram {
    // lsshells M3b: this thread drops its file version pins, so a freeable
    // file version of the released program dies with its other holders (the
    // fields below, the parse cache entry). The live versions are pinned
    // again when they are read.
    fn drop(&mut self) {
        crate::ast::release_file_version_pins();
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
pub fn explain_files(w: &mut dyn std::io::Write, locale: &crate::locale::Locale) {
    let program = go_frontend().expect("explain files of a program without a Go frontend");
    let current_directory = program.host().get_current_directory();
    program.explain_files(w, locale, &current_directory);
}

// Go: compiler/program.go:2157 ExplainFiles (ts#64159), with the directory
// that the names are relative to.
pub fn explain_files_relative_to(
    w: &mut dyn std::io::Write,
    locale: &crate::locale::Locale,
    current_directory: &str,
) {
    go_frontend()
        .expect("explain files of a program without a Go frontend")
        .explain_files(w, locale, current_directory);
}

// Go: compiler/program.go:533 SourceFiles
pub fn source_files() -> Vec<Node> {
    prog().source_files().map(|file| file.root).collect()
}

// Go: compiler/program.go:535 Options
pub fn options() -> &'static CompilerOptions {
    &prog().options
}

// Go: compiler/program.go:558 GetConfigFileParsingDiagnostics
// PORT: a program without a Go frontend has no config, so its list is
// empty.
pub fn get_config_file_parsing_diagnostics() -> Vec<Diagnostic> {
    let Some(go) = go_frontend() else {
        return Vec::new();
    };
    go.get_config_file_parsing_diagnostics()
}

/// A module resolution of the current program (`get_resolved_module`).
// PERF (chkport1): the leaked tables of a one-program process live to the
// end, so their resolution is borrowed with no reference count change. A
// program version gives a copy of the `Arc`.
pub enum ResolvedModuleRef {
    Static(&'static ResolvedModule),
    Shared(Arc<ResolvedModule>),
}

impl Deref for ResolvedModuleRef {
    type Target = ResolvedModule;

    #[inline]
    fn deref(&self) -> &ResolvedModule {
        match self {
            ResolvedModuleRef::Static(module) => module,
            ResolvedModuleRef::Shared(module) => module,
        }
    }
}

// Go: compiler/program.go:649 GetResolvedModule
// PERF: the stored resolution is shared, not copied.
pub fn get_resolved_module(
    file: Node,
    module_reference: &str,
    mode: ResolutionMode,
) -> Option<ResolvedModuleRef> {
    if let TablesSlot::Leaked(tables) = &state().tables {
        let go = tables
            .go
            .as_ref()
            .expect("Go frontend data of a program without a Go frontend");
        return go
            .get_resolved_module(file, module_reference, mode)
            .map(|module| ResolvedModuleRef::Static(module));
    }
    with_go(|go| {
        go.get_resolved_module(file, module_reference, mode)
            .cloned()
    })
    .map(ResolvedModuleRef::Shared)
}

// Go: compiler/program.go:658 GetResolvedModuleFromModuleSpecifier
pub fn get_resolved_module_from_module_specifier(
    file: Node,
    module_specifier: Node,
) -> Option<ResolvedModule> {
    if !is_string_literal_like(module_specifier) {
        panic!("moduleSpecifier must be a StringLiteralLike");
    }
    let mode = get_mode_for_usage_location(file, module_specifier);
    get_resolved_module(file, module_specifier.text(), mode).map(|module| (*module).clone())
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
pub fn get_emit_module_format_of_file(source_file: Node) -> ModuleKind {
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
    let info = source_file_info(source_file);
    with_file_options_and_meta(source_file, |options, meta| {
        get_emit_module_format_of_file_worker(&info.file_name, options, meta)
    })
}

// Go: compiler/program.go:1784 GetEmitSyntaxForUsageLocation
pub fn get_emit_syntax_for_usage_location(source_file: Node, location: Node) -> ResolutionMode {
    let info = source_file_info(source_file);
    with_file_options_and_meta(source_file, |options, meta| {
        get_emit_syntax_for_usage_location_worker(&info.file_name, meta, location, options)
    })
}

// Go: compiler/program.go:1788 GetImpliedNodeFormatForEmit
pub fn get_implied_node_format_for_emit(source_file: Node) -> ResolutionMode {
    let info = source_file_info(source_file);
    with_file_options_and_meta(source_file, |options, meta| {
        get_implied_node_format_for_emit_worker(
            &info.file_name,
            options.get_emit_module_kind(),
            meta,
        )
    })
}

// Go: compiler/program.go:1792 GetModeForUsageLocation
pub fn get_mode_for_usage_location(source_file: Node, location: Node) -> ResolutionMode {
    let info = source_file_info(source_file);
    with_file_options_and_meta(source_file, |options, meta| {
        get_mode_for_usage_location_worker(&info.file_name, meta, location, options)
    })
}

// Go: compiler/program.go:1813 GetDefaultResolutionModeForFile
pub fn get_default_resolution_mode_for_file(source_file: Node) -> ResolutionMode {
    let info = source_file_info(source_file);
    with_file_options_and_meta(source_file, |options, meta| {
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

// Go: compiler/program.go:1836 CommonSourceDirectory
// PORT: the Go frontend sets it when it builds the program
// (`go_frontend::common_source_directory_of`).
pub fn common_source_directory() -> &'static str {
    state()
        .common_source_directory
        .expect("the Go frontend sets the common source directory")
}

// Go: compiler/program.go:2237 IsSourceFileFromExternalLibrary
pub fn is_source_file_from_external_library(file: Node) -> bool {
    let path = &source_file_info(file).path;
    with_go(|go| go.is_source_file_from_external_library(path))
}

// Go: compiler/program.go:1427 IsEmitBlocked
pub fn is_emit_blocked(emit_file_name: &str) -> bool {
    with_go(|go| go.is_emit_blocked(emit_file_name))
}

// Go: compiler/program.go:2252 SourceFileMayBeEmitted
pub fn source_file_may_be_emitted(source_file: Node, force_dts_emit: bool) -> bool {
    source_file_may_be_emitted_worker(source_file, force_dts_emit, false)
}

// Go: compiler/emitter.go:478 sourceFileMayBeEmitted
fn source_file_may_be_emitted_worker(
    source_file: Node,
    force_dts_emit: bool,
    force_js_emit: bool,
) -> bool {
    let options = &prog().options;
    let info = source_file_info(source_file);
    // Js files are emitted only if option is enabled
    if !force_js_emit && options.no_emit_for_js_files.is_true() && is_source_file_js(source_file) {
        return false;
    }
    // Declaration files are not emitted
    if info.is_declaration_file {
        return false;
    }
    // PORT: Go leaves a content-mapped file out of the emit set unless it
    // can produce declarations (#4712); DEL-001 deleted the content mappers.
    // Source file from node_modules are not emitted
    if is_source_file_from_external_library(source_file) {
        return false;
    }
    // forcing dts emit => file needs to be emitted
    if force_dts_emit || force_js_emit {
        return true;
    }
    // PORT: Go does not emit the source files of referenced projects here;
    // DEL-012 deleted project references.
    // Any non json file should be emitted
    if !is_json_source_file(source_file) {
        return true;
    }
    json_file_may_be_emitted(
        &info.file_name,
        options,
        get_current_directory(),
        use_case_sensitive_file_names(),
    )
}

// Go: compiler/emitter.go:518-537 sourceFileMayBeEmitted: the JSON file part
// PORT: its own function, so the tests below can run it without a loaded
// program. Like `frontend::compiler::source_file_may_be_emitted`, it uses the
// Go ports in `frontend::outputpaths` and `frontend::tspath`. ts#64159
// (emitter.go:523-535): `GetSourceFileNameInNewDir` takes the path below the
// common directory with `RelativeFilePathFromDirectory`, so a file that is
// not under it keeps its name and is not emitted, and a file under it is
// not emitted when outDir is the common directory.
fn json_file_may_be_emitted(
    file_name: &str,
    options: &CompilerOptions,
    current_directory: &str,
    use_case_sensitive_file_names: bool,
) -> bool {
    use crate::frontend::outputpaths;
    use crate::frontend::tspath::{
        ComparePathsOptions, compare_paths, get_normalized_absolute_path,
    };

    // Json file is not emitted if outDir is not specified
    if options.out_dir.is_empty() {
        return false;
    }

    // Otherwise, if rootDir is specified or a config file exists, we know the common source directory and can check if the file would be emitted in the same location
    if !options.root_dir.is_empty() || !options.config_file_path.is_empty() {
        let common_dir = get_normalized_absolute_path(
            &outputpaths::get_common_source_directory(
                options,
                Vec::new,
                current_directory,
                use_case_sensitive_file_names,
                None,
            ),
            current_directory,
        );
        let output_path = outputpaths::get_source_file_path_in_new_dir_worker(
            file_name,
            &options.out_dir,
            current_directory,
            &common_dir,
            use_case_sensitive_file_names,
        );
        if compare_paths(
            file_name,
            &output_path,
            &ComparePathsOptions {
                use_case_sensitive_file_names,
                current_directory: current_directory.to_string(),
            },
        ) == 0
        {
            return false;
        }
    }

    true
}

// Go: compiler/program.go:2107 GetSourceFile
pub fn get_source_file(file_name: &str) -> Node {
    let path = tspath::to_path(
        file_name,
        get_current_directory(),
        use_case_sensitive_file_names(),
    );
    get_source_file_by_path(path.as_str())
}

// Go: compiler/program.go:2130 GetSourceFileByPath
pub fn get_source_file_by_path(path: &str) -> Node {
    with_tables(|tables| tables.file_at_path(path))
        .map_or(Node::NIL, |index| crate::ast::go_file(index).root)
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
// default-import check. Another program version can give another file (an
// edited file has a new id), so the memo is emptied when the current
// program changes.
pub fn get_source_file_for_resolved_module(resolved: &ResolvedModule) -> Node {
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
    let file = get_source_file_by_path(resolved.resolved_path.as_str());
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

// Go: compiler/program.go:2241 GetJSXRuntimeImportSpecifier
// Go: compiler/fileloader.go:853 jsxRuntimeImportSpecifier (the value the loader records)
// PORT: the Go frontend loader records the value and its synthetic import
// (Go `createSyntheticImport`).
pub fn get_jsx_runtime_import_specifier(path: &str) -> (String, Node) {
    with_go(|go| go.get_jsx_runtime_import_specifier(path))
}

// Go: compiler/program.go:2248 GetImportHelpersImportSpecifier
// PORT: the Go frontend loader records the synthetic imports.
pub fn get_import_helpers_import_specifier(path: &str) -> Node {
    with_go(|go| go.get_import_helpers_import_specifier(path))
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
// the Go frontend that is the version's map in `GoSharedState`, borrowed,
// so no owned copy of every resolution stays with the version. An alias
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
/// after that bind), and the checker is made. A program version that a
/// release can free owns the synthetic nodes and synthetic flow nodes that
/// this thread makes while it is current from then on, so the release frees
/// them (`release_program`); the program of a one-program process is never
/// released.
fn program_checker() -> Rc<RefCell<Checker>> {
    let program = prog();
    if let Some(checker) = CHECKERS.with(|checkers| checkers.borrow().get(&program.id).cloned()) {
        return checker;
    }
    // Outside the `CHECKERS` borrow: the bind and the checker read the
    // program.
    bind_all();
    if let Some(np) = go_frontend_program() {
        go_frontend::fill_include_diagnostics(&np);
    }
    if is_releasable(program) {
        crate::ast::open_synthetic_owner_once(program.id);
        crate::checker::open_synthetic_flow_owner(program.id);
    }
    let checker = Rc::new(RefCell::new(Checker::new(0)));
    CHECKERS.with(|checkers| {
        checkers
            .borrow_mut()
            .insert(program.id, Rc::clone(&checker));
    });
    checker
}

/// True for a program version that `release_program` can free: not the
/// program of a one-program process (`install_new_program`), whose tables
/// are leaked.
fn is_releasable(program: &'static GoProgram) -> bool {
    !matches!(
        program.state.get().map(|state| &state.tables),
        None | Some(TablesSlot::Leaked(_))
    )
}

// PORT: replaces Go's checker mutex. Lends the checker of the current
// program to `f`. The checker is borrowed for the call, so `f` must not ask
// for it again (Go would deadlock on the mutex; the borrow panics).
pub fn with_checker<R>(f: impl FnOnce(&mut Checker) -> R) -> R {
    let checker = program_checker();
    let mut checker = checker.borrow_mut();
    f(&mut checker)
}

// Go: compiler/checkerpool.go:346 getCheckerForFileNonExclusive
// PORT: Go returns the checker and a release function. Here the checker is
// lent to `f` for the call (`with_checker`); every file has the one
// checker.
pub fn with_type_checker_for_file<R>(file: Node, f: impl FnOnce(&mut Checker) -> R) -> R {
    let _ = file;
    with_checker(f)
}

// Go: compiler/checkerpool.go:451 forEachCheckerParallel
pub fn for_each_checker_parallel<R>(cb: fn(usize, &mut Checker) -> R) -> Vec<R> {
    vec![with_checker(|checker| cb(0, checker))]
}

// Go: compiler/checkerpool.go:464 GetGlobalDiagnostics
fn pool_get_global_diagnostics() -> Vec<Diagnostic> {
    sort_and_deduplicate_diagnostics(with_checker(|checker| checker.get_global_diagnostics()))
}

// Go: compiler/checkerpool.go:476 forEachCheckerGroupDo
// PORT: returns the results of `cb` by file position instead of passing the
// position to `cb`. The one checker visits the files in their order.
fn for_each_checker_group_do(
    files: &[Node],
    cb: fn(&mut Checker, Node) -> Vec<Diagnostic>,
) -> Vec<Vec<Diagnostic>> {
    with_checker(|checker| files.iter().map(|&file| cb(checker, file)).collect())
}

// ---------------------------------------------------------------------------
// Diagnostics (Go compiler/program.go)
// ---------------------------------------------------------------------------

// Go: compiler/program.go:696 collectDiagnostics
// PORT: the per-file work runs serially (D-005).
fn collect_diagnostics(
    file: Node,
    collect: &mut dyn FnMut(Node) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    let result = if file.is_some() {
        collect(file)
    } else {
        prog()
            .source_files()
            .flat_map(|f| collect(f.root))
            .collect()
    };
    // #4712
    filter_and_sort_diagnostics(result)
}

// Go: compiler/program.go:724 collectCheckerDiagnostics
/// Collects diagnostics for one file (or all files when `file` is nil) with
/// the checker that owns each file. The bin uses this to guard each file.
pub fn collect_checker_diagnostics_with(
    file: Node,
    collect: fn(&mut Checker, Node) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    if file.is_some() {
        if skip_type_checking(file, false) {
            return Vec::new();
        }
        let result = with_type_checker_for_file(file, move |c| collect(c, file));
        // #4712
        return filter_and_sort_diagnostics(result);
    }
    let files = source_files();
    let diagnostics = collect_checker_diagnostics_from_files(&files, collect);
    filter_and_sort_diagnostics(diagnostics.into_iter().flatten().collect())
}

// Go: compiler/program.go:732 filterAndSortDiagnostics (#4712)
// PORT: Go first drops a "reports unnecessary" diagnostic that lies in the
// synthesized code of a content-mapped file; DEL-001 deleted the content
// mappers, so no diagnostic is dropped.
fn filter_and_sort_diagnostics(diags: Vec<Diagnostic>) -> Vec<Diagnostic> {
    sort_and_deduplicate_diagnostics(diags)
}

// Go: compiler/program.go:749 collectCheckerDiagnosticsFromFiles
fn collect_checker_diagnostics_from_files(
    source_files: &[Node],
    collect: fn(&mut Checker, Node) -> Vec<Diagnostic>,
) -> Vec<Vec<Diagnostic>> {
    for_each_checker_group_do(source_files, collect)
}

// Go: compiler/program.go:772 GetSyntacticDiagnostics
pub fn get_syntactic_diagnostics(source_file: Node) -> Vec<Diagnostic> {
    let options = &prog().options;
    collect_diagnostics(source_file, &mut |file| {
        let info = source_file_info(file);
        let mut diags: Vec<Diagnostic> = info
            .diagnostics
            .iter()
            .chain(info.js_diagnostics.iter())
            .cloned()
            .collect();
        // For JS files that won't be checked by the checker (no checkJs/ts-check), we need
        // program-level syntactic checks that require compiler options. This mirrors Strada's
        // getJSSyntacticDiagnosticsForFile in program.ts.
        if is_source_file_js(file) && !is_check_js_enabled_for_file(file, options) {
            diags.extend(get_additional_js_syntactic_diagnostics(file, options));
        }
        diags
    })
}

// Go: compiler/program.go:791 getAdditionalJSSyntacticDiagnostics
fn get_additional_js_syntactic_diagnostics(
    file: Node,
    options: &CompilerOptions,
) -> Vec<Diagnostic> {
    if options.experimental_decorators.is_true() {
        return Vec::new();
    }
    let mut diags = Vec::new();
    // Parameter decorators are only valid with experimentalDecorators. Without it,
    // the checker would report this, but the checker doesn't run on unchecked JS files.
    fn walk(node: Node, file: Node, diags: &mut Vec<Diagnostic>) -> bool {
        if !node
            .subtree_facts()
            .intersects(SubtreeFacts::SUBTREE_CONTAINS_DECORATORS)
        {
            return false;
        }
        if node.kind() == SyntaxKind::Parameter && has_decorators(node) {
            if let Some(decorator) = node.modifier_nodes().into_iter().find(|n| is_decorator(*n)) {
                diags.push(new_diagnostic(
                    file,
                    decorator.loc(),
                    diag::Decorators_are_not_valid_here,
                    Vec::new(),
                ));
            }
        }
        node.for_each_child(|child| walk(child, file, diags));
        false
    }
    file.for_each_child(|child| walk(child, file, &mut diags));
    diags
}

// Go: compiler/program.go:816 GetBindDiagnostics
// PORT: Go binds one file when given one. The Rust binder binds every file
// into one shared arena, so this always binds all files.
pub fn get_bind_diagnostics(source_file: Node) -> Vec<Diagnostic> {
    bind_all();
    collect_diagnostics(source_file, &mut |file| {
        file_bind_data(file).bind_diagnostics.clone()
    })
}

// Go: compiler/program.go:827 GetSemanticDiagnostics
// PORT: Go's context argument went with the threads (DEL-006); Go tsc
// passes context.Background() (execute/tsc/emit.go:76).
pub fn get_semantic_diagnostics(source_file: Node) -> Vec<Diagnostic> {
    collect_checker_diagnostics_with(source_file, get_semantic_diagnostics_with_checker)
}

// PORT: Go `GetSemanticDiagnosticsForIncremental` (program.go:833) served
// the incremental program, which went with the command line (DEL-004).

// Go: compiler/program.go:844 GetSuggestionDiagnostics
pub fn get_suggestion_diagnostics(source_file: Node) -> Vec<Diagnostic> {
    collect_checker_diagnostics_with(source_file, get_suggestion_diagnostics_with_checker)
}

// Go: compiler/program.go:848 GetProgramDiagnostics
// PORT: a program without a Go frontend has an empty list.
pub fn get_program_diagnostics() -> Vec<Diagnostic> {
    let Some(go) = go_frontend() else {
        return Vec::new();
    };
    // Go builds the include processor diagnostics here.
    go.include_processor.mark_diagnostics_read();
    go_frontend::fill_include_diagnostics(&go);
    let mut diagnostics = go.program_diagnostics.clone();
    // PORT: Go adds the content mapper diagnostics here (#4712); DEL-001
    // deleted the content mappers.
    diagnostics.extend(
        go.include_processor
            .get_diagnostics(&go)
            .borrow_mut()
            .get_global_diagnostics(),
    );
    sort_and_deduplicate_diagnostics(diagnostics)
}

// Go: compiler/program.go:869 GetIncludeProcessorDiagnostics
// PORT: a program without a Go frontend has no include diagnostics.
pub fn get_include_processor_diagnostics(source_file: Node) -> Vec<Diagnostic> {
    if skip_type_checking(source_file, false) {
        return Vec::new();
    }
    let diagnostics = with_tables(|tables| match &tables.go {
        Some(go) => go.get_include_processor_diagnostics(source_file),
        None => Vec::new(),
    });
    let (filtered, _) = get_diagnostics_with_preceding_directives(source_file, diagnostics);
    filtered
}

// Go: compiler/program.go:877 SkipTypeChecking
// PORT: Go also skips a source file of a project reference
// (`IsSourceFromProjectReference`); DEL-012 deleted project references.
pub fn skip_type_checking(source_file: Node, ignore_no_check: bool) -> bool {
    let options = &prog().options;
    let info = source_file_info(source_file);
    (!ignore_no_check && options.no_check.is_true())
        || options.skip_lib_check.is_true() && info.is_declaration_file
        || options.skip_default_lib_check.is_true() && is_source_file_default_library(&info.path)
        || !can_include_bind_and_check_diagnostics(source_file)
}

// Go: compiler/program.go:885 canIncludeBindAndCheckDiagnostics
fn can_include_bind_and_check_diagnostics(source_file: Node) -> bool {
    let options = &prog().options;
    let info = source_file_info(source_file);
    if info.check_js_directive.is_some_and(|d| !d.enabled) {
        return false;
    }
    // #4712: no ScriptKindExternal.
    if info.script_kind == ScriptKind::TS || info.script_kind == ScriptKind::TSX {
        return true;
    }
    let is_js = info.script_kind == ScriptKind::JS || info.script_kind == ScriptKind::JSX;
    let is_check_js = is_js && is_check_js_enabled_for_file(source_file, options);
    let is_plain_js = is_plain_js_file(source_file, options.check_js);
    // By default, only type-check .ts, .tsx, plain JS, and checked JS
    // - plain JS: .js files with no // ts-check and checkJs: undefined
    // - check JS: .js files with either // ts-check or checkJs: true
    // #4712: no ScriptKindDeferred.
    is_plain_js || is_check_js
}

// Go: compiler/program.go:1492 GetGlobalDiagnostics
/// Sends one job to each checker of the current program and waits for them.
/// Each checker runs it after the jobs sent to it before, so the read sees
/// what those jobs added. Loading thread only.
pub fn get_global_diagnostics() -> Vec<Diagnostic> {
    if prog().source_file_order().is_empty() {
        return Vec::new();
    }
    pool_get_global_diagnostics()
}

// PORT: Go `GetDeclarationDiagnostics` and `getDeclarationDiagnosticsForFile`
// (program.go:1504, :1655) run the declaration emit transform, which went
// with emit (DEL-003).

// Go: compiler/emitter.go:540 getSourceFilesToEmit
// PORT: Go takes a `SourceFileMayBeEmittedHost`; the program functions are that host.
// Go `Program.getSourceFilesToEmit` caches the result for nil targets and no
// force; this computes it each time. Go nil `targetSourceFiles` is `None`.
pub(crate) fn get_source_files_to_emit(
    target_source_files: Option<&[Node]>,
    force_dts_emit: bool,
    force_js_emit: bool,
) -> Vec<Node> {
    let target_source_files = match target_source_files {
        Some(files) => files.to_vec(),
        None => source_files(),
    };
    target_source_files
        .into_iter()
        .filter(|&source_file| {
            source_file_may_be_emitted_worker(source_file, force_dts_emit, force_js_emit)
        })
        .collect()
}

// Go: compiler/emitter.go:549 isSourceFileNotJson
fn is_source_file_not_json(file: Node) -> bool {
    !is_json_source_file(file)
}

// PORT: Go `getDeclarationDiagnostics` (emitter.go:553) and `emitHost`
// (emitHost.go) went with emit (DEL-003).

// Go: compiler/program.go:1508 FilterNoEmitSemanticDiagnostics
pub fn filter_no_emit_semantic_diagnostics(
    mut diagnostics: Vec<Diagnostic>,
    options: &CompilerOptions,
) -> Vec<Diagnostic> {
    if !options.no_emit.is_true() {
        return diagnostics;
    }
    diagnostics.retain(|d| !d.skipped_on_no_emit());
    diagnostics
}

// Go: compiler/program.go:1517 getSemanticDiagnosticsWithChecker
// PORT: Go's context argument went with the threads (DEL-006), here and
// in the two functions below.
pub fn get_semantic_diagnostics_with_checker(
    c: &mut Checker,
    source_file: Node,
) -> Vec<Diagnostic> {
    let mut diags = filter_no_emit_semantic_diagnostics(
        get_bind_and_check_diagnostics_with_checker(
            c,
            source_file,
            false, /*includeDeferredGlobals*/
        ),
        &prog().options,
    );
    diags.extend(get_include_processor_diagnostics(source_file));
    diags
}

// Go: compiler/program.go:1527 getBindAndCheckDiagnosticsWithChecker
// getBindAndCheckDiagnosticsWithChecker gets semantic diagnostics for a single file using a
// caller-provided checker, including bind diagnostics, checker diagnostics, and handling
// of @ts-ignore/@ts-expect-error directives.
pub fn get_bind_and_check_diagnostics_with_checker(
    file_checker: &mut Checker,
    source_file: Node,
    include_deferred_globals: bool,
) -> Vec<Diagnostic> {
    let compiler_options = &prog().options;
    if skip_type_checking(source_file, false) {
        return Vec::new();
    }
    let previous_globals = if include_deferred_globals {
        file_checker.get_global_diagnostics()
    } else {
        Vec::new()
    };

    // Checker creation forces binding, so bind diagnostics will be populated.
    bind_all();
    let mut diags = file_bind_data(source_file).bind_diagnostics.clone();
    diags.extend(file_checker.get_diagnostics_exported(source_file));

    if include_deferred_globals {
        let current_globals = file_checker.get_global_diagnostics();
        if current_globals.len() > previous_globals.len() {
            for diagnostic in current_globals {
                let (_, found) = crate::gostd::slices::binary_search_func(
                    &previous_globals,
                    &diagnostic,
                    |previous: &Diagnostic, diagnostic: &&Diagnostic| {
                        compare_diagnostics(previous, diagnostic)
                    },
                );
                if !found {
                    diags.push(diagnostic);
                }
            }
        }
    }

    let is_plain_js = is_plain_js_file(source_file, compiler_options.check_js);
    if is_plain_js {
        diags.retain(|d| is_plain_js_error(d.code));
        return diags;
    }

    let info = source_file_info(source_file);
    let is_js = info.script_kind == ScriptKind::JS || info.script_kind == ScriptKind::JSX;
    let is_check_js = is_js && is_check_js_enabled_for_file(source_file, compiler_options);
    if is_check_js {
        diags.extend(info.jsdoc_diagnostics.iter().cloned());
    }

    let (mut filtered, directives_by_line) =
        get_diagnostics_with_preceding_directives(source_file, diags);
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
    source_file: Node,
    diags: Vec<Diagnostic>,
) -> (
    Vec<Diagnostic>,
    std::collections::BTreeMap<i32, CommentDirective>,
) {
    let mut directives_by_line = std::collections::BTreeMap::new();
    let info = source_file_info(source_file);
    if info.comment_directives.is_empty() {
        return (diags, directives_by_line);
    }
    // Build map of directives by line number
    for directive in &info.comment_directives {
        let line = get_ecma_line_of_position(source_file, directive.loc.pos());
        directives_by_line.insert(line, *directive);
    }
    let line_starts = &*get_ecma_line_starts(source_file);
    let text = source_file_text(source_file);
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
    file_checker: &mut Checker,
    source_file: Node,
) -> Vec<Diagnostic> {
    if skip_type_checking(source_file, false) {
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
pub fn sort_and_deduplicate_diagnostics(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let paths = DiagnosticPaths::new(&diagnostics);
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
                compare_diagnostics_after_path(&diagnostics[a], &diagnostics[b])
            }
            order => order as i32,
        }
    });
    compact_and_merge_related_infos(diagnostics, &order, &paths)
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
    fn new(diagnostics: &[Diagnostic]) -> Self {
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
                    let name = get_diagnostic_path(d);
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
                crate::gostd::slices::sort_func(&mut related_infos, compare_diagnostics);
                related_infos.dedup_by(|b, a| equal_diagnostics(a, b));
            }
            d.set_related_info(related_infos);
        }
        result.push(d);
        i += n;
    }
    result
}

// Go: compiler/program.go:1727 LineCount
pub fn line_count() -> i32 {
    let mut count = 0;
    for file in prog().source_files() {
        count += get_ecma_line_starts(file.root).len() as i32;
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
pub fn symbol_count() -> i32 {
    let mut count: u32 = 0;
    for file in prog().source_files() {
        count += file
            .file_bind
            .get()
            .map_or(0, |data| data.symbol_count as u32);
    }
    for value in for_each_checker_parallel(|_, c| c.symbol_count) {
        count = count.wrapping_add(value);
    }
    count as i32
}

// Go: compiler/program.go:1756 TypeCount
pub fn type_count() -> i32 {
    let mut val: u32 = 0;
    for value in for_each_checker_parallel(|_, c| c.type_count) {
        val = val.wrapping_add(value);
    }
    val as i32
}

// Go: compiler/program.go:1764 InstantiationCount
pub fn instantiation_count() -> i32 {
    let mut val: u32 = 0;
    for value in for_each_checker_parallel(|_, c| c.total_instantiation_count) {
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

    let options = &prog().options;
    let mut all_diagnostics = get_config_file_parsing_diagnostics();
    let config_file_parsing_diagnostics_length = all_diagnostics.len();

    // #4712
    let mut syntactic_diagnostics = Vec::new();
    append_diagnostics_for_all_files(
        files,
        &mut syntactic_diagnostics,
        &mut get_syntactic_diagnostics,
    );
    // PORT: with syntactic diagnostics, Go also reports the content mapper
    // diagnostics here (#4712); DEL-001 deleted the content mappers.
    all_diagnostics.extend(syntactic_diagnostics);

    // If we didn't have any syntactic errors, then also try getting the program (options),
    // global and semantic errors.
    if all_diagnostics.len() == config_file_parsing_diagnostics_length {
        all_diagnostics.extend(get_program_diagnostics());

        // Do binding early so we can track the time.
        append_diagnostics_for_all_files(files, &mut Vec::new(), get_bind_diagnostics);

        if options.list_files_only.is_false_or_unknown() {
            all_diagnostics.extend(get_global_diagnostics());

            if all_diagnostics.len() == config_file_parsing_diagnostics_length {
                append_diagnostics_for_all_files(
                    files,
                    &mut all_diagnostics,
                    get_semantic_diagnostics,
                );
                if is_compiler_program {
                    // Incremental programs cache checking globals with file diagnostics;
                    // a late sweep would also collect incidental signature-generation globals.
                    all_diagnostics.extend(get_global_diagnostics());
                }
            }
        }
    }
    all_diagnostics
}

// Go: compiler/program.go:2417 plainJSErrors
// PORT: built on each call from the generated message statics (a static set
// cannot read them at compile time). It is only used for plain JS files.
fn is_plain_js_error(code: i32) -> bool {
    let messages: [&'static crate::diagnostics::Message; 98] = [
        // binder errors
        diag::Cannot_redeclare_block_scoped_variable_0,
        diag::A_module_cannot_have_multiple_default_exports,
        diag::Another_export_default_is_here,
        diag::The_first_export_default_is_here,
        diag::Identifier_expected_0_is_a_reserved_word_at_the_top_level_of_a_module,
        diag::Identifier_expected_0_is_a_reserved_word_in_strict_mode_Modules_are_automatically_in_strict_mode,
        diag::Identifier_expected_0_is_a_reserved_word_that_cannot_be_used_here,
        diag::X_constructor_is_a_reserved_word,
        diag::X_delete_cannot_be_called_on_an_identifier_in_strict_mode,
        diag::Code_contained_in_a_class_is_evaluated_in_JavaScript_s_strict_mode_which_does_not_allow_this_use_of_0_For_more_information_see_https_Colon_Slash_Slashdeveloper_mozilla_org_Slashen_US_Slashdocs_SlashWeb_SlashJavaScript_SlashReference_SlashStrict_mode,
        diag::Invalid_use_of_0_Modules_are_automatically_in_strict_mode,
        diag::Invalid_use_of_0_in_strict_mode,
        diag::A_label_is_not_allowed_here,
        diag::X_with_statements_are_not_allowed_in_strict_mode,
        // grammar errors
        diag::A_break_statement_can_only_be_used_within_an_enclosing_iteration_or_switch_statement,
        diag::A_break_statement_can_only_jump_to_a_label_of_an_enclosing_statement,
        diag::A_class_declaration_without_the_default_modifier_must_have_a_name,
        diag::A_class_member_cannot_have_the_0_keyword,
        diag::A_comma_expression_is_not_allowed_in_a_computed_property_name,
        diag::A_continue_statement_can_only_be_used_within_an_enclosing_iteration_statement,
        diag::A_continue_statement_can_only_jump_to_a_label_of_an_enclosing_iteration_statement,
        diag::A_default_clause_cannot_appear_more_than_once_in_a_switch_statement,
        diag::A_default_export_must_be_at_the_top_level_of_a_file_or_module_declaration,
        // ts#64640
        diag::A_deferred_import_must_specify_a_namespace_binding,
        diag::A_definite_assignment_assertion_is_not_permitted_in_this_context,
        diag::A_destructuring_declaration_must_have_an_initializer,
        diag::A_get_accessor_cannot_have_parameters,
        diag::A_rest_element_cannot_contain_a_binding_pattern,
        diag::A_rest_element_cannot_have_a_property_name,
        diag::A_rest_element_cannot_have_an_initializer,
        diag::A_rest_element_must_be_last_in_a_destructuring_pattern,
        diag::A_rest_parameter_cannot_have_an_initializer,
        diag::A_rest_parameter_must_be_last_in_a_parameter_list,
        diag::A_rest_parameter_or_binding_pattern_may_not_have_a_trailing_comma,
        diag::A_return_statement_cannot_be_used_inside_a_class_static_block,
        diag::A_set_accessor_cannot_have_rest_parameter,
        diag::A_set_accessor_must_have_exactly_one_parameter,
        // ts#63915
        diag::A_source_phase_import_must_specify_a_local_binding,
        diag::An_export_declaration_can_only_be_used_at_the_top_level_of_a_module,
        diag::An_export_declaration_cannot_have_modifiers,
        diag::An_import_declaration_can_only_be_used_at_the_top_level_of_a_module,
        diag::An_import_declaration_cannot_have_modifiers,
        diag::An_object_member_cannot_be_declared_optional,
        diag::Argument_of_dynamic_import_cannot_be_spread_element,
        diag::Cannot_assign_to_private_method_0_Private_methods_are_not_writable,
        diag::Cannot_redeclare_identifier_0_in_catch_clause,
        diag::Catch_clause_variable_cannot_have_an_initializer,
        diag::Class_decorators_can_t_be_used_with_static_private_identifier_Consider_removing_the_experimental_decorator,
        diag::Classes_can_only_extend_a_single_class,
        diag::Classes_may_not_have_a_field_named_constructor,
        diag::Did_you_mean_to_use_a_Colon_An_can_only_follow_a_property_name_when_the_containing_object_literal_is_part_of_a_destructuring_pattern,
        diag::Duplicate_label_0,
        diag::Dynamic_imports_can_only_accept_a_module_specifier_and_an_optional_set_of_attributes_as_arguments,
        diag::X_for_await_loops_cannot_be_used_inside_a_class_static_block,
        diag::JSX_attributes_must_only_be_assigned_a_non_empty_expression,
        diag::JSX_elements_cannot_have_multiple_attributes_with_the_same_name,
        diag::JSX_expressions_may_not_use_the_comma_operator_Did_you_mean_to_write_an_array,
        diag::JSX_property_access_expressions_cannot_include_JSX_namespace_names,
        diag::Jump_target_cannot_cross_function_boundary,
        diag::Line_terminator_not_permitted_before_arrow,
        diag::Modifiers_cannot_appear_here,
        // ts#63915
        diag::Named_and_namespace_imports_are_not_allowed_in_a_source_phase_import,
        diag::Only_a_single_variable_declaration_is_allowed_in_a_for_in_statement,
        diag::Only_a_single_variable_declaration_is_allowed_in_a_for_of_statement,
        // ts#63915
        diag::Optional_chaining_cannot_be_used_with_import_source,
        diag::Private_identifiers_are_not_allowed_outside_class_bodies,
        diag::Private_identifiers_are_only_allowed_in_class_bodies_and_may_only_be_used_as_part_of_a_class_member_declaration_property_access_or_on_the_left_hand_side_of_an_in_expression,
        diag::Property_0_is_not_accessible_outside_class_1_because_it_has_a_private_identifier,
        // ts#63915
        diag::Source_phase_imports_are_not_allowed_on_statements_that_compile_to_CommonJS_require_calls,
        // ts#63915
        diag::Source_phase_imports_are_only_supported_when_the_module_option_is_set_to_esnext_nodenext_or_preserve,
        diag::Tagged_template_expressions_are_not_permitted_in_an_optional_chain,
        diag::The_left_hand_side_of_a_for_of_statement_may_not_be_async,
        diag::The_variable_declaration_of_a_for_in_statement_cannot_have_an_initializer,
        diag::The_variable_declaration_of_a_for_of_statement_cannot_have_an_initializer,
        diag::Trailing_comma_not_allowed,
        diag::Variable_declaration_list_cannot_be_empty,
        diag::X_0_and_1_operations_cannot_be_mixed_without_parentheses,
        diag::X_0_expected,
        // ts#63915
        diag::X_0_is_not_a_valid_meta_property_for_keyword_import_Did_you_mean_meta_defer_or_source,
        diag::X_0_is_not_a_valid_meta_property_for_keyword_1_Did_you_mean_2,
        diag::X_0_list_cannot_be_empty,
        diag::X_0_modifier_already_seen,
        diag::X_0_modifier_cannot_appear_on_a_constructor_declaration,
        diag::X_0_modifier_cannot_appear_on_a_module_or_namespace_element,
        diag::X_0_modifier_cannot_appear_on_a_parameter,
        diag::X_0_modifier_cannot_appear_on_class_elements_of_this_kind,
        diag::X_0_modifier_cannot_be_used_here,
        diag::X_0_modifier_must_precede_1_modifier,
        diag::X_0_declarations_can_only_be_declared_inside_a_block,
        diag::X_0_declarations_must_be_initialized,
        diag::X_extends_clause_already_seen,
        diag::X_let_is_not_allowed_to_be_used_as_a_name_in_let_or_const_declarations,
        diag::Class_constructor_may_not_be_a_generator,
        diag::Class_constructor_may_not_be_an_accessor,
        diag::X_await_expressions_are_only_allowed_within_async_functions_and_at_the_top_levels_of_modules,
        diag::X_await_using_statements_are_only_allowed_within_async_functions_and_at_the_top_levels_of_modules,
        diag::Private_field_0_must_be_declared_in_an_enclosing_class,
        // Type errors
        diag::This_condition_will_always_return_0_since_JavaScript_compares_objects_by_reference_not_value,
    ];
    messages.iter().any(|m| m.code() as i32 == code)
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
pub fn format_diagnostic(diagnostic: &Diagnostic) -> String {
    let mut output = String::new();
    if diagnostic.file.is_some() {
        let (line, character) =
            get_ecma_line_and_utf16_character_of_position(diagnostic.file, diagnostic.pos);
        let file_name = &source_file_info(diagnostic.file).file_name;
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
pub fn write_format_diagnostics(output: &mut String, diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        output.push_str(&format_diagnostic(diagnostic));
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:366 WriteFlattenedDiagnosticMessage
// PORT: this writer has no Go `FormattingOptions`, so the locale is
// Go `locale.Default` and the text is English (see execute/tsc/diagnostics.rs
// `write_format_diagnostic`).
fn write_flattened_diagnostic_message(writer: &mut String, diagnostic: &Diagnostic, newline: &str) {
    writer.push_str(&diagnostic.localize(&crate::locale::DEFAULT));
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
    writer.push_str(&chain.localize(&crate::locale::DEFAULT));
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
        use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
        fn reference(mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
            crate::gostd::slices::sort_func(&mut diagnostics, compare_diagnostics);
            let mut result = Vec::new();
            let mut i = 0;
            while i < diagnostics.len() {
                let d = &diagnostics[i];
                let mut n = 1;
                while i + n < diagnostics.len()
                    && equal_diagnostics_no_related_info(d, &diagnostics[i + n])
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
                        crate::gostd::slices::sort_func(&mut related, compare_diagnostics);
                        related.dedup_by(|b, a| equal_diagnostics(a, b));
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
            parse_source_file(&opts, "let a = 1;\n", ScriptKind::TS).root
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
        let expected = reference(diagnostics.clone());
        let got = sort_and_deduplicate_diagnostics(diagnostics);
        assert!(expected.len() < 1000, "the list has duplicates to merge");
        assert!(
            expected.iter().any(|d| d.related_information.len() > 2),
            "some merges join related information"
        );
        let text = |list: &[Diagnostic]| list.iter().map(|d| format!("{d:?}")).collect::<Vec<_>>();
        assert_eq!(text(&got), text(&expected));
        assert!(sort_and_deduplicate_diagnostics(Vec::new()).is_empty());
    }

    // Options that differ only in the `paths` order are different values:
    // each program keeps its own order.
    #[test]
    fn interned_options_keep_the_paths_order() {
        let with_paths = |keys: [&str; 2]| CompilerOptions {
            config_file_path: "/interned_options_keep_the_paths_order/tsconfig.json".into(),
            paths: Some(
                keys.iter()
                    .map(|&key| (key.to_string(), Some(vec![format!("./{key}")])))
                    .collect(),
            ),
            ..CompilerOptions::default()
        };
        let a = with_paths(["a/*", "*"]);
        let b = with_paths(["*", "a/*"]);
        assert_eq!(a, b, "the derived == ignores the order");
        assert!(!a.deep_equal(&b));
        assert!(a.deep_equal(&a.clone()));

        let interned_a = intern_compiler_options(&a);
        let interned_b = intern_compiler_options(&b);
        assert!(!std::ptr::eq(interned_a, interned_b));
        let keys = |options: &CompilerOptions| {
            options
                .paths
                .as_ref()
                .unwrap()
                .keys()
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(interned_a), ["a/*", "*"]);
        assert_eq!(keys(interned_b), ["*", "a/*"]);
        let again = intern_compiler_options(&b.clone());
        assert!(std::ptr::eq(again, interned_b));

        // The watch mode config check (Go `reflect.DeepEqual`) sees it too.
        use crate::frontend::tsoptions::parsed_options::ParsedOptions;
        let parsed = |options: CompilerOptions| ParsedOptions {
            compiler_options: std::rc::Rc::new(options),
            ..ParsedOptions::default()
        };
        assert!(parsed(a.clone()) != parsed(b));
        assert!(parsed(a.clone()) == parsed(a));
    }

    // Go: compiler/emitter.go:518-537 sourceFileMayBeEmitted: the JSON file part. No Go test covers this part. The
    // expected values come from Go at pin B (16c25522e123): the same calls in
    // a Go test, and for the cases marked "oracle" also a `noEmit`
    // incremental tsgo run, where a JSON file that Go may emit is in
    // `affectedFilesPendingEmit`. ts#64159 changed three of them (marked
    // "pin 3e9236361fa9"): the same calls in a followups79 Go probe at that
    // pin (`TestFollowups79ProbeD`).
    #[test]
    fn json_file_may_be_emitted_matches_go() {
        // (file, outDir, rootDir, config file path, may be emitted)
        let cases = [
            // No outDir.
            ("/proj/src/data.json", "", "/proj/src", "", false),
            // No rootDir and no config file: the common directory is unknown.
            ("/proj/src/data.json", "/proj/dist", "", "", true),
            // oracle: under rootDir.
            ("/proj/src/data.json", "/proj/dist", "/proj/src", "", true),
            // oracle: outside rootDir, the output path is the file itself.
            ("/proj/data.json", "/proj/dist", "/proj/src", "", false),
            // pin 3e9236361fa9: outDir is rootDir, so the output path is the
            // file itself (pin B: true).
            ("/proj/src/data.json", "/proj/src", "/proj/src", "", false),
            // pin 3e9236361fa9: outDir is the config file directory (pin B:
            // true).
            (
                "/proj/src/data.json",
                "/proj",
                "",
                "/proj/tsconfig.json",
                false,
            ),
            // pin 3e9236361fa9: the path starts with rootDir, but not at a
            // separator, so it is outside rootDir (pin B: true).
            (
                "/proj/src-data/data.json",
                "/proj/dist",
                "/proj/src",
                "",
                false,
            ),
            // A root keeps its separator.
            ("/data.json", "/", "/", "", false),
        ];
        for (file, out_dir, root_dir, config_file_path, expected) in cases {
            let options = CompilerOptions {
                out_dir: out_dir.to_string(),
                root_dir: root_dir.to_string(),
                config_file_path: config_file_path.to_string(),
                ..Default::default()
            };
            assert_eq!(
                json_file_may_be_emitted(file, &options, "/proj", true),
                expected,
                "{file} outDir {out_dir:?} rootDir {root_dir:?} config {config_file_path:?}"
            );
        }
    }

    // followups63 (R214 reviewer item 2): the binder names a pattern
    // ambient module with import attributes after the node id of the
    // attributes (Go binder.go:311 getDeclarationName, `ast.GetNodeId`). The
    // bind thread that lost such an id went with the threads (DEL-006); the
    // bind gives the ids on the loading thread.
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
            let program = try_load_version(&config.to_string_lossy(), |_| {})
                .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let scope = crate::core::enter_program(Some(program));
            bind_all();
            let symbols = bound_symbols();
            let names = program
                .source_files()
                .flat_map(|file| {
                    symbols
                        .iter(file.root.locals())
                        .map(|(name, _)| name.to_string())
                        .collect::<Vec<_>>()
                })
                .collect();
            drop(symbols);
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
    // on the loading thread and owns the synthetic nodes and synthetic flow
    // nodes that it makes (`program_checker`); the release frees them, and
    // the entries of the thread stay. A type predicate inferred from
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
        std::fs::write(dir.join("a.ts"), text).unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [], "strict": true }, "files": ["a.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        std::thread::spawn(move || {
            let program = try_load_version(&config.to_string_lossy(), |_| {})
                .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            assert!(is_releasable(program), "a program version can be released");
            // Made with no current program: an entry of the thread.
            let kept = crate::ast::NodeFactory::new().new_identifier("kept");
            let (slots, flows) = (
                crate::ast::synthetic_live_slot_count(),
                crate::checker::live_synthetic_flow_count(),
            );
            let scope = crate::core::enter_program(Some(program));
            let messages: usize = program
                .source_files()
                .map(|file| get_semantic_diagnostics(file.root).len())
                .sum();
            drop(scope);
            assert!(messages > 0, "the check reports the object literals");
            let checked = crate::ast::synthetic_live_slot_count();
            assert!(checked > slots, "the check made synthetic nodes");
            assert!(
                crate::checker::live_synthetic_flow_count() > flows,
                "the check made synthetic flow nodes"
            );
            release_program(program);
            // The entries that the arena gives the thread stay: aliases of
            // static parsed nodes and node slices (`ast/synthetic.rs`
            // "Owners").
            let released = crate::ast::synthetic_live_slot_count();
            assert!(
                released < checked,
                "the release frees the checker's nodes: {slots}, {checked}, {released}"
            );
            assert_eq!(crate::checker::live_synthetic_flow_count(), flows);
            assert_eq!(kept.text(), "kept", "the thread keeps its own entries");
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // DEL-006: the program of a one-program process (leaked tables) is
    // never released, so its checker opens no owner (`is_releasable`).
    #[test]
    fn a_one_program_process_program_is_not_releasable() {
        let shell = |one_program: bool| -> &'static GoProgram {
            let program: &'static GoProgram = Box::leak(Box::new(GoProgram {
                id: crate::core::next_program_id(),
                options: intern_compiler_options(&CompilerOptions::default()),
                state: OnceLock::new(),
            }));
            let state = ProgramState {
                cwd: "/",
                use_case_sensitive_file_names: true,
                common_source_directory: None,
                tables: TablesSlot::new(
                    VersionTables::new(Vec::new(), std::iter::empty()),
                    one_program,
                ),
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
                let program = try_load_version(&config.to_string_lossy(), |_| {})
                    .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
                let scope = crate::core::enter_program(Some(program));
                let start = next_ids().1;
                bind_all();
                let symbols = bound_symbols();
                let classes: Vec<Vec<(String, u64)>> = program
                    .source_files()
                    .map(|file| {
                        let bind = file.file_bind.get().expect("file is bound");
                        bind.private_name_classes
                            .iter()
                            .map(|class| {
                                let id = crate::ast::get_symbol_id(&symbols, class.symbol());
                                (class.name().text().to_string(), id - start)
                            })
                            .collect()
                    })
                    .collect();
                let messages: Vec<String> = program
                    .source_files()
                    .flat_map(|file| get_semantic_diagnostics(file.root))
                    .map(|d| format_diagnostic(&d))
                    .collect();
                drop(symbols);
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
            let program = try_load_version(&config.to_string_lossy(), |_| {})
                .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
            let scope = crate::core::enter_program(Some(program));
            let start = next_ids().1;
            bind_all();
            let messages: Vec<String> = program
                .source_files()
                .flat_map(|file| get_semantic_diagnostics(file.root))
                .filter(|d| d.code() == 2783)
                .map(|d| format_diagnostic(&d))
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

    #[test]
    fn json_file_may_be_emitted_case_insensitive() {
        let options = CompilerOptions {
            out_dir: "/proj/dist".to_string(),
            root_dir: "/proj/SRC".to_string(),
            ..Default::default()
        };
        assert!(json_file_may_be_emitted(
            "/proj/src/data.json",
            &options,
            "/proj",
            false
        ));
        assert!(!json_file_may_be_emitted(
            "/proj/src/data.json",
            &options,
            "/proj",
            true
        ));
    }

    // Go `getAdditionalJSSyntacticDiagnostics` reports only decorated
    // parameters: class and member decorators give none, and a decorated
    // `this` parameter gives none (its facts are only
    // `SUBTREE_CONTAINS_TYPESCRIPT`, ast.go `ParameterDeclaration`). The
    // parse mark of decorated parameters went with the early bind (DEL-006).
    #[test]
    fn only_decorated_parameters_give_additional_js_diagnostics() {
        use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
        // (text, the additional diagnostics)
        const CASES: [(&str, usize); 6] = [
            ("export class B { m(@d x) {} }\n", 1),
            ("export class B { constructor(@d x, @e y) {} }\n", 2),
            (
                "export function f(@d x) { return function (@e y) { return x + y; }; }\n",
                2,
            ),
            ("export function f(@d this) {}\n", 0),
            ("@d export class B { @d m(x) {} @d accessor y = 1; }\n", 0),
            ("export function f(x) { return (y) => x + y; }\n", 0),
        ];
        let options = CompilerOptions::default();
        for (text, count) in CASES {
            let opts = SourceFileParseOptions {
                file_name: "/a.js".to_string(),
                ..Default::default()
            };
            let parsed = parse_source_file(&opts, text, ScriptKind::JS);
            let found = get_additional_js_syntactic_diagnostics(parsed.root, &options);
            assert_eq!(found.len(), count, "{text}");
        }
    }
}
