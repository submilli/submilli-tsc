//! The module resolver: `Resolved`, the tracer, `ResolutionState` and the
//! `node_modules` walk. Loading a candidate is `loading.rs`.
//!
//! PORT: shapes shared with `loading.rs`:
//! - Go `*resolved` is `Option<Resolved>`. `nil` (`continueSearching()`) is
//!   `None`. `shouldContinueSearching()` is `is_none()`.
//! - Go `*tracer` is `Option<Rc<Tracer>>`. The resolver shares it
//!   with the state, and the tracer keeps its list in a `Cell`. `trace_write!` keeps the Go `if r.tracer != nil` form.
//! - Go `*packagejson.InfoCacheEntry` is `Option<Rc<InfoCacheEntry>>`. Go
//!   embedding is nesting (`contents.fields.path_fields.exports.json_value`).
//! - Go `*core.CompilerOptions` is `Rc<CompilerOptions>`. The state compares
//!   it by pointer with the resolver options.
//! - Go `*ResolvedModule` results are owned values. The resolver caches
//!   hold them as `Rc`.

use crate::frontend::prelude::*;
use std::borrow::Cow;
use std::cell::Cell;
use submilli_tsc_core::budget::Bound;
use submilli_tsc_core::hashing::{KeyedIndexMap, KeyedState};

/// Go `if r.tracer != nil { r.tracer.write(diag, args...) }`.
macro_rules! trace_write {
    ($state:expr, $msg:expr $(, $arg:expr)* $(,)?) => {
        if let Some(tracer) = &$state.tracer {
            tracer.write($msg, args![$($arg),*]);
        }
    };
}

/// Go `(*resolved).isResolved` on a possibly nil `*resolved`.
fn resolved_is_resolved(resolved: &Option<Resolved>) -> bool {
    resolved.as_ref().is_some_and(|r| !r.path.is_empty())
}

/// Go `(*packagejson.InfoCacheEntry).Exists` on a possibly nil entry.
fn entry_exists(info: &Option<Rc<InfoCacheEntry>>) -> bool {
    info.as_ref().is_some_and(|p| p.exists())
}

/// The contents of an entry that exists (`entry_exists`): Go reads
/// `GetContents()` of such an entry, which is never nil.
fn contents_of(info: &Option<Rc<InfoCacheEntry>>) -> Option<&Rc<PackageJson>> {
    info.as_ref()?.contents.as_ref()
}

// Go: module/resolver.go:20 resolved
#[derive(Clone, Debug, Default)]
pub struct Resolved {
    pub path: String,
    pub extension: String,
    pub package_id: PackageId,
    pub original_path: String,
    pub resolved_using_ts_extension: bool,
    // tsgo#4712
    pub resolved_using_extra_extensions: bool,
}

// Go: module/resolver.go:29 resolved.shouldContinueSearching
// PORT: `Option::is_none` on `Option<Resolved>`.

// Go: module/resolver.go:33 resolved.isResolved
// PORT: the private `resolved_is_resolved` helper.

// Go: module/resolver.go:37 continueSearching
#[must_use]
pub fn continue_searching() -> Option<Resolved> {
    None
}

// Go: module/resolver.go:41 unresolved
#[must_use]
pub fn unresolved() -> Option<Resolved> {
    Some(Resolved::default())
}

// Go: module/resolver.go:130 pathForDynamicResolution (ts#64544)
// A relative module name under an encoded dynamic directory, with its
// segments encoded as the dynamic file names are.
pub(crate) fn path_for_dynamic_resolution<'a>(
    directory: &str,
    path: &'a str,
    directory_only: bool,
) -> Cow<'a, str> {
    if is_encoded_dynamic_file_name(directory) && !path_is_absolute(path) {
        if directory_only {
            return Cow::Owned(encode_dynamic_directory_specifier(path));
        }
        return Cow::Owned(encode_dynamic_module_specifier(path));
    }
    Cow::Borrowed(path)
}

// Go: module/resolver.go:54 resolvePathForModule (ts#64544 at 59f5b0233; ts#64159
// replaces it with resolutionCandidate)
// `path` resolved against `directory`; a directory path ends with "/".
// PERF: portonly1 item 9. Go N prime resolves a candidate with
// `RootedDirectoryPath.ResolveFile` or `ResolveDirectory`
// (module/resolver.go:112, tspath/rooted_path.go:737 and :794), which append
// a path that needs no normalization to the directory with one allocation
// (`append_relative_to_normal_directory`). Other paths join and normalize.
pub(crate) fn resolve_path_for_module(directory: &str, path: &str, directory_only: bool) -> String {
    let path = path_for_dynamic_resolution(directory, path, directory_only);
    if let Some(mut resolved) = append_relative_to_normal_directory(directory, &path) {
        if directory_only {
            // `path` has no trailing separator, so the result has none.
            resolved.push(DIRECTORY_SEPARATOR as char);
        }
        return resolved;
    }
    let resolved = normalize_path(&combine_paths(directory, &[&path]));
    if directory_only {
        return ensure_trailing_directory_separator(&resolved);
    }
    resolved
}

// Go: module/resolver.go:62 resolveDynamicLogicalPath (ts#64544 at 59f5b0233; removed by
// ts#64159)
pub(crate) fn resolve_dynamic_logical_path(
    directory: &str,
    path: &str,
    directory_only: bool,
) -> String {
    let path = if !path.is_empty() && directory_only {
        remove_trailing_directory_separator(path)
    } else {
        path
    };
    let encoded = if directory_only {
        encode_dynamic_relative_uri_directory_path(path)
    } else {
        encode_dynamic_relative_uri_path(path)
    };
    let resolved = normalize_path(&combine_paths(directory, &[&encoded]));
    if directory_only {
        return ensure_trailing_directory_separator(&resolved);
    }
    resolved
}

// Go: module/resolver.go:140 resolutionCandidateFromRelativePath and :100
// resolutionCandidateFromDiskLogicalPath (ts#64159)
// `path` relative to `directory`, appended as written (a rooted-looking
// segment such as "c:" stays a segment). An empty path is the directory. A
// directory candidate ends with "/".
pub(crate) fn candidate_from_relative_path(
    directory: &str,
    path: &str,
    directory_only: bool,
) -> String {
    let path = if !path.is_empty() && directory_only {
        remove_trailing_directory_separator(path)
    } else {
        path
    };
    if path.is_empty() {
        return ensure_trailing_directory_separator(directory);
    }
    // Go RootedDirectoryPath.ResolveRelativeFile: a parent-relative path is
    // resolved, any other is appended.
    let resolved = if path == ".." || path.starts_with("../") {
        get_normalized_absolute_path(path, directory)
    } else if has_trailing_directory_separator(directory) {
        format!("{directory}{path}")
    } else {
        format!("{directory}/{path}")
    };
    if directory_only {
        return ensure_trailing_directory_separator(&resolved);
    }
    resolved
}

// Go: module/resolver.go:83 resolutionCandidateFromDynamicLogicalPath (ts#64159)
// `resolve_dynamic_logical_path`, except that an empty path is the directory.
pub(crate) fn candidate_from_dynamic_logical_path(directory: &str, path: &str) -> String {
    if path.is_empty() {
        return ensure_trailing_directory_separator(directory);
    }
    resolve_dynamic_logical_path(directory, path, has_trailing_directory_separator(path))
}

// Go: module/resolver.go:77 dynamicDirectoryCandidate (ts#64544 at 59f5b0233; ts#64159
// replaces it with resolutionCandidate.directoryPath)
// A dynamic candidate whose last segment is encoded as a directory segment
// (a file segment keeps its extension outside the escape).
pub(crate) fn dynamic_directory_candidate(candidate: &str) -> Cow<'_, str> {
    if !is_encoded_dynamic_file_name(candidate) {
        return Cow::Borrowed(candidate);
    }
    let directory = get_directory_path(candidate);
    let base = get_base_file_name(candidate);
    let logical_base = decode_dynamic_uri_path_segment(&base);
    let encoded_base = encode_dynamic_uri_directory_path(&logical_base);
    if encoded_base == base {
        return Cow::Borrowed(candidate);
    }
    Cow::Owned(combine_paths(&directory, &[&encoded_base]))
}

// Go: module/resolver.go:48 resolutionCandidate (ts#64159)
// PORT: the port keeps a candidate as one string, and a trailing separator
// is Go's `directoryOnly`. `candidate_path` is Go's `path` field: the name
// without that separator (a root keeps it, resolutionCandidateFromNormalized
// :54).
pub(crate) fn candidate_path(candidate: &str) -> &str {
    if candidate.len() > get_root_length(candidate) {
        return remove_trailing_directory_separator(candidate);
    }
    candidate
}

// Go: module/resolver.go:165 resolutionCandidate.AsDirectoryPath (ts#64159)
// A directory-only candidate is already encoded as a directory; another
// candidate uses its dynamic directory spelling (`dynamic_directory_candidate`).
pub(crate) fn candidate_directory_path(candidate: &str) -> Cow<'_, str> {
    if has_trailing_directory_separator(candidate) {
        return Cow::Borrowed(candidate_path(candidate));
    }
    dynamic_directory_candidate(candidate)
}

// Go: module/resolver.go:223 resolutionKindSpecificLoader
// PORT: Go closures capture `r`. Here the loader gets the state as its first
// argument, so the caller can keep `&mut self`.
pub type ResolutionKindSpecificLoader<'s> =
    dyn FnMut(&mut ResolutionState<'s>, Extensions, &str) -> Option<Resolved>;

// Go: module/resolver.go:225 tracer
/// The traces of one resolution. The state and the resolver share it, so
/// the list is in a `Cell` that each method takes and puts back: no borrow
/// can fail.
#[derive(Default)]
pub struct Tracer {
    traces: std::cell::Cell<Vec<DiagAndArgs>>,
}

impl std::fmt::Debug for Tracer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tracer")
            .field("traces", &self.get_traces())
            .finish()
    }
}

// Go: module/resolver.go:229 DiagAndArgs
// PORT: Go `Args []any` is `Vec<String>`. Values are formatted with
// `ToString` when written (`args!`), like the Go `%v` formatting later.
#[derive(Clone, Debug)]
pub struct DiagAndArgs {
    pub message: &'static crate::diagnostics::Message,
    pub args: Vec<String>,
}

impl Tracer {
    // Go: module/resolver.go:234 tracer.write
    // PORT: the Go nil check is on the caller side (`trace_write!`).
    pub fn write(&self, diag: &'static crate::diagnostics::Message, args: Vec<String>) {
        let mut traces = self.traces.take();
        traces.push(DiagAndArgs {
            message: diag,
            args,
        });
        self.traces.set(traces);
    }

    // Go: module/resolver.go:240 tracer.getTraces
    // PORT: a nil tracer gives an empty `Vec` (see `traces_of`).
    #[must_use]
    pub fn get_traces(&self) -> Vec<DiagAndArgs> {
        let traces = self.traces.take();
        let copy = traces.clone();
        self.traces.set(traces);
        copy
    }
}

/// Go `traceBuilder.getTraces()` on a possibly nil `*tracer`.
fn traces_of(tracer: &Option<Rc<Tracer>>) -> Vec<DiagAndArgs> {
    match tracer {
        Some(tracer) => tracer.get_traces(),
        None => Vec::new(),
    }
}

// Go: module/resolver.go:247 resolutionState
pub struct ResolutionState<'a> {
    pub resolver: &'a DefaultResolver,
    pub tracer: Option<Rc<Tracer>>,

    // request fields
    pub name: String,
    pub containing_directory: String,
    pub features: NodeResolutionFeatures,
    pub conditions: Vec<String>,
    pub extensions: Extensions,
    pub compiler_options: Rc<CompilerOptions>,
    pub resolve_package_directory_only: bool,

    // state fields
    // candidateEndingIsFromConfig is set when the candidate file extension originated from
    // configuration (package.json fields, tsconfig.json paths entries, or wildcard substitutions)
    // rather than from the module specifier written in source code. When true, resolvedUsingTsExtension
    // is suppressed so the checker does not attempt to extract a TS extension from the original specifier.
    pub candidate_ending_is_from_config: bool,
    pub resolved_package_directory: bool,
    pub diagnostics: Vec<Diagnostic>,
}

impl<'a> ResolutionState<'a> {
    // PORT: Go `&resolutionState{compilerOptions: ..., resolver: r}` and the
    // zero fields of the other composite literals.
    fn zero(
        resolver: &'a DefaultResolver,
        compiler_options: Rc<CompilerOptions>,
    ) -> ResolutionState<'a> {
        ResolutionState {
            resolver,
            tracer: None,
            name: String::new(),
            containing_directory: String::new(),
            features: NodeResolutionFeatures::NONE,
            conditions: Vec::new(),
            extensions: Extensions::default(),
            compiler_options,
            resolve_package_directory_only: false,
            candidate_ending_is_from_config: false,
            resolved_package_directory: false,
            diagnostics: Vec::new(),
        }
    }
}

// Go: module/resolver.go:273 newResolutionState
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn new_resolution_state<'a>(
    name: &str,
    containing_directory: &str,
    is_type_reference_directive: bool,
    resolution_mode: ResolutionMode,
    compiler_options: &Rc<CompilerOptions>,
    resolver: &'a DefaultResolver,
    trace_builder: Option<Rc<Tracer>>,
) -> ResolutionState<'a> {
    // PORT: Go takes a `redirectedReference` and uses its options
    // (`GetCompilerOptionsWithRedirect`); DEL-012 deleted project references.
    resolver.begin_resolution();
    let mut state = ResolutionState::zero(resolver, compiler_options.clone());
    state.name = name.to_string();
    state.containing_directory = containing_directory.to_string();
    state.tracer = trace_builder;

    if is_type_reference_directive {
        state.extensions = Extensions::DECLARATION;
    } else {
        state.extensions =
            Extensions::TYPE_SCRIPT | Extensions::JAVA_SCRIPT | Extensions::DECLARATION;
    }

    if !is_type_reference_directive && compiler_options.get_resolve_json_module() {
        state.extensions |= Extensions::JSON;
    }

    state.features = get_node_resolution_features(compiler_options);
    state.conditions = get_conditions(compiler_options, resolution_mode);
    state
}

// Go: module/resolver.go:335 DefaultResolver (ts#64519)
// PORT: Go embeds `*ResolutionData`; here it is the `resolution_data` field,
// and `Deref` gives its fields (`resolver.compiler_options`) as Go field
// promotion does. The Go resolution caches are the `caches` field.
pub struct DefaultResolver {
    pub resolution_data: Rc<ResolutionData>,
    pub host: Rc<dyn ResolutionHost>,
    // reportDiagnostic: DiagnosticReporter
    pub caches: Caches,
    /// The program's budget (`ResolverOptions::budget`).
    pub budget: Rc<Budget>,
    /// The levels of `load_module_from_target_export_or_import` open now,
    /// against `Bound::ModuleResolutionDepth` (I-014).
    resolution_depth: Cell<u64>,
    /// The resolutions that `imports` targets naming another specifier
    /// started within the outermost resolution, against
    /// `Bound::NestedModuleResolutions` (D-076); 0 when one starts
    /// (`begin_resolution`).
    nested_resolutions: Cell<u64>,
    /// The bytes of the names that package.json targets and `paths` or
    /// `typesVersions` substitutions made within the outermost resolution
    /// (`ResolutionState::charge_name_bytes`), against
    /// `Bound::ResolutionNameBytes`; 0 when one starts (`begin_resolution`).
    name_bytes: Cell<u64>,
}

impl std::ops::Deref for DefaultResolver {
    type Target = ResolutionData;

    fn deref(&self) -> &ResolutionData {
        &self.resolution_data
    }
}

// Go: module/resolver.go:350 ResolverOptions
// PORT: Go copies the struct by value; this is `Clone`. Go's `Host` and
// `CompilerOptions` can be nil, and `NewResolver` panics at their first use;
// here they are required (`ResolverOptions::new`), so that state is not
// representable.
#[derive(Clone)]
pub struct ResolverOptions {
    pub host: Rc<dyn ResolutionHost>,
    pub compiler_options: Rc<CompilerOptions>,
    pub typings_location: String,
    pub project_name: String,
    pub extra_extensions: Vec<String>,
    pub package_json_cache: Option<Rc<InfoCache>>,
    /// The budget of the program that resolves (`Ast::shared_budget`): the
    /// resolver checks `Bound::ModuleResolutionDepth` there and latches its
    /// internal errors. A resolver of no program has a budget of its own.
    pub budget: Rc<Budget>,
    /// The keys of the resolver's caches, of the package.json cache it makes
    /// and of the maps of the package.json files it reads: the program's
    /// (`Ast::keys`, D-080).
    pub keys: KeyedState,
}

impl ResolverOptions {
    /// The options of a resolver on `host` with `compiler_options` whose
    /// maps hash under `keys`, the Go zero value for the others and a budget
    /// of its own.
    #[must_use]
    pub fn new(
        host: Rc<dyn ResolutionHost>,
        compiler_options: Rc<CompilerOptions>,
        keys: KeyedState,
    ) -> Self {
        ResolverOptions {
            host,
            compiler_options,
            typings_location: String::new(),
            project_name: String::new(),
            extra_extensions: Vec::new(),
            package_json_cache: None,
            budget: Rc::default(),
            keys,
        }
    }
}

// Go: module/resolver.go:363 NewResolver (ts#64519)
#[must_use]
pub fn new_resolver(opts: ResolverOptions) -> DefaultResolver {
    let data = Rc::new(new_resolution_data(&opts));
    data.new_resolver_in(opts.host, opts.budget)
}

impl ResolutionData {
    // Go: module/resolver.go:371 (*ResolutionData).NewResolver (ts#64519)
    /// A resolver on `host` that shares this data (the options and the
    /// package.json cache), with empty resolution caches.
    // PORT: the ts#64159 checks of Go N' (a rooted base directory, the same
    // case sensitivity as the package.json cache) are not here: the port has
    // no typed paths.
    #[must_use]
    pub fn new_resolver(self: &Rc<Self>, host: Rc<dyn ResolutionHost>) -> DefaultResolver {
        self.new_resolver_in(host, Rc::default())
    }

    /// `new_resolver` charging `budget`, the program's (`ResolverOptions`).
    fn new_resolver_in(
        self: &Rc<Self>,
        host: Rc<dyn ResolutionHost>,
        budget: Rc<Budget>,
    ) -> DefaultResolver {
        DefaultResolver {
            resolution_data: self.clone(),
            host,
            caches: Caches::new(&self.keys),
            budget,
            resolution_depth: Cell::new(0),
            nested_resolutions: Cell::new(0),
            name_bytes: Cell::new(0),
        }
    }
}

impl DefaultResolver {
    /// Enters one level of a resolution's recursion over package.json
    /// targets (I-014): the new depth, or `None` past
    /// `Bound::ModuleResolutionDepth` (latched) and once the program's budget
    /// holds a failure.
    pub(crate) fn enter_resolution_level(&self) -> Option<u64> {
        let depth = self.resolution_depth.get().saturating_add(1);
        self.budget
            .check(Bound::ModuleResolutionDepth, depth)
            .ok()?;
        self.resolution_depth.set(depth);
        Some(depth)
    }

    /// Counts one more resolution that an `imports` target naming another
    /// specifier starts (`resolve_node_like` from
    /// `load_module_from_target_export_or_import`), the one place where a
    /// resolution starts another: false past `Bound::NestedModuleResolutions`
    /// within one outermost resolution (latched) and once the program's
    /// budget holds a failure. A fan-out of such targets
    /// (`"#aN": ["#aN+1", "#aN+1"]`) tried 2^N resolutions, each as costly as
    /// any (D-076).
    pub(crate) fn enter_nested_resolution(&self) -> bool {
        let nested = self.nested_resolutions.get().saturating_add(1);
        if self
            .budget
            .check(Bound::NestedModuleResolutions, nested)
            .is_err()
        {
            return false;
        }
        self.nested_resolutions.set(nested);
        true
    }

    /// Starts the counts of an outermost resolution (`new_resolution_state`,
    /// the entrypoint walk): with no level open, no resolution is under way,
    /// so the nested resolutions and name bytes of the last one are gone. A
    /// state made inside a level keeps them.
    pub(crate) fn begin_resolution(&self) {
        if self.resolution_depth.get() == 0 {
            self.nested_resolutions.set(0);
            self.name_bytes.set(0);
        }
    }

    /// Leaves the level that `enter_resolution_level` gave `depth`. The
    /// counts of the resolution go on: it may enter more levels, in another
    /// ancestor's `node_modules` (`begin_resolution` starts them anew).
    pub(crate) fn leave_resolution_level(&self, depth: u64) {
        self.resolution_depth.set(depth.saturating_sub(1));
    }
}

impl DefaultResolver {
    // Go: module/resolver.go:367 (*DefaultResolver).GetResolutionData (ts#64519)
    #[must_use]
    pub fn get_resolution_data(&self) -> Rc<ResolutionData> {
        self.resolution_data.clone()
    }

    // Go: module/resolver.go:401 newTraceBuilder
    #[must_use]
    pub fn new_trace_builder(&self) -> Option<Rc<Tracer>> {
        if self.compiler_options.trace_resolution == Tristate::True {
            return Some(Rc::new(Tracer::default()));
        }
        None
    }

    // Go: module/resolver.go:408 GetPackageScopeForPath
    pub fn get_package_scope_for_path(&self, directory: &str) -> Option<Rc<InfoCacheEntry>> {
        ResolutionState::zero(self, self.compiler_options.clone())
            .get_package_scope_for_path(directory)
    }

    // Go: module/resolver.go:412 PackageJsonCacheEntries (tsgo#4301, ts#64519)
    // PORT: the entries come in the order they were cached (Go's order is
    // not defined).
    pub fn package_json_cache_entries(
        &self,
        f: impl FnMut(&Path, PackageJsonCacheEntry<'_>) -> bool,
    ) {
        self.resolution_data.package_json_cache_entries(f);
    }
}

impl DefaultResolver {
    // Go: module/resolver.go:422 ResolveTypeReferenceDirective
    pub fn resolve_type_reference_directive(
        &self,
        type_reference_directive_name: &str,
        containing_file: &str,
        resolution_mode: ResolutionMode,
    ) -> (Rc<ResolvedTypeReferenceDirective>, Vec<DiagAndArgs>) {
        let containing_directory = get_directory_path(containing_file);
        let trace_builder = self.new_trace_builder();

        let from_inferred_types_containing_file =
            containing_file.ends_with(INFERRED_TYPES_CONTAINING_FILE);

        let cache_key = TypeRefDirectiveResolutionCacheKey {
            containing_directory: containing_directory.clone(),
            type_reference_name: type_reference_directive_name.to_string(),
            resolution_mode,
            from_inferred_types_containing_file,
        };

        if trace_builder.is_none() {
            if let Some(cached) = self
                .caches
                .type_ref_directive_resolution_cache
                .get(&cache_key)
            {
                return (cached, Vec::new());
            }
        }

        let compiler_options = &self.compiler_options;

        let (type_roots, from_config) =
            compiler_options.get_effective_type_roots(self.host.get_current_directory());
        if let Some(trace_builder) = &trace_builder {
            trace_builder.write(
                diag::Resolving_type_reference_directive_0_containing_file_1_root_directory_2,
                args![
                    type_reference_directive_name,
                    containing_file,
                    type_roots.join(",")
                ],
            );
        }

        let mut state = new_resolution_state(
            type_reference_directive_name,
            &containing_directory,
            true, /*isTypeReferenceDirective*/
            resolution_mode,
            compiler_options,
            self,
            trace_builder.clone(),
        );
        let result = Rc::new(state.resolve_type_reference_directive(
            &type_roots,
            from_config,
            from_inferred_types_containing_file,
        ));

        if let Some(trace_builder) = &trace_builder {
            trace_builder
                .trace_type_reference_directive_result(type_reference_directive_name, &result);
        }

        self.caches
            .type_ref_directive_resolution_cache
            .set(cache_key, result.clone());

        (result, traces_of(&trace_builder))
    }

    // Go: module/resolver.go:467 ResolveModuleName
    // PORT: the `module.Resolver` form is `Resolver::resolve_module_name`,
    // whose result can be nil. This one is never nil and never fails (Go
    // returns a nil error).
    pub fn resolve_module_name(
        &self,
        module_name: &str,
        containing_file: &str,
        resolution_mode: ResolutionMode,
    ) -> (
        Rc<ResolvedModule>,
        Vec<DiagAndArgs>,
        Option<ModuleResolutionError>,
    ) {
        let (result, trace) = self.resolve_module_name_worker(
            module_name,
            containing_file,
            &get_directory_path(containing_file),
            resolution_mode,
        );
        (result, trace, None)
    }

    // Go: module/resolver.go:472 ResolveModuleNameFromDirectory (ts#64299)
    // PORT: see `resolve_module_name`.
    pub fn resolve_module_name_from_directory(
        &self,
        module_name: &str,
        containing_directory: &str,
        resolution_mode: ResolutionMode,
    ) -> (
        Rc<ResolvedModule>,
        Vec<DiagAndArgs>,
        Option<ModuleResolutionError>,
    ) {
        let (result, trace) = self.resolve_module_name_worker(
            module_name,
            containing_directory,
            containing_directory,
            resolution_mode,
        );
        (result, trace, None)
    }

    // Go: module/resolver.go:477 resolveModuleName
    // PORT: named `resolve_module_name_worker`; the Go names
    // `ResolveModuleName` and `resolveModuleName` share a snake name.
    // SIZE (inlineout1): out of line. PGO put a copy in a hot caller; it runs once per module name.
    #[inline(never)]
    fn resolve_module_name_worker(
        &self,
        module_name: &str,
        containing_file: &str,
        containing_directory: &str,
        resolution_mode: ResolutionMode,
    ) -> (Rc<ResolvedModule>, Vec<DiagAndArgs>) {
        let trace_builder = self.new_trace_builder();

        // PORT: the cache lookups use the key's parts; the key itself is
        // made only for a new entry (`ModuleKey`). Go's key also has the
        // config name of the project reference redirect, which DEL-012
        // deleted.
        let key_parts = (containing_directory, module_name, resolution_mode);

        if trace_builder.is_none() {
            if let Some(cached) = self.caches.module_resolution_cache.get(&key_parts) {
                return (cached, Vec::new());
            }
        }
        let cache_key = ModuleResolutionCacheKey::from_parts(key_parts);

        let compiler_options = &self.compiler_options;
        if let Some(trace_builder) = &trace_builder {
            trace_builder.write(
                diag::Resolving_module_0_from_1,
                args![module_name, containing_file],
            );
        }

        if let Some(trace_builder) = &trace_builder {
            trace_builder.write(
                diag::Module_resolution_kind_is_not_specified_using_0,
                args!["Bundler"],
            );
        }

        let result: ResolvedModule = {
            let mut state = new_resolution_state(
                module_name,
                containing_directory,
                false, /*isTypeReferenceDirective*/
                resolution_mode,
                compiler_options,
                self,
                trace_builder.clone(),
            );
            state.resolve_node_like()
        };

        if let Some(trace_builder) = &trace_builder {
            if result.is_resolved() {
                if !result.package_id.name.is_empty() {
                    trace_builder.write(
                        diag::Module_name_0_was_successfully_resolved_to_1_with_Package_ID_2,
                        args![
                            module_name,
                            result.resolved_file_name,
                            result.package_id.string()
                        ],
                    );
                } else {
                    trace_builder.write(
                        diag::Module_name_0_was_successfully_resolved_to_1,
                        args![module_name, result.resolved_file_name],
                    );
                }
            } else {
                trace_builder.write(diag::Module_name_0_was_not_resolved, args![module_name]);
            }
        }

        let final_result = Rc::new(self.try_resolve_from_typings_location(
            module_name,
            containing_directory,
            result,
            &trace_builder,
        ));
        self.caches
            .module_resolution_cache
            .set(cache_key, final_result.clone());

        (final_result, traces_of(&trace_builder))
    }

    // Go: module/resolver.go:537 ResolvePackageDirectory
    // PORT: a Go nil `*ResolvedModule` is `None`.
    pub fn resolve_package_directory(
        &self,
        module_name: &str,
        containing_file: &str,
        resolution_mode: ResolutionMode,
    ) -> Option<ResolvedModule> {
        let containing_directory = get_directory_path(containing_file);
        let mut state = new_resolution_state(
            module_name,
            &containing_directory,
            false, /*isTypeReferenceDirective*/
            resolution_mode,
            &self.compiler_options,
            self,
            None,
        );
        state.resolve_package_directory_only = true;
        let result =
            state.load_module_from_nearest_node_modules_directory(false /*typesScopeOnly*/);
        if resolved_is_resolved(&result) {
            return Some(state.create_resolved_module_handling_symlink(result));
        }
        None
    }

    // Go: module/resolver.go:548 tryResolveFromTypingsLocation
    // PORT: takes the original result by value and returns it or a new one.
    pub fn try_resolve_from_typings_location(
        &self,
        module_name: &str,
        containing_directory: &str,
        original_result: ResolvedModule,
        trace_builder: &Option<Rc<Tracer>>,
    ) -> ResolvedModule {
        if self.typings_location.is_empty()
            || is_external_module_name_relative(module_name)
            || (!original_result.resolved_file_name.is_empty()
                && extension_is_one_of(
                    &original_result.extension,
                    SUPPORTED_TS_EXTENSIONS_WITH_JSON_FLAT,
                ))
        {
            return original_result;
        }

        let mut state = new_resolution_state(
            module_name,
            containing_directory,
            false,            /*isTypeReferenceDirective*/
            ModuleKind::NONE, // resolutionMode,
            &self.compiler_options,
            self,
            trace_builder.clone(),
        );
        if let Some(trace_builder) = trace_builder {
            trace_builder.write(
                diag::Auto_discovery_for_typings_is_enabled_in_project_0_Running_extra_resolution_pass_for_module_1_using_cache_location_2,
                args![self.project_name, module_name, self.typings_location],
            );
        }
        let global_resolved = state.load_module_from_immediate_node_modules_directory(
            Extensions::DECLARATION,
            &self.typings_location,
            false,
        );
        if global_resolved.is_none() {
            return original_result;
        }
        let mut result = state.create_resolved_module(global_resolved, true);
        let mut resolution_diagnostics = original_result.resolution_diagnostics;
        resolution_diagnostics.append(&mut result.resolution_diagnostics);
        result.resolution_diagnostics = resolution_diagnostics;
        result
    }
}

impl Tracer {
    // Go: module/resolver.go:585 tracer.traceTypeReferenceDirectiveResult
    pub fn trace_type_reference_directive_result(
        &self,
        type_reference_directive_name: &str,
        result: &ResolvedTypeReferenceDirective,
    ) {
        if !result.is_resolved() {
            self.write(
                diag::Type_reference_directive_0_was_not_resolved,
                args![type_reference_directive_name],
            );
        } else if !result.package_id.name.is_empty() {
            self.write(
                diag::Type_reference_directive_0_was_successfully_resolved_to_1_with_Package_ID_2_primary_Colon_3,
                args![
                    type_reference_directive_name,
                    result.resolved_file_name,
                    result.package_id.string(),
                    result.primary
                ],
            );
        } else {
            self.write(
                diag::Type_reference_directive_0_was_successfully_resolved_to_1_primary_Colon_2,
                args![
                    type_reference_directive_name,
                    result.resolved_file_name,
                    result.primary
                ],
            );
        }
    }
}

/// What each name a resolution makes counts beside its length
/// (`ResolutionState::charge_name_bytes`): the probes of the file system that
/// follow it, which cost the same for an empty name (review round 8: 4,000
/// empty `typesVersions` substitutions, each loading the package's directory,
/// charged nothing and took 562 G instructions).
const NAME_PROBE_BYTES: usize = 256;

impl ResolutionState<'_> {
    /// Adds `length`, the bytes of a name about to be made, and
    /// `NAME_PROBE_BYTES` for the probes that follow it, to the bytes the
    /// outermost resolution made, against `Bound::ResolutionNameBytes`
    /// (D-076, D-077): false past it (latched) and once the program's budget
    /// holds a failure.
    pub(crate) fn charge_name_bytes(&self, length: usize) -> bool {
        self.charge_resolution_bytes(length.saturating_add(NAME_PROBE_BYTES))
    }

    /// Adds `charge` to the bytes the outermost resolution made, against
    /// `Bound::ResolutionNameBytes`: what `charge_name_bytes` counts for a
    /// name, or the size of a table or of traces a load reads again.
    pub(crate) fn charge_resolution_bytes(&self, charge: usize) -> bool {
        let made = self
            .resolver
            .name_bytes
            .get()
            .saturating_add(u64::try_from(charge).unwrap_or(u64::MAX));
        if self
            .resolver
            .budget
            .check(Bound::ResolutionNameBytes, made)
            .is_err()
        {
            return false;
        }
        self.resolver.name_bytes.set(made);
        true
    }

    /// `target` with `subpath` at each `*` of a pattern (Go
    /// `strings.ReplaceAll`), or after it otherwise: the name or path a
    /// package.json target maps a specifier to. Its length, `target` plus
    /// `subpath` for each star, is charged (`charge_name_bytes`) before the
    /// name is made: a target of many stars multiplied the subpath, an
    /// `imports` target naming another specifier passes the result on as the
    /// next subpath, and an array of targets makes a name for each, which the
    /// resolution then normalizes and probes. `None` past the bound.
    fn target_with_subpath(&self, target: &str, subpath: &str, is_pattern: bool) -> Option<String> {
        let copies = if is_pattern {
            target.matches('*').count()
        } else {
            1
        };
        let length = target
            .len()
            .saturating_add(copies.saturating_mul(subpath.len()));
        if !self.charge_name_bytes(length) {
            return None;
        }
        Some(if is_pattern {
            target.replace('*', subpath)
        } else {
            format!("{target}{subpath}")
        })
    }

    /// Latches an internal error on the program's budget: a state Go panics
    /// on. The resolution goes on with the neutral value the caller picks.
    #[cold]
    pub(crate) fn fail(&self, message: &'static str) {
        let _ = self.resolver.budget.fail(InternalError::new(message));
    }
}

impl ResolutionState<'_> {
    // Go: module/resolver.go:606 resolveTypeReferenceDirective
    pub fn resolve_type_reference_directive(
        &mut self,
        type_roots: &[String],
        from_config: bool,
        from_inferred_types_containing_file: bool,
    ) -> ResolvedTypeReferenceDirective {
        // Primary lookup
        if !type_roots.is_empty() {
            trace_write!(
                self,
                diag::Resolving_with_primary_search_path_0,
                type_roots.join(", ")
            );
            for type_root in type_roots {
                let candidate = self.get_candidate_from_type_root(type_root);
                let directory_exists = self.resolver.host.fs().directory_exists(type_root);
                if !directory_exists {
                    trace_write!(
                        self,
                        diag::Directory_0_does_not_exist_skipping_all_lookups_in_it,
                        type_root
                    );
                    continue;
                }
                // ts#64159: a name with a trailing separator is only a
                // directory.
                if from_config && !has_trailing_directory_separator(&candidate) {
                    // Custom typeRoots resolve as file or directory just like we do modules
                    let resolved_from_file =
                        self.load_module_from_file(Extensions::DECLARATION, &candidate);
                    if let Some(mut resolved_from_file) = resolved_from_file {
                        let package_directory =
                            node_module_package_root_for_file(&resolved_from_file.path);
                        if !package_directory.is_empty() {
                            let package_info = self.get_package_json_info(&package_directory);
                            resolved_from_file.package_id =
                                self.get_package_id(&resolved_from_file.path, &package_info);
                        }
                        return self.create_resolved_type_reference_directive(
                            Some(resolved_from_file),
                            true, /*primary*/
                        );
                    }
                }
                let resolved_from_directory = self.load_node_module_from_directory(
                    Extensions::DECLARATION,
                    &candidate,
                    true, /*considerPackageJson*/
                );
                if resolved_from_directory.is_some() {
                    return self.create_resolved_type_reference_directive(
                        resolved_from_directory,
                        true, /*primary*/
                    );
                }
            }
        } else {
            trace_write!(
                self,
                diag::Root_directory_cannot_be_determined_skipping_primary_search_paths
            );
        }

        // Secondary lookup
        let mut resolved: Option<Resolved> = None;
        if !from_config || !from_inferred_types_containing_file {
            trace_write!(
                self,
                diag::Looking_up_in_node_modules_folder_initial_location_0,
                self.containing_directory
            );
            if !is_external_module_name_relative(&self.name) {
                resolved = self
                    .load_module_from_nearest_node_modules_directory(false /*typesScopeOnly*/);
            } else {
                let candidate =
                    normalize_path_for_cjs_resolution(&self.containing_directory, &self.name);
                resolved = self.node_load_module_by_relative_name(
                    Extensions::DECLARATION,
                    &candidate,
                    true, /*considerPackageJson*/
                );
            }
        } else {
            trace_write!(
                self,
                diag::Resolving_type_reference_directive_for_program_that_specifies_custom_typeRoots_skipping_lookup_in_node_modules_folder
            );
        }
        self.create_resolved_type_reference_directive(resolved, false /*primary*/)
    }

    // Go: module/resolver.go:659 getCandidateFromTypeRoot
    pub fn get_candidate_from_type_root(&mut self, type_root: &str) -> String {
        let mut name_for_lookup = self.name.clone();
        if type_root.ends_with("/node_modules/@types")
            || type_root.ends_with("/node_modules/@types/")
        {
            let name = self.name.clone();
            name_for_lookup = self.mangle_scoped_package_name(&name);
        }
        // ts#64159: the candidate is normalized and keeps the directory
        // intent of a trailing separator (Go resolutionCandidateFromDirectoryPath).
        resolve_path_for_module(
            type_root,
            &name_for_lookup,
            has_trailing_directory_separator(&name_for_lookup),
        )
    }

    // Go: module/resolver.go:667 resolutionState.mangleScopedPackageName
    pub fn mangle_scoped_package_name(&mut self, name: &str) -> String {
        let mangled = mangle_scoped_package_name(name);
        if self.tracer.is_some() && mangled != name {
            trace_write!(self, diag::Scoped_package_detected_looking_in_0, mangled);
        }
        mangled
    }

    // Go: module/resolver.go:678 resolveFromTypeRoot
    // resolveFromTypeRoot tries to resolve a module name from the configured typeRoots.
    // This is used as a fallback after node_modules resolution fails, for declaration file lookups.
    // Returns nil if typeRoots is not configured or if no matching module is found in any typeRoot directory.
    pub fn resolve_from_type_root(&mut self) -> Option<Resolved> {
        let Some(type_roots) = self.compiler_options.type_roots.clone() else {
            return None;
        };
        for type_root in &type_roots {
            let candidate = self.get_candidate_from_type_root(type_root);
            let directory_exists = self.resolver.host.fs().directory_exists(type_root);
            if !directory_exists {
                trace_write!(
                    self,
                    diag::Directory_0_does_not_exist_skipping_all_lookups_in_it,
                    type_root
                );
                continue;
            }
            // ts#64159: a name with a trailing separator is only a directory.
            if !has_trailing_directory_separator(&candidate) {
                let resolved_from_file =
                    self.load_module_from_file(Extensions::DECLARATION, &candidate);
                if let Some(mut resolved_from_file) = resolved_from_file {
                    let package_directory =
                        node_module_package_root_for_file(&resolved_from_file.path);
                    if !package_directory.is_empty() {
                        let package_info = self.get_package_json_info(&package_directory);
                        resolved_from_file.package_id =
                            self.get_package_id(&resolved_from_file.path, &package_info);
                    }
                    return Some(resolved_from_file);
                }
            }
            let resolved = self.load_node_module_from_directory(
                Extensions::DECLARATION,
                &candidate,
                true, /*considerPackageJson*/
            );
            if resolved.is_some() {
                return resolved;
            }
        }
        None
    }

    // Go: module/resolver.go:707 getPackageScopeForPath
    pub fn get_package_scope_for_path(&mut self, directory: &str) -> Option<Rc<InfoCacheEntry>> {
        let resolver = self.resolver;
        for_each_ancestor_directory_stopping_at_global_cache(
            &resolver.typings_location,
            directory,
            |directory: &str| -> (Option<Rc<InfoCacheEntry>>, bool) {
                let result = self.get_package_json_info(directory);
                if result.is_some() {
                    return (result, true);
                }
                (None, false)
            },
        )
    }

    // Go: module/resolver.go:719 resolveNodeLike
    pub fn resolve_node_like(&mut self) -> ResolvedModule {
        if self.tracer.is_some() {
            let conditions = self
                .conditions
                .iter()
                .map(|c| format!("'{c}'"))
                .collect::<Vec<_>>()
                .join(", ");
            trace_write!(
                self,
                diag::Resolving_in_0_mode_with_conditions_1,
                "CJS",
                conditions
            );
        }
        let mut result = self.resolve_node_like_worker();
        if self.resolved_package_directory
            && self.features.intersects(NodeResolutionFeatures::EXPORTS)
            && self
                .extensions
                .intersects(Extensions::TYPE_SCRIPT | Extensions::DECLARATION)
            && !is_external_module_name_relative(&self.name)
            && result.is_resolved()
            && result.is_external_library_import
            && !extension_is_ok(
                Extensions::TYPE_SCRIPT | Extensions::DECLARATION,
                &result.extension,
            )
            && self.conditions.iter().any(|c| c == "import")
        {
            trace_write!(
                self,
                diag::Resolution_of_non_relative_name_failed_trying_with_modern_Node_resolution_features_disabled_to_see_if_npm_library_needs_configuration_update
            );
            self.features = self.features.without(NodeResolutionFeatures::EXPORTS);
            self.extensions = self.extensions & (Extensions::TYPE_SCRIPT | Extensions::DECLARATION);
            let diagnostics_count = self.diagnostics.len();
            let diagnostic_result = self.resolve_node_like_worker();
            if diagnostic_result.is_resolved() && diagnostic_result.is_external_library_import {
                result.alternate_result = diagnostic_result.resolved_file_name;
            }
            self.diagnostics.truncate(diagnostics_count);
        }
        result
    }

    // Go: module/resolver.go:752 resolveNodeLikeWorker
    pub fn resolve_node_like_worker(&mut self) -> ResolvedModule {
        let resolved = self.try_load_module_using_optional_resolution_settings();
        if resolved.is_some() {
            return self.create_resolved_module_handling_symlink(resolved);
        }

        if !is_external_module_name_relative(&self.name) {
            if self.features.intersects(NodeResolutionFeatures::IMPORTS)
                && self.name.starts_with('#')
            {
                let resolved = self.load_module_from_imports();
                if resolved.is_some() {
                    return self.create_resolved_module_handling_symlink(resolved);
                }
            }
            if self.features.intersects(NodeResolutionFeatures::SELF_NAME) {
                let resolved = self.load_module_from_self_name_reference();
                if resolved.is_some() {
                    return self.create_resolved_module_handling_symlink(resolved);
                }
            }
            if self.name.contains(':') {
                trace_write!(
                    self,
                    diag::Skipping_module_0_that_looks_like_an_absolute_URI_target_file_types_Colon_1,
                    self.name,
                    self.extensions.string()
                );
                return self.create_resolved_module(None, false);
            }
            trace_write!(
                self,
                diag::Loading_module_0_from_node_modules_folder_target_file_types_Colon_1,
                self.name,
                self.extensions.string()
            );
            let resolved =
                self.load_module_from_nearest_node_modules_directory(false /*typesScopeOnly*/);
            if resolved.is_some() {
                return self.create_resolved_module_handling_symlink(resolved);
            }
            if self.extensions.intersects(Extensions::DECLARATION) {
                let resolved = self.resolve_from_type_root();
                if resolved.is_some() {
                    return self.create_resolved_module_handling_symlink(resolved);
                }
            }
        } else {
            let candidate =
                normalize_path_for_cjs_resolution(&self.containing_directory, &self.name);
            let extensions = self.extensions;
            let resolved = self.node_load_module_by_relative_name(extensions, &candidate, true);
            let is_external_library_import = resolved
                .as_ref()
                .is_some_and(|r| r.path.contains("/node_modules/"));
            return self.create_resolved_module(resolved, is_external_library_import);
        }
        self.create_resolved_module(None, false)
    }

    // Go: module/resolver.go:796 loadModuleFromSelfNameReference
    pub fn load_module_from_self_name_reference(&mut self) -> Option<Resolved> {
        let directory_path = get_normalized_absolute_path(
            &self.containing_directory,
            self.resolver.host.get_current_directory(),
        );
        let scope = self.get_package_scope_for_path(&directory_path);
        let Some(contents) = contents_of(&scope)
            .filter(|contents| !contents.fields.path_fields.exports.json_value.is_falsy())
            .cloned()
        else {
            // !!! falsy check seems wrong?
            return continue_searching();
        };
        let (name, ok) = contents.fields.header_fields.name.get_value();
        if !ok {
            return continue_searching();
        }
        // PERF (modpath1): Go's parts are substrings (tspath/path.go:128
        // GetPathComponents); the port copied each one.
        let module_name = normalize_slashes_cow(&self.name);
        let package_name = normalize_slashes_cow(&name);
        let parts = get_path_component_refs(&module_name);
        let name_parts = get_path_component_refs(&package_name);
        let Some(trailing_parts) = parts.strip_prefix(&name_parts[..]) else {
            return continue_searching();
        };
        let subpath = if !trailing_parts.is_empty() {
            combine_paths(".", trailing_parts)
        } else {
            ".".to_string()
        };
        // Maybe TODO: splitting extensions into two priorities should be unnecessary, except
        // https://github.com/microsoft/TypeScript/issues/50762 makes the behavior different.
        // As long as that bug exists, we need to do two passes here in self-name loading
        // in order to be consistent with (non-self) library-name loading in
        // `loadModuleFromNearestNodeModulesDirectoryWorker`, which uses two passes in order
        // to prioritize `@types` packages higher up the directory tree over untyped
        // implementation packages. See the selfNameModuleAugmentation.ts test for why this
        // matters.
        let priority_extensions =
            self.extensions & (Extensions::TYPE_SCRIPT | Extensions::DECLARATION);
        let secondary_extensions = self
            .extensions
            .without(Extensions::TYPE_SCRIPT | Extensions::DECLARATION);
        let resolved = self.load_module_from_exports(&scope, priority_extensions, &subpath);
        if resolved.is_some() {
            return resolved;
        }
        self.load_module_from_exports(&scope, secondary_extensions, &subpath)
    }

    // Go: module/resolver.go:842 loadModuleFromImports
    pub fn load_module_from_imports(&mut self) -> Option<Resolved> {
        if self.name == "#"
            || (self.name.starts_with("#/")
                && !self
                    .features
                    .intersects(NodeResolutionFeatures::IMPORTS_PATTERN_ROOT))
        {
            trace_write!(
                self,
                diag::Invalid_import_specifier_0_has_no_possible_resolutions,
                self.name
            );
            return continue_searching();
        }
        let directory_path = get_normalized_absolute_path(
            &self.containing_directory,
            self.resolver.host.get_current_directory(),
        );
        let scope = self.get_package_scope_for_path(&directory_path);
        if !entry_exists(&scope) {
            trace_write!(
                self,
                diag::Directory_0_has_no_containing_package_json_scope_Imports_will_not_resolve,
                directory_path
            );
            return continue_searching();
        }
        // The scope exists, so it has contents.
        let Some((scope, contents)) = scope.and_then(|scope| {
            let contents = scope.contents.clone()?;
            Some((scope, contents))
        }) else {
            return continue_searching();
        };
        let imports = &contents.fields.path_fields.imports;
        if imports.json_value.type_ != JSONValueType::OBJECT {
            // !!! Old compiler only checks for undefined, but then assumes `imports` is an object if present.
            // Maybe should have a new diagnostic for imports of an invalid type. Also, array should be handled?
            trace_write!(
                self,
                diag::X_package_json_scope_0_has_no_imports_defined,
                scope.package_directory
            );
            return continue_searching();
        }

        // An object (tested above) holds its map.
        let Some(imports_object) = imports.as_object() else {
            return continue_searching();
        };
        let extensions = self.extensions;
        let name = self.name.clone();
        let result = self.load_module_from_exports_or_imports(
            extensions,
            &name,
            imports_object,
            &scope,
            true, /*isImports*/
        );
        if result.is_some() {
            return result;
        }

        trace_write!(
            self,
            diag::Import_specifier_0_does_not_exist_in_package_json_scope_at_path_1,
            self.name,
            scope.package_directory
        );
        continue_searching()
    }

    // Go: module/resolver.go:876 loadModuleFromExports
    pub fn load_module_from_exports(
        &mut self,
        package_info: &Option<Rc<InfoCacheEntry>>,
        ext: Extensions,
        subpath: &str,
    ) -> Option<Resolved> {
        // !!! This is ported exactly, but the falsy check seems wrong
        if contents_of(&package_info)
            .is_none_or(|contents| contents.fields.path_fields.exports.json_value.is_falsy())
        {
            return continue_searching();
        }
        let Some((package_info, contents)) = package_info.clone().and_then(|package_info| {
            let contents = package_info.contents.clone()?;
            Some((package_info, contents))
        }) else {
            return continue_searching();
        };
        let exports = &contents.fields.path_fields.exports;

        if subpath == "." {
            let mut main_export = ExportsOrImports::default();
            match exports.json_value.type_ {
                JSONValueType::STRING | JSONValueType::ARRAY => {
                    main_export = exports.clone();
                }
                JSONValueType::OBJECT => {
                    if exports.is_conditions() {
                        main_export = exports.clone();
                    } else if let Some(dot) = exports.as_object().and_then(|o| o.get(".")) {
                        main_export = dot.clone();
                    }
                }
                _ => {}
            }
            if main_export.json_value.type_ != JSONValueType::NOT_PRESENT {
                return self.load_module_from_target_export_or_import(
                    ext,
                    subpath,
                    &package_info,
                    false, /*isImports*/
                    &main_export,
                    "",
                    false, /*isPattern*/
                    ".",
                );
            }
        } else if exports.json_value.type_ == JSONValueType::OBJECT
            && exports.is_subpaths()
            && let Some(exports_object) = exports.as_object()
        {
            let result = self.load_module_from_exports_or_imports(
                ext,
                subpath,
                exports_object,
                &package_info,
                false, /*isImports*/
            );
            if result.is_some() {
                return result;
            }
        }

        trace_write!(
            self,
            diag::Export_specifier_0_does_not_exist_in_package_json_scope_at_path_1,
            subpath,
            package_info.package_directory
        );
        continue_searching()
    }

    // Go: module/resolver.go:909 loadModuleFromExportsOrImports
    pub fn load_module_from_exports_or_imports(
        &mut self,
        extensions: Extensions,
        module_name: &str,
        lookup_table: &KeyedIndexMap<String, ExportsOrImports>,
        scope: &Rc<InfoCacheEntry>,
        is_imports: bool,
    ) -> Option<Resolved> {
        if !module_name.ends_with('/') && !module_name.contains('*') {
            if let Some(target) = lookup_table.get(module_name) {
                return self.load_module_from_target_export_or_import(
                    extensions,
                    module_name,
                    scope,
                    is_imports,
                    target,
                    "",
                    false, /*isPattern*/
                    module_name,
                );
            }
        }

        let mut expanding_keys: Vec<&String> = Vec::with_capacity(lookup_table.len());
        for key in lookup_table.keys() {
            if key.matches('*').count() == 1 || key.ends_with('/') {
                expanding_keys.push(key);
            }
        }
        // Go: module/resolver.go:725 slices.SortFunc(expandingKeys, ComparePatternKeys)
        crate::gostd::slices::sort_func(&mut expanding_keys, |a, b| compare_pattern_keys(a, b));

        // PORT: Go matches and slices bytes. The names are port forms, so
        // this works on their Go bytes (see `scanner_util::UNIT_MARKER`).
        let module_name_len = byte_len(module_name);
        for potential_target in expanding_keys {
            // `expanding_keys` holds keys of `lookup_table`.
            let Some(target) = lookup_table.get(potential_target) else {
                continue;
            };
            if self
                .features
                .intersects(NodeResolutionFeatures::EXPORTS_PATTERN_TRAILERS)
                && matches_pattern_with_trailer(potential_target, module_name)
            {
                // A key that matches with a trailer has its one `*`.
                let Some((before_star, _)) = potential_target.split_once('*') else {
                    continue;
                };
                let star_pos = byte_len(before_star);
                let trailer_len = byte_len(potential_target)
                    .saturating_sub(1)
                    .saturating_sub(star_pos);
                let subpath = byte_slice(
                    module_name,
                    star_pos,
                    module_name_len.saturating_sub(trailer_len),
                );
                return self.load_module_from_target_export_or_import(
                    extensions,
                    module_name,
                    scope,
                    is_imports,
                    target,
                    &subpath,
                    true,
                    potential_target,
                );
            } else if let Some(prefix) = potential_target.strip_suffix('*')
                && has_byte_prefix(module_name, prefix)
            {
                let subpath = byte_slice(
                    module_name,
                    byte_len(potential_target).saturating_sub(1),
                    module_name_len,
                );
                return self.load_module_from_target_export_or_import(
                    extensions,
                    module_name,
                    scope,
                    is_imports,
                    target,
                    &subpath,
                    true,
                    potential_target,
                );
            } else if has_byte_prefix(module_name, potential_target) {
                let subpath = byte_slice(module_name, byte_len(potential_target), module_name_len);
                return self.load_module_from_target_export_or_import(
                    extensions,
                    module_name,
                    scope,
                    is_imports,
                    target,
                    &subpath,
                    false,
                    potential_target,
                );
            }
        }

        continue_searching()
    }

    // Go: module/resolver.go:950 loadModuleFromTargetExportOrImport
    /// Every level of the resolver's recursion passes here: the conditions
    /// and arrays of a target, and an `imports` target that names another
    /// specifier, whose resolution can come back (I-014: `"#a": "#a"` never
    /// ends in Go). Each level counts against `Bound::ModuleResolutionDepth`;
    /// past it, and once the program's budget holds a failure, the target
    /// resolves to nothing and the search stops.
    #[allow(clippy::too_many_arguments)]
    pub fn load_module_from_target_export_or_import(
        &mut self,
        extensions: Extensions,
        module_name: &str,
        scope: &Rc<InfoCacheEntry>,
        is_imports: bool,
        target: &ExportsOrImports,
        subpath: &str,
        is_pattern: bool,
        key: &str,
    ) -> Option<Resolved> {
        let resolver = self.resolver;
        let Some(depth) = resolver.enter_resolution_level() else {
            return unresolved();
        };
        let result = self.load_module_from_target_export_or_import_level(
            extensions,
            module_name,
            scope,
            is_imports,
            target,
            subpath,
            is_pattern,
            key,
        );
        resolver.leave_resolution_level(depth);
        result
    }

    /// One level of `load_module_from_target_export_or_import`.
    #[allow(clippy::too_many_arguments)]
    fn load_module_from_target_export_or_import_level(
        &mut self,
        extensions: Extensions,
        module_name: &str,
        scope: &Rc<InfoCacheEntry>,
        is_imports: bool,
        target: &ExportsOrImports,
        subpath: &str,
        is_pattern: bool,
        key: &str,
    ) -> Option<Resolved> {
        match target.json_value.type_ {
            JSONValueType::STRING => {
                let target_string: String = target
                    .json_value
                    .as_string()
                    .unwrap_or_default()
                    .to_string();
                if !is_pattern && !subpath.is_empty() && !target_string.ends_with('/') {
                    trace_write!(
                        self,
                        diag::X_package_json_scope_0_has_invalid_type_for_target_of_specifier_1,
                        scope.package_directory,
                        module_name
                    );
                    return continue_searching();
                }
                if !target_string.starts_with("./") {
                    if is_imports
                        && !target_string.starts_with("../")
                        && !target_string.starts_with('/')
                        && !is_rooted_disk_path(&target_string)
                    {
                        let Some(combined_lookup) =
                            self.target_with_subpath(&target_string, subpath, is_pattern)
                        else {
                            return unresolved();
                        };
                        let scope_containing_directory =
                            ensure_trailing_directory_separator(&scope.package_directory);
                        trace_write!(
                            self,
                            diag::Using_0_subpath_1_with_target_2,
                            "imports",
                            key,
                            combined_lookup
                        );
                        trace_write!(
                            self,
                            diag::Resolving_module_0_from_1,
                            combined_lookup,
                            scope_containing_directory
                        );
                        // The one resolution that starts another (D-076).
                        if !self.resolver.enter_nested_resolution() {
                            return unresolved();
                        }
                        // PORT: Go restores `name` and `containingDirectory` with `defer`.
                        let name = std::mem::replace(&mut self.name, combined_lookup);
                        let containing_directory = std::mem::replace(
                            &mut self.containing_directory,
                            scope_containing_directory,
                        );
                        let result = self.resolve_node_like();
                        self.name = name;
                        self.containing_directory = containing_directory;
                        if result.is_resolved() {
                            return Some(Resolved {
                                path: result.resolved_file_name,
                                extension: result.extension,
                                package_id: result.package_id,
                                original_path: result.original_path,
                                resolved_using_ts_extension: result.resolved_using_ts_extension,
                                ..Default::default()
                            });
                        }
                        return continue_searching();
                    }
                    trace_write!(
                        self,
                        diag::X_package_json_scope_0_has_invalid_type_for_target_of_specifier_1,
                        scope.package_directory,
                        module_name
                    );
                    return continue_searching();
                }
                // PERF (modpath1): Go's parts are substrings of the target
                // (tspath/path.go:128 GetPathComponents); the port copied
                // each one twice.
                let target_normal = normalize_slashes_cow(&target_string);
                let target_parts = get_path_component_refs(&target_normal);
                // A component list starts with the root ("" for a relative
                // path), so these slices are Go's `[1:]` of non-empty lists.
                let parts = if path_is_relative(&target_string) {
                    target_parts.get(1..).unwrap_or_default()
                } else {
                    &target_parts[..]
                };
                let parts_after_first = parts.get(1..).unwrap_or_default();
                if parts_after_first
                    .iter()
                    .any(|p| matches!(*p, ".." | "." | "node_modules"))
                {
                    trace_write!(
                        self,
                        diag::X_package_json_scope_0_has_invalid_type_for_target_of_specifier_1,
                        scope.package_directory,
                        module_name
                    );
                    return continue_searching();
                }
                // TODO: Assert that `resolvedTarget` is actually within the package directory? That's what the spec says.... but I'm not sure we need
                // to be in the business of validating everyone's import and export map correctness.
                let subpath_normal = normalize_slashes_cow(subpath);
                if get_path_component_refs(&subpath_normal)
                    .iter()
                    .any(|p| matches!(*p, ".." | "." | "node_modules"))
                {
                    trace_write!(
                        self,
                        diag::X_package_json_scope_0_has_invalid_type_for_target_of_specifier_1,
                        scope.package_directory,
                        module_name
                    );
                    return continue_searching();
                }

                // ts#64544: the target is resolved against the package
                // directory, and a target that ends with "/" stays a
                // directory path.
                let Some(target_path) =
                    self.target_with_subpath(&target_string, subpath, is_pattern)
                else {
                    return unresolved();
                };
                trace_write!(
                    self,
                    diag::Using_0_subpath_1_with_target_2,
                    if is_imports { "imports" } else { "exports" },
                    key,
                    target_path
                );
                let final_path = resolve_path_for_module(
                    &scope.package_directory,
                    &target_path,
                    has_trailing_directory_separator(&target_path),
                );
                let scope_info = Some(scope.clone());
                let result = self.load_file_name_from_package_json_field(
                    extensions,
                    &final_path,
                    &target_string,
                );
                if let Some(mut result) = result {
                    result.package_id = self.get_package_id(&result.path, &scope_info);
                    return Some(result);
                }
                return continue_searching();
            }
            JSONValueType::OBJECT => {
                trace_write!(self, diag::Entering_conditional_exports);
                for (condition, sub_target) in target.as_object().into_iter().flatten() {
                    if self.condition_matches(condition) {
                        trace_write!(
                            self,
                            diag::Matched_0_condition_1,
                            if is_imports { "imports" } else { "exports" },
                            condition
                        );
                        let result = self.load_module_from_target_export_or_import(
                            extensions,
                            module_name,
                            scope,
                            is_imports,
                            sub_target,
                            subpath,
                            is_pattern,
                            key,
                        );
                        if result.is_some() {
                            if resolved_is_resolved(&result) {
                                trace_write!(self, diag::Resolved_under_condition_0, condition);
                            }
                            trace_write!(self, diag::Exiting_conditional_exports);
                            return result;
                        } else {
                            trace_write!(
                                self,
                                diag::Failed_to_resolve_under_condition_0,
                                condition
                            );
                        }
                    } else {
                        trace_write!(self, diag::Saw_non_matching_condition_0, condition);
                    }
                }
                trace_write!(self, diag::Exiting_conditional_exports);
                return continue_searching();
            }
            JSONValueType::ARRAY => {
                if target.as_array().is_none_or(<[_]>::is_empty) {
                    trace_write!(
                        self,
                        diag::X_package_json_scope_0_has_invalid_type_for_target_of_specifier_1,
                        scope.package_directory,
                        module_name
                    );
                    return continue_searching();
                }
                for elem in target.as_array().into_iter().flatten() {
                    let result = self.load_module_from_target_export_or_import(
                        extensions,
                        module_name,
                        scope,
                        is_imports,
                        elem,
                        subpath,
                        is_pattern,
                        key,
                    );
                    if result.is_some() {
                        return result;
                    }
                }
            }
            JSONValueType::NULL => {
                trace_write!(
                    self,
                    diag::X_package_json_scope_0_explicitly_maps_specifier_1_to_null,
                    scope.package_directory,
                    module_name
                );
                return unresolved();
            }
            _ => {}
        }

        trace_write!(
            self,
            diag::X_package_json_scope_0_has_invalid_type_for_target_of_specifier_1,
            scope.package_directory,
            module_name
        );
        continue_searching()
    }

    // Go: module/resolver.go:1176 loadModuleFromNearestNodeModulesDirectory
    pub fn load_module_from_nearest_node_modules_directory(
        &mut self,
        types_scope_only: bool,
    ) -> Option<Resolved> {
        let mut mode = RESOLUTION_MODE_COMMON_JS;
        if self.condition_matches("import") {
            mode = RESOLUTION_MODE_ESM;
        }
        // Do (up to) two passes through node_modules:
        //   1. For each ancestor node_modules directory, try to find:
        //      i.  TS/DTS files in the implementation package
        //      ii. DTS files in the @types package
        //   2. For each ancestor node_modules directory, try to find:
        //      i.  JS files in the implementation package
        let priority_extensions =
            self.extensions & (Extensions::TYPE_SCRIPT | Extensions::DECLARATION);
        let secondary_extensions = self
            .extensions
            .without(Extensions::TYPE_SCRIPT | Extensions::DECLARATION);
        // (1)
        if priority_extensions != Extensions::default() {
            trace_write!(
                self,
                diag::Searching_all_ancestor_node_modules_directories_for_preferred_extensions_Colon_0,
                priority_extensions.string()
            );
            let result = self.load_module_from_nearest_node_modules_directory_worker(
                priority_extensions,
                mode,
                types_scope_only,
            );
            if result.is_some() {
                return result;
            }
        }
        // (2)
        if secondary_extensions != Extensions::default() && !types_scope_only {
            trace_write!(
                self,
                diag::Searching_all_ancestor_node_modules_directories_for_fallback_extensions_Colon_0,
                secondary_extensions.string()
            );
            return self.load_module_from_nearest_node_modules_directory_worker(
                secondary_extensions,
                mode,
                types_scope_only,
            );
        }
        continue_searching()
    }

    // Go: module/resolver.go:1208 loadModuleFromNearestNodeModulesDirectoryWorker
    // PORT: Go does not read `mode`.
    pub fn load_module_from_nearest_node_modules_directory_worker(
        &mut self,
        ext: Extensions,
        _mode: ResolutionMode,
        types_scope_only: bool,
    ) -> Option<Resolved> {
        let containing_directory = self.containing_directory.clone();
        let (result, _) = for_each_ancestor_directory(
            &containing_directory,
            |directory: &str| -> (Option<Resolved>, bool) {
                // !!! stop at global cache
                // PERF (modpath1): Go reads `directory.AsPath().BaseName()`,
                // a slice (tspath/path.go:887); the port copied it.
                if get_base_file_name_from_normalized(&normalize_slashes_cow(directory))
                    != "node_modules"
                {
                    let result = self.load_module_from_immediate_node_modules_directory(
                        ext,
                        directory,
                        types_scope_only,
                    );
                    let stop = result.is_some();
                    return (result, stop);
                }
                (continue_searching(), false)
            },
        );
        result
    }

    // Go: module/resolver.go:1222 loadModuleFromImmediateNodeModulesDirectory
    pub fn load_module_from_immediate_node_modules_directory(
        &mut self,
        extensions: Extensions,
        directory: &str,
        types_scope_only: bool,
    ) -> Option<Resolved> {
        let node_modules_folder = combine_paths(directory, &["node_modules"]);
        if !self
            .resolver
            .host
            .fs()
            .directory_exists(&node_modules_folder)
        {
            trace_write!(
                self,
                diag::Directory_0_does_not_exist_skipping_all_lookups_in_it,
                node_modules_folder
            );
            return continue_searching();
        }

        if !types_scope_only {
            let name = self.name.clone();
            let package_result = self.load_module_from_specific_node_modules_directory(
                extensions,
                &name,
                &node_modules_folder,
            );
            if package_result.is_some() {
                return package_result;
            }
        }

        if extensions.intersects(Extensions::DECLARATION) {
            let node_modules_at_types = combine_paths(&node_modules_folder, &["@types"]);
            if !self
                .resolver
                .host
                .fs()
                .directory_exists(&node_modules_at_types)
            {
                trace_write!(
                    self,
                    diag::Directory_0_does_not_exist_skipping_all_lookups_in_it,
                    node_modules_at_types
                );
                return continue_searching();
            }
            let name = self.name.clone();
            let mangled = self.mangle_scoped_package_name(&name);
            return self.load_module_from_specific_node_modules_directory(
                Extensions::DECLARATION,
                &mangled,
                &node_modules_at_types,
            );
        }

        continue_searching()
    }

    // Go: module/resolver.go:1251 loadModuleFromSpecificNodeModulesDirectory
    pub fn load_module_from_specific_node_modules_directory(
        &mut self,
        ext: Extensions,
        module_name: &str,
        node_modules_directory: &str,
    ) -> Option<Resolved> {
        // Strip any trailing directory separator so that imports like `pkg/` and `pkg`
        // produce identical `candidate` and `packageDirectory` strings. Otherwise the
        // `package.json` info cache (which is keyed by normalized path but stores the
        // caller's `PackageDirectory` verbatim) can hand back, under concurrent
        // inserts, an entry whose `PackageDirectory` doesn't match `candidate`,
        // causing `loadNodeModuleFromDirectoryWorker`'s `ComparePaths(candidate, ...)`
        // check to fail and skip loading the package's `main`/`types` entry.
        // https://github.com/microsoft/typescript-go/issues/3526
        // ts#64544: the candidate and the package directory resolve as
        // module paths, so the segments of a dynamic directory stay encoded.
        // ts#64159: Go `resolutionCandidateFromDirectoryPath(nodeModulesDirectory,
        // moduleName)` (resolver.go:1259) keeps the directory intent of "pkg/"
        // in the candidate (N: the separator was removed); the candidate
        // directory has none.
        let candidate = resolve_path_for_module(
            node_modules_directory,
            module_name,
            has_trailing_directory_separator(module_name),
        );
        let candidate_directory = candidate_directory_path(&candidate).into_owned();
        let (package_name, rest) = parse_package_name(module_name);
        let mut package_directory = remove_trailing_directory_separator(&resolve_path_for_module(
            node_modules_directory,
            &package_name,
            true,
        ))
        .to_string();
        if package_name.is_empty() {
            package_directory = candidate_directory.clone();
        }

        if self.resolve_package_directory_only {
            if self.resolver.host.fs().directory_exists(&package_directory) {
                return Some(Resolved {
                    path: package_directory,
                    ..Default::default()
                });
            }
            return continue_searching();
        }

        let mut root_package_info: Option<Rc<InfoCacheEntry>> = None;
        // First look for a nested package.json, as in `node_modules/foo/bar/package.json`
        let mut package_info = self.get_package_json_info(&candidate_directory);
        // But only if we're not respecting export maps (if we are, we might redirect around this location)
        if !rest.is_empty() && entry_exists(&package_info) {
            if self.features.intersects(NodeResolutionFeatures::EXPORTS) {
                root_package_info = self.get_package_json_info(&package_directory);
            }
            if contents_of(&root_package_info).is_none_or(|contents| {
                contents.fields.path_fields.exports.json_value.type_ == JSONValueType::NOT_PRESENT
            }) {
                let from_file = self.load_module_from_file(ext, &candidate);
                if from_file.is_some() {
                    return from_file;
                }

                let from_directory = self.load_node_module_from_directory_worker(
                    ext,
                    &candidate_directory,
                    &package_info,
                );
                if let Some(mut from_directory) = from_directory {
                    from_directory.package_id =
                        self.get_package_id(&from_directory.path, &package_info);
                    return Some(from_directory);
                }
            }
        }

        // PORT: Go defines `loader` here and it reads `packageInfo` by
        // reference. `packageInfo` is only reassigned below, before any call
        // of `loader`, so the Rust closure is defined after the reassignment.
        if !rest.is_empty() {
            package_info = root_package_info;
            if package_info.is_none() {
                // Previous `packageInfo` may have been from a nested package.json; ensure we have the one from the package root now.
                package_info = self.get_package_json_info(&package_directory);
            }
        }

        let mut loader =
            |state: &mut Self, extensions: Extensions, candidate: &str| -> Option<Resolved> {
                let loader_candidate_directory = candidate_directory_path(candidate);
                let from_file = state.load_module_from_file(extensions, candidate);
                if let Some(mut from_file) = from_file {
                    from_file.package_id = state.get_package_id(&from_file.path, &package_info);
                    return Some(from_file);
                }
                let from_directory = state.load_node_module_from_directory_worker(
                    extensions,
                    &loader_candidate_directory,
                    &package_info,
                );
                if let Some(mut from_directory) = from_directory {
                    from_directory.package_id =
                        state.get_package_id(&from_directory.path, &package_info);
                    return Some(from_directory);
                }
                continue_searching()
            };

        if package_info.is_some() {
            self.resolved_package_directory = true;
            if self.features.intersects(NodeResolutionFeatures::EXPORTS)
                && contents_of(&package_info).is_some_and(|contents| {
                    !contents.fields.path_fields.exports.json_value.is_falsy()
                })
            {
                // package exports are higher priority than file/directory/typesVersions lookups and (and, if there's exports present*, blocks them)
                // *Well, weirdly enough a top-level `"exports": null` does NOT block fallback resolution.
                // https://github.com/microsoft/TypeScript/pull/49327
                return self.load_module_from_exports(
                    &package_info,
                    ext,
                    &combine_paths(".", &[&rest]),
                );
            }
            if !rest.is_empty() && entry_exists(&package_info) {
                let Some(contents) = contents_of(&package_info).cloned() else {
                    return continue_searching();
                };
                // A tracer is given the version traces again at each load.
                if self.tracer.is_some()
                    && !self.charge_resolution_bytes(contents.version_trace_bytes())
                {
                    return unresolved();
                }
                let version_paths = contents.get_version_paths(self.get_trace_func());
                if version_paths.exists() {
                    trace_write!(
                        self,
                        diag::X_package_json_has_a_typesVersions_entry_0_that_matches_compiler_version_1_looking_for_a_pattern_to_match_module_name_2,
                        version_paths.version,
                        version(),
                        rest
                    );
                    // Each load of the package's directory builds and scans the
                    // whole table again (Go `TryParsePatterns(GetPaths())`), so
                    // its size counts with the resolution's names (D-077).
                    if !self.charge_name_bytes(version_paths.table_bytes()) {
                        return unresolved();
                    }
                    let paths = version_paths.get_paths();
                    let path_patterns = try_parse_patterns(paths, &self.resolver.keys);
                    let from_paths = self.try_load_module_using_paths(
                        ext,
                        &rest,
                        &package_directory,
                        paths,
                        &path_patterns,
                        &mut loader,
                    );
                    if from_paths.is_some() {
                        return from_paths;
                    }
                }
            }
        }
        loader(self, ext, &candidate)
    }
}

// Go: module/resolver_internal_test.go (ts#64159)
// PORT: Go uses `vfstest.FromMap`; these tests write the files to a
// temporary directory and use the OS file system, as `cache.rs` tests do.
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod internal_tests {
    use super::*;
    use crate::frontend::vfs::osvfs_fs;
    use submilli_tsc_core::budget::{Budget, Limits};

    struct TestHost {
        fs: Rc<dyn Fs>,
        current_directory: String,
    }

    impl ResolutionHost for TestHost {
        fn fs(&self) -> &dyn Fs {
            &*self.fs
        }

        fn get_current_directory(&self) -> &str {
            &self.current_directory
        }
    }

    /// A temporary directory `name` with `files` in it; its path with "/".
    fn write_files(name: &str, files: &[(&str, &str)]) -> String {
        let root = std::env::temp_dir().join(format!("submilli_tsc_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        root.to_string_lossy().replace('\\', "/")
    }

    fn test_resolver(dir: &str, options: CompilerOptions) -> DefaultResolver {
        let host: Rc<dyn ResolutionHost> = Rc::new(TestHost {
            fs: osvfs_fs(),
            current_directory: dir.to_string(),
        });
        new_resolver(ResolverOptions::new(
            host,
            Rc::new(options),
            submilli_tsc_core::hashing::KeyedState::for_tests(),
        ))
    }

    // A resolution that traces is given the traces of the `typesVersions`
    // keys before the one that matches again at each load of the package's
    // directory (review round 10: 10,000 keys, 18.4 G instructions and
    // 1.15 GB); with a tracer it charges them, at the lookup that maps a
    // subpath (`pkg/x/foo`) and at the load of the directory (`pkg`).
    #[test]
    fn traced_version_traces_count_at_each_load() {
        let keys: Vec<String> = (0..2_000).map(|k| format!("\"!k{k}\": {{}}")).collect();
        let package_json = format!(
            "{{\"name\": \"pkg\", \"version\": \"1.0.0\", \"typesVersions\": {{{}, \">=0\": {{\"x/*\": [\"types/*\"]}}}}}}",
            keys.join(", ")
        );
        let dir = write_files(
            "traced_version_traces",
            &[
                ("node_modules/pkg/package.json", &package_json),
                ("node_modules/pkg/types/foo.d.ts", "export {};"),
                ("node_modules/pkg/index.d.ts", "export {};"),
            ],
        );
        for specifier in ["pkg/x/foo", "pkg"] {
            for trace in [false, true] {
                let host: Rc<dyn ResolutionHost> = Rc::new(TestHost {
                    fs: osvfs_fs(),
                    current_directory: dir.clone(),
                });
                let options = CompilerOptions {
                    trace_resolution: if trace {
                        Tristate::True
                    } else {
                        Tristate::Unknown
                    },
                    ..CompilerOptions::default()
                };
                let budget = Rc::new(Budget::with_limits(
                    Limits::PRODUCT.with_bound(Bound::ResolutionNameBytes, 8_192),
                ));
                let resolver = new_resolver(ResolverOptions {
                    budget: budget.clone(),
                    ..ResolverOptions::new(
                        host,
                        Rc::new(options),
                        submilli_tsc_core::hashing::KeyedState::for_tests(),
                    )
                });
                let (resolved, _, _) = resolver.resolve_module_name(
                    specifier,
                    &format!("{dir}/a.ts"),
                    ModuleKind::ES_NEXT,
                );
                if trace {
                    assert!(budget.failure().is_some(), "{specifier}");
                } else {
                    assert_eq!(budget.failure(), None, "{specifier}");
                    assert!(resolved.is_resolved(), "{specifier}");
                }
            }
        }
    }

    // Go: module/resolver_internal_test.go:85 TestPackageJSONPathWithTrailingSeparatorDoesNotResolveAsFile
    #[test]
    fn package_json_path_with_trailing_separator_does_not_resolve_as_file() {
        let dir = write_files(
            "pjson_trailing_separator",
            &[("project/index.d.ts", "export {};")],
        );
        let resolver = test_resolver(&dir, CompilerOptions::default());
        let mut state = ResolutionState::zero(&resolver, resolver.compiler_options.clone());
        // Go resolveResolutionCandidate("/project", "index.d.ts/").
        let candidate = resolve_path_for_module(&format!("{dir}/project"), "index.d.ts/", true);
        let result = state.load_file_name_from_package_json_field(
            Extensions::DECLARATION,
            &candidate,
            "./index.d.ts/",
        );
        assert!(
            result.is_none(),
            "directory-only candidate resolved as {:?}",
            result.map(|r| r.path)
        );
    }

    // Go: module/resolver_internal_test.go:102 TestExtensionReplacementPreservesEmptyAndDotStems
    #[test]
    fn extension_replacement_preserves_empty_and_dot_stems() {
        let mut errors = Vec::new();
        for (index, (import_name, expected)) in [
            (".js", "project/.native.ts"),
            ("..js", "project/..native.ts"),
            ("...js", "project/...native.ts"),
            (".js", "project/.native.d.ts"),
        ]
        .into_iter()
        .enumerate()
        {
            let dir = write_files(
                &format!("extension_replacement_stems_{index}"),
                &[(expected, "export {};")],
            );
            let resolver = test_resolver(
                &dir,
                CompilerOptions {
                    module_suffixes: Some(vec![".native".to_string(), String::new()]),
                    ..Default::default()
                },
            );
            let mut state = ResolutionState::zero(&resolver, resolver.compiler_options.clone());
            // Go resolveResolutionCandidate("/project", importName).
            let candidate = resolve_path_for_module(&format!("{dir}/project"), import_name, false);
            let result = state.load_module_from_file_no_implicit_extensions(
                Extensions::TYPE_SCRIPT | Extensions::DECLARATION,
                &candidate,
            );
            let expected = format!("{dir}/{expected}");
            if result.as_ref().map(|r| r.path.as_str()) != Some(expected.as_str()) {
                errors.push(format!(
                    "{import_name:?}: got {:?}, expected {expected:?}",
                    result.map(|r| r.path)
                ));
            }
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }
}
