//! Go `internal/compiler/includeprocessor.go`: include reasons per file,
//! the processing diagnostics, and caches used to explain why a file is in
//! the program.

use crate::frontend::prelude::*;
use std::cell::{Cell, OnceCell};
use submilli_tsc_core::hashing::{KeyedHashMap, KeyedState};

/// Go `fileIncludeData` and `includeProcessor`.
// Go: includeprocessor.go:15 fileIncludeData, includeprocessor.go:20
// includeProcessor (ts#64519: the processed files keep the reasons and the
// processing diagnostics, and each program has its own includeProcessor
// with the caches)
// PORT: one struct holds both. The processed files hold it.
// PORT: Go `collections.SyncMap` caches are `RefCell` maps (single thread).
// Maps keyed by `*FileIncludeReason` use the `Rc` pointer as the key, like
// Go pointer keys. Go `sync.Once` values are `OnceCell`. The maps keyed by
// texts and paths hash under the program's keys (D-080).
pub struct IncludeProcessor {
    pub file_include_reasons: FileIncludeReasons,
    pub processing_diagnostics: Vec<Rc<ProcessingDiagnostic>>,
    // PORT: Go `checkSourceFilesBelongToPath` appends processing diagnostics
    // from `CommonSourceDirectory`, which takes `&self` here. They are kept
    // apart and read after `processing_diagnostics`, the Go append order.
    pub late_processing_diagnostics: RefCell<Vec<Rc<ProcessingDiagnostic>>>,

    // ts#64519
    pub(crate) reason_diagnostics: RefCell<KeyedHashMap<IncludeReasonDiagnosticKey, Diagnostic>>,
    pub(crate) reason_to_reference_location:
        RefCell<FxHashMap<*const FileIncludeReason, Rc<ReferenceFileLocation>>>,
    pub(crate) include_reason_to_related_info:
        RefCell<FxHashMap<*const FileIncludeReason, Option<Diagnostic>>>,
    pub(crate) redirect_and_file_format: RefCell<KeyedHashMap<Path, Vec<Diagnostic>>>,
    // PORT: Go returns a shared `*ast.DiagnosticsCollection` that callers
    // sort in place. Here callers lend it mutably (`with_diagnostics`).
    pub(crate) computed_diagnostics: OnceCell<RefCell<DiagnosticsCollection>>,
    /// PORT: Go builds `computed_diagnostics` lazily, from
    /// `GetProgramDiagnostics` or `GetIncludeProcessorDiagnostics`. The port
    /// builds it there too, and also after the bind that comes before a
    /// checker read (`publish::fill_include_diagnostics`), which can be
    /// before `ExplainFiles` runs. The `redirectAndFileFormat` lines that the
    /// collection makes (with absolute names) wait here until the port
    /// reaches a point where Go builds the collection
    /// (`mark_diagnostics_read`). Until then `ExplainFiles` makes its own
    /// lines with relative names, as in Go.
    pub(crate) collection_redirect_and_file_format: RefCell<KeyedHashMap<Path, Vec<Diagnostic>>>,
    /// True once the port reached a point where Go builds
    /// `computed_diagnostics` (`mark_diagnostics_read`).
    pub(crate) diagnostics_read: Cell<bool>,
}

/// Go `fileIncludeReasons`: the include reasons of each file, by path.
// Go: includeprocessor.go:16 fileIncludeData: fileIncludeReasons
// PORT: the order of an iteration of this map is not Go's. It depends on
// the program's keys (D-080), and Go iterates a map in random order. Since
// collect1 the capacity is Go's (filesparser.go:355 getProcessedFiles: one
// entry per loaded file). No output depends on the order, because the
// program only looks reasons up by path, as Go does:
// - filesparser.go:598 addIncludeReason: the walk adds a reason;
// - includeprocessor.go:66 addProcessingDiagnosticsForFileCasing: the
//   casing check;
// - processingDiagnostic.go:102 createDiagnosticExplainingFile: the
//   include details of a diagnostic;
// - program.go:2167 ExplainFiles: `--explainFiles`.
// So this type gives no iteration. Only tests take the whole map, through
// `map_for_tests` (Go `GetIncludeReasons`, "Testing only"). The test
// `whole_include_reasons_map_readers` fails when a new reader in `src`
// takes it.
pub struct FileIncludeReasons(KeyedHashMap<Path, Vec<Rc<FileIncludeReason>>>);

impl FileIncludeReasons {
    /// An empty map under `keys` with room for `capacity` files.
    pub fn with_capacity(keys: &KeyedState, capacity: usize) -> Self {
        Self(KeyedHashMap::with_capacity_and_hasher(
            capacity,
            keys.clone(),
        ))
    }

    /// The reasons of the file at `path`.
    pub fn get(&self, path: &Path) -> Option<&Vec<Rc<FileIncludeReason>>> {
        self.0.get(path)
    }

    /// Sets the reasons of the file at `path`.
    pub fn insert(&mut self, path: Path, reasons: Vec<Rc<FileIncludeReason>>) {
        self.0.insert(path, reasons);
    }

    /// The whole map. For tests only: program code must not depend on its
    /// order (see the type).
    pub fn map_for_tests(&self) -> &KeyedHashMap<Path, Vec<Rc<FileIncludeReason>>> {
        &self.0
    }
}

/// Go `includeReasonDiagnosticKey` (ts#64519).
// Go: includeprocessor.go:31 includeReasonDiagnosticKey
// PORT: the Go `*FileIncludeReason` key is the reason's address.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct IncludeReasonDiagnosticKey {
    pub reason: *const FileIncludeReason,
    pub relative_file_name: bool,
    // ts#64159 (includeprocessor.go:34)
    pub relative_to: String,
}

impl IncludeProcessor {
    /// An empty processor whose maps hash under `keys`, with room for the
    /// reasons of `file_count` files.
    #[must_use]
    pub fn new(keys: &KeyedState, file_count: usize) -> Self {
        IncludeProcessor {
            file_include_reasons: FileIncludeReasons::with_capacity(keys, file_count),
            processing_diagnostics: Vec::new(),
            late_processing_diagnostics: RefCell::default(),
            reason_diagnostics: RefCell::new(keys.hash_map()),
            reason_to_reference_location: RefCell::default(),
            include_reason_to_related_info: RefCell::default(),
            redirect_and_file_format: RefCell::new(keys.hash_map()),
            computed_diagnostics: OnceCell::new(),
            collection_redirect_and_file_format: RefCell::new(keys.hash_map()),
            diagnostics_read: Cell::new(false),
        }
    }

    // Go: includeprocessor.go:37 (*includeProcessor).getDiagnostics
    /// Runs `read` on the diagnostics collection, built at the first call.
    /// `None`, with an internal error latched, when the collection is lent
    /// already (no reader calls back into this).
    pub fn with_diagnostics<R>(
        &self,
        ast: &Ast,
        p: &Program,
        read: impl FnOnce(&mut DiagnosticsCollection) -> R,
    ) -> Option<R> {
        let lent = self.get_diagnostics(ast, p).write(read);
        if lent.is_none() {
            ast.fail("IncludeProcessor::with_diagnostics: the collection is lent already");
        }
        lent
    }

    fn get_diagnostics(&self, ast: &Ast, p: &Program) -> &RefCell<DiagnosticsCollection> {
        self.computed_diagnostics.get_or_init(|| {
            let mut computed_diagnostics = DiagnosticsCollection::default();
            let late = self
                .late_processing_diagnostics
                .read(Vec::clone)
                .unwrap_or_else(|| {
                    ast.fail("IncludeProcessor::get_diagnostics: the late diagnostics are lent");
                    Vec::new()
                });
            for d in self.processing_diagnostics.iter().chain(late.iter()) {
                // An unstored diagnostic latched an internal error.
                let _ = computed_diagnostics.add(ast, d.to_diagnostic(ast, p));
            }
            // PORT: Go map order is random here; the collection sorts later.
            for resolutions in p.resolved_modules.values() {
                for resolved_module in resolutions.values() {
                    for diag in &resolved_module.resolution_diagnostics {
                        let _ = computed_diagnostics.add(ast, diag.clone());
                    }
                }
            }
            for type_resolutions in p.type_resolutions_in_file.values() {
                for resolved_type_ref in type_resolutions.values() {
                    for diag in &resolved_type_ref.resolution_diagnostics {
                        let _ = computed_diagnostics.add(ast, diag.clone());
                    }
                }
            }
            RefCell::new(computed_diagnostics)
        })
    }

    /// Marks the point where Go builds `computed_diagnostics`: Go
    /// `GetProgramDiagnostics` and `GetIncludeProcessorDiagnostics` when the
    /// file is checked. See `collection_redirect_and_file_format`.
    pub fn mark_diagnostics_read(&self) {
        self.diagnostics_read.set(true);
    }

    // Go: includeprocessor.go:61 (*fileIncludeData).addProcessingDiagnostic
    pub fn add_processing_diagnostic(
        &mut self,
        d: impl IntoIterator<Item = Rc<ProcessingDiagnostic>>,
    ) {
        self.processing_diagnostics.extend(d);
    }

    // Go: includeprocessor.go:65 (*fileIncludeData).addProcessingDiagnosticsForFileCasing
    pub fn add_processing_diagnostics_for_file_casing(
        &mut self,
        file: &Path,
        existing_casing: &str,
        current_casing: &str,
        reason: Rc<FileIncludeReason>,
    ) {
        if !reason.is_referenced_file()
            && self
                .file_include_reasons
                .get(file)
                .is_some_and(|reasons| reasons.iter().any(|r| r.is_referenced_file()))
        {
            self.add_processing_diagnostic([Rc::new(ProcessingDiagnostic {
                kind: ProcessingDiagnosticKind::EXPLAINING_FILE_INCLUDE,
                data: ProcessingDiagnosticData::IncludeExplaining(IncludeExplainingDiagnostic {
                    file: file.clone(),
                    diagnostic_reason: Some(reason),
                    message:
                        diag::Already_included_file_name_0_differs_from_file_name_1_only_in_casing,
                    args: args![existing_casing, current_casing],
                }),
            })]);
        } else {
            self.add_processing_diagnostic([Rc::new(ProcessingDiagnostic {
                kind: ProcessingDiagnosticKind::EXPLAINING_FILE_INCLUDE,
                data: ProcessingDiagnosticData::IncludeExplaining(IncludeExplainingDiagnostic {
                    file: file.clone(),
                    diagnostic_reason: Some(reason),
                    message:
                        diag::File_name_0_differs_from_already_included_file_name_1_only_in_casing,
                    args: args![current_casing, existing_casing],
                }),
            })]);
        }
    }

    // Go: includeprocessor.go:91 (*includeProcessor).getReferenceLocation
    /// `None` where Go panics (`FileIncludeReason::get_referenced_location`,
    /// which latches an internal error); nothing is kept for it.
    pub fn get_reference_location(
        &self,
        ast: &Ast,
        r: &FileIncludeReason,
        program: &Program,
    ) -> Option<Rc<ReferenceFileLocation>> {
        let key: *const FileIncludeReason = r;
        if let Some(existing) = self
            .reason_to_reference_location
            .read(|cache| cache.get(&key).cloned())
            .flatten()
        {
            return Some(existing);
        }

        // PORT: the borrow is released while the location is computed.
        let loc = Rc::new(r.get_referenced_location(ast, program)?);
        Some(
            self.reason_to_reference_location
                .write(|cache| cache.entry(key).or_insert_with(|| loc.clone()).clone())
                .unwrap_or(loc),
        )
    }

    // Go: includeprocessor.go:116 (*includeProcessor).getRelatedInfo
    pub fn get_related_info(
        &self,
        ast: &Ast,
        r: &FileIncludeReason,
        program: &Program,
    ) -> Option<Diagnostic> {
        let key: *const FileIncludeReason = r;
        if let Some(existing) = self
            .include_reason_to_related_info
            .read(|cache| cache.get(&key).cloned())
            .flatten()
        {
            return existing;
        }

        // PORT: the borrow is released while the info is computed.
        let related_info = r.to_related_info(ast, program);
        self.include_reason_to_related_info
            .write(|cache| {
                cache
                    .entry(key)
                    .or_insert_with(|| related_info.clone())
                    .clone()
            })
            .unwrap_or(related_info)
    }

    // Go: includeprocessor.go:125 (*includeProcessor).explainRedirectAndImpliedFormat
    // PORT: Go nil and empty results are both an empty `Vec`. Callers only
    // append the result. This is the `ExplainFiles` caller; the diagnostics
    // collection calls `explain_redirect_and_implied_format_for_collection`.
    pub fn explain_redirect_and_implied_format(
        &self,
        program: &Program,
        file_path: &Path,
        to_file_name: impl Fn(&str) -> String,
    ) -> Vec<Diagnostic> {
        let ast = program.ast();
        if let Some(existing) = self.cached_redirect_and_file_format(ast, file_path) {
            return existing;
        }
        // Go built the collection before this call, so its lines are in
        // the cache.
        if self.diagnostics_read.get()
            && let Some(lines) = self
                .collection_redirect_and_file_format
                .read_or_fail(ast, |cache| cache.get(file_path).cloned())
        {
            return self.cache_redirect_and_file_format(ast, file_path, lines);
        }
        let Some(result) = self.redirect_and_implied_format(program, file_path, to_file_name)
        else {
            return Vec::new();
        };
        self.cache_redirect_and_file_format(ast, file_path, result)
    }

    // PORT: these two tables keep the first lines of each file, and the
    // `ExplainFiles` lines must be the collection's (absolute names) once Go
    // built it: they are state, not caches, so a lent table latches an
    // internal error (`CellAccess::*_or_fail`).

    /// The lines of `file_path` in the `ExplainFiles` table.
    fn cached_redirect_and_file_format(
        &self,
        ast: &Ast,
        file_path: &Path,
    ) -> Option<Vec<Diagnostic>> {
        self.redirect_and_file_format
            .read_or_fail(ast, |cache| cache.get(file_path).cloned())
    }

    /// Keeps `lines` for `file_path` in the `ExplainFiles` table unless it
    /// has lines for it, and gives the kept ones.
    fn cache_redirect_and_file_format(
        &self,
        ast: &Ast,
        file_path: &Path,
        lines: Vec<Diagnostic>,
    ) -> Vec<Diagnostic> {
        self.redirect_and_file_format.write_or_fail(ast, |cache| {
            cache.entry(file_path.clone()).or_insert(lines).clone()
        })
    }

    // Go: processingDiagnostic.go:107 the `explainRedirectAndImpliedFormat`
    // call of the diagnostics collection, with absolute names.
    // PORT: the lines go to `collection_redirect_and_file_format`, not to
    // the Go cache (see that field).
    pub fn explain_redirect_and_implied_format_for_collection(
        &self,
        program: &Program,
        file_path: &Path,
    ) -> Vec<Diagnostic> {
        let ast = program.ast();
        if let Some(existing) = self.cached_redirect_and_file_format(ast, file_path) {
            return existing;
        }
        if let Some(existing) = self
            .collection_redirect_and_file_format
            .read_or_fail(ast, |cache| cache.get(file_path).cloned())
        {
            return existing;
        }
        let Some(result) =
            self.redirect_and_implied_format(program, file_path, |file_name| file_name.to_string())
        else {
            return Vec::new();
        };
        self.collection_redirect_and_file_format
            .write_or_fail(ast, |cache| {
                cache.entry(file_path.clone()).or_insert(result).clone()
            })
    }

    // Go: includeprocessor.go:133-182, the body of
    // explainRedirectAndImpliedFormat between the cache read and the cache
    // write. `None` is Go's early `return nil` (no file at the path), which
    // caches nothing.
    fn redirect_and_implied_format(
        &self,
        program: &Program,
        file_path: &Path,
        to_file_name: impl Fn(&str) -> String,
    ) -> Option<Vec<Diagnostic>> {
        // PORT: Go `file ast.HasFileName` is the redirect file or the source
        // file. Both are kept, and `file_name`/`path` read the one that is set.
        let mut source_file: Option<Rc<ParsedSourceFile>> = None;
        let redirects_file: Option<&RedirectsFile> = program
            .redirect_files_by_path
            .as_ref()
            .and_then(|redirects| redirects.get(file_path));
        let file: &dyn HasFileName = if let Some(redirects_file) = redirects_file {
            redirects_file
        } else {
            source_file = program.get_source_file_by_path(file_path);
            match &source_file {
                None => return None,
                Some(source_file) => &**source_file,
            }
        };
        let mut result: Vec<Diagnostic> = Vec::new();
        // PORT: Go first explains a file that is the output of a project
        // reference's source (`File_is_output_of_project_reference_source_0`);
        // DEL-012 deleted project references.

        if let Some(redirects_file) = redirects_file {
            // PORT: Go dereferences a nil target file and panics: a redirect
            // names a target the loader kept, so that latches an internal
            // error and the line is left out.
            match program.get_source_file_by_path(&redirects_file.target) {
                Some(target_file) => result.push(new_compiler_diagnostic(
                    diag::File_redirects_to_file_0,
                    args![to_file_name(target_file.file_name())],
                )),
                None => program.ast().fail(
                    "IncludeProcessor::redirect_and_implied_format: a redirect target is not in \
                     the program",
                ),
            }
        }

        if let Some(source_file) = &source_file
            && source_file.external_module_indicator.is_some()
        {
            let meta_data = program.get_source_file_meta_data(&file.path());
            // ts#64159 (includeprocessor.go:168): the package.json name is
            // `PackageJsonDirectory.ResolveFile("package.json")`, so one in
            // the root is "/package.json" (N: "//package.json").
            match program.get_implied_node_format_for_emit(file) {
                ModuleKind::ES_NEXT => {
                    if meta_data.package_json_type == "module" {
                        result.push(new_compiler_diagnostic(
                            diag::File_is_ECMAScript_module_because_0_has_field_type_with_value_module,
                            args![to_file_name(&combine_paths(&meta_data.package_json_directory, &["package.json"]))],
                        ));
                    }
                }
                ModuleKind::COMMON_JS => {
                    if !meta_data.package_json_type.is_empty() {
                        result.push(new_compiler_diagnostic(
                            diag::File_is_CommonJS_module_because_0_has_field_type_whose_value_is_not_module,
                            args![to_file_name(&combine_paths(&meta_data.package_json_directory, &["package.json"]))],
                        ));
                    } else if !meta_data.package_json_directory.is_empty() {
                        if meta_data.package_json_type.is_empty() {
                            result.push(new_compiler_diagnostic(
                                diag::File_is_CommonJS_module_because_0_does_not_have_field_type,
                                args![to_file_name(&combine_paths(
                                    &meta_data.package_json_directory,
                                    &["package.json"]
                                ))],
                            ));
                        }
                    } else {
                        result.push(new_compiler_diagnostic(
                            diag::File_is_CommonJS_module_because_package_json_was_not_found,
                            args![],
                        ));
                    }
                }
                _ => {}
            }
        }

        Some(result)
    }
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
    use std::path::Path;

    /// Lists the readers in `src` that take the whole include reasons map
    /// (`FileIncludeReasons::map_for_tests`, `Program::get_include_reasons`),
    /// so it fails when program code adds one: the map's order is not Go's
    /// (see `FileIncludeReasons`). A new test reader goes in the list.
    #[test]
    fn whole_include_reasons_map_readers() {
        fn visit(src: &Path, dir: &Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    visit(src, &path, found);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let name = path.strip_prefix(src).unwrap().to_string_lossy();
                    let name = name.replace('\\', "/");
                    for method in ["map_for_tests", "get_include_reasons"] {
                        let call = format!(".{method}()");
                        found.extend(text.matches(&call).map(|_| format!("{name} {method}")));
                    }
                }
            }
        }
        // The sources of every crate of the compiler (ARC-007), each named
        // from its `src`.
        let crates = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."));
        let mut found = Vec::new();
        for name in [
            "submilli-tsc-core",
            "submilli-tsc-syntax",
            "submilli-tsc-binder",
            "submilli-tsc-program",
            "submilli-tsc-checker",
            "submilli-tsc",
        ] {
            let src = crates.join(name).join("src");
            visit(&src, &src, &mut found);
        }
        crate::gostd::slices::stable_sort_by(&mut found, Ord::cmp);
        assert_eq!(
            found,
            [
                // Its unit test include_reason_diagnostics_are_program_local.
                "frontend/compiler/file_loader.rs get_include_reasons",
                // Program::get_include_reasons (Go "Testing only").
                "frontend/compiler/program_lookup.rs map_for_tests",
                // Its unit test the_source_keyed_maps_hash_under_the_programs_keys
                // (the map's keys only).
                "program/publish.rs map_for_tests",
            ]
        );
    }
}
