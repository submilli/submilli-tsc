//! Go `internal/compiler/program.go` lines 1 to 444: program options, the
//! `Program` struct, construction and the simple accessors. `Program` owns one
//! compilation: its `Ast`, options, loaded files, binder symbols and tables.
//! `crate::program` holds the free functions that read it.

use crate::frontend::prelude::*;
use std::cell::OnceCell;
use submilli_tsc_core::budget::Budget;
use submilli_tsc_core::hashing::{KeyedHashMap, KeyedHashSet, KeyedState};

/// What a program compiles (Go `tsoptions.ParsedCommandLine` without the
/// configuration file): the checking options, the root files and the
/// library. A library is ordinary declaration files that the caller names:
/// the program has no target to choose them by (D-025).
#[derive(Clone, Debug, Default)]
pub struct ProgramInput {
    pub compiler_options: Rc<CompilerOptions>,
    pub root_files: Vec<String>,
    /// The file names (`lib.es5.d.ts`) of the library's root files in the
    /// host's default library directory. `None` is no library at all: a
    /// `/// <reference lib="..."/>` is then ignored, as under the pin's
    /// `noLib`.
    pub library: Option<Vec<String>>,
    /// The directory that the program's paths resolve against.
    pub base_directory: String,
}

impl ProgramInput {
    /// `options`, with the library's root files, in the current directory
    /// `base_directory`.
    #[must_use]
    pub fn new(
        compiler_options: Rc<CompilerOptions>,
        root_files: Vec<String>,
        library: Option<Vec<String>>,
        base_directory: String,
    ) -> ProgramInput {
        ProgramInput {
            compiler_options,
            root_files,
            library,
            base_directory,
        }
    }

    // Go: tsoptions/parsedcommandline.go:713 (*ParsedCommandLine).CompilerOptions
    #[must_use]
    pub fn compiler_options(&self) -> &Rc<CompilerOptions> {
        &self.compiler_options
    }

    // Go: tsoptions/parsedcommandline.go:729 (*ParsedCommandLine).FileNames
    #[must_use]
    pub fn file_names(&self) -> &[String] {
        &self.root_files
    }
}

/// Go `compiler.ProgramOptions`.
// Go: program.go:38 ProgramOptions (ts#64519: it embeds ProgramConfig,
// ProgramHosts and ProgramFactories)
// PORT: Go callers name each embedded part. The Rust literal keeps the flat
// field list, so callers do not change; `split` gives the three parts, and
// the program keeps only the config and the hosts.
// PORT: `CreateCheckerPool` went with the language server's pool (DEL-001,
// DEL-006); the checker pool is in program.rs.
// `Tracing` went with tracing (DEL-004). `UseSourceOfProjectReference` went
// with project references (DEL-012). `SingleThreaded` went with the
// threads (DEL-006): every program is checked as Go checks a
// `--singleThreaded` one (D-005).
#[derive(Clone)]
pub struct ProgramOptions {
    pub host: Rc<dyn CompilerHost>,
    pub config: Rc<ProgramInput>,
    pub typings_location: String,
    pub project_name: String,
    // ts#64299. PORT: a nil Go func is `None`.
    pub create_module_resolver: Option<CreateModuleResolver>,
    // SkipModuleResolution avoids all module and type reference resolution while
    // still collecting import metadata needed for emit.
    pub skip_module_resolution: bool,
}

/// Go `ProgramFactories.CreateModuleResolver` (ts#64299).
pub type CreateModuleResolver = Rc<dyn Fn(ResolverOptions) -> Rc<dyn Resolver>>;

impl ProgramOptions {
    /// The Go embedded parts of the options (ts#64519).
    #[must_use]
    pub fn split(self) -> (ProgramConfig, ProgramHosts, ProgramFactories) {
        (
            ProgramConfig {
                config: self.config,
                typings_location: self.typings_location,
                project_name: self.project_name,
                skip_module_resolution: self.skip_module_resolution,
            },
            ProgramHosts { host: self.host },
            ProgramFactories {
                create_module_resolver: self.create_module_resolver,
            },
        )
    }
}

/// Go `compiler.ProgramConfig`: the options that a program keeps (ts#64519).
// Go: program.go:44 ProgramConfig
// PORT: no `UseSourceOfProjectReference` or `SingleThreaded` (see
// `ProgramOptions`).
#[derive(Clone)]
pub struct ProgramConfig {
    pub config: Rc<ProgramInput>,
    pub typings_location: String,
    pub project_name: String,
    // SkipModuleResolution avoids all module and type reference resolution while
    // still collecting import metadata needed for emit.
    pub skip_module_resolution: bool,
}

/// Go `compiler.ProgramHosts` (ts#64519).
// Go: program.go:55 ProgramHosts
// PORT: `Tracing` went with tracing (DEL-004).
#[derive(Clone)]
pub struct ProgramHosts {
    pub host: Rc<dyn CompilerHost>,
}

/// Go `compiler.ProgramFactories`: used while the program is built, not
/// kept by it (ts#64519).
// Go: program.go:60 ProgramFactories
// PORT: `CreateCheckerPool` went with the language server's pool (DEL-001).
#[derive(Clone, Default)]
pub struct ProgramFactories {
    pub create_module_resolver: Option<CreateModuleResolver>,
}

/// Go `lazyValue[T]`.
// PORT: Go `sync.Once` plus `initialized` is a `OnceCell` (single thread).
pub struct LazyValue<T> {
    value: OnceCell<T>,
}

impl<T> Default for LazyValue<T> {
    fn default() -> Self {
        Self {
            value: OnceCell::new(),
        }
    }
}

impl<T> LazyValue<T> {
    // Go: program.go:75 (*lazyValue[T]).getValue
    pub fn get_value(&self, compute: impl FnOnce() -> T) -> &T {
        self.value.get_or_init(compute)
    }

    /// The value when it is computed, else None (Go `initialized.Load()`).
    pub fn get(&self) -> Option<&T> {
        self.value.get()
    }
}

// Go: fileloader.go:109 (*redirectsFile).FileName, fileloader.go:113 (*redirectsFile).PathKey
// PORT: Go `*redirectsFile` implements `ast.HasFileName`. The inherent
// methods are in file_loader.rs; no other unit adds the trait impl.
impl HasFileName for RedirectsFile {
    fn file_name(&self) -> String {
        RedirectsFile::file_name(self)
    }
    fn path(&self) -> Path {
        RedirectsFile::path(self)
    }
}

/// Go `compiler.Program`: one compilation. It owns everything of the
/// compilation, so its drop frees what its checker made; a `Checker<'a>`
/// borrows it, and the caller holds both (`crate::program::CheckerPool`).
// PORT: Go embeds `processedFiles`. Rust holds it in `processed_files` and
// derefs to it, so `self.files` works as in Go.
// PORT: dropped fields: `checkerPool` and `compilerCheckerPool` (the pool
// is `crate::program::CheckerPool`), `declarationDiagnosticCache` (declaration
// emit).
// Go: program.go:98 Program (ts#64519: `opts ProgramConfig`, `hosts
// ProgramHosts`, `resolutionData`, `includeProcessor` and
// `moduleResolutionError`)
// PORT: Go `resolutionData` is not ported yet: the module part of ts#64519
// (`module.ResolutionData`) is not in the port, so `ProcessedFiles` keeps
// the loader's resolver. Go `includeProcessor` is
// `processed_files.include_processor` (see `IncludeProcessor`).
pub struct Program {
    /// Everything a node read needs. Nothing stored here borrows it: the
    /// loader borrows it from a local, and the program takes it by move.
    pub(crate) ast: Ast,
    pub opts: ProgramConfig,
    pub hosts: ProgramHosts,
    // ts#64299, ts#64519
    pub module_resolution_error: Option<ModuleResolutionError>,
    pub processed_files: ProcessedFiles,
    // Go never sets this field in `NewProgram`; it keeps the zero value.
    pub uses_uri_style_node_core_modules: Tristate,
    pub program_diagnostics: Vec<Diagnostic>,
    // Cached unresolved imports for ATA
    pub unresolved_imports: LazyValue<KeyedHashSet<String>>,
    pub known_symlinks: LazyValue<Rc<KnownSymlinks>>,
    // Used by auto-imports
    pub package_names: LazyValue<Rc<PackageNamesInfo>>,
    // Go `hasTSFileOnce` plus `hasTSFile`.
    pub has_ts_file: OnceCell<bool>,
    /// The host's current directory, against which the program's paths are
    /// made (`crate::program::get_current_directory`).
    pub(crate) cwd: String,
    /// Go `caseSensitivity`: the rule of the host's file system.
    use_case_sensitive_file_names: bool,
    /// The Go `SourceFile` fields that the program sets, for each program
    /// file, by slot (`Ast::file_slot`).
    pub(crate) file_meta: Vec<crate::program::FileProgramMeta>,
    /// The package.json copies of module specifier generation.
    pub(crate) package_json_copies: crate::modulespecifiers::host::PackageJsonCopies,
    /// The binder symbols of the program (`bind_all`). It owns their chunks,
    /// and each checker borrows them (`SymbolArena::for_checker`), so `'static`
    /// here says only that it borrows nothing.
    pub(crate) bound_symbols: OnceCell<SymbolArena<'static>>,
    /// Go `Program.packagesMap`, made on first use (`get_packages_map`).
    pub(crate) packages_map: OnceCell<Rc<KeyedHashMap<String, bool>>>,
    /// Go include processor diagnostics of each program file, by file index.
    /// Go builds them at the first read (`includeProcessor.getDiagnostics`);
    /// here at such a read, or after the bind that comes before any checker
    /// read (`CheckerPool::checker`).
    pub(crate) include_diagnostics: OnceCell<FxHashMap<usize, Vec<Diagnostic>>>,
    /// True for a program that `load_input_checked` made: its include processor
    /// diagnostics are checked against the frontend collection when they are
    /// built (`publish::fill_include_diagnostics`).
    pub(crate) check_include_diagnostics: bool,
    /// Memo of `get_source_file_for_resolved_module` by file name.
    /// Under the program's keys (D-080).
    pub(crate) resolved_module_files: RefCell<KeyedHashMap<String, Node>>,
}

impl std::ops::Deref for Program {
    type Target = ProcessedFiles;
    fn deref(&self) -> &ProcessedFiles {
        &self.processed_files
    }
}

impl std::ops::DerefMut for Program {
    fn deref_mut(&mut self) -> &mut ProcessedFiles {
        &mut self.processed_files
    }
}

impl Program {
    /// Everything a node read of this program needs.
    #[must_use]
    pub fn ast(&self) -> &Ast {
        &self.ast
    }

    /// Whether the include processor diagnostics are built, for tests of
    /// when they are (`include_diagnostics`).
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn include_diagnostics_built(&self) -> bool {
        self.include_diagnostics.get().is_some()
    }

    // PORT: Go `p.resolver` is set by `processAllProgramFiles`, which makes
    // it before any file; `ProcessedFiles` always has one.
    fn resolver_ref(&self) -> &Rc<dyn Resolver> {
        &self.resolver
    }

    // Go: program.go:146 (*Program).FileExists
    pub fn file_exists(&self, path: &str) -> bool {
        self.host().fs().file_exists(path)
    }

    // Go: program.go:151 (*Program).BaseDirectory (ts#64159, rule R1)
    /// The directory that the program's paths resolve against
    /// (`ProgramInput::base_directory`).
    // PORT: an input with no base directory gives the host's current
    // directory, as N did.
    pub fn base_directory(&self) -> String {
        let base_directory = &self.opts.config.base_directory;
        if base_directory.is_empty() {
            return self.host().get_current_directory();
        }
        base_directory.clone()
    }

    // Go: program.go:155 (*Program).GetCurrentDirectory (ts#64159)
    // PORT: the path keys of the program's files are made against the
    // host's current directory (`FileLoader::to_path`); Go N' keys rooted
    // names with no directory. Sites that make such keys use
    // `host().get_current_directory()`.
    pub fn get_current_directory(&self) -> String {
        self.base_directory()
    }

    // Go: program.go:169 (*Program).GetNearestAncestorDirectoryWithPackageJson
    pub fn get_nearest_ancestor_directory_with_package_json(&self, dirname: &str) -> String {
        let scoped = self.resolver_ref().get_package_scope_for_path(dirname);
        if let Some(scoped) = scoped
            && scoped.exists()
        {
            return scoped.package_directory.clone();
        }
        String::new()
    }

    // Go: program.go:178 (*Program).GetPackageJsonInfo
    pub fn get_package_json_info(&self, pkg_json_path: &str) -> Option<Rc<InfoCacheEntry>> {
        let directory = get_directory_path(pkg_json_path);
        let scoped = self.resolver_ref().get_package_scope_for_path(&directory);
        if let Some(scoped) = scoped
            && scoped.exists()
            && scoped.package_directory == directory
        {
            return Some(scoped);
        }
        None
    }

    // Go: program.go:188 (*Program).PackageJsonCacheEntries (tsgo#4301)
    // PackageJsonCacheEntries iterates on all package json cache entries.
    pub fn package_json_cache_entries(
        &self,
        mut f: impl FnMut(&Path, PackageJsonCacheEntry<'_>) -> bool,
    ) {
        self.resolver_ref().package_json_cache_entries(&mut f);
    }

    // Go: program.go:199 (*Program).GetRedirectTargets
    // GetRedirectTargets returns the list of file paths that redirect to the given path.
    // These are files from the same package (same name@version) installed in different locations.
    pub fn get_redirect_targets(&self, path: &Path) -> Vec<String> {
        self.redirect_targets_map
            .as_ref()
            .and_then(|targets| targets.get(path))
            .cloned()
            .unwrap_or_default()
    }

    // PORT: Go `GetSourceOfProjectReferenceIfOutputIncluded`,
    // `GetProjectReferenceFromSource`, `IsSourceFromProjectReference`,
    // `GetProjectReferenceFromOutputDts`, `GetResolvedProjectReferenceFor`,
    // `GetRedirectForResolution`, `GetParseFileRedirect`,
    // `GetResolvedProjectReferences` and the `RangeResolvedProjectReference`
    // pair (program.go:207 to 258) went with project references (DEL-012).

    // Go: program.go:265 (*Program).UseCaseSensitiveFileNames
    pub fn use_case_sensitive_file_names(&self) -> bool {
        self.use_case_sensitive_file_names
    }

    // Go: program.go:269 (*Program).UsesUriStyleNodeCoreModules
    pub fn uses_uri_style_node_core_modules(&self) -> Tristate {
        self.uses_uri_style_node_core_modules
    }

    // Go: program.go:276 (*Program).GetSourceFileFromReference
    // PORT: Go looks each name up with `getSourceFileWithRedirect`, which
    // also tries a project reference's parse file redirect; DEL-012 deleted
    // project references, so the lookup by path is the whole of it.
    /** This should have similar behavior to 'processSourceFile' without diagnostics or mutation. */
    pub fn get_source_file_from_reference(
        &self,
        origin: &ParsedSourceFile,
        r: &FileReference,
    ) -> Option<Rc<ParsedSourceFile>> {
        // TODO: The module loader in corsa is fairly different than strada, it should probably be able to expose this functionality at some point,
        // rather than redoing the logic approximately here, since most of the related logic now lives in module.Resolver
        // Still, without the failed lookup reporting that only the loader does, this isn't terribly complicated

        // ts#64159 (program.go:280): Go `ResolveFile` drops a trailing
        // separator (N: `ResolvePath` kept it).
        let file_name = resolve_path_without_trailing_directory_separator(
            &get_directory_path(origin.file_name()),
            &[&r.file_name],
        );
        let supported_extensions =
            get_supported_extensions_with_json_if_resolve_json_module(self.options());
        let allow_non_ts_extensions = self.options().allow_non_ts_extensions.is_true();
        if has_extension(&file_name) {
            if !allow_non_ts_extensions {
                let canonical_file_name =
                    get_canonical_file_name(&file_name, self.use_case_sensitive_file_names());
                let mut supported = false;
                for group in &supported_extensions {
                    let group: Vec<&str> = group.iter().map(|ext| &**ext).collect();
                    if file_extension_is_one_of(&canonical_file_name, &group) {
                        supported = true;
                        break;
                    }
                }
                if !supported {
                    return None; // unsupported extensions are forced to fail
                }
            }

            return self.get_source_file(&file_name);
        }
        if allow_non_ts_extensions {
            let extensionless = self.get_source_file(&file_name);
            if extensionless.is_some() {
                return extensionless;
            }
        }

        // Only try adding extensions from the first supported group (which should be .ts/.tsx/.d.ts)
        for ext in supported_extensions.first().into_iter().flatten() {
            let file_name_with_extension = format!("{file_name}{ext}");
            let result = self.get_source_file(&file_name_with_extension);
            if result.is_some() {
                return result;
            }
        }
        None
    }
}

impl Program {
    // Go: program.go:314 NewProgram
    /// Loads a program: parses and resolves its files, verifies its options
    /// and publishes its files. It runs on the caller's thread, and the
    /// program stays there. Its maps hash under keys drawn from the OS, and
    /// its work is bounded by the product's limits (`Ast::budget`).
    ///
    /// # Errors
    ///
    /// An internal error when a host gives a parse of an earlier program,
    /// when the OS gives no keys, or when the publish fails
    /// (`publish_program`).
    pub fn load(opts: ProgramOptions) -> Result<Program, InternalError> {
        Self::load_with(opts, false, Budget::new())
    }

    /// `load` with `budget`, for a test whose limits are lower than the
    /// product's.
    ///
    /// # Errors
    ///
    /// `load`'s.
    pub fn load_with_budget(
        opts: ProgramOptions,
        budget: Budget,
    ) -> Result<Program, InternalError> {
        Self::load_with(opts, false, budget)
    }

    pub(crate) fn load_with(
        opts: ProgramOptions,
        check_include_diagnostics: bool,
        budget: Budget,
    ) -> Result<Program, InternalError> {
        let (config, hosts, factories) = opts.split();
        let keys = KeyedState::from_entropy()?;
        let ast = Ast::new(keys, budget);
        // PORT: Go builds `p` with a zero `processedFiles` and then processes
        // the files. `ProcessedFiles` has no zero value, so the files are
        // processed first.
        let (processed_files, module_resolution_error) =
            process_all_program_files(&ast, config.clone(), hosts.clone(), factories)?;
        let use_case_sensitive_file_names = hosts.host.fs().use_case_sensitive_file_names();
        let package_json_copies = crate::modulespecifiers::host::PackageJsonCopies::new(ast.keys());
        let resolved_module_files = RefCell::new(ast.keys().hash_map());
        let mut p = Program {
            ast,
            opts: config,
            hosts,
            module_resolution_error,
            processed_files,
            uses_uri_style_node_core_modules: Tristate::default(),
            program_diagnostics: Vec::new(),
            unresolved_imports: LazyValue::default(),
            known_symlinks: LazyValue::default(),
            package_names: LazyValue::default(),
            has_ts_file: OnceCell::new(),
            cwd: String::new(),
            use_case_sensitive_file_names,
            file_meta: Vec::new(),
            package_json_copies,
            bound_symbols: OnceCell::new(),
            packages_map: OnceCell::new(),
            include_diagnostics: OnceCell::new(),
            check_include_diagnostics,
            resolved_module_files,
        };
        p.init_checker_pool();
        p.verify_compiler_options();
        crate::program::publish_program(&mut p)?;
        Ok(p)
    }
}

impl Program {
    // Go: program.go:456 (*Program).initCheckerPool
    // PORT: the checker pool stays in program.rs, so only the check is kept:
    // Go panics, here it latches an internal error.
    pub fn init_checker_pool(&mut self) {
        if !self.finished_processing {
            self.ast.fail(
                "Program::init_checker_pool: Program must finish processing files before \
                 initializing checker pool",
            );
        }
    }
}

impl Program {
    // Go: program.go:533 (*Program).SourceFiles
    pub fn source_files(&self) -> &[Rc<ParsedSourceFile>] {
        &self.files
    }

    // Go: program.go:534 (*Program).DuplicateSourceFiles
    pub fn duplicate_source_files(&self) -> &[DuplicateSourceFile] {
        &self.duplicate_source_files
    }

    // Go: program.go:535 (*Program).Options
    pub fn options(&self) -> &CompilerOptions {
        self.opts.config.compiler_options()
    }

    // Go: program.go:556 (*Program).Host
    pub fn host(&self) -> &Rc<dyn CompilerHost> {
        &self.hosts.host
    }

    // Go: program.go:564 (*Program).GetUnresolvedImports
    // GetUnresolvedImports returns the unresolved imports for this program.
    // The result is cached and computed only once.
    pub fn get_unresolved_imports(&self) -> &KeyedHashSet<String> {
        self.unresolved_imports
            .get_value(|| self.extract_unresolved_imports())
    }

    // Go: program.go:568 (*Program).extractUnresolvedImports
    fn extract_unresolved_imports(&self) -> KeyedHashSet<String> {
        let mut unresolved_set = self.ast.keys().hash_set();

        for source_file in &self.files {
            let unresolved_imports = self.extract_unresolved_imports_from_source_file(source_file);
            for imp in unresolved_imports {
                unresolved_set.insert(imp);
            }
        }

        unresolved_set
    }

    // Go: program.go:581 (*Program).extractUnresolvedImportsFromSourceFile
    fn extract_unresolved_imports_from_source_file(&self, file: &ParsedSourceFile) -> Vec<String> {
        let mut unresolved_imports = Vec::new();

        if let Some(resolved_modules) = self.resolved_modules.get(file.path()) {
            for (cache_key, resolution) in resolved_modules {
                let resolved = resolution.is_resolved();
                if (!resolved
                    || !extension_is_one_of(
                        &resolution.extension,
                        SUPPORTED_TS_EXTENSIONS_WITH_JSON_FLAT,
                    ))
                    && !is_external_module_name_relative(&cache_key.name)
                {
                    unresolved_imports.push(cache_key.name.clone());
                }
            }
        }

        unresolved_imports
    }

    // PORT: Go `(*Program).SingleThreaded` (program.go:596) went with the
    // threads (DEL-006).

    // Go: program.go:600 (*Program).BindSourceFiles
    // PORT: binding is in program.rs (`bind_all`).
}
