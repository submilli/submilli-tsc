//! Go: compiler/fileloader.go (the file loader that finds, parses and
//! resolves every program file).
//!
//! PORT: Go's `opts.Tracing` events went with tracing (DEL-004).

use crate::frontend::prelude::*;
use std::borrow::Cow;
use std::cell::{Cell, OnceCell};
use submilli_tsc_core::hashing::{KeyedHashMap, KeyedHashSet, KeyedIndexMap};

// Go: fileloader.go:38 LibFile
#[derive(Clone, Debug, Default)]
pub struct LibFile {
    pub name: String,
    pub path: String,
    /// ts#64159 (Go N' `LibFile.pathKey`): the path of `path`.
    pub path_key: Path,
}

// Go: fileloader.go:45 sourceFileFromReferenceDiagnostic
pub struct SourceFileFromReferenceDiagnostic {
    pub message: &'static Message,
    pub args: Vec<String>,
}

// Go: fileloader.go:50 fileLoader
// PORT: the Go loader is shared by the parse work group. The port is single
// threaded (contract 10), so the atomics and sync maps are `Cell` and
// `RefCell`, and `factoryMu` is not needed. `resolver` is `None` only until
// `process_all_program_files` sets it, as in Go.
// Go: fileloader.go:50 fileLoader (ts#64519: `opts ProgramConfig`, `host`,
// `tracing`). PORT: `tracing` went with DEL-004.
pub struct FileLoader<'a> {
    pub(crate) ast: &'a Ast,
    pub opts: ProgramConfig,
    pub host: Rc<dyn CompilerHost>,
    pub resolver: Rc<dyn Resolver>,
    pub default_library_path: String,
    pub compare_paths_options: ComparePathsOptions,
    pub supported_extensions: Vec<Vec<String>>,
    pub supported_extensions_with_json_if_resolve_json_module: Vec<Vec<String>>,

    pub files_parser: RefCell<FilesParser>,
    pub root_tasks: Vec<ParseTaskRef>,

    pub total_file_count: Cell<i32>,
    pub lib_file_count: Cell<i32>,

    pub path_for_lib_file_cache: RefCell<KeyedHashMap<String, Rc<LibFile>>>,

    // ts#64299. PORT: Go `moduleResolutionErrorOnce` plus the error is a
    // `OnceCell` that keeps the first error.
    pub module_resolution_error: OnceCell<ModuleResolutionError>,

    /// The first parse that a host gave from another `Ast`: its `Err` of the
    /// load. File ids restart in each `Ast`, so its nodes must not be read.
    refused_parse: OnceCell<String>,
}

// Go: fileloader.go:85 redirectsFile
#[derive(Clone, Debug, Default)]
pub struct RedirectsFile {
    // Index of file at which this redirect file needs to be iterated
    pub index: i32,
    pub file_name: String,
    pub path: Path,
    pub target: Path,
}

// Go: fileloader.go:93 DuplicateSourceFile
// PORT: Go keeps `Hash xxh3.Uint128` for the language server parse cache.
// Here `hash` is the hash that a parse cache set on the file
// (`ParsedSourceFile::hash`), and `text` is kept so the language server can
// hash it when none was set (`source_hash`), as Go `fh.Hash()`.
#[derive(Clone, Debug)]
pub struct DuplicateSourceFile {
    pub parse_options: SourceFileParseOptions,
    pub text: FileText,
    pub hash: Option<u128>,
    pub script_kind: ScriptKind,
}

impl DuplicateSourceFile {
    /// Go `file.Hash`: `hash`, else the xxh3-128 of the text (see
    /// `ParsedSourceFile::source_hash`).
    #[must_use]
    pub fn source_hash(&self) -> u128 {
        self.hash
            .unwrap_or_else(|| xxhash_rust::xxh3::xxh3_128(self.text.as_bytes()))
    }
}

impl RedirectsFile {
    // Go: fileloader.go:109 (*redirectsFile).FileName
    pub fn file_name(&self) -> String {
        self.file_name.clone()
    }

    // Go: fileloader.go:109 (*redirectsFile).Path (at 673a5f17d713; ts#64159 renames it PathKey, compiler/fileloader.go:113)
    pub fn path(&self) -> Path {
        self.path.clone()
    }
}

// Go: fileloader.go:117 processedFiles
// PORT: Go nil maps that stay nil until first use are `Option`. Go
// `*includeProcessor` is owned by value. The maps hash under the program's
// keys; those that the program's queries iterate keep the collect's order
// (D-080).
pub struct ProcessedFiles {
    pub resolver: Rc<dyn Resolver>,
    pub files: Vec<Rc<ParsedSourceFile>>,
    // duplicateSourceFiles tracks parsed files loaded during program construction
    // that were later dropped from the final program, such as losing filename
    // casing variants for the same path or files hidden behind package redirect
    // deduplication. Their parse-cache acquires still need to be balanced when
    // the program is disposed.
    pub duplicate_source_files: Vec<DuplicateSourceFile>,
    pub files_by_path: KeyedIndexMap<Path, Rc<ParsedSourceFile>>,
    pub missing_files: Vec<String>,
    pub resolved_modules: KeyedIndexMap<Path, ModeAwareCache<Rc<ResolvedModule>>>,
    pub type_resolutions_in_file:
        KeyedIndexMap<Path, ModeAwareCache<Rc<ResolvedTypeReferenceDirective>>>,
    pub source_file_meta_datas: KeyedIndexMap<Path, SourceFileMetaData>,
    pub lib_files: KeyedHashMap<Path, Rc<LibFile>>,
    // List of present unsupported extensions
    pub source_files_found_searching_node_modules: KeyedHashSet<Path>,
    pub include_processor: IncludeProcessor,
    // Key is a file path. Value is the list of files that redirect to it (same package, different install location)
    pub redirect_targets_map: Option<KeyedHashMap<Path, Vec<String>>>,
    // filesByPath for redirect files
    pub redirect_files_by_path: Option<KeyedHashMap<Path, RedirectsFile>>,
    // Go `moduleResolutionError` (ts#64299) is a `Program` field since
    // ts#64519 (`Program::module_resolution_error`).
    pub finished_processing: bool,
}

// Go: fileloader.go:149 compilerResolutionHost
// PORT: Go passes the `CompilerHost` interface value where a
// `module.ResolutionHost` is expected. `ResolutionHost` returns borrowed
// values, so this keeps the host's `FS()` and current directory.
pub struct CompilerResolutionHost {
    pub host: Rc<dyn CompilerHost>,
    pub fs: Rc<dyn Fs>,
    pub current_directory: String,
}

impl CompilerResolutionHost {
    #[must_use]
    pub fn new(host: Rc<dyn CompilerHost>) -> Self {
        let fs = host.fs();
        let current_directory = host.get_current_directory();
        CompilerResolutionHost {
            host,
            fs,
            current_directory,
        }
    }
}

impl ResolutionHost for CompilerResolutionHost {
    // Go: fileloader.go:154 (*compilerResolutionHost).FS
    fn fs(&self) -> &dyn Fs {
        &*self.fs
    }

    // Go: fileloader.go:158 (*compilerResolutionHost).GetCurrentDirectory
    fn get_current_directory(&self) -> &str {
        &self.current_directory
    }
}

// Go: fileloader.go:167 processAllProgramFiles
// PORT: Go ts#64519 returns the processed files, the resolver's
// `ResolutionData` and the module resolution error. The module part of
// ts#64519 is not ported, so the processed files keep the resolver and
// this returns the files and the error.
///
/// # Errors
///
/// A host that gives a parse of an earlier program, or a parser that is lent
/// already.
pub fn process_all_program_files(
    ast: &Ast,
    opts: ProgramConfig,
    hosts: ProgramHosts,
    factories: ProgramFactories,
) -> Result<(ProcessedFiles, Option<ModuleResolutionError>), InternalError> {
    let ProgramHosts { host } = hosts;
    let compiler_options = opts.config.compiler_options().clone();
    // PERF (buildprog1): the root names are read from the config, as Go
    // reads `opts.Config.FileNames()`, not from a copy of the list.
    let config = Rc::clone(&opts.config);
    let root_files: &[String] = config.file_names();
    let supported_extensions = get_supported_extensions();
    let supported_extensions_with_json_if_resolve_json_module =
        get_supported_extensions_with_json_if_resolve_json_module(&compiler_options);
    let current_directory = host.get_current_directory();
    // PORT: Go sets `loader.resolver` after it makes the loader; the
    // resolver is made first here, so the loader always has one.
    let resolver_host: Rc<dyn ResolutionHost> = Rc::new(CompilerResolutionHost::new(host.clone()));
    let resolver_options = ResolverOptions {
        typings_location: opts.typings_location.clone(),
        project_name: opts.project_name.clone(),
        // Go's content mapper extensions went with DEL-001.
        budget: ast.shared_budget(),
        ..ResolverOptions::new(resolver_host, compiler_options, ast.keys().clone())
    };
    let resolver: Rc<dyn Resolver> = match factories.create_module_resolver {
        Some(create_module_resolver) => create_module_resolver(resolver_options),
        None => Rc::new(new_resolver(resolver_options)),
    };
    let mut loader = FileLoader {
        ast,
        default_library_path: get_normalized_absolute_path(
            &host.default_library_path(),
            &current_directory,
        ),
        compare_paths_options: ComparePathsOptions {
            use_case_sensitive_file_names: host.fs().use_case_sensitive_file_names(),
            current_directory: current_directory.clone(),
        },
        files_parser: RefCell::new(FilesParser {
            queue: Vec::new(),
            task_data_by_path: ast.keys().hash_map(),
        }),
        root_tasks: Vec::with_capacity(
            root_files
                .len()
                .saturating_add(config.library.as_ref().map_or(0, Vec::len)),
        ),
        supported_extensions,
        supported_extensions_with_json_if_resolve_json_module,
        resolver,
        total_file_count: Cell::new(0),
        lib_file_count: Cell::new(0),
        path_for_lib_file_cache: RefCell::new(ast.keys().hash_map()),
        module_resolution_error: OnceCell::new(),
        refused_parse: OnceCell::new(),
        opts,
        host,
    };
    for root_file in root_files {
        loader.add_root_file_task(
            root_file,
            None,
            new_file_include_reason(FileIncludeKind::ROOT_FILE, FileIncludeData::None),
        );
    }
    if !root_files.is_empty() {
        for name in config.library.iter().flatten() {
            let lib_file = loader.path_for_lib_file(name);
            loader.add_root_task(
                &lib_file.path,
                Some(lib_file.clone()),
                new_file_include_reason(FileIncludeKind::LIB_FILE, FileIncludeData::None),
            );
        }
    }

    if !root_files.is_empty() && !loader.opts.skip_module_resolution {
        loader.add_automatic_type_directive_tasks();
    }

    let root_tasks = loader.root_tasks.clone();
    let lent = || InternalError::new("process_all_program_files: the files parser is lent");
    loader
        .files_parser
        .write(|files_parser| files_parser.parse(&loader, &root_tasks))
        .ok_or_else(lent)?;
    let processed_files = loader
        .files_parser
        .read(|files_parser| files_parser.get_processed_files(&loader))
        .ok_or_else(lent)?;
    if let Some(refused) = loader.refused_parse.take() {
        return Err(InternalError::new(refused));
    }
    let module_resolution_error = loader.module_resolution_error.get().cloned();
    drop(root_tasks);
    Ok((processed_files, module_resolution_error))
}

/// `process_all_program_files` of the flat options, for the tests.
#[cfg(test)]
#[allow(clippy::expect_used)]
fn process_all_program_files_of(ast: &Ast, opts: ProgramOptions) -> ProcessedFiles {
    let (config, hosts, factories) = opts.split();
    process_all_program_files(ast, config, hosts, factories)
        .expect("a parse of this load")
        .0
}

impl<'a> FileLoader<'a> {
    // Go: fileloader.go:239 (*fileLoader).toPath
    pub fn to_path(&self, file: &str) -> Path {
        to_path(
            file,
            &self.host.get_current_directory(),
            self.host.fs().use_case_sensitive_file_names(),
        )
    }

    /// Go `resolved.ResolvedPath` of a resolved module (ts#64159). Debug
    /// builds check it against the loader's `to_path` of its name.
    pub fn resolved_path<'r>(&self, resolved: &'r ResolvedModule) -> &'r Path {
        self.ast.debug_ensure(
            || resolved.resolved_path == self.to_path(&resolved.resolved_file_name),
            "FileLoader::resolved_path: the resolved path is not the loader's path of the name",
        );
        &resolved.resolved_path
    }

    // Go: fileloader.go:243 (*fileLoader).addRootTask
    pub fn add_root_task(
        &mut self,
        file_name: &str,
        lib_file: Option<Rc<LibFile>>,
        include_reason: Rc<FileIncludeReason>,
    ) {
        let abs_path = get_normalized_absolute_path(file_name, &self.host.get_current_directory());
        if self
            .opts
            .config
            .compiler_options()
            .allow_non_ts_extensions
            .is_true()
            || has_extension(&abs_path)
        {
            self.root_tasks.push(Rc::new(RefCell::new(ParseTask {
                normalized_file_path: abs_path,
                lib_file,
                include_reason: Some(include_reason),
                ..Default::default()
            })));
        }
    }

    // Go: fileloader.go:254 (*fileLoader).addRootFileTask
    pub fn add_root_file_task(
        &mut self,
        file_name: &str,
        lib_file: Option<Rc<LibFile>>,
        include_reason: Rc<FileIncludeReason>,
    ) {
        // PERF (buildprog1): the loader's copy of the host's directory
        // (`set_task_path`), not a copy for each root file.
        let abs_path =
            get_normalized_absolute_path(file_name, &self.compare_paths_options.current_directory);
        let (resolved_file, diagnostic) = self.get_source_file_from_reference(&abs_path, file_name);
        // A borrowed result is `abs_path` itself (or empty with a
        // diagnostic), so the task takes `abs_path` and no copy is made.
        let resolved_file = match resolved_file {
            Cow::Owned(resolved_file) if diagnostic.is_none() => Some(resolved_file),
            _ => None,
        };
        let mut root_task = ParseTask {
            normalized_file_path: resolved_file.unwrap_or(abs_path),
            lib_file,
            include_reason: Some(include_reason.clone()),
            ..Default::default()
        };
        if let Some(diagnostic) = diagnostic {
            root_task.failed_lookup = true;
            root_task.processing_diagnostics = vec![new_explaining_processing_diagnostic(
                Some(include_reason),
                diagnostic.message,
                diagnostic.args,
            )];
        }
        self.root_tasks.push(Rc::new(RefCell::new(root_task)));
    }

    // Go: fileloader.go:278 (*fileLoader).addAutomaticTypeDirectiveTasks
    pub fn add_automatic_type_directive_tasks(&mut self) {
        let containing_directory = self.host.get_current_directory();
        let containing_file_name =
            combine_paths(&containing_directory, &[INFERRED_TYPES_CONTAINING_FILE]);
        self.root_tasks.push(Rc::new(RefCell::new(ParseTask {
            normalized_file_path: containing_file_name,
            is_for_automatic_type_directive: true,
            ..Default::default()
        })));
    }

    // Go: fileloader.go:287 (*fileLoader).resolveAutomaticTypeDirectives
    #[allow(clippy::type_complexity)]
    pub fn resolve_automatic_type_directives(
        &self,
        containing_file_name: &str,
    ) -> (
        Vec<ResolvedRef>,
        ModeAwareCache<Rc<ResolvedTypeReferenceDirective>>,
        Vec<DiagAndArgs>,
        Vec<Rc<ProcessingDiagnostic>>,
    ) {
        let mut to_parse: Vec<ResolvedRef> = Vec::new();
        let mut type_resolutions_in_file: ModeAwareCache<Rc<ResolvedTypeReferenceDirective>> =
            self.ast.keys().index_map();
        let mut type_resolutions_trace: Vec<DiagAndArgs> = Vec::new();
        let mut p_diagnostics: Vec<Rc<ProcessingDiagnostic>> = Vec::new();
        // PORT: Go passes the compiler host as a `module.ResolutionHost`.
        let host = CompilerResolutionHost::new(self.host.clone());
        let host: &dyn ResolutionHost = &host;
        let automatic_type_directive_names = get_automatic_type_directive_names(
            self.opts.config.compiler_options(),
            host,
            self.ast.keys(),
        );
        if !automatic_type_directive_names.is_empty() {
            to_parse.reserve(automatic_type_directive_names.len());
            for name in &automatic_type_directive_names {
                // Under bundler module resolution, an `undefined` mode triggers the "import" condition.
                let resolution_mode = RESOLUTION_MODE_NONE;
                let (resolved, trace) = self.resolver().resolve_type_reference_directive(
                    name,
                    containing_file_name,
                    resolution_mode,
                );
                type_resolutions_in_file.insert(
                    ModeAwareCacheKey {
                        name: name.clone(),
                        mode: resolution_mode,
                    },
                    resolved.clone(),
                );
                type_resolutions_trace.extend(trace);
                if resolved.is_resolved() {
                    to_parse.push(ResolvedRef {
                        file_name: resolved.resolved_file_name.clone(),
                        path: resolved.resolved_path.clone(),
                        increase_depth: resolved.is_external_library_import,
                        include_reason: Some(new_file_include_reason(
                            FileIncludeKind::AUTOMATIC_TYPE_DIRECTIVE_FILE,
                            FileIncludeData::AutomaticTypeDirectiveFile(
                                AutomaticTypeDirectiveFileData {
                                    type_reference: name.clone(),
                                    package_id: resolved.package_id.clone(),
                                },
                            ),
                        )),
                        package_id: resolved.package_id.clone(),
                    });
                } else {
                    p_diagnostics.push(new_explaining_processing_diagnostic(
                        Some(new_file_include_reason(
                            FileIncludeKind::AUTOMATIC_TYPE_DIRECTIVE_FILE,
                            FileIncludeData::AutomaticTypeDirectiveFile(
                                AutomaticTypeDirectiveFileData {
                                    type_reference: name.clone(),
                                    package_id: PackageId::default(),
                                },
                            ),
                        )),
                        diag::Cannot_find_type_definition_file_for_0,
                        args![name],
                    ));
                }
            }
        }
        (
            to_parse,
            type_resolutions_in_file,
            type_resolutions_trace,
            p_diagnostics,
        )
    }

    // Go: fileloader.go:362 (*fileLoader).sortLibs
    // ts#64693: a stable sort, so libs with the same priority (a lib
    // replacement and the libs it replaces) keep their order.
    pub fn sort_libs(&self, lib_files: &mut [Rc<ParsedSourceFile>]) {
        // Go: fileloader.go:363 slices.SortStableFunc(libFiles, cmp.Compare on the priorities)
        crate::gostd::slices::sort_stable_func(lib_files, |f1, f2| {
            self.get_default_lib_file_priority(f1)
                .cmp(&self.get_default_lib_file_priority(f2)) as i32
        });
    }

    // Go: fileloader.go:368 (*fileLoader).getDefaultLibFilePriority
    pub fn get_default_lib_file_priority(&self, a: &ParsedSourceFile) -> usize {
        // defaultLibraryPath and a.FileName() are absolute and normalized; a prefix check should suffice.
        let default_library_path = remove_trailing_directory_separator(&self.default_library_path);
        let a_file_name = a.file_name();

        if a_file_name
            .strip_prefix(default_library_path)
            .is_some_and(|rest| rest.as_bytes().first() == Some(&DIRECTORY_SEPARATOR))
        {
            // avoid tspath.GetBaseFileName; we know these paths are already absolute and normalized.
            let basename = a_file_name
                .rsplit_once(char::from(DIRECTORY_SEPARATOR))
                .map_or(a_file_name, |(_, basename)| basename);
            if basename == "lib.d.ts" || basename == "lib.es6.d.ts" {
                return 0;
            }
            let without_prefix = basename.strip_prefix("lib.").unwrap_or(basename);
            let name = without_prefix
                .strip_suffix(".d.ts")
                .unwrap_or(without_prefix);
            if let Some(index) = LIB_MAP.iter().position(|(lib, _)| *lib == name) {
                return index.saturating_add(1);
            }
        }
        LIB_MAP.len().saturating_add(2)
    }

    // Go: fileloader.go:383 (*fileLoader).loadSourceFileMetaData
    pub fn load_source_file_meta_data(&self, file_name: &str) -> SourceFileMetaData {
        if self.opts.skip_module_resolution {
            return SourceFileMetaData {
                implied_node_format: get_implied_node_format_for_file(file_name, ""),
                ..SourceFileMetaData::default()
            };
        }

        source_file_meta_data(&*self.resolver, file_name)
    }

    // Go: fileloader.go:413 (*fileLoader).parseSourceFile
    pub fn parse_source_file(&self, t: &ParseTask) -> Option<Rc<ParsedSourceFile>> {
        let path = self.to_path(&t.normalized_file_path);
        let options = self.opts.config.compiler_options();
        let parse_options = SourceFileParseOptions {
            file_name: t.normalized_file_path.clone(),
            path,
            external_module_indicator_options: get_external_module_indicator_options(
                &t.normalized_file_path,
                options,
                &t.metadata,
            ),
            // SUBMILLI INTERVENTION (O-96): a program checked in `submilli`
            // mode parses its files in `submilli` mode's grammar (row
            // `typed-multi-catch`); Go: compiler/fileloader.go:parseSourceFile
            grammar: if options.submilli_scope().is_some() {
                Grammar::Submilli
            } else {
                Grammar::Pin
            },
        };
        // PORT: Go parses a file with a content mapper extension through its
        // mapper here (tsgo#4712); DEL-001 deleted the content mappers.
        let file = self.host.get_source_file(self.ast, &parse_options)?;
        if !file.is_parse_of(self.ast) {
            let _ = self.refused_parse.set(format!(
                "program file {} belongs to an earlier program",
                file.file_name()
            ));
            return None;
        }
        Some(file)
    }

    // Go: fileloader.go:679 (*fileLoader).isSupportedExtension
    pub fn is_supported_extension(&self, canonical_file_name: &str) -> bool {
        // PERF (buildprog1): Go `ExtensionIsOneOf` on each group, with no
        // list of borrowed names made for each group.
        self.supported_extensions_with_json_if_resolve_json_module
            .iter()
            .any(|group| {
                group
                    .iter()
                    .any(|extension| file_extension_is(canonical_file_name, extension))
            })
    }

    // Go: fileloader.go:683 (*fileLoader).getSourceFileFromReference
    // ts#64159: the "A file cannot have a reference to itself" check moved
    // to `resolve_tripleslash_path_reference`, after the extension lookup.
    // PERF (buildprog1): the file is `file_name` itself (borrowed) or a
    // name with an added extension (owned), and an empty borrowed name with
    // a diagnostic, so a caller that owns `file_name` copies no name (Go
    // returns its string).
    // The canonical name and the diagnostic text are made only when read.
    pub fn get_source_file_from_reference<'t>(
        &self,
        file_name: &'t str,
        reference_text: &str,
    ) -> (Cow<'t, str>, Option<SourceFileFromReferenceDiagnostic>) {
        let options = self.opts.config.compiler_options();
        let allow_non_ts_extensions = options.allow_non_ts_extensions.is_true();
        let diagnostic_file_name = || normalize_slashes(reference_text);
        let fs = self.host.fs();
        let failed = |diagnostic| (Cow::Borrowed(""), Some(diagnostic));

        // ts#64832
        if crate::frontend::nativepath::is_network_path(file_name) {
            return failed(SourceFileFromReferenceDiagnostic {
                message: diag::Network_path_0_is_not_supported,
                args: args![diagnostic_file_name()],
            });
        }

        if has_extension(file_name) {
            // Go `PathKey`: the name itself when the file system is case
            // sensitive (`get_canonical_file_name`).
            let canonical_file_name: Cow<str> = if fs.use_case_sensitive_file_names() {
                Cow::Borrowed(file_name)
            } else {
                Cow::Owned(get_canonical_file_name(file_name, false))
            };
            // `allowNonTsExtensions` accepts any extension but `.tsx` and the
            // JavaScript ones: JSX and JavaScript input never enter a program
            // (R-11, R-13).
            if (!allow_non_ts_extensions
                || is_tsx_file_name(file_name)
                || is_js_file_name(file_name))
                && !self.is_supported_extension(&canonical_file_name)
            {
                if has_js_file_extension(&canonical_file_name) {
                    return failed(SourceFileFromReferenceDiagnostic {
                        message: diag::File_0_is_a_JavaScript_file_Did_you_mean_to_enable_the_allowJs_option,
                        args: args![diagnostic_file_name()],
                    });
                }
                return failed(SourceFileFromReferenceDiagnostic {
                    message: diag::File_0_has_an_unsupported_extension_The_only_supported_extensions_are_1,
                    args: args![
                        diagnostic_file_name(),
                        format!("'{}'", join_flattened_extensions(&self.supported_extensions))
                    ],
                });
            }

            if !fs.file_exists(file_name) {
                return failed(SourceFileFromReferenceDiagnostic {
                    message: diag::File_0_not_found,
                    args: args![diagnostic_file_name()],
                });
            }
            return (Cow::Borrowed(file_name), None);
        }

        if allow_non_ts_extensions && fs.file_exists(file_name) {
            return (Cow::Borrowed(file_name), None);
        }

        if allow_non_ts_extensions {
            return failed(SourceFileFromReferenceDiagnostic {
                message: diag::File_0_not_found,
                args: args![diagnostic_file_name()],
            });
        }

        for ext in self.supported_extensions.first().into_iter().flatten() {
            let candidate = format!("{file_name}{ext}");
            if fs.file_exists(&candidate) {
                return (Cow::Owned(candidate), None);
            }
        }

        failed(SourceFileFromReferenceDiagnostic {
            message: diag::Could_not_resolve_the_path_0_with_the_extensions_Colon_1,
            args: args![
                diagnostic_file_name(),
                format!(
                    "'{}'",
                    join_flattened_extensions(&self.supported_extensions)
                )
            ],
        })
    }

    // Go: fileloader.go:728 (*fileLoader).resolveTripleslashPathReference
    pub fn resolve_tripleslash_path_reference(
        &self,
        module_name: &str,
        containing_file: &str,
        index: usize,
    ) -> (Option<ResolvedRef>, Option<Rc<ProcessingDiagnostic>>) {
        // ts#64159 (fileloader.go:724): Go
        // `containingFile.Directory().ResolveFile(moduleName)` normalizes the
        // name and drops a trailing separator, so `/// <reference
        // path="other/" />` finds other.ts. N kept the separator.
        let normalized_file_name = resolve_path_without_trailing_directory_separator(
            &get_directory_path(containing_file),
            &[module_name],
        );
        let containing_path = self.to_path(containing_file);
        let include_reason = new_file_include_reason(
            FileIncludeKind::REFERENCE_FILE,
            FileIncludeData::ReferencedFile(ReferencedFileData {
                file: containing_path.clone(),
                index,
            }),
        );

        let (resolved_file_name, diagnostic) =
            self.get_source_file_from_reference(&normalized_file_name, module_name);
        if let Some(diagnostic) = diagnostic {
            return (
                None,
                Some(new_explaining_processing_diagnostic(
                    Some(include_reason),
                    diagnostic.message,
                    diagnostic.args,
                )),
            );
        }
        // ts#64159 (fileloader.go:747): the check is on the resolved file,
        // so `/// <reference path="a" />` in a.ts (found as "a" + ".ts")
        // is an error too. N checked only a name with an extension.
        let resolved_file_name = resolved_file_name.into_owned();
        let resolved_path = self.to_path(&resolved_file_name);
        if containing_path == resolved_path {
            return (
                None,
                Some(new_explaining_processing_diagnostic(
                    Some(include_reason),
                    diag::A_file_cannot_have_a_reference_to_itself,
                    Vec::new(),
                )),
            );
        }

        (
            Some(ResolvedRef {
                file_name: resolved_file_name,
                path: resolved_path,
                include_reason: Some(include_reason),
                ..Default::default()
            }),
            None,
        )
    }

    // Go: fileloader.go:770 (*fileLoader).resolveTypeReferenceDirectives
    pub fn resolve_type_reference_directives(&self, t: &mut ParseTask) {
        let Some(file) = t.file.clone() else {
            self.ast
                .fail("FileLoader::resolve_type_reference_directives: the task has no parsed file");
            return;
        };
        if file.type_reference_directives.is_empty() {
            return;
        }
        let meta = t.metadata.clone();

        let mut type_resolutions_in_file: ModeAwareCache<Rc<ResolvedTypeReferenceDirective>> =
            self.ast.keys().index_map();
        type_resolutions_in_file.reserve(file.type_reference_directives.len());
        let mut type_resolutions_trace: Vec<DiagAndArgs> = Vec::new();
        for (index, ref_) in file.type_reference_directives.iter().enumerate() {
            let resolution_mode = get_mode_for_type_reference_directive_in_file(
                ref_,
                &file,
                &meta,
                self.opts.config.compiler_options(),
            );
            let (resolved, trace) = self.resolver().resolve_type_reference_directive(
                &ref_.file_name,
                file.file_name(),
                resolution_mode,
            );
            type_resolutions_in_file.insert(
                ModeAwareCacheKey {
                    name: ref_.file_name.clone(),
                    mode: resolution_mode,
                },
                resolved.clone(),
            );
            let include_reason = new_file_include_reason(
                FileIncludeKind::TYPE_REFERENCE_DIRECTIVE,
                FileIncludeData::ReferencedFile(ReferencedFileData {
                    file: t.path.clone(),
                    index,
                }),
            );
            type_resolutions_trace.extend(trace);

            if resolved.is_resolved() {
                t.add_sub_task(
                    ResolvedRef {
                        file_name: resolved.resolved_file_name.clone(),
                        path: resolved.resolved_path.clone(),
                        increase_depth: resolved.is_external_library_import,
                        include_reason: Some(include_reason),
                        package_id: resolved.package_id.clone(),
                    },
                    None,
                );
            } else {
                t.processing_diagnostics
                    .push(new_unknown_reference_processing_diagnostic(include_reason));
            }
        }

        t.type_resolutions_in_file = Some(type_resolutions_in_file);
        t.type_resolutions_trace = type_resolutions_trace;
    }

    // Go: fileloader.go:826 (*fileLoader).resolveImportsAndModuleAugmentations
    pub(crate) fn resolve_imports_and_module_augmentations(&self, t: &mut ParseTask) {
        let Some(file) = t.file.clone() else {
            self.ast.fail(
                "FileLoader::resolve_imports_and_module_augmentations: the task has no parsed file",
            );
            return;
        };
        let meta = t.metadata.clone();

        let mut module_names: Vec<Node> = Vec::with_capacity(
            file.imports
                .len()
                .saturating_add(file.module_augmentations.len())
                .saturating_add(2),
        );

        let file_name = file.file_name();
        let options_for_file = self.opts.config.compiler_options().clone();

        module_names.extend(file.imports.iter().copied());
        for imp in &file.module_augmentations {
            if imp.kind(self.ast) == SyntaxKind::StringLiteral {
                module_names.push(*imp);
            }
            // Do nothing if it's an Identifier; we don't need to do module resolution for `declare global`.
        }

        if self.opts.skip_module_resolution {
            return;
        }

        if !module_names.is_empty() {
            let mut resolutions_trace: Vec<DiagAndArgs> = Vec::new();
            let mut file_emit_mode = None;
            let mut resolutions_in_file: ModeAwareCache<Rc<ResolvedModule>> =
                self.ast.keys().index_map();
            resolutions_in_file.reserve(module_names.len());

            for (index, entry) in module_names.iter().copied().enumerate() {
                let (module_name, usage) = (entry.text(self.ast), import_usage(self.ast, entry));
                // ts#63915: a source phase import is not resolved
                // (fileloader.go:880).
                if module_name.is_empty()
                    || is_source_phase_import(self.ast, entry.parent(self.ast))
                {
                    continue;
                }

                let mode = mode_for_import_usage(
                    usage,
                    file.file_name(),
                    &meta,
                    Some(&options_for_file),
                    &mut file_emit_mode,
                );
                // Go: fileloader.go:887 (ts#64491) We know moduleName resolves to an ambient
                // module provided that moduleName:
                // - is in the list of ambient modules locally declared in the current source file.
                if file
                    .ambient_module_names
                    .iter()
                    .any(|name| name == module_name)
                {
                    if options_for_file.trace_resolution.is_true() {
                        resolutions_trace.push(DiagAndArgs {
                            message:
                                diag::Module_0_was_resolved_as_locally_declared_ambient_module_in_file_1,
                            args: vec![module_name.to_string(), file.file_name().to_string()],
                        });
                    }
                    resolutions_in_file.insert(
                        ModeAwareCacheKey {
                            name: module_name.to_string(),
                            mode,
                        },
                        Rc::new(ResolvedModule::default()),
                    );
                    continue;
                }
                let resolved_module = {
                    let (resolved_module, trace, err) =
                        self.resolver()
                            .resolve_module_name(module_name, file_name, mode);
                    if let Some(err) = err {
                        self.note_module_resolution_error(err);
                    }
                    resolutions_trace.extend(trace);
                    resolved_module.unwrap_or_else(|| Rc::new(ResolvedModule::default()))
                };
                resolutions_in_file.insert(
                    ModeAwareCacheKey {
                        name: module_name.to_string(),
                        mode,
                    },
                    resolved_module.clone(),
                );

                if !resolved_module.is_resolved() {
                    continue;
                }

                let resolved_file_name = &resolved_module.resolved_file_name;
                let resolved_path = self.resolved_path(&resolved_module);
                // tsgo#4712: Don't treat files resolved through a content
                // mapper extension as JS files.
                // PORT: nor, in Go, the redirected files of a project
                // reference; DEL-012 deleted project references.
                let is_js_file = !resolved_module.resolved_using_extra_extensions
                    && !file_extension_is_one_of(
                        resolved_file_name,
                        SUPPORTED_TS_EXTENSIONS_WITH_JSON_FLAT,
                    );

                // add file to program only if:
                // - resolution was successful
                // - noResolve is falsy
                // - module name comes from the list of imports
                // - it's not a JavaScript file

                let should_add_file = !module_name.is_empty()
                    && get_resolution_diagnostic(&options_for_file, &resolved_module, &file)
                        .is_none()
                    && !options_for_file.no_resolve.is_true()
                    && !is_js_file
                    && file
                        .imports
                        .get(index)
                        .is_some_and(|&import| import_adds_file(self.ast, import));

                if should_add_file {
                    t.add_sub_task(
                        ResolvedRef {
                            file_name: resolved_file_name.clone(),
                            path: resolved_path.clone(),
                            increase_depth: resolved_module.is_external_library_import,
                            include_reason: Some(new_file_include_reason(
                                FileIncludeKind::IMPORT,
                                FileIncludeData::ReferencedFile(ReferencedFileData {
                                    file: t.path.clone(),
                                    index,
                                }),
                            )),
                            package_id: resolved_module.package_id.clone(),
                        },
                        None,
                    );
                }
            }

            t.resolutions_in_file = Some(resolutions_in_file);
            t.resolutions_trace = resolutions_trace;
        }
    }

    // Go: fileloader.go:970 (*fileLoader).pathForLibFile
    pub fn path_for_lib_file(&self, name: &str) -> Rc<LibFile> {
        if let Some(cached) = self
            .path_for_lib_file_cache
            .read(|cache| cache.get(name).cloned())
            .flatten()
        {
            return cached;
        }

        let path = combine_paths(&self.default_library_path, &[name]);
        let lib_file = Rc::new(LibFile {
            name: name.to_string(),
            path_key: self.to_path(&path),
            path,
        });
        // A cache: a lent one keeps nothing, and the answer is the same.
        self.path_for_lib_file_cache
            .write(|cache| {
                cache
                    .entry(name.to_string())
                    .or_insert_with(|| lib_file.clone())
                    .clone()
            })
            .unwrap_or(lib_file)
    }

    /// Go `p.moduleResolutionErrorOnce.Do(func() { p.moduleResolutionError = err })`
    /// (ts#64299): keeps the first error.
    fn note_module_resolution_error(&self, err: ModuleResolutionError) {
        let _ = self.module_resolution_error.set(err);
    }

    /// Go `p.resolver`. It is set before any file is loaded.
    fn resolver(&self) -> &dyn Resolver {
        &*self.resolver
    }
}

/// Whether Go `loadSourceFileMetaData` takes the package.json `type` of the
/// scope of `file_name` (fileloader.go:397 to :400): for a path under
/// `/node_modules/`.
pub fn package_json_type_applies(file_name: &str) -> bool {
    file_name.contains("/node_modules/")
}

/// The body of Go `(*fileLoader).loadSourceFileMetaData` with the loader's
/// resolver as a parameter.
// Go: fileloader.go:383 (*fileLoader).loadSourceFileMetaData
// PORT: the scope is the parts of it that this function reads
// (`PackageScope`).
pub(crate) fn source_file_meta_data(
    resolver: &dyn Resolver,
    file_name: &str,
) -> SourceFileMetaData {
    let directory = get_directory_path(file_name);
    let package_json_scope =
        PackageScope::of(resolver.get_package_scope_for_path(&directory).as_deref());
    meta_of_package_scope(package_json_scope, file_name)
}

/// The metadata of `file_name` in the package scope `package_json_scope`
/// (`source_file_meta_data` after its scope lookup).
// Go: fileloader.go:383 (*fileLoader).loadSourceFileMetaData
pub(crate) fn meta_of_package_scope(
    package_json_scope: Option<PackageScope>,
    file_name: &str,
) -> SourceFileMetaData {
    let mut package_json_type = String::new();
    let mut package_json_directory = String::new();
    if let Some(scope) = package_json_scope {
        package_json_directory = scope.package_directory;
        if let Some(value) = scope.type_
            && package_json_type_applies(file_name)
        {
            package_json_type = value;
        }
    }

    let implied_node_format = get_implied_node_format_for_file(file_name, &package_json_type);
    SourceFileMetaData {
        package_json_type,
        package_json_directory,
        implied_node_format,
    }
}

// Go: fileloader.go:1038 getModeForTypeReferenceDirectiveInFile
pub fn get_mode_for_type_reference_directive_in_file(
    ref_: &FileReference,
    file: &ParsedSourceFile,
    meta: &SourceFileMetaData,
    options: &CompilerOptions,
) -> ResolutionMode {
    if ref_.resolution_mode != RESOLUTION_MODE_NONE {
        ref_.resolution_mode
    } else {
        get_default_resolution_mode_for_file(file.file_name(), meta, options)
    }
}

// Go: fileloader.go:1046 getDefaultResolutionModeForFile
// PORT: private, because program.rs has a public
// `get_default_resolution_mode_for_file` (Go program.go) with another shape.
pub(crate) fn get_default_resolution_mode_for_file(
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

// Go: fileloader.go:1054 getModeForUsageLocation
// PORT: private, because program.rs has a public `get_mode_for_usage_location`
// (Go program.go) with another shape. Go `options` can be nil (`None`). The
// node reads are `import_usage`, and the rest is `mode_for_import_usage`.
pub(crate) fn get_mode_for_usage_location(
    ast: &Ast,
    file_name: &str,
    meta: &SourceFileMetaData,
    usage: Node,
    options: Option<&CompilerOptions>,
) -> ResolutionMode {
    mode_for_import_usage(
        import_usage(ast, usage),
        file_name,
        meta,
        options,
        &mut None,
    )
}

/// What Go `getModeForUsageLocation` reads of a module name node: a
/// resolution-mode override, or the kind of usage that
/// `getEmitSyntaxForUsageLocationWorker` tells apart (`import_usage`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImportUsage {
    /// The `resolution-mode` of a type-only import or export, or of an
    /// import type.
    Override(ResolutionMode),
    /// `require(...)`, or `import x = require(...)`.
    Require,
    /// `import(...)`.
    ImportCall,
    /// `import.source(...)` (ts#63915).
    SourcePhaseImportCall,
    /// Any other module name.
    Other,
}

/// The node reads of Go `getModeForUsageLocation` for the module name
/// `usage`, in their order, and those of
/// `getEmitSyntaxForUsageLocationWorker` (`emit_usage`).
// Go: fileloader.go:1054 getModeForUsageLocation
fn import_usage(ast: &Ast, usage: Node) -> ImportUsage {
    let parent = usage.parent(ast);
    if is_import_declaration(ast, parent)
        || is_export_declaration(ast, parent)
        || is_js_doc_import_tag(ast, parent)
    {
        let is_type_only = is_exclusively_type_only_import_or_export(ast, parent);
        if is_type_only {
            // PORT: the Go switch on the parent kind reads `Attributes` of
            // the import declaration, export declaration or JSDoc import tag.
            // `Node::attributes` reads the field of each of these kinds.
            let (override_, ok) = match parent.kind(ast) {
                SyntaxKind::ImportDeclaration
                | SyntaxKind::ExportDeclaration
                | SyntaxKind::JsDocImportTag => parent
                    .attributes(ast)
                    .get_resolution_mode_override(ast, None),
                _ => (RESOLUTION_MODE_NONE, false),
            };
            if ok {
                return ImportUsage::Override(override_);
            }
        }
    }
    if is_literal_type_node(ast, parent) && is_import_type_node(ast, parent.parent(ast)) {
        let (override_, ok) = parent
            .parent(ast)
            .attributes(ast)
            .get_resolution_mode_override(ast, None);
        if ok {
            return ImportUsage::Override(override_);
        }
    }
    emit_usage(ast, parent)
}

/// The node reads of Go `getEmitSyntaxForUsageLocationWorker` for a module
/// name whose parent is `parent`.
// Go: fileloader.go:1092 getEmitSyntaxForUsageLocationWorker
fn emit_usage(ast: &Ast, parent: Node) -> ImportUsage {
    if is_require_call(ast, parent, false /*requireStringLiteralLikeArgument*/)
        || is_external_module_reference(ast, parent)
            && is_import_equals_declaration(ast, parent.parent(ast))
    {
        return ImportUsage::Require;
    }
    let call = walk_up_parenthesized_expressions(ast, parent);
    if is_import_call(ast, call) {
        // ts#63915
        if is_source_phase_import_call(ast, call) {
            return ImportUsage::SourcePhaseImportCall;
        }
        return ImportUsage::ImportCall;
    }
    ImportUsage::Other
}

/// Go `getModeForUsageLocation` for a module name of `usage` in
/// `file_name`. `file_emit_mode` keeps the file's emit format for the other
/// names of the file (`emit_syntax_for_usage`).
// Go: fileloader.go:1054 getModeForUsageLocation
pub(crate) fn mode_for_import_usage(
    usage: ImportUsage,
    file_name: &str,
    meta: &SourceFileMetaData,
    options: Option<&CompilerOptions>,
    file_emit_mode: &mut Option<ModuleKind>,
) -> ResolutionMode {
    if let ImportUsage::Override(mode) = usage {
        return mode;
    }
    if let Some(options) = options {
        if import_syntax_affects_module_resolution(options) {
            return emit_syntax_for_usage(usage, file_name, meta, file_emit_mode);
        }
    }

    RESOLUTION_MODE_NONE
}
/// Whether an import adds its file to the program, as far as the node
/// tells (Go `resolveImportsAndModuleAugmentations`: a JSDoc import of a TS
/// file adds no file).
// Go: fileloader.go (*fileLoader).resolveImportsAndModuleAugmentations, the
// importIndex condition (fileloader.go:934)
fn import_adds_file(ast: &Ast, import: Node) -> bool {
    !import.flags(ast).intersects(NodeFlags::JS_DOC)
}

// Go: fileloader.go:1086 importSyntaxAffectsModuleResolution
fn import_syntax_affects_module_resolution(options: &CompilerOptions) -> bool {
    options.get_resolve_package_json_exports() || options.get_resolve_package_json_imports()
}

// Go: fileloader.go:1092 getEmitSyntaxForUsageLocationWorker
pub(crate) fn get_emit_syntax_for_usage_location_worker(
    ast: &Ast,
    file_name: &str,
    meta: &SourceFileMetaData,
    usage: Node,
) -> ResolutionMode {
    emit_syntax_for_usage(
        emit_usage(ast, usage.parent(ast)),
        file_name,
        meta,
        &mut None,
    )
}

/// Go `getEmitSyntaxForUsageLocationWorker` for a module name of `usage`
/// (`emit_usage`). `file_emit_mode` keeps Go `GetEmitModuleFormatOfFileWorker`
/// of the file, which reads only the file name, the options and the
/// metadata, for the other names of the file.
// Go: fileloader.go:1092 getEmitSyntaxForUsageLocationWorker
fn emit_syntax_for_usage(
    usage: ImportUsage,
    file_name: &str,
    meta: &SourceFileMetaData,
    file_emit_mode: &mut Option<ModuleKind>,
) -> ResolutionMode {
    if usage == ImportUsage::Require {
        return ModuleKind::COMMON_JS;
    }
    let file_emit_mode = *file_emit_mode
        .get_or_insert_with(|| get_emit_module_format_of_file_worker(file_name, meta));
    // ts#63915: `import.source(...)` is ESNext syntax (fileloader.go:1092).
    if usage == ImportUsage::SourcePhaseImportCall {
        return ModuleKind::ES_NEXT;
    }
    if usage == ImportUsage::ImportCall {
        return file_emit_mode;
    }
    file_emit_mode
}

/// Go `tspath.SupportedTSExtensions` without `.tsx`: a `.tsx` file never
/// enters a program, as JSX is deleted (R-11, D-046). Module resolution
/// keeps the tspath tables, so it still tries `.tsx` and reports a `.tsx`
/// result with TS6142 (`get_resolution_diagnostic`).
const SUPPORTED_TS_SOURCE_EXTENSIONS: &[&[&str]] = &[
    &[EXTENSION_TS, EXTENSION_DTS],
    &[EXTENSION_CTS, EXTENSION_DCTS],
    &[EXTENSION_MTS, EXTENSION_DMTS],
];

// Go: tsoptions/tsconfigparsing.go:1946 GetSupportedExtensions
// PORT: Go returns the shared tspath tables; this returns owned copies of
// the tables without `.tsx` (D-046).
pub fn get_supported_extensions() -> Vec<Vec<String>> {
    SUPPORTED_TS_SOURCE_EXTENSIONS
        .iter()
        .map(|group| group.iter().map(|ext| (*ext).to_string()).collect())
        .collect()
}

// Go: tsoptions/tsconfigparsing.go:1970 GetSupportedExtensionsWithJsonIfResolveJsonModule
pub fn get_supported_extensions_with_json_if_resolve_json_module(
    compiler_options: &CompilerOptions,
) -> Vec<Vec<String>> {
    let mut extensions = get_supported_extensions();
    if compiler_options.get_resolve_json_module() {
        extensions.push(vec![EXTENSION_JSON.to_string()]);
    }
    extensions
}

/// The file name ends in `extension`, in any case.
fn has_extension_in_any_case(file_name: &str, extension: &str) -> bool {
    file_name
        .len()
        .checked_sub(extension.len())
        .and_then(|start| file_name.as_bytes().get(start..))
        .is_some_and(|tail| tail.eq_ignore_ascii_case(extension.as_bytes()))
}

/// The file name ends in `.tsx`, in any case. A `.tsx` file never enters a
/// program, not even under `allowNonTsExtensions`: JSX input is deleted
/// (R-11, D-046).
pub(crate) fn is_tsx_file_name(file_name: &str) -> bool {
    has_extension_in_any_case(file_name, EXTENSION_TSX)
}

/// The file name has a JavaScript extension, in any case. A JavaScript file
/// never enters a program, not even under `allowNonTsExtensions` (R-13,
/// D-048).
pub(crate) fn is_js_file_name(file_name: &str) -> bool {
    SUPPORTED_JS_EXTENSIONS_FLAT
        .iter()
        .any(|extension| has_extension_in_any_case(file_name, extension))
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
mod tests {
    use super::*;

    /// `Program::load`, which these tests expect to pass.
    fn new_program(opts: ProgramOptions) -> Program {
        Program::load(opts).expect("a load gives new files")
    }

    use crate::frontend::bundled;
    use crate::frontend::vfs::osvfs_fs;

    /// Writes `files` (path, text) and a tsconfig.json with `tsconfig` to a
    /// temp dir, loads the program and returns its file names in program
    /// order: paths relative to the dir, or the base name for a lib file.
    fn program_file_names(
        ast: &Ast,
        label: &str,
        tsconfig: &str,
        files: &[(&str, &str)],
    ) -> Vec<String> {
        program_file_names_with(ast, label, tsconfig, files, |_| {})
    }

    /// `program_file_names` with the read options edited by `edit`, for an
    /// internal option that a test project does not set.
    fn program_file_names_with(
        ast: &Ast,
        label: &str,
        tsconfig: &str,
        files: &[(&str, &str)],
        edit: impl FnOnce(&mut CompilerOptions),
    ) -> Vec<String> {
        let dir = std::env::temp_dir().join(format!(
            "submilli_tsc_file_loader_{label}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::write(dir.join("tsconfig.json"), tsconfig).unwrap();
        let cwd = dir.to_string_lossy().replace('\\', "/");
        let fs = bundled::wrap_fs(osvfs_fs());
        let mut config = super::super::test_config::input_of_text(tsconfig, &cwd).unwrap();
        let mut options = (*config.compiler_options).clone();
        edit(&mut options);
        config.compiler_options = Rc::new(options);
        let host = new_cached_fs_compiler_host(
            &cwd,
            fs,
            &bundled::lib_path(),
            None,
            &submilli_tsc_core::hashing::KeyedState::for_tests(),
        );
        let processed = process_all_program_files_of(
            ast,
            ProgramOptions {
                host,
                config: Rc::new(config),
                typings_location: String::new(),
                project_name: String::new(),
                create_module_resolver: None,
                skip_module_resolution: false,
            },
        );
        let _ = std::fs::remove_dir_all(&dir);
        let prefix = format!("{cwd}/");
        processed
            .files
            .iter()
            .map(|file| match file.file_name().strip_prefix(&prefix) {
                Some(relative) => relative.to_string(),
                None => get_base_file_name(file.file_name()),
            })
            .collect()
    }

    /// Loads a one-file project with `compilerOptions` and returns the base
    /// names of the lib files in the program.
    fn lib_file_names(ast: &Ast, label: &str, compiler_options: &str) -> Vec<String> {
        program_file_names(
            ast,
            label,
            &format!(r#"{{ "compilerOptions": {compiler_options}, "files": ["a.ts"] }}"#),
            &[("a.ts", "export const a = 1;\n")],
        )
        .into_iter()
        .filter(|name| name.starts_with("lib."))
        .collect()
    }

    // DEL-008 (D-046): `allowNonTsExtensions` admits a `.vue` root as in
    // the pin, but not a `.tsx` root, in any case.
    #[test]
    fn allow_non_ts_extensions_does_not_admit_tsx_or_js() {
        let ast = &Ast::for_tests();
        let names: Vec<String> = program_file_names_with(
            ast,
            "non_ts_tsx",
            r#"{ "compilerOptions": { "types": [] },
                 "files": ["a.tsx", "b.TSX", "c.vue", "d.ts",
                           "e.js", "f.jsx", "g.mjs", "h.cjs", "i.JS"] }"#,
            &[
                ("a.tsx", "export const a = 1;\n"),
                ("b.TSX", "export const b = 1;\n"),
                ("c.vue", "export const c = 1;\n"),
                ("d.ts", "export const d = 1;\n"),
                ("e.js", "export const e = 1;\n"),
                ("f.jsx", "export const f = 1;\n"),
                ("g.mjs", "export const g = 1;\n"),
                ("h.cjs", "exports.h = 1;\n"),
                ("i.JS", "export const i = 1;\n"),
            ],
            |options| options.allow_non_ts_extensions = Tristate::True,
        )
        .into_iter()
        .filter(|name| !name.starts_with("lib."))
        .collect();
        assert_eq!(names, ["c.vue", "d.ts"]);
    }

    #[test]
    fn tsx_file_names_in_any_case() {
        for (name, tsx) in [
            ("a.tsx", true),
            ("A.TSX", true),
            ("é.Tsx", true),
            (".tsx", true),
            ("a.ts", false),
            ("a.d.ts", false),
            ("tsx", false),
            ("é", false),
            ("", false),
        ] {
            assert_eq!(is_tsx_file_name(name), tsx, "{name}");
        }
    }

    #[test]
    fn js_file_names_in_any_case() {
        for (name, js) in [
            ("a.js", true),
            ("A.JS", true),
            ("a.Jsx", true),
            ("a.mJS", true),
            ("é.CJS", true),
            (".js", true),
            ("a.ts", false),
            ("a.json", false),
            ("a.d.ts", false),
            ("js", false),
            ("", false),
        ] {
            assert_eq!(is_js_file_name(name), js, "{name}");
        }
    }

    // Go `compilerOptions.Lib == nil` loads the default lib. An explicit
    // empty list is not nil, so it loads no lib.
    #[test]
    fn empty_lib_list_loads_no_lib() {
        let ast = &Ast::for_tests();
        assert_eq!(
            lib_file_names(ast, "empty", r#"{ "lib": [] }"#),
            Vec::<String>::new()
        );
    }

    // DEL-011 (D-049): the library comes from the program input. No library
    // means no lib file at all, and a lib reference finds nothing to load,
    // as under the pin's `noLib`.
    #[test]
    fn a_program_without_a_library_loads_no_lib_file() {
        let ast = &Ast::for_tests();
        let files = [(
            "a.ts",
            "/// <reference lib=\"es2015.core\" />\nexport const a = 1;\n",
        )];
        let no_library =
            r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.ts"] }"#;
        assert_eq!(
            program_file_names(ast, "no_library", no_library, &files),
            ["a.ts"]
        );
        let library =
            r#"{ "compilerOptions": { "lib": ["es5"], "types": [] }, "files": ["a.ts"] }"#;
        let names = program_file_names(ast, "library", library, &files);
        assert!(names.iter().any(|name| name == "lib.es5.d.ts"), "{names:?}");
        assert!(
            names.iter().any(|name| name == "lib.es2015.core.d.ts"),
            "{names:?}"
        );
    }

    /// A temp dir with `files` and a `tsconfig.json` with `tsconfig`, its
    /// parsed config and a compiler host on it. The caller removes the dir.
    fn ts64519_project(
        label: &str,
        tsconfig: &str,
        files: &[(&str, &str)],
    ) -> (std::path::PathBuf, String, Rc<ProgramInput>) {
        let dir = std::env::temp_dir().join(format!(
            "submilli_tsc_ts64519_{label}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::write(dir.join("tsconfig.json"), tsconfig).unwrap();
        let cwd = dir.to_string_lossy().replace('\\', "/");
        let config = super::super::test_config::input_of_text(tsconfig, &cwd).unwrap();
        (dir, cwd, Rc::new(config))
    }

    /// A fresh compiler host on the OS file system in `cwd`.
    fn ts64519_host(cwd: &str) -> Rc<dyn CompilerHost> {
        new_cached_fs_compiler_host(
            cwd,
            bundled::wrap_fs(osvfs_fs()),
            &bundled::lib_path(),
            None,
            &submilli_tsc_core::hashing::KeyedState::for_tests(),
        )
    }

    fn ts64519_options(
        host: Rc<dyn CompilerHost>,
        config: &Rc<ProgramInput>,
        create_module_resolver: Option<CreateModuleResolver>,
    ) -> ProgramOptions {
        ProgramOptions {
            host,
            config: config.clone(),
            typings_location: String::new(),
            project_name: String::new(),
            create_module_resolver,
            skip_module_resolution: false,
        }
    }

    /// A module resolver that fails every module name, as an API resolver
    /// whose callback fails (ts#64299).
    struct FailingResolver(DefaultResolver);

    impl Resolver for FailingResolver {
        fn resolve_module_name(
            &self,
            _module_name: &str,
            _containing_file: &str,
            _resolution_mode: ResolutionMode,
        ) -> (
            Option<Rc<ResolvedModule>>,
            Vec<DiagAndArgs>,
            Option<ModuleResolutionError>,
        ) {
            (
                None,
                Vec::new(),
                Some(ModuleResolutionError::new("resolver failed")),
            )
        }
        fn resolve_module_name_from_directory(
            &self,
            module_name: &str,
            containing_directory: &str,
            resolution_mode: ResolutionMode,
        ) -> (
            Option<Rc<ResolvedModule>>,
            Vec<DiagAndArgs>,
            Option<ModuleResolutionError>,
        ) {
            let (resolved, trace, err) = self.0.resolve_module_name_from_directory(
                module_name,
                containing_directory,
                resolution_mode,
            );
            (Some(resolved), trace, err)
        }
        fn resolve_type_reference_directive(
            &self,
            name: &str,
            containing_file: &str,
            resolution_mode: ResolutionMode,
        ) -> (Rc<ResolvedTypeReferenceDirective>, Vec<DiagAndArgs>) {
            self.0
                .resolve_type_reference_directive(name, containing_file, resolution_mode)
        }
        fn get_resolution_data(&self) -> Rc<ResolutionData> {
            self.0.get_resolution_data()
        }
        fn get_package_scope_for_path(&self, directory: &str) -> Option<Rc<InfoCacheEntry>> {
            self.0.get_package_scope_for_path(directory)
        }
        fn package_json_cache_entries(
            &self,
            f: &mut dyn FnMut(&Path, PackageJsonCacheEntry<'_>) -> bool,
        ) {
            self.0.package_json_cache_entries(f);
        }
        fn resolve_package_directory(
            &self,
            module_name: &str,
            containing_file: &str,
            resolution_mode: ResolutionMode,
        ) -> Option<ResolvedModule> {
            self.0
                .resolve_package_directory(module_name, containing_file, resolution_mode)
        }
    }

    // Go: compiler/program_test.go:80 TestIncludeReasonDiagnosticsAreProgramLocal
    // (ts#64519). PORT: Go compares the cached pointers of two programs that
    // share a reason. Here a load of its own makes the second program, and a
    // reason of the first still caches its diagnostics in the program that
    // reads them.
    #[test]
    fn include_reason_diagnostics_are_program_local() {
        let (dir, cwd, config) = ts64519_project(
            "reasons",
            r#"{"compilerOptions":{"noLib":true},"files":["index.ts"]}"#,
            &[("index.ts", "export const a = 1;")],
        );
        let old = new_program(ts64519_options(ts64519_host(&cwd), &config, None));
        let new = new_program(ts64519_options(ts64519_host(&cwd), &config, None));
        let path = old
            .get_source_file(&format!("{cwd}/index.ts"))
            .unwrap()
            .path()
            .clone();
        let reason = old.get_include_reasons()[&path][0].clone();
        for relative in [false, true] {
            let old_diagnostic = reason.to_diagnostic(old.ast(), &old, relative, "");
            assert_eq!(
                old.include_processor.reason_diagnostics.borrow().len(),
                usize::from(relative) + 1
            );
            assert_eq!(
                new.include_processor.reason_diagnostics.borrow().len(),
                usize::from(relative)
            );
            let new_diagnostic = reason.to_diagnostic(new.ast(), &new, relative, "");
            assert_eq!(
                new.include_processor.reason_diagnostics.borrow().len(),
                usize::from(relative) + 1
            );
            assert_eq!(new_diagnostic.message_text(), old_diagnostic.message_text());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Go: compiler/program.go:397 (ts#64519): a program keeps the error of its
    // module resolver, and a program of the default resolver has none. (The
    // reuse that the error blocks in Go went with program updates, ARC-009.)
    #[test]
    fn module_resolver_error_is_kept_on_the_program() {
        let (dir, cwd, config) = ts64519_project(
            "resolver_error",
            r#"{"compilerOptions":{"noLib":true},"files":["index.ts"]}"#,
            &[
                (
                    "index.ts",
                    r#"import { b } from "./b"; export const a = b;"#,
                ),
                ("b.ts", "export const b = 1;"),
            ],
        );
        let failing: CreateModuleResolver = Rc::new(|options: ResolverOptions| {
            let resolver: Rc<dyn Resolver> = Rc::new(FailingResolver(new_resolver(options)));
            resolver
        });
        let p = new_program(ts64519_options(ts64519_host(&cwd), &config, Some(failing)));
        assert!(p.module_resolution_error().is_some());
        // The default resolver resolves the import.
        let p = new_program(ts64519_options(ts64519_host(&cwd), &config, None));
        assert!(p.module_resolution_error().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Go: compiler/program_test.go:95 TestProgramHostsAndFactories (ts#64519):
    // a load calls the module resolver factory that it is given once.
    // PORT: the update half of the Go test went with program updates
    // (ARC-009).
    #[test]
    fn a_load_calls_its_resolver_factory_once() {
        let (dir, cwd, config) = ts64519_project(
            "factories",
            r#"{"compilerOptions":{"noLib":true},"files":["index.ts"]}"#,
            &[
                (
                    "index.ts",
                    r#"import { b } from "./b"; export const a = b;"#,
                ),
                ("b.ts", "export const b = 1;"),
            ],
        );
        let resolvers = Rc::new(Cell::new(0));
        let counting: CreateModuleResolver = {
            let resolvers = resolvers.clone();
            Rc::new(move |options: ResolverOptions| {
                resolvers.set(resolvers.get() + 1);
                let resolver: Rc<dyn Resolver> = Rc::new(new_resolver(options));
                resolver
            })
        };
        let _p = new_program(ts64519_options(ts64519_host(&cwd), &config, Some(counting)));
        assert_eq!(resolvers.get(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Go: compiler/program_test.go:483 TestImportSourceProgram (ts#63915)
    #[test]
    fn import_source_program() {
        for (name, source, evaluation) in [
            (
                "static",
                r#"import source a from "./a.js";"#,
                r#"import { a as value } from "./a.js";"#,
            ),
            (
                "dynamic",
                r#"import.source("./a.js");"#,
                r#"import("./a.js");"#,
            ),
        ] {
            let content =
                format!(r#"{source}import source b from "missing"; import.source("other");"#);
            let (dir, cwd, config) = ts64519_project(
                &format!("import_source_{name}"),
                r#"{"compilerOptions":{"module":"esnext","noLib":true},"files":["index.ts"]}"#,
                &[("index.ts", &content), ("a.ts", "export const a = 1;")],
            );
            let index = format!("{cwd}/index.ts");
            let a = format!("{cwd}/a.ts");
            let program = new_program(ts64519_options(ts64519_host(&cwd), &config, None));
            let file = program.get_source_file(&index).unwrap();
            assert!(program.get_source_file(&a).is_none(), "{name}");
            assert!(
                program
                    .resolved_modules
                    .get(file.path())
                    .is_none_or(|resolutions| resolutions.is_empty()),
                "{name}"
            );
            assert!(program.get_unresolved_imports().is_empty(), "{name}");
            assert!(
                program.unresolved_package_names(program.ast()).is_empty(),
                "{name}"
            );
            let assert_resolutions = |program: &Program, file: &ParsedSourceFile| {
                let ast = program.ast();
                for &specifier in &file.imports {
                    let resolved =
                        program.get_resolved_module_from_module_specifier(ast, file, specifier);
                    assert_eq!(
                        resolved.is_some_and(|resolved| resolved.is_resolved()),
                        !is_source_phase_import(ast, specifier.parent(ast)),
                        "{name}"
                    );
                }
            };

            let edited = format!("{evaluation}{}", content.strip_prefix(source).unwrap());
            std::fs::write(dir.join("index.ts"), &edited).unwrap();
            let program = new_program(ts64519_options(ts64519_host(&cwd), &config, None));
            assert!(program.get_source_file(&a).is_some(), "{name}");
            assert_resolutions(&program, &program.get_source_file(&index).unwrap());

            std::fs::write(dir.join("index.ts"), &content).unwrap();
            let program = new_program(ts64519_options(ts64519_host(&cwd), &config, None));
            assert!(program.get_source_file(&a).is_none(), "{name}");

            std::fs::write(dir.join("index.ts"), format!("{evaluation}{content}")).unwrap();
            let program = new_program(ts64519_options(ts64519_host(&cwd), &config, None));
            let file = program.get_source_file(&index).unwrap();
            assert_resolutions(&program, &file);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    // ts#64159 (fileloader.go:747): "A file cannot have a reference to
    // itself" is checked on the resolved file, so a reference without an
    // extension that resolves to its own file is TS1006 too. A reference to
    // another spelling that does not exist stays "not found".
    #[test]
    fn triple_slash_self_reference_is_checked_after_resolution() {
        let (dir, _cwd, config) = ts64519_project(
            "self_reference",
            r#"{"compilerOptions":{"noLib":true},"files":["a.ts","b.ts","c.ts"]}"#,
            &[
                (
                    "a.ts",
                    "/// <reference path=\"a\" />\nexport const a = 1;\n",
                ),
                (
                    "b.ts",
                    "/// <reference path=\"./b.ts\" />\nexport const b = 1;\n",
                ),
                (
                    "c.ts",
                    "/// <reference path=\"./C.ts\" />\nexport const c = 1;\n",
                ),
            ],
        );
        let cwd = _cwd;
        let program = new_program(ts64519_options(ts64519_host(&cwd), &config, None));
        let ast = program.ast();
        let codes = |name: &str| {
            let file = program.get_source_file(&format!("{cwd}/{name}")).unwrap();
            program
                .include_processor
                .with_diagnostics(ast, &program, |collection| {
                    collection.get_diagnostics_for_file(ast, file.root)
                })
                .unwrap()
                .iter()
                .map(Diagnostic::code)
                .collect::<Vec<_>>()
        };
        assert_eq!(codes("a.ts"), [1006]);
        assert_eq!(codes("b.ts"), [1006]);
        // On a case-insensitive file system (macOS, Windows) "./C.ts" is c.ts
        // itself, so Go reports TS1006 there too.
        let c_is_self = std::path::Path::new(&format!("{cwd}/C.ts")).exists();
        assert_eq!(codes("c.ts"), [if c_is_self { 1006 } else { 6053 }]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ts#64159 (fileloader.go:724): a triple-slash path reference resolves
    // like Go `ResolveFile`, which drops a trailing separator. So "other/"
    // finds other.ts, and "h/" in h.ts is a self reference (TS1006). N gave
    // TS6231 and TS6054 here.
    #[test]
    fn triple_slash_reference_drops_a_trailing_separator() {
        let (dir, cwd, config) = ts64519_project(
            "trailing_separator",
            r#"{"compilerOptions":{"noLib":true},"files":["main.ts","h.ts"]}"#,
            &[
                (
                    "main.ts",
                    concat!(
                        "/// <reference path=\"other/\" />\n",
                        "/// <reference path=\"./third//\" />\n",
                        "/// <reference path=\"dir/\" />\n",
                        "/// <reference path=\"dir/inner/\" />\n",
                        "/// <reference path=\"fourth.ts/\" />\n",
                        "export {};\n",
                    ),
                ),
                ("other.ts", "declare const otherValue: number;\n"),
                ("third.ts", "declare const thirdValue: number;\n"),
                ("dir.ts", "declare const dirValue: number;\n"),
                ("dir/inner.ts", "declare const innerValue: number;\n"),
                ("fourth.ts", "declare const fourthValue: number;\n"),
                (
                    "h.ts",
                    "/// <reference path=\"h/\" />\nexport const h = 1;\n",
                ),
            ],
        );
        let program = new_program(ts64519_options(ts64519_host(&cwd), &config, None));
        let ast = program.ast();
        let codes = |name: &str| {
            let file = program.get_source_file(&format!("{cwd}/{name}")).unwrap();
            program
                .include_processor
                .with_diagnostics(ast, &program, |collection| {
                    collection.get_diagnostics_for_file(ast, file.root)
                })
                .unwrap()
                .iter()
                .map(Diagnostic::code)
                .collect::<Vec<_>>()
        };
        assert_eq!(codes("main.ts"), [] as [i32; 0]);
        assert_eq!(codes("h.ts"), [1006]);
        // program.go:280 `GetSourceFileFromReference` resolves the same way.
        let main = program.get_source_file(&format!("{cwd}/main.ts")).unwrap();
        let referenced: Vec<_> = main
            .referenced_files
            .iter()
            .map(|r| {
                program
                    .get_source_file_from_reference(&main, r)
                    .map(|file| file.file_name().to_string())
            })
            .collect();
        let expected: Vec<_> = [
            "other.ts",
            "third.ts",
            "dir.ts",
            "dir/inner.ts",
            "fourth.ts",
        ]
        .iter()
        .map(|name| Some(format!("{cwd}/{name}")))
        .collect();
        assert_eq!(referenced, expected);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
