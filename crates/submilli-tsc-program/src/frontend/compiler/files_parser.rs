//! Go: compiler/filesparser.go (parse tasks, the files parser and
//! `getProcessedFiles`).

use crate::frontend::prelude::*;
use std::rc::Weak;
use submilli_tsc_core::budget::Counter;
use submilli_tsc_core::hashing::{KeyedHashMap, KeyedHashSet, KeyedIndexMap, KeyedState};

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
    // PORT: `None` is Go's nil map, before the load resolves the file's
    // references; the collect gives the program an empty map for it.
    pub resolutions_in_file: Option<ModeAwareCache<Rc<ResolvedModule>>>,
    pub resolutions_trace: Vec<DiagAndArgs>,
    pub type_resolutions_in_file: Option<ModeAwareCache<Rc<ResolvedTypeReferenceDirective>>>,
    pub type_resolutions_trace: Vec<DiagAndArgs>,
    pub resolution_diagnostics: Vec<Diagnostic>,
    pub processing_diagnostics: Vec<Rc<ProcessingDiagnostic>>,

    pub increase_depth: bool,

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
            // `allowNonTsExtensions` accepts any extension but `.tsx` and the
            // JavaScript ones: JSX and JavaScript input never enter a program
            // (R-11, R-13).
            if !allow_non_ts_extensions
                || is_tsx_file_name(&self.normalized_file_path)
                || is_js_file_name(&self.normalized_file_path)
            {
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
            .set(loader.total_file_count.get().saturating_add(1));
        // PORT: (D-2112.) The budget keeps the failure, which ends the queue.
        if loader.ast.budget().charge(Counter::LoadedFiles, 1).is_err() {
            return;
        }
        if self.lib_file.is_some() {
            loader
                .lib_file_count
                .set(loader.lib_file_count.get().saturating_add(1));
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
            file.referenced_files
                .len()
                .saturating_add(file.imports.len())
                .saturating_add(file.module_augmentations.len()),
        );

        let compiler_options = loader.opts.config.compiler_options();
        if !compiler_options.no_resolve.is_true() && !loader.opts.skip_module_resolution {
            for (index, ref_) in file.referenced_files.iter().enumerate() {
                let (resolved_ref, processing_diagnostic) = loader
                    .resolve_tripleslash_path_reference(&ref_.file_name, &file.file_name(), index);
                if let Some(processing_diagnostic) = processing_diagnostic {
                    self.processing_diagnostics.push(processing_diagnostic);
                    continue;
                }
                // A reference without a diagnostic resolved.
                let Some(resolved_ref) = resolved_ref else {
                    loader.ast.fail(
                        "ParseTask::load: a triple-slash reference resolved to nothing without \
                         a diagnostic",
                    );
                    continue;
                };
                self.add_sub_task(resolved_ref, None);
            }

            loader.resolve_type_reference_directives(self);
        }

        if loader.opts.config.library.is_some() && !loader.opts.skip_module_resolution {
            for (index, lib) in file.lib_reference_directives.iter().enumerate() {
                let include_reason = new_file_include_reason(
                    FileIncludeKind::LIB_REFERENCE_DIRECTIVE,
                    FileIncludeData::ReferencedFile(ReferencedFileData {
                        file: self.path.clone(),
                        index,
                    }),
                );
                if let Some(name) = get_lib_file_name(&lib.file_name) {
                    let lib_file = loader.path_for_lib_file(name);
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
        self.type_resolutions_in_file = Some(type_resolutions_in_file);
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
        loader.ast.debug_ensure(
            || {
                task.path
                    == to_path(
                        &task.normalized_file_path,
                        &loader.compare_paths_options.current_directory,
                        loader.compare_paths_options.use_case_sensitive_file_names,
                    )
            },
            "files_parser::set_task_path: the path of a task is not its file name's",
        );
    }
}

/// Go `filesParser.taskDataByPath`, under the program's keys (D-080).
pub type TaskDataByPath = KeyedHashMap<Path, Rc<RefCell<ParseTaskData>>>;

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
}

// PORT: Go's garbage collector frees the parse tasks with the loader. Here
// a loaded task holds its sub tasks, and a sub task of a file that was
// queued before holds the task that loaded the file (`loaded_task`). When
// files import each other, these links make an `Rc` cycle that is never
// freed. Every task that has links is in `task_data_by_path` (only those
// tasks load), so taking their links out lets the whole graph go
// (`ParseTaskLinks`).
impl Drop for FilesParser {
    fn drop(&mut self) {
        let keys = self.task_data_by_path.hasher().clone();
        drop(ParseTaskLinks(std::mem::replace(
            &mut self.task_data_by_path,
            keys.hash_map(),
        )));
    }
}

/// The parse tasks of a dropped `FilesParser`. The drop takes their links
/// out, which frees the task graph (see the `FilesParser` drop).
struct ParseTaskLinks(TaskDataByPath);

impl Drop for ParseTaskLinks {
    fn drop(&mut self) {
        // Nothing else holds a borrow at a drop; a lent cell keeps its links.
        for data in self.0.values() {
            let _ = data.read(|data| {
                for task in data.tasks.values() {
                    let _ = task.write(|task| {
                        task.sub_tasks = Vec::new();
                        task.loaded_task = None;
                    });
                }
            });
        }
    }
}

// Go: filesparser.go:247 getParseTaskData
// PORT: Go takes the value from `parseTaskDataPool`; `putParseTaskData`
// (filesparser.go:226) returns an unused one. No pool is needed here.
fn get_parse_task_data(ast: &Ast, task: &ParseTaskRef) -> Rc<RefCell<ParseTaskData>> {
    let mut tasks = KeyedIndexMap::with_capacity_and_hasher(1, ast.keys().clone());
    tasks.insert(
        task.read_or_fail(ast, |task| task.normalized_file_path.clone()),
        task.clone(),
    );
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
// reached through file names that differ in casing. It hashes under the
// program's keys (D-080).
pub struct ParseTaskData {
    // map of tasks by file casing
    pub tasks: KeyedIndexMap<String, ParseTaskRef>,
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
            // PORT: a program past a limit loads no file more (D-2112).
            if loader.ast.budget().failure().is_some() {
                self.queue.clear();
                return;
            }
            self.run_queued(loader, queued);
        }
    }

    // Go: filesparser.go:273 (*filesParser).start
    pub fn start(&mut self, loader: &FileLoader, tasks: &[ParseTaskRef], depth: i32) {
        let ast = loader.ast;
        for task in tasks {
            // ts#64159 (filesparser.go:275): Go panics on a task without a
            // path. PORT: the tasks that Go gives a path when it makes them
            // and the port does not (root, lib, automatic type directive
            // and redirect tasks) get it here.
            task.write_or_fail(ast, |task| set_task_path(loader, task));
            // Go `taskDataByPath.LoadOrStore(task.path, ..)`
            // (filesparser.go:279), the load part.
            let path = task.read_or_fail(ast, |task| task.path.clone());
            let existing = self.task_data_by_path.get(&path).cloned();
            let (data, loaded) = match existing {
                Some(data) => (data, true),
                None => {
                    let candidate = get_parse_task_data(ast, task);
                    self.task_data_by_path.insert(path, candidate.clone());
                    (candidate, false)
                }
            };
            task.write_or_fail(ast, |task| task.data = Rc::downgrade(&data));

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

        let ast = loader.ast;
        let mut start_subtasks = false;
        if loaded {
            let name = task.read_or_fail(ast, |task| task.normalized_file_path.clone());
            let existing_task = data.read_or_fail(ast, |data| data.tasks.get(&name).cloned());
            if let Some(existing_task) = existing_task {
                // Go: tasks[i].loadedTask = existingTask (tasks[i] is task)
                // PORT: a restart of started subtasks (see below) queues the
                // same task again, so `existing_task` can be `task`. Go then
                // sets `task.loadedTask = task`, which `collectFiles` resolves
                // to the same task. Skip it here so no `Rc` cycle forms.
                if !Rc::ptr_eq(&existing_task, &task) {
                    task.write_or_fail(ast, |task| task.loaded_task = Some(existing_task));
                }
            } else {
                start_subtasks = data.write_or_fail(ast, |d| {
                    d.tasks.insert(name, task.clone());
                    // This is new task for file name - so load subtasks if there was loading for any other casing
                    d.started_sub_tasks
                });
            }
        }

        // Propagate packageId to data if we have one and data doesn't yet
        let (package_id, increase_depth) =
            task.read_or_fail(ast, |t| (t.package_id.clone(), t.increase_depth));
        data.write_or_fail(ast, |d| {
            if d.package_id.name.is_empty() && !package_id.name.is_empty() {
                d.package_id = package_id;
            }
        });

        let current_depth = if increase_depth {
            depth.saturating_add(1)
        } else {
            depth
        };
        let lowered = data.write_or_fail(ast, |d| {
            let lowered = current_depth < d.lowest_depth;
            if lowered {
                // If we're seeing this task at a lower depth than before,
                // reprocess its subtasks to ensure they are loaded.
                d.lowest_depth = current_depth;
                d.started_sub_tasks = true;
            }
            lowered
        });
        if lowered {
            start_subtasks = true;
        }

        // PORT: Go does not change `data.tasks` in this loop, so an index
        // walks the same tasks. PERF (parload1 step 4): no copy of the list.
        let count = data.read_or_fail(ast, |d| d.tasks.len());
        for index in 0..count {
            let Some(task_by_file_name) = data.read_or_fail(ast, |d| {
                d.tasks.get_index(index).map(|(_, task)| task.clone())
            }) else {
                ast.fail("files_parser::run_queued: a task of the data is gone");
                break;
            };
            let load_sub_tasks = start_subtasks;
            if !task_by_file_name.read_or_fail(ast, |task| task.loaded) {
                task_by_file_name.write_or_fail(ast, |task| task.load(loader));
                // PORT: Go always loads the subtask of a redirected task
                // here; DEL-012 deleted project references.
            }
            // ts#64632: a later arrival that lowers the depth starts the
            // subtasks again at the new depth, so each file ends at its
            // lowest depth over all paths, in every run order.
            if load_sub_tasks
                && (lowered || !task_by_file_name.read_or_fail(ast, |task| task.started_sub_tasks))
            {
                task_by_file_name.write_or_fail(ast, |task| task.started_sub_tasks = true);
                let lowest_depth = data.read_or_fail(ast, |d| d.lowest_depth);
                // PERF (parload1 step 4): no copy of the list. `start`
                // borrows only the subtasks, which are tasks of their own.
                task_by_file_name.read_or_fail(ast, |parent| {
                    self.start(loader, &parent.sub_tasks, lowest_depth);
                });
            }
        }
    }

    // Go: filesparser.go:337 (*filesParser).getProcessedFiles
    pub fn get_processed_files(&self, loader: &FileLoader) -> ProcessedFiles {
        let total_file_count = usize::try_from(loader.total_file_count.get()).unwrap_or_default();
        let lib_file_count = usize::try_from(loader.lib_file_count.get()).unwrap_or_default();

        let mut missing_files: Vec<String> = Vec::new();
        let mut duplicate_source_files: Vec<DuplicateSourceFile> = Vec::new();
        let mut files: Vec<Rc<ParsedSourceFile>> =
            Vec::with_capacity(total_file_count.saturating_sub(lib_file_count));
        // totalFileCount here since we append files to it later to construct the final list
        let mut lib_files: Vec<Rc<ParsedSourceFile>> = Vec::with_capacity(total_file_count);

        // PERF: the maps that are only looked up are sized for every loaded
        // file up front, so the serial collect after the parse does not
        // grow them. The maps of the program keep their growth.
        // Every map here hashes under the program's keys; those that a
        // reader iterates keep insertion order (D-080).
        let keys = loader.ast.keys();
        let mut files_by_path: KeyedIndexMap<Path, Rc<ParsedSourceFile>> = keys.index_map();
        // stores 'filename -> file association' ignoring case
        // used to track cases when two file names differ only in casing
        let mut tasks_seen_by_name_ignore_case: Option<KeyedHashMap<String, ParseTaskRef>> =
            if loader.compare_paths_options.use_case_sensitive_file_names {
                Some(KeyedHashMap::with_capacity_and_hasher(
                    total_file_count,
                    keys.clone(),
                ))
            } else {
                None
            };

        // PERF (collect1): sized as Go sizes it (filesparser.go:355). Only
        // tests iterate this map, so its capacity changes no output (see
        // `FileIncludeReasons`).
        let mut include_processor = IncludeProcessor::new(keys, total_file_count);
        let mut type_resolutions_in_file: KeyedIndexMap<
            Path,
            ModeAwareCache<Rc<ResolvedTypeReferenceDirective>>,
        > = keys.index_map();
        let mut lib_files_map: KeyedHashMap<Path, Rc<LibFile>> =
            KeyedHashMap::with_capacity_and_hasher(lib_file_count, keys.clone());

        let mut redirect_targets_map: Option<KeyedHashMap<Path, Vec<String>>> = None;
        let mut redirect_files_by_path: Option<KeyedHashMap<Path, RedirectsFile>> = None;
        let mut package_id_to_source_file: Option<KeyedHashMap<PackageId, Rc<ParsedSourceFile>>> =
            None;
        if !loader
            .opts
            .config
            .compiler_options()
            .deduplicate_packages
            .is_false()
        {
            redirect_targets_map = Some(keys.hash_map());
            package_id_to_source_file = Some(keys.hash_map());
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

        /// A file that `Collector::visit` saw first, kept until its subtasks
        /// are walked.
        struct Visited {
            task: ParseTaskRef,
            file: Option<Rc<ParsedSourceFile>>,
            data_lowest_depth: i32,
        }

        // PORT: the Go closure `collectFiles` is a walk with a work stack
        // over a struct that holds its captured variables.
        struct Collector<'a, 'b> {
            loader: &'a FileLoader<'b>,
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
            files_by_path: &'a mut KeyedIndexMap<Path, Rc<ParsedSourceFile>>,
            tasks_seen_by_name_ignore_case: &'a mut Option<KeyedHashMap<String, ParseTaskRef>>,
            include_processor: &'a mut IncludeProcessor,
            file_maps: &'a mut FileMaps,
            type_resolutions_in_file:
                &'a mut KeyedIndexMap<Path, ModeAwareCache<Rc<ResolvedTypeReferenceDirective>>>,
            lib_files_map: &'a mut KeyedHashMap<Path, Rc<LibFile>>,
            redirect_targets_map: &'a mut Option<KeyedHashMap<Path, Vec<String>>>,
            redirect_files_by_path: &'a mut Option<KeyedHashMap<Path, RedirectsFile>>,
            package_id_to_source_file:
                &'a mut Option<KeyedHashMap<PackageId, Rc<ParsedSourceFile>>>,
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
            recorded_duplicates: FxHashMap<*const RefCell<ParseTaskData>, KeyedHashSet<String>>,
            total_file_count: usize,
        }

        impl Collector<'_, '_> {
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
                // The slots number the task data, fewer than 2^32.
                let number = u32::try_from(next).unwrap_or(u32::MAX);
                let index =
                    usize::try_from(*self.slot_index.entry(key).or_insert(number)).unwrap_or(next);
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
                // `index` is a slot that `slot_of` made.
                let Some(slot) = self.slots.get_mut(index) else {
                    self.loader
                        .ast
                        .fail("files_parser::push_reason: no slot at the index");
                    return;
                };
                slot.owner.get_or_insert_with(|| task.clone());
                slot.reasons.push(reason.clone());
            }

            /// Puts the reasons of the slot of task data `key` into
            /// `fileIncludeReasons` now, for a reader during the walk (the
            /// casing check, includeprocessor.go:65). `finish` puts them
            /// again at the end.
            fn sync_reasons(&mut self, key: *const RefCell<ParseTaskData>) {
                let Some(slot) = self
                    .slot_index
                    .get(&key)
                    .and_then(|&index| usize::try_from(index).ok())
                    .and_then(|index| self.slots.get(index))
                else {
                    return;
                };
                // Each casing of a file's name copies its reasons, and its
                // diagnostic explains them (D-076).
                let copies = u64::try_from(slot.reasons.len()).unwrap_or(u64::MAX);
                if self
                    .loader
                    .ast
                    .budget()
                    .charge(Counter::IncludeReasonCopies, copies)
                    .is_err()
                {
                    return;
                }
                if let Some(owner) = &slot.owner {
                    let path = owner.read_or_fail(self.loader.ast, |owner| owner.path.clone());
                    self.include_processor
                        .file_include_reasons
                        .insert(path, slot.reasons.clone());
                }
            }

            /// Go's `fileIncludeReasons` after the walk: the reasons of each
            /// slot under its data's path.
            fn finish(self) {
                let ast = self.loader.ast;
                let reasons = &mut self.include_processor.file_include_reasons;
                for slot in self.slots {
                    if let Some(owner) = slot.owner {
                        reasons.insert(
                            owner.read_or_fail(ast, |owner| owner.path.clone()),
                            slot.reasons,
                        );
                    }
                }
            }

            // Go: filesparser.go:386 collectFiles
            // PORT: Go recurses into the subtasks of each file it collects,
            // so its depth follows the depth-first walk of the import graph,
            // which grows with the program. Here the walk is a work stack in
            // the same order: a file's visit (`visit`), the walk of its
            // subtasks, then its maps (`finish`), before the next file of its
            // list.
            fn collect_files(&mut self, roots: &[ParseTaskRef]) {
                enum Step {
                    /// The rest of a list of tasks, from `next`.
                    List {
                        tasks: Vec<ParseTaskRef>,
                        next: usize,
                    },
                    /// The maps of a visited file, once its subtasks are walked.
                    Finish(Visited),
                }
                let mut steps = vec![Step::List {
                    tasks: roots.to_vec(),
                    next: 0,
                }];
                while let Some(step) = steps.last_mut() {
                    match step {
                        Step::List { tasks, next } => {
                            let Some(listed) = tasks.get(*next).cloned() else {
                                steps.pop();
                                continue;
                            };
                            *next = next.saturating_add(1);
                            if let Some((visited, sub_tasks)) = self.visit(&listed) {
                                steps.push(Step::Finish(visited));
                                if !sub_tasks.is_empty() {
                                    steps.push(Step::List {
                                        tasks: sub_tasks,
                                        next: 0,
                                    });
                                }
                            }
                        }
                        Step::Finish(_) => {
                            if let Some(Step::Finish(visited)) = steps.pop() {
                                self.finish_file(visited);
                            }
                        }
                    }
                }
            }

            /// The visit of `listed` in `collectFiles`, up to the walk of its
            /// subtasks: `None` when the walk goes on with the next task of the
            /// list (Go's `continue`), else the file to finish and the
            /// subtasks to walk first (a copy of the list of `Rc`s, as the
            /// task is not borrowed across the walk).
            fn visit(&mut self, listed: &ParseTaskRef) -> Option<(Visited, Vec<ParseTaskRef>)> {
                let loader = self.loader;
                let ast = loader.ast;
                // Exclude automatic type directive tasks from include reason processing,
                // as these are internal implementation details and should not contribute
                // to the reasons for including files.
                let (loaded_task, add_reason, listed_reason) = listed.read_or_fail(ast, |l| {
                    if l.is_for_automatic_type_directive {
                        (None, false, l.include_reason.clone())
                    } else {
                        (l.loaded_task.clone(), true, l.include_reason.clone())
                    }
                });
                let task = loaded_task.as_ref().unwrap_or(listed);
                // Go: `addIncludeReason` before the `loaded` check. Only
                // a loaded task gets the reason, below, through the slot
                // that the visit looks up anyway.
                let Some((loaded, data_key)) = task
                    .read(|task| (task.loaded, Self::data_key(task)))
                    .or_else(|| {
                        ast.fail("files_parser::collect_files: a task is lent");
                        None
                    })
                else {
                    return None;
                };
                if !loaded {
                    return None;
                }
                let index = self.slot_of(data_key);
                if add_reason && let Some(reason) = &listed_reason {
                    self.push_reason(index, task, reason);
                }

                // ensure we only walk each task once
                // PERF (collect1): a visit of the stored task (most
                // visits: Go's `loadedTask`) has the stored name, so Go's
                // name check below is false and is skipped.
                let Some(slot) = self.slots.get_mut(index) else {
                    ast.fail("files_parser::collect_files: no slot at the index");
                    return None;
                };
                let checked = match &slot.seen {
                    Some(seen) if Rc::ptr_eq(seen, task) => return None,
                    Some(seen) => Some(seen.clone()),
                    None => {
                        slot.seen = Some(task.clone());
                        None
                    }
                };
                if let Some(checked) = checked {
                    let (Ok(checked), Ok(t)) = (checked.try_borrow(), task.try_borrow()) else {
                        ast.fail("files_parser::collect_files: a task is lent");
                        return None;
                    };
                    let checked_name = &checked.normalized_file_path;
                    let normalized_file_path = &t.normalized_file_path;
                    if checked_name != normalized_file_path {
                        if let Some(file) = &t.file
                            && self
                                .recorded_duplicates
                                .entry(data_key)
                                .or_insert_with(|| self.loader.ast.keys().hash_set())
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
                            let checked_absolute_path = get_normalized_absolute_path_without_root(
                                checked_name,
                                &loader.compare_paths_options.current_directory,
                            );
                            let input_absolute_path = get_normalized_absolute_path_without_root(
                                normalized_file_path,
                                &loader.compare_paths_options.current_directory,
                            );
                            if checked_absolute_path != input_absolute_path {
                                self.sync_reasons(data_key);
                                // Go dereferences a nil reason: only the
                                // automatic type directive root task has
                                // none, and it is not a duplicate.
                                match listed_reason.clone() {
                                    Some(reason) => self
                                        .include_processor
                                        .add_processing_diagnostics_for_file_casing(
                                            &t.path,
                                            checked_name,
                                            normalized_file_path,
                                            reason,
                                        ),
                                    None => ast.fail(
                                        "files_parser::collect_files: nil pointer \
                                         dereference: includeReason",
                                    ),
                                }
                            }
                        }
                    }
                    return None;
                }

                // PERF (collect1): the first visit reads the task's name,
                // path and package id in place; only the values that a
                // map or a list keeps are copied.
                let Ok(t) = task.try_borrow() else {
                    ast.fail("files_parser::collect_files: a task is lent");
                    return None;
                };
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
                        match (first.try_borrow(), listed_reason.clone()) {
                            (Ok(other), Some(reason)) => {
                                self.sync_reasons(Self::data_key(&other));
                                self.include_processor
                                    .add_processing_diagnostics_for_file_casing(
                                        &other.path,
                                        &other.normalized_file_path,
                                        &t.normalized_file_path,
                                        reason,
                                    );
                            }
                            // Go dereferences a nil reason.
                            _ => ast.fail(
                                "files_parser::collect_files: nil pointer dereference: \
                                 includeReason",
                            ),
                        }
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
                // `start` links a task to its data, which the parser keeps.
                let Some(data) = t.data.upgrade() else {
                    ast.fail("files_parser::collect_files: a loaded task without task data");
                    return None;
                };
                let Ok(data) = data.try_borrow() else {
                    ast.fail("files_parser::collect_files: a task data is lent");
                    return None;
                };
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
                        // Go sets `redirectTargetsMap` with
                        // `packageIdToSourceFile`, and so does this.
                        match self.redirect_targets_map.as_mut() {
                            Some(redirect_targets_map) => redirect_targets_map
                                .entry(package_id_file.path().clone())
                                .or_default()
                                .push(t.normalized_file_path.clone()),
                            None => ast.fail(
                                "files_parser::collect_files: redirectTargetsMap is not set \
                                 with packageIdToSourceFile",
                            ),
                        }
                        let redirect_files_by_path =
                            self.redirect_files_by_path.get_or_insert_with(|| {
                                KeyedHashMap::with_capacity_and_hasher(
                                    self.total_file_count,
                                    self.loader.ast.keys().clone(),
                                )
                            });
                        let index = i32::try_from(
                            self.files
                                .len()
                                .saturating_add(redirect_files_by_path.len()),
                        )
                        .unwrap_or(i32::MAX);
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
                        return None;
                    } else if let Some(file) = &file {
                        package_id_to_source_file.insert(data.package_id.clone(), file.clone());
                    }
                }
                drop(data);

                let sub_tasks = t.sub_tasks.clone();
                drop(t);
                Some((
                    Visited {
                        task: task.clone(),
                        file,
                        data_lowest_depth,
                    },
                    sub_tasks,
                ))
            }

            /// The rest of `collectFiles` for a visited file, once its subtasks
            /// are walked: its per-file maps.
            fn finish_file(&mut self, visited: Visited) {
                let Visited {
                    task,
                    file,
                    data_lowest_depth,
                } = visited;
                let ast = self.loader.ast;
                // PERF: the loader does not read a task after its file
                // is collected, so the per-file maps move out of it
                // instead of being copied (Go stores the map values).
                // Each task data is walked once (`seen`), so no outer
                // walk borrows this task now.
                let Ok(mut t) = task.try_borrow_mut() else {
                    ast.fail("files_parser::collect_files: a task is lent");
                    return;
                };
                // PORT: Go records the source of a redirected task's
                // output here (`outputFileToProjectReferenceSource`);
                // DEL-012 deleted project references.

                let keys = self.loader.ast.keys();
                if t.is_for_automatic_type_directive {
                    let type_resolutions = t
                        .type_resolutions_in_file
                        .take()
                        .unwrap_or_else(|| keys.index_map());
                    self.type_resolutions_in_file
                        .insert(t.path.clone(), type_resolutions);
                    if !t.processing_diagnostics.is_empty() {
                        let diagnostics = std::mem::take(&mut t.processing_diagnostics);
                        self.include_processor
                            .processing_diagnostics
                            .extend(diagnostics);
                    }
                    return;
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
                    return;
                };

                if let Some(lib_file) = &t.lib_file {
                    self.lib_files.push(file.clone());
                    self.lib_files_map.insert(path.clone(), lib_file.clone());
                } else {
                    self.files.push(file.clone());
                }
                self.files_by_path.insert(path.clone(), file);
                let resolutions = t
                    .resolutions_in_file
                    .take()
                    .unwrap_or_else(|| keys.index_map());
                self.type_resolutions_in_file.insert(
                    path.clone(),
                    t.type_resolutions_in_file
                        .take()
                        .unwrap_or_else(|| keys.index_map()),
                );
                let meta = std::mem::take(&mut t.metadata);

                self.file_maps.add(FileMapEntry::File {
                    path,
                    resolutions,
                    meta,
                    found_searching_node_modules: data_lowest_depth > 0,
                });
            }
        }

        let FileMaps {
            mut resolved_modules,
            source_file_meta_datas,
            source_files_found_searching_node_modules,
        } = FileMaps::collect(keys, |file_maps| {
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

        let lib_files_len = i32::try_from(lib_files.len()).unwrap_or(i32::MAX);
        let mut all_files = lib_files;
        all_files.extend(files);
        if let Some(redirect_files_by_path) = redirect_files_by_path.as_mut() {
            for redirect_file in redirect_files_by_path.values_mut() {
                redirect_file.index = redirect_file.index.saturating_add(lib_files_len);
            }
        }

        ProcessedFiles {
            finished_processing: true,
            resolver: loader.resolver.clone(),
            files: all_files,
            duplicate_source_files,
            files_by_path,
            resolved_modules,
            type_resolutions_in_file,
            source_file_meta_datas,
            source_files_found_searching_node_modules,
            lib_files: lib_files_map,
            missing_files,
            include_processor,
            redirect_targets_map,
            redirect_files_by_path,
        }
    }
}

/// What `collect_files` adds for one file to the maps of `FileMaps`.
enum FileMapEntry {
    /// A program file at `path`: its module resolutions and metadata, and
    /// whether the load found it searching node_modules.
    File {
        path: Path,
        resolutions: ModeAwareCache<Rc<ResolvedModule>>,
        meta: SourceFileMetaData,
        found_searching_node_modules: bool,
    },
    /// A package dedup redirect path that the load found searching
    /// node_modules.
    Found(Path),
}

/// The maps of `get_processed_files` that `collect_files` only adds to: Go
/// `resolvedModules`, `sourceFileMetaDatas` and
/// `sourceFilesFoundSearchingNodeModules`. The program's queries iterate
/// the first two, which keep the walk's order (D-080).
struct FileMaps {
    resolved_modules: KeyedIndexMap<Path, ModeAwareCache<Rc<ResolvedModule>>>,
    source_file_meta_datas: KeyedIndexMap<Path, SourceFileMetaData>,
    source_files_found_searching_node_modules: KeyedHashSet<Path>,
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

    /// The maps under `keys` that `walk` adds to, in the order of the walk.
    fn collect(keys: &KeyedState, walk: impl FnOnce(&mut FileMaps)) -> FileMaps {
        let mut maps = FileMaps {
            resolved_modules: keys.index_map(),
            source_file_meta_datas: keys.index_map(),
            source_files_found_searching_node_modules: keys.hash_set(),
        };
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
