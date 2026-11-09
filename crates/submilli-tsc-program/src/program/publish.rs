//! The publish of a program: the Go files and tables that `Program::load`
//! builds from the node stores that its loader parsed.
//!
//! Go: execute/tsc.go:307 (host), tsc.go:321 (program).

use super::*;
use crate::ast::ProgramFiles;
use crate::ast::store::publish_file_stores;
use crate::diagnostics::Message;
use crate::frontend::bundled;
use crate::frontend::compiler::{
    ProgramInput, ProgramOptions, TraceFn, new_cached_fs_compiler_host,
};
use crate::frontend::parser::ParsedSourceFile;
use crate::frontend::tspath;
use crate::frontend::tspath::Path as TsPath;
use crate::frontend::vfs::osvfs_fs;
use std::rc::Rc;
use submilli_tsc_core::failure::InternalError;
use submilli_tsc_core::hashing::{KeyedHashMap, KeyedHashSet, KeyedIndexMap, KeyedState};

/// `load_input` (program.rs): `check_include_diagnostics` checks the include
/// processor diagnostics of the new program.
#[cfg(any(test, feature = "test-support"))]
pub(super) fn load_input(
    input: ProgramInput,
    check_include_diagnostics: bool,
) -> Result<Program, InternalError> {
    let cwd = current_directory().map_err(InternalError::new)?;
    Program::load_with(
        program_options_of(input, &cwd)?,
        check_include_diagnostics,
        submilli_tsc_core::budget::Budget::new(),
    )
}

/// Builds the include processor diagnostics of `program` where Go first reads
/// them (`GetProgramDiagnostics`), or after the bind that comes before any
/// checker read (`CheckerPool::checker`). Does nothing when they are built.
pub fn fill_include_diagnostics(program: &Program) {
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
pub fn get_include_processor_diagnostics(program: &Program, file: Node) -> Vec<Diagnostic> {
    program.include_processor.mark_diagnostics_read();
    fill_include_diagnostics(program);
    program
        .include_diagnostics
        .get()
        .and_then(|diagnostics| diagnostics.get(&file.file_index()))
        .cloned()
        .unwrap_or_default()
}

/// Latches an internal error when the include processor diagnostics
/// `diagnostics` differ from those that Go `GetIncludeProcessorDiagnostics`
/// reads for each program file (`include_diagnostics_of`).
fn assert_include_diagnostics(program: &Program, diagnostics: &FxHashMap<usize, Vec<Diagnostic>>) {
    let ast = program.ast();
    let each_file: FxHashMap<usize, Vec<Diagnostic>> = program
        .source_files()
        .iter()
        .filter_map(|file| {
            let diagnostics = program
                .include_processor
                .with_diagnostics(ast, program, |collection| {
                    collection.get_diagnostics_for_file(ast, file.root)
                })
                .unwrap_or_default();
            (!diagnostics.is_empty()).then_some((file.store, diagnostics))
        })
        .collect();
    assert_same_include_diagnostics(ast, diagnostics, &each_file);
}

/// The process current directory, normalized. The error is Go's
/// `os.Getwd` text (`*os.SyscallError` "getwd: <errno text>").
#[cfg(any(test, feature = "test-support"))]
pub fn current_directory() -> Result<String, String> {
    let cwd = crate::frontend::vfs::os_current_dir()
        .map_err(|e| format!("getwd: {}", crate::frontend::syscall::io_error_text(&e)))?;
    Ok(tspath::normalize_path(&cwd))
}

/// The compiler host of a load (tsc.go:293): the program options of `input`.
/// The host's file system caches hash under keys drawn for the host.
///
/// # Errors
///
/// An internal error when the OS gives no keys.
#[cfg(any(test, feature = "test-support"))]
pub fn program_options_of(input: ProgramInput, cwd: &str) -> Result<ProgramOptions, InternalError> {
    // Go: sys.FS() is bundled.WrapFS(osvfs.FS()).
    let fs = bundled::wrap_fs(osvfs_fs());
    // Go: tsc.go:307 NewCachedFSCompilerHost, tsc.go:321 NewProgram.
    // PORT: Go's last argument, the content mapper project (tsgo#4712), went
    // with the content mappers (DEL-001).
    let host = new_cached_fs_compiler_host(
        cwd,
        fs,
        &bundled::lib_path(),
        Some(trace_from_sys()),
        &KeyedState::from_entropy()?,
    );
    Ok(ProgramOptions {
        host,
        config: Rc::new(input),
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: None,
        skip_module_resolution: false,
    })
}

/// Builds the Go files of the stores that `program` parsed, publishes them and
/// sets the tables of the program.
///
/// # Errors
///
/// `publish_file_stores`'s, a program file that the publish did not make a
/// source file, and a second publish of the program's files.
pub(crate) fn publish_program(program: &mut Program) -> Result<(), InternalError> {
    let use_case_sensitive_file_names = program.use_case_sensitive_file_names();
    let cwd = program.host().get_current_directory();
    let ast = &program.ast;
    let files = program.processed_files.files.as_slice();

    let parsed: FxHashMap<usize, &Rc<ParsedSourceFile>> =
        files.iter().map(|file| (file.store, file)).collect();
    let mut published = Ok(());
    let publish = || {
        let loaded_files =
            loaded_files_of_unpublished_stores(ast, &parsed, &cwd, use_case_sensitive_file_names);
        // The stores become read-only here.
        published = publish_file_stores(ast, loaded_files);
        if published.is_err() {
            return;
        }
        // A program file must be published as a source file.
        if let Some(file) = files
            .iter()
            .find(|file| crate::ast::loaded_file(ast, file.store).root.is_nil())
        {
            published = Err(InternalError::new(format!(
                "publish_program: program file {} was published as a store that is not a \
                 source file",
                file.file_name()
            )));
        }
    };
    // The per-file part of the tables is built with the publish of the Go
    // files (`TableParts::build`). Port only: Go has no tables.
    let parts = TableParts::build(program, publish);
    published?;
    let TableParts { files, file_meta } = parts;
    if ast.set_program_files(files).is_err() {
        return Err(InternalError::new(
            "publish_program: a program publishes its files once",
        ));
    }
    program.cwd = cwd;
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
        let paths: Vec<&TsPath> = files.iter().map(|file| file.path()).collect();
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
            np.ast().debug_ensure(
                || {
                    paths
                        .iter()
                        .all(|path| np.files_by_path().contains_key(*path))
                },
                "publish::TableParts::build: a program file path is not in files_by_path",
            );
            Vec::new()
        };
        let metas: &KeyedIndexMap<TsPath, SourceFileMetaData> =
            &np.processed_files.source_file_meta_datas;
        let mut libs: KeyedHashSet<&str> = np.ast().keys().hash_set();
        libs.extend(
            np.processed_files
                .lib_files
                .keys()
                .map(|path| path.as_str()),
        );
        let slots = || {
            let mut slots = SlotsBuilder::new(&source_file_order);
            let mut file_by_path = KeyedHashMap::with_capacity_and_hasher(
                by_path_len.max(paths.len()),
                np.ast().keys().clone(),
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
#[cfg(any(test, feature = "test-support"))]
fn trace_from_sys() -> TraceFn {
    Rc::new(|msg: &'static Message, args: Vec<String>| {
        // A placeholder past the arguments (Go panics): the message text, for
        // this trace.
        let text = format_message(msg, &args).unwrap_or_else(|| msg.text().to_string());
        // PORT: `text` is in the port form (see
        // `scanner_util::UNIT_MARKER`); stdout gets its Go bytes.
        let _ = std::io::Write::write_all(
            &mut std::io::stdout().lock(),
            &text_bytes(&format!("{text}\n")),
        );
    })
}

/// Go `GetIncludeProcessorDiagnostics` (the include processor part) of each
/// program file that has any, by file id.
// PERF: reads the files that the collection has diagnostics for, not every
// program file (editfast1). The collection keys its lists by file name, and
// one program has one file name per path.
fn include_diagnostics_of(p: &Program) -> FxHashMap<usize, Vec<Diagnostic>> {
    let ast = p.ast();
    let files = p.source_files();
    p.include_processor
        .with_diagnostics(ast, p, |collection| {
            let names: Vec<Name> = collection.file_names().collect();
            names
                .into_iter()
                .filter_map(|name| {
                    let text = ast.names.text(&name);
                    let file = files.get(ast.file_slot(&p.to_path(text).0)?)?;
                    (file.file_name() == text).then(|| {
                        (
                            file.store,
                            collection.get_diagnostics_for_file_name(ast, name),
                        )
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Latches an internal error when two maps of include processor diagnostics
/// by file id differ.
// PORT: `Diagnostic` has no `==`; the debug text holds every field.
fn assert_same_include_diagnostics(
    ast: &Ast,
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
    ast.ensure(
        text(diagnostics) == text(expected),
        "publish: the include processor diagnostics differ from the frontend's",
    );
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
pub(super) mod tests {
    use super::*;
    use crate::frontend::compiler::test_config::write_project;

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
            crate::frontend::compiler::test_config::input_of(&config).unwrap(),
            &current_directory().unwrap(),
        )
        .unwrap();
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

    // SAF-017 (D-080): the maps of a program whose keys its sources choose
    // (paths, module names) hash under the program's keys, and a program
    // draws keys of its own.
    #[test]
    fn the_source_keyed_maps_hash_under_the_programs_keys() {
        let np = redirect_group_program("submilli-tsc-program-keys");
        let keys = np.ast().keys();
        let files = &np.processed_files;
        assert!(files.files_by_path.hasher() == keys);
        assert!(files.resolved_modules.hasher() == keys);
        assert!(!files.resolved_modules.is_empty());
        for resolutions in files.resolved_modules.values() {
            assert!(resolutions.hasher() == keys);
        }
        assert!(files.type_resolutions_in_file.hasher() == keys);
        for resolutions in files.type_resolutions_in_file.values() {
            assert!(resolutions.hasher() == keys);
        }
        assert!(files.source_file_meta_datas.hasher() == keys);
        assert!(files.lib_files.hasher() == keys);
        assert!(files.source_files_found_searching_node_modules.hasher() == keys);
        let redirect_targets = files.redirect_targets_map.as_ref().unwrap();
        assert!(!redirect_targets.is_empty() && redirect_targets.hasher() == keys);
        assert!(files.redirect_files_by_path.as_ref().unwrap().hasher() == keys);
        let reasons = files.include_processor.file_include_reasons.map_for_tests();
        assert!(reasons.hasher() == keys);
        assert!(crate::program::get_packages_map(&np).hasher() == keys);
        assert!(np.get_symlink_cache().directories().hasher() == keys);
        assert!(np.get_unresolved_imports().hasher() == keys);
        let other = redirect_group_program("submilli-tsc-program-keys-other");
        assert!(other.ast().keys() != keys);
    }

    // progtables1: Go builds the symlink cache on first use
    // (program.go:2330 GetSymlinkCache, a `lazyValue`). A load does not
    // build it. Every read gives the same value.
    #[cfg(unix)]
    #[test]
    fn symlink_cache_is_built_on_first_use() {
        let dir = symlinked_package_project("submilli-tsc-lazy-symlinks");
        let program = crate::program::load_input(
            crate::frontend::compiler::test_config::input_of(&format!("{dir}/tsconfig.json"))
                .unwrap(),
        )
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
        let dir = symlinked_package_project("submilli-tsc-seed-symlinks");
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
        let program = crate::program::load_input(
            crate::frontend::compiler::test_config::input_of(&format!("{dir}/tsconfig.json"))
                .unwrap(),
        )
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

    // A redirect path is the path of a package copy that the loader leaves
    // out of the program files (Go filesparser.go:455-484, the `continue`).
    #[test]
    fn redirect_paths_are_not_program_files() {
        let np = redirect_group_program("submilli-tsc-redirect-paths");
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

    // specstat1 (realworld3 gap 1): the program asks its host's `cachedvfs.FS`
    // (compiler/host.go:52), as Go checkers do, and module specifier generation
    // asks through `ProgramHost`. So the first answer for a path stays for the
    // program. Before, each call asked the disk: lexical made 8.6M stat calls,
    // Go 8,768.
    #[test]
    fn file_exists_keeps_the_first_answer() {
        let dir = write_project(
            "submilli-tsc-worker-file-exists",
            &[
                (
                    "tsconfig.json",
                    r#"{"compilerOptions":{"types":[]},"files":["index.ts"]}"#,
                ),
                ("index.ts", "export const x = 1;\n"),
            ],
        )
        .unwrap();
        let program = crate::program::load_input(
            crate::frontend::compiler::test_config::input_of(&format!("{dir}/tsconfig.json"))
                .unwrap(),
        )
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
}
