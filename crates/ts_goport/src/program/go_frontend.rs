//! The goport program loader: the Go program loader (`compiler.NewProgram`:
//! scanner, parser, module resolution, file order) and the `GoProgram` built
//! from its node stores.
//!
//! Go: execute/tsc.go:307 (host), tsc.go:321 (program).

use super::*;
use crate::ast::store::{
    file_store_file_name, file_store_parser_flags, publish_file_stores, unpublished_file_ids,
};
use crate::diagnostics::Message;
use crate::frontend::bundled;
use crate::frontend::compiler::{
    NewProgram, ProgramInput, ProgramOptions, TraceFn, new_cached_fs_compiler_host, new_program,
    with_loader_state_forgotten,
};
use crate::frontend::parser::{ParsedSourceFile, SourceFileParseOptions};
use crate::frontend::tspath;
use crate::frontend::tspath::Path as GoPath;
use crate::frontend::vfs::{Fs, osvfs_fs};
use rustc_hash::FxHashSet;
use std::rc::Rc;

/// Thread-safe copies of the Go frontend data that checker code reads.
/// Built once on the loading thread, before any checker exists.
// PORT: Go shares the frontend program between checker goroutines. The
// Rust frontend uses `Rc` and `RefCell`, so the values the checker asks for
// are copied here instead. The module resolutions are the exception: the
// frontend keeps them behind `Arc`, so they are shared.
pub(super) struct GoSharedState {
    /// Go `processedFiles.resolvedModules`: the frontend map itself.
    // PERF: no copy. A lookup borrows the specifier text
    // (`ModeAwareKey`).
    resolved_modules: Arc<FrontendResolutions>,
    /// Go include processor diagnostics of each program file, by file index.
    /// Go builds them at the first read (`includeProcessor.getDiagnostics`).
    /// The loading thread builds them at such a read, or after the bind that
    /// comes before any checker read (`fill_include_diagnostics`).
    include_diagnostics: OnceLock<FxHashMap<usize, Vec<Diagnostic>>>,
    /// The frontend `IncludeProcessor::diagnostics_read`: set where Go builds
    /// the include processor diagnostics (`get_include_processor_diagnostics`).
    include_diagnostics_read: Arc<std::sync::atomic::AtomicBool>,
    /// Go `processedFiles.redirectTargetsMap`, by path.
    redirect_targets: FxHashMap<String, Vec<String>>,
    /// `ProgramInput::library`.
    library: Vec<String>,
    /// Go `GetSourceFileFromReference` of each preserved `/// <reference
    /// path>` of a program file, by file index and reference file name.
    references: FxHashMap<(usize, String), Node>,
    /// Go `Program.knownSymlinks`: set on first use (`known_symlinks`).
    known_symlinks: OnceLock<Arc<crate::modulespecifiers::symlinks::KnownSymlinks>>,
    /// Go `processedFiles.sourceFilesFoundSearchingNodeModules`, by path.
    source_files_found_searching_node_modules: FxHashSet<String>,
    /// True for a version that `try_load_version_checked` made: its include
    /// processor diagnostics are checked against the frontend collection when
    /// they are built (`fill_include_diagnostics`).
    check_include_diagnostics: bool,
}

/// `GoSharedState::resolved_modules`.
type FrontendResolutions =
    FxHashMap<GoPath, crate::frontend::module::ModeAwareCache<Arc<ResolvedModule>>>;

thread_local! {
    /// Go `SourceFile.jsdocCache` entries added by lazy JSDoc parses on this
    /// thread. PORT: the parsed file is shared and read only, so the lazy
    /// entries live here. The slices are leaked to give `NodeSlice` a static
    /// borrow. The parsed nodes are synthetic nodes of this thread. The entries of a
    /// dead file version go, and so do its JSDoc nodes (a file scope,
    /// `resolve_lazy_js_doc`).
    static LAZY_JSDOC: RefCell<PerFileMap<&'static [Node]>> = const { RefCell::new(PerFileMap::new()) };
    /// The file system of a program with no frontend program on this
    /// thread (Go `host.FS()` without the cache; the program's
    /// `HostFsCache` caches its answers).
    static OS_FS: Rc<dyn Fs> = bundled::wrap_fs(osvfs_fs());
}

/// `try_load_version` (program.rs): `check_include_diagnostics` checks the
/// include processor diagnostics of the new version.
pub(super) fn try_load_version(
    ast: &'static Ast,
    input: ProgramInput,
    check_include_diagnostics: bool,
) -> Result<&'static GoProgram, String> {
    // A new version parses with no current program, like the first load.
    let _scope = crate::core::enter_program(None);
    let cwd = current_directory()?;
    let opts = program_options_of(input, &cwd);
    let np = Rc::new(new_program(ast, opts));
    build_program(ast, &np, Entry::Version, cwd, check_include_diagnostics)
}

// Go: compiler/program.go:2343 GetSymlinkCache (`get_go_symlink_cache`)
// PORT: Go builds the cache on first use. The port builds it from the
// frontend program of the loading thread, and keeps a copy in the
// program's shared state, where the checker reads it. None for a program
// with no frontend program on this thread.
pub(super) fn known_symlinks() -> Option<Arc<crate::modulespecifiers::symlinks::KnownSymlinks>> {
    if let Some(built) = with_go(GoSharedState::built_known_symlinks) {
        return Some(built);
    }
    let id = prog().id;
    let frontend = FRONTENDS.with(|frontends| frontends.borrow().get(&id).cloned())?;
    // PORT: a Go first use after the project host is frozen
    // (project/compilerhost.go:57) makes no tracked calls. So when the
    // frontend has not built its value, the copy is built with the tracking
    // paused, and the frontend's own value is left for its first use.
    let copy = match frontend.symlink_cache_if_built() {
        Some(built) => Arc::new((*built).clone()),
        None => {
            let mut built = None;
            frontend
                .host()
                .without_fs_tracking(&mut || built = Some(frontend.build_symlink_cache()));
            Arc::new(built?)
        }
    };
    Some(with_go(|go| {
        Arc::clone(go.known_symlinks.get_or_init(|| copy))
    }))
}

/// `new_program_version` (program.rs).
pub(super) fn new_program_version(
    ast: &Ast,
    np: &Rc<NewProgram>,
) -> Result<&'static GoProgram, String> {
    // The files are built and published with no current program, like the
    // first load. `build_program` makes the new version current for its
    // state.
    let _scope = crate::core::enter_program(None);
    // The path keys of the frontend program are made against the host's
    // current directory, as the loader made them (`NewProgram::to_path`).
    build_program(
        ast,
        np,
        Entry::Version,
        np.host().get_current_directory(),
        false,
    )
}

/// Builds the include processor diagnostics of `p`, the current program,
/// where Go first reads them (`GetProgramDiagnostics`), or after the bind
/// that comes before any checker read (`program::program_checker`). Does
/// nothing when they are built.
pub(super) fn fill_include_diagnostics(ast: &Ast, p: &NewProgram) {
    let tables = state_of(prog()).tables;
    if let Some(go) = &tables.go {
        go.fill_include_diagnostics(ast, p, &tables.file_by_path);
    }
}

thread_local! {
    /// Source files that were parsed on this thread outside a program load
    /// (test fixtures) and are not published yet, by store id. A publish
    /// gives such a file its parser fields.
    static PARSED_UNPUBLISHED: RefCell<FxHashMap<usize, Rc<ParsedSourceFile>>> =
        RefCell::new(FxHashMap::default());
}

/// `note_parsed_source_file` (program.rs).
pub(super) fn note_parsed_source_file(ast: &Ast, file: &Rc<ParsedSourceFile>) {
    if !crate::ast::is_published(ast, file.store) {
        PARSED_UNPUBLISHED.with(|parsed| parsed.borrow_mut().insert(file.store, file.clone()));
    }
}

/// `publish_parsed_files` (program.rs).
pub(super) fn publish_parsed_files(ast: &Ast, cwd: &str) {
    let parsed = FxHashMap::default();
    let files = go_files_of_unpublished_stores(
        ast,
        &parsed,
        cwd,
        osvfs_fs().use_case_sensitive_file_names(),
    );
    publish_file_stores(ast, files);
}

// Go: ast/ast.go:2672 (*SourceFile).resolveJSDoc (slow path; the caller
// has checked the parser cache) and parser/jsdoc.go:19 parseJSDocForNode
/// The lazy JSDoc of `node` in published file `file`, whose info is
/// `info`. The result is cached in `LAZY_JSDOC`.
// PORT: as in Go, the parser inputs come from the file itself: Go
// `ParseOptions()` (the name, path and module indicator options of
// `info`), `ScriptKind` and `Text()` (the store text). So every file that
// a node handle can read parses its JSDoc, with or without a program: a
// file of the current program, of a program without a Go frontend, or of a
// released program version that only the parse cache keeps (editfuzz2
// P2-1, which reached `unported!` when no live program had the file).
pub(super) fn resolve_lazy_js_doc(
    ast: &'static Ast,
    file: Node,
    info: &SourceFileInfo,
    node: Node,
) -> &'static [Node] {
    if let Some(jsdocs) = cached_lazy_js_doc(node) {
        return jsdocs;
    }
    let parse_options = SourceFileParseOptions {
        file_name: info.file_name.clone(),
        path: GoPath(info.path.clone()),
        external_module_indicator_options: info.external_module_indicator_options,
    };
    let text = crate::ast::file_store_text(ast, file.file_index());
    // The cache outlives program versions and keeps the nodes as long as
    // `node` lives: they belong to its file version, or to the thread.
    let _file = crate::ast::enter_file_synthetic_owner(ast, node);
    let jsdocs: &'static [Node] = Box::leak(
        crate::frontend::parser::parse_js_doc_for_node(
            ast,
            &parse_options,
            &text,
            info.script_kind,
            node,
        )
        .into_boxed_slice(),
    );
    LAZY_JSDOC.with(|cache| cache.borrow_mut().write().insert(node, jsdocs));
    jsdocs
}

/// The entry that `resolve_lazy_js_doc` cached for `node` on this thread,
/// or `None`. It never parses (Go `EagerJSDoc` reads `jsdocCache`, which
/// holds such entries; `Node::eager_js_doc`).
pub(crate) fn cached_lazy_js_doc(node: Node) -> Option<&'static [Node]> {
    LAZY_JSDOC.with(|cache| cache.borrow().get(&node).copied())
}

// Go: compiler/program.go:146 FileExists (the Go frontend program)
// PORT: the loading thread asks the program host (with its cache). A
// program with no frontend program on this thread asks the program's cache
// (Go `cachedvfs.FS`, compiler/host.go:49), which asks the OS file system
// on a miss. Module specifier generation probes the same paths for many
// types (`tryGetAnyFileFromPath`): realworld3 lexical made 8.6M uncached
// stat calls, Go 8,768.
pub(super) fn file_exists(path: &str) -> bool {
    let id = prog().id;
    if let Some(go) = FRONTENDS.with(|frontends| frontends.borrow().get(&id).cloned()) {
        return go.file_exists(path);
    }
    super::with_tables(|tables| {
        tables
            .host_fs_cache
            .file_exists(path, || OS_FS.with(|fs| fs.file_exists(path)))
    })
}

/// The Go files of this thread's unpublished stores, in store id order
/// (`publish_file_stores`). `parsed` holds the program files by store id.
/// A store that is not a program file is a file parsed outside a program
/// load (`PARSED_UNPUBLISHED`), or a parse that the load dropped.
/// Each parse that gets its Go file here is kept for good.
fn go_files_of_unpublished_stores(
    ast: &Ast,
    parsed: &FxHashMap<usize, &Rc<ParsedSourceFile>>,
    cwd: &str,
    use_case_sensitive_file_names: bool,
) -> Vec<GoFile> {
    let outside = PARSED_UNPUBLISHED.with(|outside| std::mem::take(&mut *outside.borrow_mut()));
    // `files[i]` is the GoFile of store `unpublished_file_ids().start + i`.
    let stores = unpublished_file_ids();
    let mut files = Vec::with_capacity(stores.len());
    for store in stores {
        // PERF: the `SourceFileInfo` of a file borrows lists of the parse. A
        // published file is never freed, so its parse is kept for good,
        // whether a program or a test fixture made it. The frontend program
        // is freed with its last holder; this keeps only the parses.
        let file = parsed.get(&store).copied().or_else(|| outside.get(&store));
        let info = match file {
            Some(file) => {
                crate::ast::note_published_path(&file.path().0);
                let kept: &'static Rc<ParsedSourceFile> = Box::leak(Box::new(Rc::clone(file)));
                program_file_info(store, kept)
            }
            None => other_store_info(ast, store, cwd, use_case_sensitive_file_names),
        };
        // PORT: a store that is not a parsed source file is never bound or
        // checked, so its root is not read.
        let root = file.map_or(Node::NIL, |file| file.root);
        files.push(GoFile {
            root,
            parser_flags: file_store_parser_flags(ast, store),
            info,
            node_bind: OnceLock::new(),
            file_bind: OnceLock::new(),
            flow_nodes: OnceLock::new(),
        });
    }
    files
}

/// The process current directory, normalized. The error is Go's
/// `os.Getwd` text (`*os.SyscallError` "getwd: <errno text>").
fn current_directory() -> Result<String, String> {
    let cwd = crate::frontend::vfs::os_current_dir()
        .map_err(|e| format!("getwd: {}", crate::frontend::syscall::io_error_text(&e)))?;
    Ok(tspath::normalize_path(&cwd))
}

/// The compiler host of a load (tsc.go:293): the program options of `input`.
fn program_options_of(input: ProgramInput, cwd: &str) -> ProgramOptions {
    // Go: sys.FS() is bundled.WrapFS(osvfs.FS()).
    let fs = bundled::wrap_fs(osvfs_fs());
    // Go: tsc.go:307 NewCachedFSCompilerHost, tsc.go:321 NewProgram.
    // PORT: Go's last argument, the content mapper project (tsgo#4712), went
    // with the content mappers (DEL-001).
    let host = new_cached_fs_compiler_host(cwd, fs, &bundled::lib_path(), Some(trace_from_sys()));
    ProgramOptions {
        host,
        config: Rc::new(input),
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: None,
        skip_module_resolution: false,
    }
}

/// Go `compiler.NewProgram` for the options `opts`. It builds
/// the Go files and installs the program for the process. Call it once.
pub(super) fn install_new_program(
    ast: &'static Ast,
    opts: ProgramOptions,
) -> Result<&'static GoProgram, String> {
    let cwd = current_directory()?;
    // PERF: the program of a one-program process is never freed, so its
    // loader state is not freed either (`with_loader_state_forgotten`). The
    // forgotten clone keeps the program when `FRONTENDS` drops at process
    // exit, so the exit does not free it either.
    let new_program = Rc::new(with_loader_state_forgotten(|| new_program(ast, opts)));
    std::mem::forget(Rc::clone(&new_program));
    build_program(ast, &new_program, Entry::Only, cwd, false)
}

/// How `build_program` makes a program known.
enum Entry {
    /// The program of a one-program process (`core::set_prog`).
    Only,
    /// A program version of a multi-program process
    /// (`core::register_program_version`). The caller parses and builds it
    /// inside `core::enter_program(None)`.
    Version,
}

/// Builds the Go files of the stores that `np` parsed, publishes them and
/// makes the `GoProgram` of `np` with its state. `cwd` is the current
/// directory of the process. Each program loads its own files: `Err` when a
/// file of `np` is already published, so a host gave a parse of an earlier
/// program, or `np` already has a program.
fn build_program(
    ast: &Ast,
    np: &Rc<NewProgram>,
    entry: Entry,
    cwd: String,
    check_include_diagnostics: bool,
) -> Result<&'static GoProgram, String> {
    let use_case_sensitive_file_names = osvfs_fs().use_case_sensitive_file_names();
    let options = Arc::new(np.options().clone());
    let files = np.source_files();
    let unpublished = unpublished_file_ids();
    if let Some(file) = files.iter().find(|file| !unpublished.contains(&file.store)) {
        return Err(format!(
            "program file {} belongs to an earlier program",
            file.file_name()
        ));
    }

    // PERF: the publish keeps the parse of each new file, so each
    // `SourceFileInfo` can borrow its fields instead of copying them
    // (`go_files_of_unpublished_stores`).
    let parsed: FxHashMap<usize, &Rc<ParsedSourceFile>> =
        files.iter().map(|file| (file.store, file)).collect();
    let id = next_program_id();
    let publish = || {
        let go_files =
            go_files_of_unpublished_stores(ast, &parsed, &cwd, use_case_sensitive_file_names);
        FRONTENDS.with(|frontends| {
            assert!(
                frontends.borrow_mut().insert(id, Rc::clone(np)).is_none(),
                "program {id} already loaded"
            );
        });
        // The stores become read-only here, before the program is installed.
        publish_file_stores(ast, go_files);
        // A program file must be published as a source file. A parse that an
        // earlier publish did not know (see `note_parsed_source_file`) became a
        // store with no root there, and its bind would fail far from the cause.
        files.iter().for_each(|file| {
            assert!(
                crate::ast::go_file(ast, file.store).root.is_some(),
                "program file {} was published as a store that is not a source file",
                file.file_name()
            );
        });
    };
    // The per-file part of the tables is built with the publish of the Go
    // files (`TableParts::build`). Port only: Go has no tables.
    let parts = TableParts::build(np, publish);
    let program: &'static GoProgram = Box::leak(Box::new(GoProgram {
        id,
        options,
        state: OnceLock::new(),
    }));
    let one_program = match entry {
        Entry::Only => {
            set_prog(program);
            true
        }
        Entry::Version => {
            register_program_version(program);
            false
        }
    };
    // The tables are built with the program current, like the lazy Go
    // reads they replace.
    let _scope = (!one_program).then(|| crate::core::enter_program(Some(program)));
    let mut tables = tables_of(np, parts);
    if let Some(go) = tables.go.as_mut() {
        go.check_include_diagnostics = check_include_diagnostics;
    }
    let program_state = ProgramState {
        cwd: intern_program_str(&cwd),
        use_case_sensitive_file_names,
        tables: Box::leak(Box::new(tables)),
        one_program,
    };
    assert!(program.state.set(program_state).is_ok());
    Ok(program)
}

/// True in debug builds: a load checks what it builds against the frontend
/// program (`TableParts::build`, `fill_include_diagnostics`). A release
/// build checks a version that `try_load_version_checked` makes
/// (`GoSharedState::check_include_diagnostics`).
fn check_version_tables() -> bool {
    cfg!(debug_assertions)
}

/// The tables of `np` with its per-file part `parts`.
fn tables_of(np: &NewProgram, parts: TableParts) -> VersionTables {
    let TableParts {
        source_file_order,
        other_files,
        file_by_path,
        file_meta,
    } = parts;
    VersionTables {
        go: Some(GoSharedState::new(np)),
        ..VersionTables::from_parts(source_file_order, other_files, file_by_path, file_meta)
    }
}

/// The per-file part of `VersionTables`: the file ids in slot order, the
/// files that are not program files, the slot of each path and the program
/// fields of each file.
struct TableParts {
    source_file_order: Vec<usize>,
    other_files: Vec<usize>,
    file_by_path: FxHashMap<String, usize>,
    file_meta: Vec<FileProgramMeta>,
}

impl TableParts {
    /// The table parts of `np`, after `beside` runs; `beside` must not
    /// change the program. In build_program `beside` makes and publishes
    /// the Go files.
    fn build(np: &NewProgram, beside: impl FnOnce()) -> TableParts {
        let files = np.source_files();
        let source_file_order: Vec<usize> = files.iter().map(|file| file.store).collect();
        let paths: Vec<&GoPath> = files.iter().map(|file| file.path()).collect();
        let by_path_len = np.files_by_path().len();
        // Go: filesparser.go:480 `filesByPath[task.path] = packageIdFile`. A
        // package dedup redirect path maps to the first file with the same
        // package id, so `GetSourceFileByPath` finds that file. Every
        // program file path is in `files_by_path` too (`collect_files`
        // adds each file at its path), so the map has other paths only when
        // it has more entries than the program has files.
        let redirects: Vec<(&str, usize)> = if by_path_len > files.len() {
            np.files_by_path()
                .iter()
                .map(|(path, file)| (path.as_str(), file.store))
                .collect()
        } else {
            if check_version_tables() {
                assert!(
                    paths
                        .iter()
                        .all(|path| np.files_by_path().contains_key(*path)),
                    "a program file path is not in files_by_path"
                );
            }
            Vec::new()
        };
        let metas: &FxHashMap<GoPath, SourceFileMetaData> =
            &np.processed_files.source_file_meta_datas;
        let libs: FxHashSet<&str> = np
            .processed_files
            .lib_files
            .keys()
            .map(|path| path.as_str())
            .collect();
        let slots = || {
            let mut slots = SlotsBuilder::new(&source_file_order);
            let mut file_by_path = FxHashMap::with_capacity_and_hasher(
                by_path_len.max(paths.len()),
                Default::default(),
            );
            for (slot, path) in paths.iter().enumerate() {
                file_by_path.insert(path.0.clone(), slot);
            }
            // PERF: copies the path only when it adds an entry (`entry`
            // needs an owned key even when the path is already there).
            for &(path, store) in &redirects {
                if !file_by_path.contains_key(path) {
                    file_by_path.insert(path.to_string(), slots.slot_of(store));
                }
            }
            (file_by_path, slots.other_files)
        };
        // Go `SourceFile.Metadata` and `IsDefaultLibrary` of each file.
        let meta = || -> Vec<FileProgramMeta> {
            paths
                .iter()
                .map(|path| FileProgramMeta {
                    meta_data: metas.get(*path).cloned().unwrap_or_default(),
                    is_default_library: libs.contains(path.as_str()),
                })
                .collect()
        };
        beside();
        let (file_by_path, other_files) = slots();
        let file_meta = meta();
        TableParts {
            source_file_order,
            other_files,
            file_by_path,
            file_meta,
        }
    }
}

/// Go `getTraceFromSys` (tsc.go:280) with no testing hooks:
/// `tsc.GetTraceWithWriterFromSys` (tsc/emit.go:20) writes each localized
/// trace message and a newline to `sys.Writer()`, which is stdout.
// PORT: the write error is dropped, as Go's `fmt.Fprintln` result is. The
// writer was the command line's stdout (`execute::tsc::stdio::CliStdout`)
// until DEL-004 deleted the command line; it is std's stdout now.
fn trace_from_sys() -> TraceFn {
    Rc::new(|msg: &'static Message, args: Vec<String>| {
        let text = format_message(msg, &args);
        // PORT: `text` is in the port form (see
        // `scanner_util::GO_STRING_MARKER`); stdout gets its Go bytes.
        let _ = std::io::Write::write_all(
            &mut std::io::stdout().lock(),
            &go_string_bytes(&format!("{text}\n")),
        );
    })
}

/// `SourceFileInfo` of a program file, from the Go parser fields. The Go
/// program fields are in `VersionTables::file_meta`.
// PERF: the diagnostics and the JSDoc cache are the lists of the parse, which
// the publish keeps. The other lists stay copies:
// `source_file_parser_fields` (ast/synthetic.rs) copies them out as owned
// lists, and the frontend program still reads the parsed file.
fn program_file_info(store: usize, file: &'static ParsedSourceFile) -> SourceFileInfo {
    let late = LateSourceFileInfo {
        file_index: store,
        external_module_indicator: file.external_module_indicator,
        imports: file.imports.clone(),
        module_augmentations: file.module_augmentations.clone(),
        ambient_module_names: file.ambient_module_names.clone(),
        uses_uri_style_node_core_modules: file.uses_uri_style_node_core_modules,
        jsdoc_cache: &file.jsdoc_cache,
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
        diagnostics: &file.diagnostics,
        has_lazy_js_doc: file.has_lazy_js_doc,
        external_module_indicator_options: file.parse_options.external_module_indicator_options,
        // PERF (buildprog1): set when made, without a `OnceLock::set`.
        late: OnceLock::from(late),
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
    let info = SourceFileInfo {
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
        diagnostics: &[],
        has_lazy_js_doc: false,
        external_module_indicator_options: Default::default(),
        late: OnceLock::new(),
    };
    let late = LateSourceFileInfo {
        file_index: store,
        external_module_indicator: Node::NIL,
        imports: Vec::new(),
        module_augmentations: Vec::new(),
        ambient_module_names: Vec::new(),
        uses_uri_style_node_core_modules: Tristate::Unknown,
        jsdoc_cache: &EMPTY_JSDOC_CACHE,
    };
    assert!(info.late.set(late).is_ok());
    info
}

impl GoSharedState {
    /// Copies what the checker reads from the frontend program. The include
    /// processor diagnostics come later (`fill_include_diagnostics`).
    fn new(p: &NewProgram) -> Self {
        let program_files = p.source_files();
        let files = &p.processed_files;
        let resolved_modules = Arc::clone(&files.resolved_modules);
        let redirect_targets = files
            .redirect_targets_map
            .iter()
            .flat_map(|map| map.iter())
            .map(|(path, targets)| (path.0.clone(), targets.clone()))
            .collect();
        // Go: the declaration transformer asks only for preserved references
        // (transformers/declarations/transform.go:469).
        let references = program_files
            .iter()
            .flat_map(|file| {
                file.referenced_files
                    .iter()
                    .filter(|r| r.preserve)
                    .map(move |r| {
                        let target = p
                            .get_source_file_from_reference(file, r)
                            .map_or(Node::NIL, |target| target.root);
                        ((file.store, r.file_name.clone()), target)
                    })
            })
            .collect();
        // Go builds the symlink cache on first use (`known_symlinks`).
        let source_files_found_searching_node_modules = files
            .source_files_found_searching_node_modules
            .iter()
            .map(|path| path.0.clone())
            .collect();
        Self {
            resolved_modules,
            include_diagnostics: OnceLock::new(),
            include_diagnostics_read: Arc::clone(&p.include_processor.diagnostics_read),
            redirect_targets,
            library: p.opts.config.library.clone().unwrap_or_default(),
            references,
            known_symlinks: OnceLock::new(),
            source_files_found_searching_node_modules,
            check_include_diagnostics: false,
        }
    }

    /// The copy of Go `Program.GetSymlinkCache` when it is built
    /// (`known_symlinks`).
    fn built_known_symlinks(
        &self,
    ) -> Option<Arc<crate::modulespecifiers::symlinks::KnownSymlinks>> {
        self.known_symlinks.get().cloned()
    }

    // Go: compiler/program.go:199 GetRedirectTargets
    pub(super) fn get_redirect_targets(&self, path: &str) -> Vec<String> {
        self.redirect_targets.get(path).cloned().unwrap_or_default()
    }

    // Go: compiler/program.go:276 GetSourceFileFromReference (for the
    // preserved references of a program file)
    pub(super) fn get_source_file_from_reference(&self, origin: Node, r: &FileReference) -> Node {
        self.references
            .get(&(origin.file_index(), r.file_name.clone()))
            .copied()
            .expect("not a preserved reference of a program file")
    }

    // Go: compiler/program.go:649 GetResolvedModule
    // PERF: returns a borrow, and looks the name up as `&str`. A name has at
    // most one entry per mode, so the mode scan finds the Go map entry.
    pub(super) fn get_resolved_module(
        &self,
        ast: &Ast,
        file: Node,
        module_reference: &str,
        mode: ResolutionMode,
    ) -> Option<&Arc<ResolvedModule>> {
        let info = source_file_info(ast, file);
        let path = info.path.as_str();
        self.resolved_modules
            .get(path)?
            .get(&(module_reference, mode) as &dyn crate::frontend::module::ModeAwareKey)
    }

    // Go: compiler/program.go:669 GetResolvedModules (ranged over: every
    // resolution of every file)
    // PERF: borrows the program's own map, as Go returns `p.resolvedModules`
    // with no copy. The order is the map order; Go ranges over maps in a
    // random order.
    pub(super) fn resolved_modules(&self) -> impl Iterator<Item = &ResolvedModule> + '_ {
        self.resolved_modules
            .values()
            .flat_map(|cache| cache.values())
            .map(|resolved| &**resolved)
    }

    // Go: compiler/program.go:2237 IsSourceFileFromExternalLibrary
    pub(super) fn is_source_file_from_external_library(&self, path: &str) -> bool {
        self.source_files_found_searching_node_modules
            .contains(path)
    }

    // Go: compiler/program.go:869 GetIncludeProcessorDiagnostics (the
    // include processor part)
    // PORT: a read builds them. The checker reads them after they are
    // built (`fill_include_diagnostics`). The test
    // `include_diagnostics_are_built_before_the_checker_reads` pins it.
    pub(super) fn get_include_processor_diagnostics(
        &self,
        ast: &Ast,
        file: Node,
    ) -> Vec<Diagnostic> {
        // Go builds the collection here (`includeProcessor.getDiagnostics`).
        self.include_diagnostics_read
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if self.include_diagnostics.get().is_none()
            && let Some(p) = go_frontend()
        {
            self.fill_include_diagnostics(ast, &p, &state_of(prog()).tables.file_by_path);
        }
        self.include_diagnostics
            .get()
            .expect("include processor diagnostics read before they are built")
            .get(&file.file_index())
            .cloned()
            .unwrap_or_default()
    }

    /// True when the include processor diagnostics are built.
    #[cfg(test)]
    pub(super) fn include_diagnostics_built(&self) -> bool {
        self.include_diagnostics.get().is_some()
    }

    /// `program::library_includes`.
    pub(super) fn library_includes(&self, file_name: &str) -> bool {
        self.library.iter().any(|name| name == file_name)
    }

    /// Builds the include processor diagnostics of `p`, the frontend
    /// program of this state, once. `file_by_path` holds the slots of the
    /// program files (`VersionTables::file_by_path`).
    fn fill_include_diagnostics(
        &self,
        ast: &Ast,
        p: &NewProgram,
        file_by_path: &FxHashMap<String, usize>,
    ) {
        let mut built = false;
        self.include_diagnostics.get_or_init(|| {
            built = true;
            include_diagnostics_of(ast, p, file_by_path)
        });
        if built && (self.check_include_diagnostics || check_version_tables()) {
            self.assert_include_diagnostics(ast, p);
        }
    }

    /// Panics when the include processor diagnostics differ from those that
    /// Go `GetIncludeProcessorDiagnostics` reads for each program file of
    /// `p` (`include_diagnostics_of`).
    fn assert_include_diagnostics(&self, ast: &Ast, p: &NewProgram) {
        let collection = p.include_processor.get_diagnostics(ast, p);
        let each_file: FxHashMap<usize, Vec<Diagnostic>> = p
            .source_files()
            .iter()
            .filter_map(|file| {
                let diagnostics = collection
                    .borrow_mut()
                    .get_diagnostics_for_file(ast, file.root);
                (!diagnostics.is_empty()).then_some((file.store, diagnostics))
            })
            .collect();
        assert_same_include_diagnostics(
            self.include_diagnostics
                .get()
                .expect("include processor diagnostics are built"),
            &each_file,
        );
    }
}

/// Go `GetIncludeProcessorDiagnostics` (the include processor part) of each
/// program file of `p` that has any, by file id. `file_by_path` holds the
/// slots of the program files (`VersionTables::file_by_path`).
// PERF: reads the files that the collection has diagnostics for, not every
// program file (editfast1). The collection keys its lists by file name, and
// one program has one file name per path.
fn include_diagnostics_of(
    ast: &Ast,
    p: &NewProgram,
    file_by_path: &FxHashMap<String, usize>,
) -> FxHashMap<usize, Vec<Diagnostic>> {
    let files = p.source_files();
    let mut collection = p.include_processor.get_diagnostics(ast, p).borrow_mut();
    let names: Vec<&'static str> = collection.file_names().collect();
    names
        .into_iter()
        .filter_map(|name| {
            let file = files.get(*file_by_path.get(&p.to_path(name).0)?)?;
            (file.file_name() == name).then(|| {
                (
                    file.store,
                    collection.get_diagnostics_for_file_name(ast, name),
                )
            })
        })
        .collect()
}

/// Panics when two maps of include processor diagnostics by file id differ.
// PORT: `Diagnostic` has no `==`; the debug text holds every field.
fn assert_same_include_diagnostics(
    diagnostics: &FxHashMap<usize, Vec<Diagnostic>>,
    expected: &FxHashMap<usize, Vec<Diagnostic>>,
) {
    let text = |map: &FxHashMap<usize, Vec<Diagnostic>>| {
        let mut entries: Vec<_> = map
            .iter()
            .map(|(store, list)| (*store, format!("{list:?}")))
            .collect();
        entries.sort_unstable();
        entries
    };
    assert_eq!(
        text(diagnostics),
        text(expected),
        "include processor diagnostics"
    );
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A program whose `index.ts` imports two packages, each with its own
    /// copy of pkg@1.0.0: a package redirect group. The second copy's path
    /// is a redirect path, and the first copy is its target. `name` names
    /// the fixture dir. The caller enters the program scope.
    fn redirect_group_program(ast: &'static Ast, name: &str) -> NewProgram {
        let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pkg = r#"{"name":"pkg","version":"1.0.0","types":"index.d.ts"}"#;
        let files = [
            ("tsconfig.json", r#"{"compilerOptions":{"types":[]}}"#),
            (
                "index.ts",
                "import { a } from \"a\";\nimport { b } from \"b\";\nexport const x = a + b;\n",
            ),
            (
                "node_modules/a/package.json",
                r#"{"name":"a","types":"index.d.ts"}"#,
            ),
            (
                "node_modules/a/index.d.ts",
                "import { p } from \"pkg\";\nexport declare const a: typeof p;\n",
            ),
            ("node_modules/a/node_modules/pkg/package.json", pkg),
            (
                "node_modules/a/node_modules/pkg/index.d.ts",
                "export declare const p: number;\n",
            ),
            (
                "node_modules/b/package.json",
                r#"{"name":"b","types":"index.d.ts"}"#,
            ),
            (
                "node_modules/b/index.d.ts",
                "import { p } from \"pkg\";\nexport declare const b: typeof p;\n",
            ),
            ("node_modules/b/node_modules/pkg/package.json", pkg),
            (
                "node_modules/b/node_modules/pkg/index.d.ts",
                "export declare const p: number;\n",
            ),
        ];
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let config = format!("{}/tsconfig.json", dir.to_string_lossy().replace('\\', "/"));
        let opts = program_options_of(
            crate::frontend::compiler::test_config::input_of(&config),
            &current_directory().unwrap(),
        );
        let np = new_program(ast, opts);
        let _ = std::fs::remove_dir_all(&dir);
        np
    }

    /// A project in a new dir under the system temp dir: `index.ts`
    /// imports `pkg`, and `node_modules/pkg` is a symlink to `real/pkg`, so
    /// the resolution goes through the symlink. Returns the dir with `/`
    /// separators. `name` names the dir.
    #[cfg(unix)]
    fn symlinked_package_project(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = [
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"types":[]},"files":["index.ts"]}"#,
            ),
            (
                "index.ts",
                "import { p } from \"pkg\";\nexport const x = p;\n",
            ),
            (
                "real/pkg/package.json",
                r#"{"name":"pkg","types":"index.d.ts"}"#,
            ),
            ("real/pkg/index.d.ts", "export declare const p: number;\n"),
        ];
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir_all(dir.join("node_modules")).unwrap();
        std::os::unix::fs::symlink("../real/pkg", dir.join("node_modules/pkg")).unwrap();
        dir.to_string_lossy().replace('\\', "/")
    }

    /// The frontend program of `version` on this thread.
    fn frontend_of(version: &GoProgram) -> Rc<NewProgram> {
        FRONTENDS
            .with(|frontends| frontends.borrow().get(&version.id).cloned())
            .expect("a version loaded on this thread")
    }

    // progtables1: Go builds the symlink cache on first use
    // (program.go:2330 GetSymlinkCache, a `lazyValue`). A load does not
    // build it. Every read gives the same copy.
    #[cfg(unix)]
    #[test]
    fn symlink_cache_is_built_on_first_use() {
        let ast = Ast::registry();
        let dir = symlinked_package_project("goport-lazy-symlinks");
        let program = crate::program::try_load_version(
            ast,
            crate::frontend::compiler::test_config::input_of(&format!("{dir}/tsconfig.json")),
        )
        .unwrap_or_else(|e| panic!("cannot load {dir}: {e}"));
        let frontend = frontend_of(program);
        assert!(
            frontend.known_symlinks.get().is_none(),
            "the load built the symlink cache"
        );
        let (first, built) = {
            let _scope = crate::core::enter_program(Some(program));
            let first = crate::program::get_go_symlink_cache().expect("a Go frontend program");
            let built = crate::program::get_go_symlink_cache().expect("a Go frontend program");
            (first, built)
        };
        assert!(Arc::ptr_eq(&first, &built), "two copies of the cache");
        let directories = |symlinks: &crate::modulespecifiers::symlinks::KnownSymlinks| {
            symlinks.directories().keys().cloned().collect::<Vec<_>>()
        };
        assert_eq!(
            directories(&built),
            directories(&frontend.get_symlink_cache())
        );
        assert!(
            directories(&built)
                .iter()
                .any(|path| path.0.ends_with("/node_modules/pkg/")),
            "node_modules/pkg is not a known symlink"
        );
        drop(frontend);
        crate::program::release_program(program);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // syscut1: the cache finds the symlink of a runtime dependency that
    // nothing imports (`dep`, found only by `ResolvePackageDirectory`,
    // program.go:2367) as the frontend does. The seed of the cache for
    // another thread went with the threads (DEL-006).
    #[cfg(unix)]
    #[test]
    fn symlink_cache_finds_runtime_dependencies() {
        let ast = Ast::registry();
        let dir = symlinked_package_project("goport-seed-symlinks");
        std::fs::write(
            format!("{dir}/package.json"),
            r#"{"name":"app","dependencies":{"pkg":"1.0.0","dep":"1.0.0"}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(format!("{dir}/real/dep")).unwrap();
        std::fs::write(
            format!("{dir}/real/dep/package.json"),
            r#"{"name":"dep","types":"index.d.ts"}"#,
        )
        .unwrap();
        std::fs::write(
            format!("{dir}/real/dep/index.d.ts"),
            "export declare const d: number;\n",
        )
        .unwrap();
        std::os::unix::fs::symlink("../real/dep", format!("{dir}/node_modules/dep")).unwrap();
        let program = crate::program::try_load_version(
            ast,
            crate::frontend::compiler::test_config::input_of(&format!("{dir}/tsconfig.json")),
        )
        .unwrap_or_else(|e| panic!("cannot load {dir}: {e}"));
        let frontend = frontend_of(program);
        let cache = {
            let _scope = crate::core::enter_program(Some(program));
            crate::program::get_go_symlink_cache().expect("a Go frontend program")
        };
        let directories = |symlinks: &crate::modulespecifiers::symlinks::KnownSymlinks| {
            symlinks.directories().keys().cloned().collect::<Vec<_>>()
        };
        assert_eq!(
            directories(&cache),
            directories(&frontend.build_symlink_cache())
        );
        for name in ["pkg", "dep"] {
            assert!(
                directories(&cache)
                    .iter()
                    .any(|path| path.0.ends_with(&format!("/node_modules/{name}/"))),
                "node_modules/{name} is not a known symlink"
            );
        }
        drop(frontend);
        crate::program::release_program(program);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A program loads its own files: a second program of one frontend program
    // is refused before anything is published or bound, and the first stays.
    #[test]
    fn a_second_program_of_a_frontend_program_is_refused() {
        let ast = Ast::registry();
        let dir = write_project(
            "goport-second-program",
            &[
                (
                    "tsconfig.json",
                    r#"{"compilerOptions":{"types":[],"noLib":true},"files":["index.ts"]}"#,
                ),
                ("index.ts", "export const x: number = 1;\n"),
            ],
        );
        let config = format!("{dir}/tsconfig.json");
        std::thread::spawn(move || {
            let opts = program_options_of(
                crate::frontend::compiler::test_config::input_of(&config),
                &current_directory().unwrap(),
            );
            let np = {
                let _scope = crate::core::enter_program(None);
                Rc::new(new_program(ast, opts))
            };
            let program = new_program_version(ast, &np).expect("the first program");
            let Err(refused) = new_program_version(ast, &np) else {
                panic!("the second program is not refused");
            };
            assert!(
                refused.ends_with("/index.ts belongs to an earlier program"),
                "{refused}"
            );
            let scope = crate::core::enter_program(Some(program));
            let diagnostics = program
                .source_files(ast)
                .flat_map(|file| get_semantic_diagnostics(ast, file.root))
                .count();
            assert_eq!(diagnostics, 0, "the first program stays");
            drop(scope);
            release_program(program);
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A redirect path is the path of a package copy that the loader leaves
    // out of the program files (Go filesparser.go:455-484, the `continue`).
    #[test]
    fn redirect_paths_are_not_program_files() {
        let ast = Ast::registry();
        let _scope = crate::core::enter_program(None);
        let np = redirect_group_program(ast, "goport-redirect-paths");
        let redirects = np
            .redirect_files_by_path
            .as_ref()
            .expect("a redirect path for the second copy of pkg");
        assert!(
            redirects.keys().any(|path| path
                .0
                .ends_with("/node_modules/b/node_modules/pkg/index.d.ts")),
            "the second copy of pkg is not a redirect path"
        );
        let files = np.source_files();
        assert!(
            files.iter().any(|file| file
                .path()
                .0
                .ends_with("/node_modules/a/node_modules/pkg/index.d.ts")),
            "the first copy of pkg is not a program file"
        );
        for file in files {
            assert!(
                !redirects.contains_key(file.path()),
                "program file {} has a redirect path",
                file.path().0
            );
        }
        // Each redirect path still finds its target (Go `filesByPath`).
        for (path, redirect) in redirects.iter() {
            let target = np
                .files_by_path()
                .get(path)
                .expect("a file at the redirect path");
            assert_eq!(target.path(), &redirect.target);
        }
    }

    /// Writes `files` (path, text) to a new dir under the system temp dir
    /// and returns the dir with `/` separators. `name` names the dir.
    fn write_project(name: &str, files: &[(&str, &str)]) -> String {
        let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir.to_string_lossy().replace('\\', "/")
    }

    // specstat1 (realworld3 gap 1): a thread without the frontend program
    // asks the program's `HostFsCache`, as Go checkers
    // ask the program host's `cachedvfs.FS` (compiler/host.go:52). So the
    // first answer for a path stays for the program version. Before, each
    // call asked the disk: lexical made 8.6M stat calls, Go 8,768.
    #[test]
    fn worker_file_exists_keeps_the_first_answer() {
        let ast = Ast::registry();
        let dir = write_project(
            "goport-worker-file-exists",
            &[
                (
                    "tsconfig.json",
                    r#"{"compilerOptions":{"types":[]},"files":["index.ts"]}"#,
                ),
                ("index.ts", "export const x = 1;\n"),
            ],
        );
        let program = crate::program::try_load_version(
            ast,
            crate::frontend::compiler::test_config::input_of(&format!("{dir}/tsconfig.json")),
        )
        .unwrap_or_else(|e| panic!("cannot load {dir}: {e}"));
        let probe = |path: String| {
            std::thread::spawn(move || {
                crate::core::set_thread_program(Some(program));
                crate::program::file_exists(&path)
            })
            .join()
            .unwrap()
        };
        let later = format!("{dir}/later.ts");
        assert!(!probe(later.clone()));
        std::fs::write(&later, "").unwrap();
        let after_write = probe(later);
        let index = probe(format!("{dir}/index.ts"));
        crate::program::release_program(program);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            !after_write,
            "a worker asked the disk again: the program cache keeps the first answer"
        );
        assert!(index);
    }

    // followups82 (R238 reviewer, loadparity2): Go builds the include
    // processor diagnostics at their first read (includeprocessor.go:37
    // getDiagnostics, a sync.Once that any goroutine can run). A checker
    // reads them only after the bind that its creation runs (checker.go:936
    // NewChecker calls BindSourceFiles), so on any goroutine that first
    // read gives the bound collection. The port reads the frontend program on the loading thread
    // only (`program::go_frontend`), so it builds that same collection
    // there, after the bind and before the checker reads it
    // (`program_checker`). This pins the rule: a load builds nothing, the
    // check builds, and the checker reads the built copy, which equals the
    // frontend collection (`try_load_version` with the check on).
    #[test]
    fn include_diagnostics_are_built_before_the_checker_reads() {
        let ast = Ast::registry();
        let dir = std::env::temp_dir().join(format!("goport-include-diags-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let globals = "interface Array<T> {}\ninterface Boolean {}\ninterface CallableFunction {}\n\
                       interface Function {}\ninterface IArguments {}\ninterface NewableFunction {}\n\
                       interface Number {}\ninterface Object {}\ninterface RegExp {}\n\
                       interface String {}\n";
        let files = [
            ("globals.d.ts", globals),
            (
                "a.ts",
                "/// <reference path=\"missing.ts\" />\nexport const a = 1;\n",
            ),
            ("b.ts", "export const b = 2;\n"),
        ];
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        let config_of = |name: &str, single_threaded: bool| -> String {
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
            config.to_string_lossy().replace('\\', "/")
        };
        // tsc: `program_checker` builds them after its bind, with and
        // without `singleThreaded` (which changes nothing since DEL-006).
        for (name, single_threaded) in [("tsc-single", true), ("tsc", false)] {
            let config = config_of(name, single_threaded);
            let messages = std::thread::spawn(move || {
                let built = || with_go(GoSharedState::include_diagnostics_built);
                let program = try_load_version(
                    ast,
                    crate::frontend::compiler::test_config::input_of(&config),
                    true,
                )
                .unwrap_or_else(|e| panic!("cannot load {config}: {e}"));
                let scope = crate::core::enter_program(Some(program));
                assert!(!built(), "{config}: the load built them");
                let messages: Vec<String> = program
                    .source_files(ast)
                    .flat_map(|file| get_semantic_diagnostics(ast, file.root))
                    .map(|d| format_diagnostic(ast, &d))
                    .collect();
                assert!(built(), "{config}: the check did not build them");
                drop(scope);
                release_program(program);
                messages
            })
            .join()
            .unwrap();
            assert!(
                messages.len() == 1 && messages[0].contains("TS6053"),
                "{name}: the checker reads the include diagnostic: {messages:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
