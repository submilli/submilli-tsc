//! Go: compiler/filesparser.go (parse tasks, the files parser and
//! `getProcessedFiles`).

use crate::frontend::prelude::*;
use crate::gostd::slices::stable_sort_by;
use rustc_hash::FxBuildHasher;
use std::rc::Weak;
use std::sync::Arc;

// Go: filesparser.go:19 parseTask
// PORT: Go `*parseTask` is shared by the root task list, sub task lists,
// `parseTaskData.tasks` and `loadedTask`, and changed through all of them.
// It is `Rc<RefCell<ParseTask>>` (`ParseTaskRef`).
#[derive(Default)]
pub struct ParseTask {
    pub normalized_file_path: String,
    pub path: Path,
    pub file: Option<Rc<ParsedSourceFile>>,
    pub lib_file: Option<Rc<LibFile>>,
    // PORT: Go `redirectedParseTask`, the task of a project reference's
    // output or source in place of this file, went with project references
    // (DEL-012).
    pub sub_tasks: Vec<ParseTaskRef>,
    pub loaded: bool,
    pub started_sub_tasks: bool,
    pub is_for_automatic_type_directive: bool,
    pub failed_lookup: bool,
    pub include_reason: Option<Rc<FileIncludeReason>>,
    pub package_id: PackageId,

    pub metadata: SourceFileMetaData,
    pub resolutions_in_file: ModeAwareCache<Arc<ResolvedModule>>,
    pub resolutions_trace: Vec<DiagAndArgs>,
    pub type_resolutions_in_file: ModeAwareCache<Rc<ResolvedTypeReferenceDirective>>,
    pub type_resolutions_trace: Vec<DiagAndArgs>,
    pub resolution_diagnostics: Vec<Diagnostic>,
    pub processing_diagnostics: Vec<Rc<ProcessingDiagnostic>>,
    pub import_helpers_import_specifier: Node,
    pub jsx_runtime_import_specifier: Option<Rc<JsxRuntimeImportSpecifier>>,

    pub increase_depth: bool,
    pub elide_on_depth: bool,

    pub loaded_task: Option<ParseTaskRef>,
    pub all_include_reasons: Vec<Rc<FileIncludeReason>>,
    /// The task data of the task's path (`task_data_by_path`), set when
    /// `FilesParser::start` queues the task.
    // PERF (parload1 step 4): Go looks the data up by path at each visit of
    // `collectFiles`; the link saves the string hash per visit. A `Weak`
    // link makes no `Rc` cycle (task, data, task).
    pub data: Weak<RefCell<ParseTaskData>>,
}

/// Go `*parseTask`.
pub type ParseTaskRef = Rc<RefCell<ParseTask>>;

impl ParseTask {
    // Go: filesparser.go:51 (*parseTask).FileName
    pub fn file_name(&self) -> String {
        self.normalized_file_path.clone()
    }

    // Go: filesparser.go:55 (*parseTask).Path (at 673a5f17d713; ts#64159 renames it PathKey, compiler/filesparser.go:55)
    pub fn path(&self) -> Path {
        self.path.clone()
    }

    // Go: filesparser.go:59 (*parseTask).load
    pub fn load(&mut self, loader: &FileLoader) {
        self.loaded = true;
        if self.is_for_automatic_type_directive {
            self.load_automatic_type_directives(loader);
            return;
        }
        if self.failed_lookup {
            // The root file name did not resolve to a supported extension; the task
            // exists only to carry its processing diagnostic, so nothing is parsed.
            return;
        }
        // PORT: Go loads the project reference redirect of the file here
        // (`getParseFileRedirect`); DEL-012 deleted project references.

        // PORT: Go skips this check for a content mapper supplemental task
        // (tsgo#4712); DEL-001 deleted the content mappers.
        if has_extension(&self.normalized_file_path) {
            let compiler_options = loader.opts.config.compiler_options();
            let allow_non_ts_extensions = compiler_options.allow_non_ts_extensions.is_true();
            if !allow_non_ts_extensions {
                let canonical_file_name = get_canonical_file_name(
                    &self.normalized_file_path,
                    loader.host.fs().use_case_sensitive_file_names(),
                );
                if !loader.is_supported_extension(&canonical_file_name) {
                    if has_js_file_extension(&canonical_file_name) {
                        self.processing_diagnostics.push(new_explaining_processing_diagnostic(
                            self.include_reason.clone(),
                            diag::File_0_is_a_JavaScript_file_Did_you_mean_to_enable_the_allowJs_option,
                            args![self.normalized_file_path.clone()],
                        ));
                    } else {
                        self.processing_diagnostics.push(new_explaining_processing_diagnostic(
                            self.include_reason.clone(),
                            diag::File_0_has_an_unsupported_extension_The_only_supported_extensions_are_1,
                            args![
                                self.normalized_file_path.clone(),
                                format!("'{}'", join_flattened_extensions(&loader.supported_extensions))
                            ],
                        ));
                    }
                    return;
                }
            }
        }

        loader
            .total_file_count
            .set(loader.total_file_count.get() + 1);
        if self.lib_file.is_some() {
            loader.lib_file_count.set(loader.lib_file_count.get() + 1);
            // Default lib files are all scripts; we can safely skip looking up their package.json
            // to avoid adding spurious lookups to file watcher tracking.
            self.metadata = SourceFileMetaData {
                implied_node_format: ModuleKind::COMMON_JS,
                ..Default::default()
            };
        } else {
            self.metadata = loader.load_source_file_meta_data(&self.normalized_file_path);
        }

        // PORT: Go takes the file of a content mapper supplemental task
        // (tsgo#4712), which comes with its file; DEL-001 deleted the
        // content mappers, so every task parses here.
        let Some(file) = loader.parse_source_file(self) else {
            return;
        };

        self.file = Some(file.clone());
        // PORT: Go takes the implied node format of a content-mapped file
        // from its virtual file name (tsgo#4712); DEL-001 deleted the content
        // mappers.
        self.sub_tasks = Vec::with_capacity(
            file.referenced_files.len() + file.imports.len() + file.module_augmentations.len(),
        );

        let compiler_options = loader.opts.config.compiler_options();
        if !compiler_options.no_resolve.is_true() && !loader.opts.skip_module_resolution {
            for (index, ref_) in file.referenced_files.iter().enumerate() {
                let (resolved_ref, processing_diagnostic) = loader
                    .resolve_tripleslash_path_reference(
                        &ref_.file_name,
                        &file.file_name(),
                        index as i32,
                    );
                if let Some(processing_diagnostic) = processing_diagnostic {
                    self.processing_diagnostics.push(processing_diagnostic);
                    continue;
                }
                self.add_sub_task(
                    resolved_ref.expect("resolved reference without a diagnostic"),
                    None,
                );
            }

            loader.resolve_type_reference_directives(self);
        }

        if compiler_options.no_lib != Tristate::True && !loader.opts.skip_module_resolution {
            for (index, lib) in file.lib_reference_directives.iter().enumerate() {
                let include_reason = new_file_include_reason(
                    FileIncludeKind::LIB_REFERENCE_DIRECTIVE,
                    FileIncludeData::ReferencedFile(ReferencedFileData {
                        file: self.path.clone(),
                        index: index as i32,
                        synthetic: Node::NIL,
                    }),
                );
                let (name, ok) = get_lib_file_name(&lib.file_name);
                if ok {
                    let lib_file = loader.path_for_lib_file(&name);
                    self.add_sub_task(
                        ResolvedRef {
                            file_name: lib_file.path.clone(),
                            path: lib_file.path_key.clone(),
                            include_reason: Some(include_reason),
                            ..Default::default()
                        },
                        Some(lib_file),
                    );
                } else {
                    self.processing_diagnostics
                        .push(new_unknown_reference_processing_diagnostic(include_reason));
                }
            }
        }

        loader.resolve_imports_and_module_augmentations(self);
        // PORT: Go adds a sub task for each content mapper supplemental file
        // here (tsgo#4712); DEL-001 deleted the content mappers.
    }

    // Go: filesparser.go:198 (*parseTask).loadAutomaticTypeDirectives
    pub fn load_automatic_type_directives(&mut self, loader: &FileLoader) {
        let (to_parse_type_refs, type_resolutions_in_file, type_resolutions_trace, p_diagnostics) =
            loader.resolve_automatic_type_directives(&self.normalized_file_path);
        self.type_resolutions_in_file = type_resolutions_in_file;
        self.type_resolutions_trace = type_resolutions_trace;
        self.processing_diagnostics.extend(p_diagnostics);
        for type_resolution in to_parse_type_refs {
            self.add_sub_task(type_resolution, None);
        }
    }

    // Go: filesparser.go:220 (*parseTask).addSubTask
    pub fn add_sub_task(&mut self, mut ref_: ResolvedRef, lib_file: Option<Rc<LibFile>>) {
        // PERF: a resolved name is normal already (Go normalizes it again);
        // then the name moves, with no copy.
        if !is_normalized_path(&ref_.file_name) {
            ref_.file_name = normalize_path(&ref_.file_name);
        }
        let sub_task = Rc::new(RefCell::new(ParseTask {
            normalized_file_path: ref_.file_name,
            path: ref_.path,
            lib_file,
            increase_depth: ref_.increase_depth,
            elide_on_depth: ref_.elide_on_depth,
            include_reason: ref_.include_reason,
            package_id: ref_.package_id,
            ..Default::default()
        }));
        self.sub_tasks.push(sub_task);
    }
}

// Go: filesparser.go:211 resolvedRef
#[derive(Clone, Default)]
pub struct ResolvedRef {
    pub file_name: String,
    /// ts#64159 (Go N' `resolvedRef.path`): the path of `file_name`, from
    /// the resolution. Empty: `FilesParser::start` makes it.
    pub path: Path,
    pub increase_depth: bool,
    pub elide_on_depth: bool,
    pub include_reason: Option<Rc<FileIncludeReason>>,
    pub package_id: PackageId,
}

/// Sets the path of a task that `FilesParser::start` queues: the one it
/// came with (Go `task.path`, ts#64159), else the loader's `to_path` of its
/// file name.
fn set_task_path(loader: &FileLoader, task: &mut ParseTask) {
    if task.path.is_empty() {
        // PERF: Go `loader.toPath` asks the host for its current directory
        // and case sensitivity each time; the loader keeps the same values
        // (`compare_paths_options`), so no copy of the directory is made.
        task.path = to_path(
            &task.normalized_file_path,
            &loader.compare_paths_options.current_directory,
            loader.compare_paths_options.use_case_sensitive_file_names,
        );
    } else {
        debug_assert_eq!(
            task.path,
            to_path(
                &task.normalized_file_path,
                &loader.compare_paths_options.current_directory,
                loader.compare_paths_options.use_case_sensitive_file_names,
            ),
            "path of task {}",
            task.normalized_file_path
        );
    }
}

/// Go `filesParser.taskDataByPath`.
pub type TaskDataByPath = hashbrown::HashMap<Path, Rc<RefCell<ParseTaskData>>, FxBuildHasher>;

/// One queued run of the closure that Go `filesParser.start` passes to
/// `wg.Queue`, with the values it captures.
pub(crate) struct QueuedParseTask {
    task: ParseTaskRef,
    data: Rc<RefCell<ParseTaskData>>,
    loaded: bool,
    depth: i32,
}

// Go: filesparser.go:233 filesParser
// PORT: Go `core.WorkGroup` is single threaded here (contract 10). Go
// `singleThreadedWorkGroup` keeps queued functions in a slice and
// `RunAndWait` pops the last one first, so `queue` is a stack with the same
// order. The Go `sync.Pool` of `parseTaskData` values is not ported: a new
// value is made only when the path is new, which is the same result.
pub struct FilesParser {
    pub(crate) queue: Vec<QueuedParseTask>,
    pub task_data_by_path: TaskDataByPath,
    pub max_depth: i32,
}

// PORT: Go's garbage collector frees the parse tasks with the loader. Here
// a loaded task holds its sub tasks, and a sub task of a file that was
// queued before holds the task that loaded the file (`loaded_task`). When
// files import each other, these links make an `Rc` cycle that is never
// freed. Every task that has links is in `task_data_by_path` (only those
// tasks load), so taking their links out lets the whole graph go
// (`ParseTaskLinks`). On the dispatch thread of the LSP server that free
// waits until the answer is sent (`gostd::local::drop_later`). A
// one-program process does not drop the parser
// (`with_loader_state_forgotten`).
impl Drop for FilesParser {
    fn drop(&mut self) {
        crate::gostd::local::drop_later(Box::new(ParseTaskLinks(std::mem::take(
            &mut self.task_data_by_path,
        ))));
    }
}

/// The parse tasks of a dropped `FilesParser`. The drop takes their links
/// out, which frees the task graph (see the `FilesParser` drop).
struct ParseTaskLinks(TaskDataByPath);

impl Drop for ParseTaskLinks {
    fn drop(&mut self) {
        for data in self.0.values() {
            for task in data.borrow().tasks.values() {
                let mut task = task.borrow_mut();
                task.sub_tasks = Vec::new();
                task.loaded_task = None;
            }
        }
    }
}

// Go: filesparser.go:247 getParseTaskData
// PORT: Go takes the value from `parseTaskDataPool`; `putParseTaskData`
// (filesparser.go:226) returns an unused one. No pool is needed here.
fn get_parse_task_data(task: &ParseTaskRef) -> Rc<RefCell<ParseTaskData>> {
    let mut tasks = IndexMap::with_capacity(1);
    tasks.insert(task.borrow().normalized_file_path.clone(), task.clone());
    Rc::new(RefCell::new(ParseTaskData {
        tasks,
        // PORT: Go `math.MaxInt`. Depths are small, so `i32::MAX` gives the same comparisons.
        lowest_depth: i32::MAX,
        started_sub_tasks: false,
        package_id: PackageId::default(),
    }))
}

// Go: filesparser.go:259 parseTaskData
// PORT: Go iterates `tasks` (a Go map) in random order. `IndexMap` keeps
// insertion order. The map holds more than one task only when one path is
// reached through file names that differ in casing.
pub struct ParseTaskData {
    // map of tasks by file casing
    pub tasks: IndexMap<String, ParseTaskRef>,
    pub lowest_depth: i32,
    pub started_sub_tasks: bool,
    pub package_id: PackageId,
}

impl FilesParser {
    // Go: filesparser.go:268 (*filesParser).parse
    // PORT: Go's work group is single threaded here (D-005): `start` queues
    // the root tasks and `run_queue` runs the queue until it is empty.
    pub fn parse(&mut self, loader: &FileLoader, tasks: &[ParseTaskRef]) {
        self.start(loader, tasks, 0);
        self.run_queue(loader);
    }

    // Go: core/workgroup.go singleThreadedWorkGroup.RunAndWait
    // PORT: Go runs each queued func through `core.WorkGroup.Queue`; the
    // single-threaded group pops the last one first, as this loop does.
    fn run_queue(&mut self, loader: &FileLoader) {
        while let Some(queued) = self.queue.pop() {
            self.run_queued(loader, queued);
        }
    }

    // Go: filesparser.go:273 (*filesParser).start
    pub fn start(&mut self, loader: &FileLoader, tasks: &[ParseTaskRef], depth: i32) {
        for task in tasks {
            // ts#64159 (filesparser.go:275): Go panics on a task without a
            // path. PORT: the tasks that Go gives a path when it makes them
            // and the port does not (root, lib, automatic type directive
            // and redirect tasks) get it here.
            set_task_path(loader, &mut task.borrow_mut());
            // Go `taskDataByPath.LoadOrStore(task.path, ..)`
            // (filesparser.go:279), the load part.
            let existing = self.task_data_by_path.get(&task.borrow().path).cloned();
            let (data, loaded) = match existing {
                Some(data) => (data, true),
                None => {
                    let candidate = get_parse_task_data(task);
                    let path = task.borrow().path.clone();
                    self.task_data_by_path.insert(path, candidate.clone());
                    (candidate, false)
                }
            };
            task.borrow_mut().data = Rc::downgrade(&data);

            self.queue.push(QueuedParseTask {
                task: task.clone(),
                data,
                loaded,
                depth,
            });
        }
    }

    /// The body of the closure that Go `start` queues.
    // Go: filesparser.go:273 (*filesParser).start (queued func)
    fn run_queued(&mut self, loader: &FileLoader, queued: QueuedParseTask) {
        let QueuedParseTask {
            task,
            data,
            loaded,
            depth,
        } = queued;

        let mut start_subtasks = false;
        if loaded {
            let existing_task = data
                .borrow()
                .tasks
                .get(&task.borrow().normalized_file_path)
                .cloned();
            if let Some(existing_task) = existing_task {
                // Go: tasks[i].loadedTask = existingTask (tasks[i] is task)
                // PORT: a restart of started subtasks (see below) queues the
                // same task again, so `existing_task` can be `task`. Go then
                // sets `task.loadedTask = task`, which `collectFiles` resolves
                // to the same task. Skip it here so no `Rc` cycle forms.
                if !Rc::ptr_eq(&existing_task, &task) {
                    task.borrow_mut().loaded_task = Some(existing_task);
                }
            } else {
                let name = task.borrow().normalized_file_path.clone();
                let mut d = data.borrow_mut();
                d.tasks.insert(name, task.clone());
                // This is new task for file name - so load subtasks if there was loading for any other casing
                start_subtasks = d.started_sub_tasks;
            }
        }

        {
            let mut d = data.borrow_mut();
            // Propagate packageId to data if we have one and data doesn't yet
            let t = task.borrow();
            if d.package_id.name.is_empty() && !t.package_id.name.is_empty() {
                d.package_id = t.package_id.clone();
            }
        }

        let current_depth = if task.borrow().increase_depth {
            depth + 1
        } else {
            depth
        };
        let lowered;
        {
            let mut d = data.borrow_mut();
            lowered = current_depth < d.lowest_depth;
            if lowered {
                // If we're seeing this task at a lower depth than before,
                // reprocess its subtasks to ensure they are loaded.
                d.lowest_depth = current_depth;
                start_subtasks = true;
                d.started_sub_tasks = true;
            }
        }

        if task.borrow().elide_on_depth && current_depth > self.max_depth {
            return;
        }

        // PORT: Go does not change `data.tasks` in this loop, so an index
        // walks the same tasks. PERF (parload1 step 4): no copy of the list.
        let count = data.borrow().tasks.len();
        for index in 0..count {
            let task_by_file_name = data.borrow().tasks[index].clone();
            let mut load_sub_tasks = start_subtasks;
            if !task_by_file_name.borrow().loaded {
                task_by_file_name.borrow_mut().load(loader);
                // PORT: Go always loads the subtask of a redirected task
                // here; DEL-012 deleted project references.
            }
            // ts#64632: a later arrival that lowers the depth starts the
            // subtasks again at the new depth, so each file ends at its
            // lowest depth over all paths, in every run order.
            if load_sub_tasks && (lowered || !task_by_file_name.borrow().started_sub_tasks) {
                task_by_file_name.borrow_mut().started_sub_tasks = true;
                let lowest_depth = data.borrow().lowest_depth;
                // PERF (parload1 step 4): no copy of the list. `start`
                // borrows only the subtasks, which are tasks of their own.
                let parent = task_by_file_name.borrow();
                self.start(loader, &parent.sub_tasks, lowest_depth);
            }
        }
    }

    // Go: filesparser.go:337 (*filesParser).getProcessedFiles
    pub fn get_processed_files(&self, loader: &FileLoader) -> ProcessedFiles {
        let total_file_count = loader.total_file_count.get() as usize;
        let lib_file_count = loader.lib_file_count.get() as usize;

        let mut missing_files: Vec<String> = Vec::new();
        let mut duplicate_source_files: Vec<DuplicateSourceFile> = Vec::new();
        let mut files: Vec<Rc<ParsedSourceFile>> =
            Vec::with_capacity(total_file_count - lib_file_count);
        // totalFileCount here since we append files to it later to construct the final list
        let mut lib_files: Vec<Rc<ParsedSourceFile>> = Vec::with_capacity(total_file_count);

        // PERF: the maps that are only looked up are sized for every loaded
        // file up front, so the serial collect after the parse does not
        // grow them. The maps of the program keep their growth: a map's
        // iteration order depends on its capacity, and some readers
        // iterate them.
        let mut files_by_path: FxHashMap<Path, Rc<ParsedSourceFile>> = FxHashMap::default();
        // stores 'filename -> file association' ignoring case
        // used to track cases when two file names differ only in casing
        let mut tasks_seen_by_name_ignore_case: Option<FxHashMap<String, ParseTaskRef>> =
            if loader.compare_paths_options.use_case_sensitive_file_names {
                Some(FxHashMap::with_capacity_and_hasher(
                    total_file_count,
                    Default::default(),
                ))
            } else {
                None
            };

        // PERF (collect1): sized as Go sizes it (filesparser.go:355). Only
        // tests iterate this map, so its capacity changes no output (see
        // `FileIncludeReasons`).
        let mut include_processor = IncludeProcessor {
            file_include_reasons: Rc::new(FileIncludeReasons::with_capacity(total_file_count)),
            ..IncludeProcessor::default()
        };
        let mut type_resolutions_in_file: FxHashMap<
            Path,
            ModeAwareCache<Rc<ResolvedTypeReferenceDirective>>,
        > = FxHashMap::default();
        let mut jsx_runtime_import_specifiers: Option<
            FxHashMap<Path, Rc<JsxRuntimeImportSpecifier>>,
        > = None;
        let mut import_helpers_import_specifiers: Option<FxHashMap<Path, Node>> = None;
        let mut lib_files_map: FxHashMap<Path, Rc<LibFile>> =
            FxHashMap::with_capacity_and_hasher(lib_file_count, Default::default());

        let mut redirect_targets_map: Option<FxHashMap<Path, Vec<String>>> = None;
        let mut redirect_files_by_path: Option<FxHashMap<Path, RedirectsFile>> = None;
        let mut package_id_to_source_file: Option<FxHashMap<PackageId, Rc<ParsedSourceFile>>> =
            None;
        if !loader
            .opts
            .config
            .compiler_options()
            .deduplicate_packages
            .is_false()
        {
            redirect_targets_map = Some(FxHashMap::default());
            package_id_to_source_file = Some(FxHashMap::default());
        }

        /// The walk's state of one task data (one path).
        // PERF (collect1): one slot holds Go's `seen[data]` and, until the
        // walk ends, the `fileIncludeReasons` entry of the data's path. So a
        // visit makes one lookup by pointer and none by path (Go makes one by
        // pointer and two by path).
        struct WalkSlot {
            /// Go `seen[data]`: the task whose name Go stores, not a copy of
            /// the name. A task gets its `normalized_file_path` when it is
            /// made and keeps it, so this task gives Go's `checkedName`.
            seen: Option<ParseTaskRef>,
            /// The first task that got a reason: its path is the key of
            /// `reasons` in `fileIncludeReasons`. Every task of one data has
            /// the data's path.
            owner: Option<ParseTaskRef>,
            /// Go `fileIncludeReasons[path]`, in the order of the walk.
            reasons: Vec<Rc<FileIncludeReason>>,
        }

        // PORT: the Go closure `collectFiles` is an explicit recursive
        // function over a struct that holds its captured variables.
        struct Collector<'a> {
            loader: &'a FileLoader,
            // PORT: Go `seen map[*parseTaskData]string` is keyed by pointer.
            // The key here is the `Rc` pointer of the task data, and the
            // value the index of its slot in `slots` (slots in the order
            // they are made).
            slot_index: FxHashMap<*const RefCell<ParseTaskData>, u32>,
            slots: Vec<WalkSlot>,
            missing_files: &'a mut Vec<String>,
            duplicate_source_files: &'a mut Vec<DuplicateSourceFile>,
            files: &'a mut Vec<Rc<ParsedSourceFile>>,
            lib_files: &'a mut Vec<Rc<ParsedSourceFile>>,
            files_by_path: &'a mut FxHashMap<Path, Rc<ParsedSourceFile>>,
            tasks_seen_by_name_ignore_case: &'a mut Option<FxHashMap<String, ParseTaskRef>>,
            include_processor: &'a mut IncludeProcessor,
            file_maps: &'a mut FileMaps,
            type_resolutions_in_file:
                &'a mut FxHashMap<Path, ModeAwareCache<Rc<ResolvedTypeReferenceDirective>>>,
            jsx_runtime_import_specifiers:
                &'a mut Option<FxHashMap<Path, Rc<JsxRuntimeImportSpecifier>>>,
            import_helpers_import_specifiers: &'a mut Option<FxHashMap<Path, Node>>,
            lib_files_map: &'a mut FxHashMap<Path, Rc<LibFile>>,
            redirect_targets_map: &'a mut Option<FxHashMap<Path, Vec<String>>>,
            redirect_files_by_path: &'a mut Option<FxHashMap<Path, RedirectsFile>>,
            package_id_to_source_file: &'a mut Option<FxHashMap<PackageId, Rc<ParsedSourceFile>>>,
            // recordedDuplicates tracks, per task data, the set of file-name casings that
            // have already been recorded in duplicateSourceFiles. A file that is reached
            // from multiple import sites is walked once per site, but each distinct casing
            // is only parsed and acquired in the parse cache once. Recording the same casing
            // as a duplicate more than once would cause it to be released more times than it
            // was acquired when the snapshot is disposed, leaving a dangling cache entry that
            // panics the next time it is referenced.
            //
            // PORT: Go `map[*parseTaskData]*collections.Set[string]`, made on first use.
            // The key is the `Rc` pointer of the task data, as for `seen`.
            recorded_duplicates: FxHashMap<*const RefCell<ParseTaskData>, FxHashSet<String>>,
            total_file_count: usize,
        }

        impl Collector<'_> {
            /// The slot key of loaded task `t`: the pointer of its task
            /// data, Go's `seen` key. Only a task that `FilesParser::start`
            /// queued is loaded, and `start` sets its link
            /// (`ParseTask::data`) to the data of its path, which
            /// `task_data_by_path` keeps while the parser lives.
            // PERF (collect1): the link's pointer, with no upgrade and no
            // lookup by path (Go looks the data up by path).
            fn data_key(t: &ParseTask) -> *const RefCell<ParseTaskData> {
                t.data.as_ptr()
            }

            /// The index of the slot of task data `key`, made on first use.
            fn slot_of(&mut self, key: *const RefCell<ParseTaskData>) -> usize {
                let next = self.slots.len();
                let index = *self.slot_index.entry(key).or_insert(next as u32) as usize;
                if index == next {
                    self.slots.push(WalkSlot {
                        seen: None,
                        owner: None,
                        reasons: Vec::new(),
                    });
                }
                index
            }

            /// Adds `reason` to the reasons of slot `index`, whose data is
            /// the data of `task`.
            // Go: filesparser.go:594 (*filesParser).addIncludeReason, for a
            // loaded task (a task with a redirect went with project
            // references, DEL-012).
            // PORT: Go can append a nil reason. Only the automatic type
            // directive root task has no reason, and `collectFiles` never
            // passes it here, so a nil reason is skipped. The reason goes to
            // the slot of the task's data (`WalkSlot::reasons`).
            fn push_reason(
                &mut self,
                index: usize,
                task: &ParseTaskRef,
                reason: &Rc<FileIncludeReason>,
            ) {
                let slot = &mut self.slots[index];
                slot.owner.get_or_insert_with(|| task.clone());
                slot.reasons.push(reason.clone());
            }

            /// Puts the reasons of the slot of task data `key` into
            /// `fileIncludeReasons` now, for a reader during the walk (the
            /// casing check, includeprocessor.go:65). `finish` puts them
            /// again at the end.
            fn sync_reasons(&mut self, key: *const RefCell<ParseTaskData>) {
                let Some(&index) = self.slot_index.get(&key) else {
                    return;
                };
                let slot = &self.slots[index as usize];
                if let Some(owner) = &slot.owner {
                    Rc::make_mut(&mut self.include_processor.file_include_reasons)
                        .insert(owner.borrow().path.clone(), slot.reasons.clone());
                }
            }

            /// Go's `fileIncludeReasons` after the walk: the reasons of each
            /// slot under its data's path.
            fn finish(self) {
                // The map is not shared yet, so `make_mut` copies nothing.
                let reasons = Rc::make_mut(&mut self.include_processor.file_include_reasons);
                for slot in self.slots {
                    if let Some(owner) = slot.owner {
                        reasons.insert(owner.borrow().path.clone(), slot.reasons);
                    }
                }
            }

            // Go: filesparser.go:386 collectFiles
            fn collect_files(&mut self, tasks: &[ParseTaskRef]) {
                let loader = self.loader;
                // PERF (collect1): the task of the list, its loaded task and
                // its include reason are borrowed, not cloned (Go copies
                // pointers). The reason is cloned once, when it is stored.
                for listed in tasks {
                    // Exclude automatic type directive tasks from include reason processing,
                    // as these are internal implementation details and should not contribute
                    // to the reasons for including files.
                    let (loaded_task, add_reason) = {
                        let l = listed.borrow();
                        if l.is_for_automatic_type_directive {
                            (None, false)
                        } else {
                            (l.loaded_task.clone(), true)
                        }
                    };
                    let task = loaded_task.as_ref().unwrap_or(listed);
                    // Go: `addIncludeReason` before the `loaded` check. Only
                    // a loaded task gets the reason, below, through the slot
                    // that the visit looks up anyway.
                    if !task.borrow().loaded {
                        continue;
                    }
                    let data_key = Self::data_key(&task.borrow());
                    let index = self.slot_of(data_key);
                    if add_reason && let Some(reason) = &listed.borrow().include_reason {
                        self.push_reason(index, task, reason);
                    }

                    // ensure we only walk each task once
                    // PERF (collect1): a visit of the stored task (most
                    // visits: Go's `loadedTask`) has the stored name, so Go's
                    // name check below is false and is skipped.
                    let slot = &mut self.slots[index];
                    let checked = match &slot.seen {
                        Some(seen) if Rc::ptr_eq(seen, task) => continue,
                        Some(seen) => Some(seen.clone()),
                        None => {
                            slot.seen = Some(task.clone());
                            None
                        }
                    };
                    if let Some(checked) = checked {
                        let checked = checked.borrow();
                        let t = task.borrow();
                        let checked_name = &checked.normalized_file_path;
                        let normalized_file_path = &t.normalized_file_path;
                        if checked_name != normalized_file_path {
                            if let Some(file) = &t.file
                                && self
                                    .recorded_duplicates
                                    .entry(data_key)
                                    .or_default()
                                    .insert(normalized_file_path.clone())
                            {
                                self.duplicate_source_files.push(DuplicateSourceFile {
                                    parse_options: file.parse_options().clone(),
                                    text: file.text.clone(),
                                    hash: file.hash.get(),
                                    script_kind: file.script_kind,
                                });
                            }
                            // PORT: equal names give equal absolute paths, so
                            // the check below only runs for different names.
                            if !loader
                                .opts
                                .config
                                .compiler_options()
                                .force_consistent_casing_in_file_names
                                .is_false()
                            {
                                // Check if it differs only in drive letters its ok to ignore that error:
                                let checked_absolute_path =
                                    get_normalized_absolute_path_without_root(
                                        checked_name,
                                        &loader.compare_paths_options.current_directory,
                                    );
                                let input_absolute_path = get_normalized_absolute_path_without_root(
                                    normalized_file_path,
                                    &loader.compare_paths_options.current_directory,
                                );
                                if checked_absolute_path != input_absolute_path {
                                    self.sync_reasons(data_key);
                                    self.include_processor
                                        .add_processing_diagnostics_for_file_casing(
                                            &t.path,
                                            checked_name,
                                            normalized_file_path,
                                            listed
                                                .borrow()
                                                .include_reason
                                                .clone()
                                                .expect("nil pointer dereference: includeReason"),
                                        );
                                }
                            }
                        }
                        continue;
                    }

                    // PERF (collect1): the first visit reads the task's name,
                    // path and package id in place; only the values that a
                    // map or a list keeps are copied.
                    let t = task.borrow();
                    if let Some(tasks_seen_by_name_ignore_case) =
                        self.tasks_seen_by_name_ignore_case.as_mut()
                    {
                        let path_lower_case = t.path.case_insensitive_key();
                        // PERF (collect1): one lookup (Go: a get, then a set).
                        let first = match tasks_seen_by_name_ignore_case.entry(path_lower_case) {
                            std::collections::hash_map::Entry::Occupied(entry) => {
                                Some(entry.get().clone())
                            }
                            std::collections::hash_map::Entry::Vacant(entry) => {
                                entry.insert(task.clone());
                                None
                            }
                        };
                        if let Some(first) = first {
                            let other = first.borrow();
                            self.sync_reasons(Self::data_key(&other));
                            self.include_processor
                                .add_processing_diagnostics_for_file_casing(
                                    &other.path,
                                    &other.normalized_file_path,
                                    &t.normalized_file_path,
                                    listed
                                        .borrow()
                                        .include_reason
                                        .clone()
                                        .expect("nil pointer dereference: includeReason"),
                                );
                        }
                    }

                    for trace in &t.type_resolutions_trace {
                        loader.host.trace(trace.message, trace.args.clone());
                    }
                    for trace in &t.resolutions_trace {
                        loader.host.trace(trace.message, trace.args.clone());
                    }

                    let file = t.file.clone();
                    // PERF (parload1 step 4): the task's link to its data
                    // (`ParseTask::data`, see `data_key`), not a lookup by
                    // path.
                    let data = t
                        .data
                        .upgrade()
                        .expect("loaded parse task without task data");
                    let data = data.borrow();
                    let data_lowest_depth = data.lowest_depth;
                    if let Some(package_id_to_source_file) = self.package_id_to_source_file.as_mut()
                        && !data.package_id.name.is_empty()
                    {
                        if let Some(package_id_file) =
                            package_id_to_source_file.get(&data.package_id).cloned()
                        {
                            if let Some(file) = &file {
                                // Package deduplication keeps the first package instance in the
                                // program, but we still parsed this file and acquired it through
                                // the host, so snapshot disposal must release that extra owner.
                                self.duplicate_source_files.push(DuplicateSourceFile {
                                    parse_options: file.parse_options().clone(),
                                    text: file.text.clone(),
                                    hash: file.hash.get(),
                                    script_kind: file.script_kind,
                                });
                            }
                            self.redirect_targets_map
                                .as_mut()
                                .expect("redirectTargetsMap is set with packageIdToSourceFile")
                                .entry(package_id_file.path().clone())
                                .or_default()
                                .push(t.normalized_file_path.clone());
                            let redirect_files_by_path =
                                self.redirect_files_by_path.get_or_insert_with(|| {
                                    FxHashMap::with_capacity_and_hasher(
                                        self.total_file_count,
                                        Default::default(),
                                    )
                                });
                            let index = (self.files.len() + redirect_files_by_path.len()) as i32;
                            redirect_files_by_path.insert(
                                t.path.clone(),
                                RedirectsFile {
                                    index,
                                    file_name: t.normalized_file_path.clone(),
                                    path: t.path.clone(),
                                    target: package_id_file.path().clone(),
                                },
                            );
                            self.files_by_path.insert(t.path.clone(), package_id_file);
                            if data_lowest_depth > 0 {
                                self.file_maps.add(FileMapEntry::Found(t.path.clone()));
                            }
                            continue;
                        } else if let Some(file) = &file {
                            package_id_to_source_file.insert(data.package_id.clone(), file.clone());
                        }
                    }
                    drop(data);

                    // PERF: walks the subtasks in place (no copy of the
                    // list). Collecting only reads tasks.
                    if !t.sub_tasks.is_empty() {
                        self.collect_files(&t.sub_tasks);
                    }
                    drop(t);

                    // PERF: the loader does not read a task after its file
                    // is collected, so the per-file maps move out of it
                    // instead of being copied (Go stores the map values).
                    // Each task data is walked once (`seen`), so no outer
                    // walk borrows this task now.
                    let mut t = task.borrow_mut();
                    // PORT: Go records the source of a redirected task's
                    // output here (`outputFileToProjectReferenceSource`);
                    // DEL-012 deleted project references.

                    if t.is_for_automatic_type_directive {
                        let type_resolutions = std::mem::take(&mut t.type_resolutions_in_file);
                        self.type_resolutions_in_file
                            .insert(t.path.clone(), type_resolutions);
                        if !t.processing_diagnostics.is_empty() {
                            let diagnostics = std::mem::take(&mut t.processing_diagnostics);
                            self.include_processor
                                .processing_diagnostics
                                .extend(diagnostics);
                        }
                        continue;
                    }

                    let path = t.path.clone();

                    if !t.processing_diagnostics.is_empty() {
                        let diagnostics = std::mem::take(&mut t.processing_diagnostics);
                        self.include_processor
                            .processing_diagnostics
                            .extend(diagnostics);
                    }

                    let Some(file) = file else {
                        self.missing_files.push(t.normalized_file_path.clone());
                        continue;
                    };

                    if let Some(lib_file) = &t.lib_file {
                        self.lib_files.push(file.clone());
                        self.lib_files_map.insert(path.clone(), lib_file.clone());
                    } else {
                        self.files.push(file.clone());
                    }
                    self.files_by_path.insert(path.clone(), file);
                    let resolutions = std::mem::take(&mut t.resolutions_in_file);
                    self.type_resolutions_in_file.insert(
                        path.clone(),
                        std::mem::take(&mut t.type_resolutions_in_file),
                    );
                    let meta = std::mem::take(&mut t.metadata);

                    if let Some(jsx_runtime_import_specifier) = &t.jsx_runtime_import_specifier {
                        self.jsx_runtime_import_specifiers
                            .get_or_insert_with(FxHashMap::default)
                            .insert(path.clone(), jsx_runtime_import_specifier.clone());
                    }
                    if t.import_helpers_import_specifier.is_some() {
                        self.import_helpers_import_specifiers
                            .get_or_insert_with(FxHashMap::default)
                            .insert(path.clone(), t.import_helpers_import_specifier);
                    }
                    self.file_maps.add(FileMapEntry::File {
                        path,
                        resolutions,
                        meta,
                        found_searching_node_modules: data_lowest_depth > 0,
                    });
                }
            }
        }

        let FileMaps {
            mut resolved_modules,
            source_file_meta_datas,
            source_files_found_searching_node_modules,
        } = FileMaps::collect(|file_maps| {
            let mut collector = Collector {
                loader,
                slot_index: FxHashMap::with_capacity_and_hasher(
                    self.task_data_by_path.len(),
                    Default::default(),
                ),
                slots: Vec::with_capacity(self.task_data_by_path.len()),
                missing_files: &mut missing_files,
                duplicate_source_files: &mut duplicate_source_files,
                files: &mut files,
                lib_files: &mut lib_files,
                files_by_path: &mut files_by_path,
                tasks_seen_by_name_ignore_case: &mut tasks_seen_by_name_ignore_case,
                include_processor: &mut include_processor,
                file_maps,
                type_resolutions_in_file: &mut type_resolutions_in_file,
                jsx_runtime_import_specifiers: &mut jsx_runtime_import_specifiers,
                import_helpers_import_specifiers: &mut import_helpers_import_specifiers,
                lib_files_map: &mut lib_files_map,
                redirect_targets_map: &mut redirect_targets_map,
                redirect_files_by_path: &mut redirect_files_by_path,
                package_id_to_source_file: &mut package_id_to_source_file,
                recorded_duplicates: FxHashMap::default(),
                total_file_count,
            };
            collector.collect_files(&loader.root_tasks);
            collector.finish();
        });
        loader.sort_libs(&mut lib_files);

        let lib_files_len = lib_files.len() as i32;
        let mut all_files = lib_files;
        all_files.extend(files);
        if let Some(redirect_files_by_path) = redirect_files_by_path.as_mut() {
            for redirect_file in redirect_files_by_path.values_mut() {
                redirect_file.index += lib_files_len;
            }
        }

        let mut keys: Vec<Path> = loader
            .path_for_lib_file_resolutions
            .borrow()
            .keys()
            .cloned()
            .collect();
        // PORT: Go sorts by the bytes of the paths (see `compare_go_bytes`).
        stable_sort_by(&mut keys, |a, b| compare_go_bytes(a.as_str(), b.as_str()));
        for key in keys {
            let value = loader
                .path_for_lib_file_resolutions
                .borrow()
                .get(&key)
                .cloned()
                .expect("key from the map");
            let mut cache: ModeAwareCache<Arc<ResolvedModule>> = ModeAwareCache::default();
            cache.insert(
                ModeAwareCacheKey {
                    name: value.library_name.clone(),
                    mode: ModuleKind::COMMON_JS,
                },
                value.resolution.clone(),
            );
            resolved_modules.insert(key, cache);
            for trace in &value.trace {
                loader.host.trace(trace.message, trace.args.clone());
            }
        }

        ProcessedFiles {
            synthetic_owner: Some(Rc::clone(&loader.synthetic_owner)),
            finished_processing: true,
            resolver: loader.resolver.clone(),
            files: all_files,
            duplicate_source_files,
            files_by_path,
            resolved_modules: Arc::new(resolved_modules),
            type_resolutions_in_file: Rc::new(type_resolutions_in_file),
            source_file_meta_datas: Rc::new(source_file_meta_datas),
            jsx_runtime_import_specifiers: jsx_runtime_import_specifiers.map(Rc::new),
            import_helpers_import_specifiers: import_helpers_import_specifiers.map(Rc::new),
            source_files_found_searching_node_modules: Rc::new(
                source_files_found_searching_node_modules,
            ),
            lib_files: Rc::new(lib_files_map),
            missing_files,
            include_processor,
            redirect_targets_map: redirect_targets_map.map(Rc::new),
            redirect_files_by_path: redirect_files_by_path.map(Rc::new),
        }
    }
}

/// What `collect_files` adds for one file to the maps of `FileMaps`.
enum FileMapEntry {
    /// A program file at `path`: its module resolutions and metadata, and
    /// whether the load found it searching node_modules.
    File {
        path: Path,
        resolutions: ModeAwareCache<Arc<ResolvedModule>>,
        meta: SourceFileMetaData,
        found_searching_node_modules: bool,
    },
    /// A package dedup redirect path that the load found searching
    /// node_modules.
    Found(Path),
}

/// The maps of `get_processed_files` that `collect_files` only adds to: Go
/// `resolvedModules`, `sourceFileMetaDatas` and
/// `sourceFilesFoundSearchingNodeModules`.
#[derive(Default)]
struct FileMaps {
    resolved_modules: FxHashMap<Path, ModeAwareCache<Arc<ResolvedModule>>>,
    source_file_meta_datas: FxHashMap<Path, SourceFileMetaData>,
    source_files_found_searching_node_modules: FxHashSet<Path>,
}

impl FileMaps {
    /// Adds `entry` as Go `collectFiles` adds it (filesparser.go:455-548).
    fn add(&mut self, entry: FileMapEntry) {
        match entry {
            FileMapEntry::File {
                path,
                resolutions,
                meta,
                found_searching_node_modules,
            } => {
                self.resolved_modules.insert(path.clone(), resolutions);
                self.source_file_meta_datas.insert(path.clone(), meta);
                if found_searching_node_modules {
                    self.source_files_found_searching_node_modules.insert(path);
                }
            }
            FileMapEntry::Found(path) => {
                self.source_files_found_searching_node_modules.insert(path);
            }
        }
    }

    /// The maps that `walk` adds to, in the order of the walk.
    fn collect(walk: impl FnOnce(&mut FileMaps)) -> FileMaps {
        let mut maps = FileMaps::default();
        walk(&mut maps);
        maps
    }
}

/// Go `strings.Join(core.Flatten(supportedExtensions), "', '")`.
pub(crate) fn join_flattened_extensions(extensions: &[Vec<String>]) -> String {
    extensions
        .iter()
        .flatten()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("', '")
}

/// Go `&processingDiagnostic{kind: processingDiagnosticKindExplainingFileInclude, data: &includeExplainingDiagnostic{...}}`.
pub(crate) fn new_explaining_processing_diagnostic(
    diagnostic_reason: Option<Rc<FileIncludeReason>>,
    message: &'static Message,
    args: Vec<String>,
) -> Rc<ProcessingDiagnostic> {
    Rc::new(ProcessingDiagnostic {
        kind: ProcessingDiagnosticKind::EXPLAINING_FILE_INCLUDE,
        data: ProcessingDiagnosticData::IncludeExplaining(IncludeExplainingDiagnostic {
            file: Path::default(),
            diagnostic_reason,
            message,
            args,
        }),
    })
}

/// Go `&processingDiagnostic{kind: processingDiagnosticKindUnknownReference, data: includeReason}`.
pub(crate) fn new_unknown_reference_processing_diagnostic(
    include_reason: Rc<FileIncludeReason>,
) -> Rc<ProcessingDiagnostic> {
    Rc::new(ProcessingDiagnostic {
        kind: ProcessingDiagnosticKind::UNKNOWN_REFERENCE,
        data: ProcessingDiagnosticData::FileIncludeReason(include_reason),
    })
}
