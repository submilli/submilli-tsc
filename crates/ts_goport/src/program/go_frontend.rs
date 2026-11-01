//! The publish of a program: the Go files and tables that `Program::load`
//! builds from the node stores that its loader parsed.
//!
//! Go: execute/tsc.go:307 (host), tsc.go:321 (program).

use super::*;
use crate::ast::ProgramFiles;
use crate::ast::store::{
    file_store_file_name, file_store_parser_flags, publish_file_stores, unpublished_file_ids,
};
use crate::diagnostics::Message;
use crate::frontend::bundled;
use crate::frontend::compiler::{
    ProgramInput, ProgramOptions, TraceFn, new_cached_fs_compiler_host,
};
use crate::frontend::parser::{ParsedSourceFile, SourceFileParseOptions};
use crate::frontend::tspath;
use crate::frontend::tspath::Path as GoPath;
use crate::frontend::vfs::osvfs_fs;
use rustc_hash::FxHashSet;
use std::rc::Rc;

thread_local! {
    /// Go `SourceFile.jsdocCache` entries added by lazy JSDoc parses on this
    /// thread. PORT: the parsed file is shared and read only, so the lazy
    /// entries live here. The slices are leaked to give `NodeSlice` a static
    /// borrow. The parsed nodes are synthetic nodes of this thread. The entries of a
    /// dead file version go, and so do its JSDoc nodes (a file scope,
    /// `resolve_lazy_js_doc`).
    static LAZY_JSDOC: RefCell<PerFileMap<&'static [Node]>> = const { RefCell::new(PerFileMap::new()) };
}

/// `load_input` (program.rs): `check_include_diagnostics` checks the include
/// processor diagnostics of the new program.
pub(super) fn load_input(
    input: ProgramInput,
    check_include_diagnostics: bool,
) -> Result<Program, String> {
    let cwd = current_directory()?;
    Program::load_with(program_options_of(input, &cwd), check_include_diagnostics)
}

/// Builds the include processor diagnostics of `program` where Go first reads
/// them (`GetProgramDiagnostics`), or after the bind that comes before any
/// checker read (`CheckerPool::checker`). Does nothing when they are built.
pub(super) fn fill_include_diagnostics(program: &Program) {
    let mut built = false;
    let diagnostics = program.include_diagnostics.get_or_init(|| {
        built = true;
        include_diagnostics_of(program)
    });
    if built && (program.check_include_diagnostics || check_version_tables()) {
        assert_include_diagnostics(program, diagnostics);
    }
}

// Go: compiler/program.go:869 GetIncludeProcessorDiagnostics (the include
// processor part)
// PORT: a read builds them (Go `includeProcessor.getDiagnostics`). The test
// `include_diagnostics_are_built_before_the_checker_reads` pins that the
// checker reads them after the pool built them.
pub(super) fn get_include_processor_diagnostics(program: &Program, file: Node) -> Vec<Diagnostic> {
    program.include_processor.mark_diagnostics_read();
    fill_include_diagnostics(program);
    program
        .include_diagnostics
        .get()
        .and_then(|diagnostics| diagnostics.get(&file.file_index()))
        .cloned()
        .unwrap_or_default()
}

/// Panics when the include processor diagnostics `diagnostics` differ from
/// those that Go `GetIncludeProcessorDiagnostics` reads for each program file
/// (`include_diagnostics_of`).
fn assert_include_diagnostics(program: &Program, diagnostics: &FxHashMap<usize, Vec<Diagnostic>>) {
    let ast = program.ast();
    let collection = program.include_processor.get_diagnostics(ast, program);
    let each_file: FxHashMap<usize, Vec<Diagnostic>> = program
        .source_files()
        .iter()
        .filter_map(|file| {
            let diagnostics = collection
                .borrow_mut()
                .get_diagnostics_for_file(ast, file.root);
            (!diagnostics.is_empty()).then_some((file.store, diagnostics))
        })
        .collect();
    assert_same_include_diagnostics(diagnostics, &each_file);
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
// a node handle can read parses its JSDoc, with or without a program.
pub(super) fn resolve_lazy_js_doc(
    ast: &Ast,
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
    // The cache outlives programs and keeps the nodes as long as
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
        // whether a program or a test fixture made it. The program is freed
        // when it drops; this keeps only the parses.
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

/// Builds the Go files of the stores that `program` parsed, publishes them and
/// sets the tables of the program. Each program loads its own files: `Err`
/// when a file of `program` is already published, so a host gave a parse of an
/// earlier program.
pub(crate) fn publish_program(program: &mut Program) -> Result<(), String> {
    let use_case_sensitive_file_names = osvfs_fs().use_case_sensitive_file_names();
    let cwd = program.host().get_current_directory();
    let ast = &program.ast;
    let files = program.processed_files.files.as_slice();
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
    let publish = || {
        let go_files =
            go_files_of_unpublished_stores(ast, &parsed, &cwd, use_case_sensitive_file_names);
        // The stores become read-only here.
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
    let parts = TableParts::build(program, publish);
    let TableParts { files, file_meta } = parts;
    if ast.set_program_files(files).is_err() {
        return Err("a program publishes its files once".to_string());
    }
    program.cwd = cwd;
    program.os_use_case_sensitive_file_names = use_case_sensitive_file_names;
    program.file_meta = file_meta;
    Ok(())
}

/// True in debug builds: a load checks what it builds against the frontend
/// program (`TableParts::build`, `fill_include_diagnostics`). A release
/// build checks a program that `load_input_checked` makes
/// (`Program::check_include_diagnostics`).
fn check_version_tables() -> bool {
    cfg!(debug_assertions)
}

/// The per-file part of the program's tables: the files of `Ast` and the
/// program fields of each file.
struct TableParts {
    files: ProgramFiles,
    file_meta: Vec<FileProgramMeta>,
}

impl TableParts {
    /// The table parts of `np`, after `beside` runs; `beside` must not
    /// change the program. In `publish_program` `beside` makes and publishes
    /// the Go files.
    fn build(np: &Program, beside: impl FnOnce()) -> TableParts {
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
            files: ProgramFiles::new(source_file_order, other_files, file_by_path),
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
/// program fields are in `Program::file_meta`.
// PERF: the diagnostics and the JSDoc cache are the lists of the parse, which
// the publish keeps. The other lists stay copies:
// `source_file_parser_fields` (ast/synthetic.rs) copies them out as owned
// lists, and the program still reads the parsed file.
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

/// Go `GetIncludeProcessorDiagnostics` (the include processor part) of each
/// program file that has any, by file id.
// PERF: reads the files that the collection has diagnostics for, not every
// program file (editfast1). The collection keys its lists by file name, and
// one program has one file name per path.
fn include_diagnostics_of(p: &Program) -> FxHashMap<usize, Vec<Diagnostic>> {
    let ast = p.ast();
    let files = p.source_files();
    let mut collection = p.include_processor.get_diagnostics(ast, p).borrow_mut();
    let names: Vec<&'static str> = collection.file_names().collect();
    names
        .into_iter()
        .filter_map(|name| {
            let file = files.get(ast.file_slot(&p.to_path(name).0)?)?;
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
    /// the fixture dir.
    fn redirect_group_program(name: &str) -> Program {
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
        let np = Program::load(opts).expect("a load gives new files");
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

    // progtables1: Go builds the symlink cache on first use
    // (program.go:2330 GetSymlinkCache, a `lazyValue`). A load does not
    // build it. Every read gives the same value.
    #[cfg(unix)]
    #[test]
    fn symlink_cache_is_built_on_first_use() {
        let dir = symlinked_package_project("goport-lazy-symlinks");
        let program = crate::program::load_input(crate::frontend::compiler::test_config::input_of(
            &format!("{dir}/tsconfig.json"),
        ))
        .unwrap_or_else(|e| panic!("cannot load {dir}: {e}"));
        assert!(
            program.known_symlinks.get().is_none(),
            "the load built the symlink cache"
        );
        let first = program.get_symlink_cache();
        let built = program.get_symlink_cache();
        assert!(Rc::ptr_eq(&first, &built), "two copies of the cache");
        let directories = |symlinks: &crate::modulespecifiers::symlinks::KnownSymlinks| {
            symlinks.directories().keys().cloned().collect::<Vec<_>>()
        };
        assert!(
            directories(&built)
                .iter()
                .any(|path| path.0.ends_with("/node_modules/pkg/")),
            "node_modules/pkg is not a known symlink"
        );
        drop(program);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // syscut1: the cache finds the symlink of a runtime dependency that
    // nothing imports (`dep`, found only by `ResolvePackageDirectory`,
    // program.go:2367).
    #[cfg(unix)]
    #[test]
    fn symlink_cache_finds_runtime_dependencies() {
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
        let program = crate::program::load_input(crate::frontend::compiler::test_config::input_of(
            &format!("{dir}/tsconfig.json"),
        ))
        .unwrap_or_else(|e| panic!("cannot load {dir}: {e}"));
        let cache = program.get_symlink_cache();
        let directories = |symlinks: &crate::modulespecifiers::symlinks::KnownSymlinks| {
            symlinks.directories().keys().cloned().collect::<Vec<_>>()
        };
        for name in ["pkg", "dep"] {
            assert!(
                directories(&cache)
                    .iter()
                    .any(|path| path.0.ends_with(&format!("/node_modules/{name}/"))),
                "node_modules/{name} is not a known symlink"
            );
        }
        drop(program);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A host that keeps the parses of the program it first loads, as a parse
    /// cache would, and gives them to every later load.
    struct ParseKeepingHost {
        inner: Rc<dyn crate::frontend::compiler::CompilerHost>,
        kept: RefCell<FxHashMap<String, Rc<ParsedSourceFile>>>,
    }

    impl crate::frontend::compiler::CompilerHost for ParseKeepingHost {
        fn fs(&self) -> Rc<dyn crate::frontend::vfs::Fs> {
            self.inner.fs()
        }
        fn default_library_path(&self) -> String {
            self.inner.default_library_path()
        }
        fn get_current_directory(&self) -> String {
            self.inner.get_current_directory()
        }
        fn trace(&self, msg: &'static Message, args: Vec<String>) {
            self.inner.trace(msg, args);
        }
        fn get_source_file(
            &self,
            ast: &Ast,
            opts: &SourceFileParseOptions,
        ) -> Option<Rc<ParsedSourceFile>> {
            if let Some(file) = self.kept.borrow().get(&opts.file_name) {
                return Some(Rc::clone(file));
            }
            let file = self.inner.get_source_file(ast, opts)?;
            self.kept
                .borrow_mut()
                .insert(opts.file_name.clone(), Rc::clone(&file));
            Some(file)
        }
    }

    // A program loads its own files: a load that a host gives a parse of an
    // earlier program is refused before anything is published or bound, and
    // the first program stays.
    #[test]
    fn a_parse_of_an_earlier_program_is_refused() {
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
            let cwd = current_directory().unwrap();
            let options = || {
                program_options_of(
                    crate::frontend::compiler::test_config::input_of(&config),
                    &cwd,
                )
            };
            let keeping: Rc<dyn crate::frontend::compiler::CompilerHost> =
                Rc::new(ParseKeepingHost {
                    inner: options().host,
                    kept: RefCell::default(),
                });
            let with_host = || ProgramOptions {
                host: Rc::clone(&keeping),
                ..options()
            };
            let program = Program::load(with_host()).expect("the first program");
            let Err(refused) = Program::load(with_host()) else {
                panic!("the second program is not refused");
            };
            assert!(
                refused.ends_with("/index.ts belongs to an earlier program"),
                "{refused}"
            );
            let mut pool = CheckerPool::new(&program);
            let diagnostics = source_files(&program)
                .into_iter()
                .flat_map(|file| get_semantic_diagnostics(&mut pool, file))
                .count();
            assert_eq!(diagnostics, 0, "the first program stays");
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A host may keep a program in a thread-local, so the drop of the program
    // can come after the compiler's thread-locals are gone. It frees what it
    // owns and does not panic, which would abort the process.
    #[test]
    fn a_program_drops_after_the_thread_locals() {
        thread_local! {
            static HELD: RefCell<Option<Program>> = const { RefCell::new(None) };
        }
        let dir = write_project(
            "goport-held-program",
            &[
                (
                    "tsconfig.json",
                    r#"{"compilerOptions":{"types":[],"noLib":true},"files":["index.ts"]}"#,
                ),
                ("index.ts", "export const x: string = 1;\n"),
            ],
        );
        let config = format!("{dir}/tsconfig.json");
        std::thread::spawn(move || {
            // First on the thread, so that it is the last to go.
            HELD.with(|held| held.borrow_mut().take());
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config),
            )
            .unwrap();
            let mut pool = CheckerPool::new(&program);
            let diagnostics = source_files(&program)
                .into_iter()
                .flat_map(|file| get_semantic_diagnostics(&mut pool, file))
                .count();
            assert_eq!(diagnostics, 1);
            drop(pool);
            HELD.with(|held| *held.borrow_mut() = Some(program));
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A redirect path is the path of a package copy that the loader leaves
    // out of the program files (Go filesparser.go:455-484, the `continue`).
    #[test]
    fn redirect_paths_are_not_program_files() {
        let np = redirect_group_program("goport-redirect-paths");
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

    // specstat1 (realworld3 gap 1): the program asks its host's `cachedvfs.FS`
    // (compiler/host.go:52), as Go checkers do, and module specifier generation
    // asks through `ProgramHost`. So the first answer for a path stays for the
    // program. Before, each call asked the disk: lexical made 8.6M stat calls,
    // Go 8,768.
    #[test]
    fn file_exists_keeps_the_first_answer() {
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
        let program = crate::program::load_input(crate::frontend::compiler::test_config::input_of(
            &format!("{dir}/tsconfig.json"),
        ))
        .unwrap_or_else(|e| panic!("cannot load {dir}: {e}"));
        use crate::modulespecifiers::types::ModuleSpecifierGenerationHost;
        let host = crate::modulespecifiers::host::ProgramHost::new(&program);
        let later = format!("{dir}/later.ts");
        assert!(!host.file_exists(&later));
        std::fs::write(&later, "").unwrap();
        let after_write = host.file_exists(&later);
        let index = host.file_exists(&format!("{dir}/index.ts"));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            !after_write,
            "the program asked the disk again: its cache keeps the first answer"
        );
        assert!(index);
    }

    // followups82 (R238 reviewer, loadparity2): Go builds the include
    // processor diagnostics at their first read (includeprocessor.go:37
    // getDiagnostics, a sync.Once that any goroutine can run). A checker
    // reads them only after the bind that its creation runs (checker.go:936
    // NewChecker calls BindSourceFiles), so that first read gives the bound
    // collection. The port builds that same collection after the bind and
    // before the checker reads it (`CheckerPool::checker`). This pins the
    // rule: a load builds nothing, the check builds, and the checker reads
    // the built copy, which equals the frontend collection (`load_input_checked`).
    #[test]
    fn include_diagnostics_are_built_before_the_checker_reads() {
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
        // tsc: `CheckerPool::checker` builds them after its bind, with and
        // without `singleThreaded` (which changes nothing since DEL-006).
        for (name, single_threaded) in [("tsc-single", true), ("tsc", false)] {
            let config = config_of(name, single_threaded);
            let messages = std::thread::spawn(move || {
                let program = crate::program::load_input_checked(
                    crate::frontend::compiler::test_config::input_of(&config),
                )
                .unwrap_or_else(|e| panic!("cannot load {config}: {e}"));
                let built = || program.include_diagnostics.get().is_some();
                let mut pool = CheckerPool::new(&program);
                assert!(!built(), "{config}: the load built them");
                crate::program::with_checker(&mut pool, |_| ());
                assert!(built(), "{config}: the pool did not build them");
                let messages: Vec<String> = source_files(&program)
                    .into_iter()
                    .flat_map(|file| get_semantic_diagnostics(&mut pool, file))
                    .map(|d| format_diagnostic(&program, &d))
                    .collect();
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
