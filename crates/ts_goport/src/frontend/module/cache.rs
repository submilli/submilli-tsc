//! Port of module/cache.go.

use crate::frontend::prelude::*;
use std::cell::Cell;
use std::sync::Arc;

// Go: module/cache.go:10 ModeAwareCache
pub type ModeAwareCache<T> = FxHashMap<ModeAwareCacheKey, T>;

// Go: module/cache.go:12 moduleResolutionCacheKey
// PORT: Go's `redirectConfigName`, the config of a project reference
// redirect, went with project references (DEL-012).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModuleResolutionCacheKey {
    pub containing_directory: String,
    pub module_name: String,
    pub resolution_mode: ResolutionMode,
}

/// The fields of a `ModuleResolutionCacheKey`: containing directory,
/// module name and resolution mode.
pub type ModuleKeyParts<'a> = (&'a str, &'a str, ResolutionMode);

/// A module resolution cache key as its parts, so a lookup needs no new
/// key (`ModuleResolutionCache::get`).
// PORT: not in Go (perf). A Go key is a struct of string headers, which
// costs no allocation; a Rust key owns its strings.
pub trait ModuleKey {
    fn parts(&self) -> ModuleKeyParts<'_>;
}

impl ModuleKey for ModuleResolutionCacheKey {
    fn parts(&self) -> ModuleKeyParts<'_> {
        (
            &self.containing_directory,
            &self.module_name,
            self.resolution_mode,
        )
    }
}

impl ModuleKey for ModuleKeyParts<'_> {
    fn parts(&self) -> ModuleKeyParts<'_> {
        *self
    }
}

impl<'a> std::borrow::Borrow<dyn ModuleKey + 'a> for ModuleResolutionCacheKey {
    fn borrow(&self) -> &(dyn ModuleKey + 'a) {
        self
    }
}

// The same hash as a derived one (the fields in order), so the map order
// does not change.
impl std::hash::Hash for ModuleResolutionCacheKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.parts().hash(state);
    }
}

impl std::hash::Hash for dyn ModuleKey + '_ {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.parts().hash(state);
    }
}

impl PartialEq for dyn ModuleKey + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.parts() == other.parts()
    }
}

impl Eq for dyn ModuleKey + '_ {}

impl ModuleResolutionCacheKey {
    /// The key of `parts`.
    #[must_use]
    pub fn from_parts(parts: ModuleKeyParts<'_>) -> Self {
        let (containing_directory, module_name, resolution_mode) = parts;
        ModuleResolutionCacheKey {
            containing_directory: containing_directory.to_string(),
            module_name: module_name.to_string(),
            resolution_mode,
        }
    }
}

// Go: module/cache.go:19 moduleResolutionCache
// PORT: Go `collections.SyncMap` is a plain map behind a `RefCell`, so the
// `DefaultResolver` methods can take `&self`. Cached Go pointers are `Arc`: parse
// workers share them (`SharedResolutionCache`), and checker threads read
// the program's resolutions with no copy (`GoSharedState`).
#[derive(Default)]
pub struct ModuleResolutionCache {
    pub cache: RefCell<FxHashMap<ModuleResolutionCacheKey, Arc<ResolvedModule>>>,
}

impl ModuleResolutionCache {
    // Go: module/cache.go:23 moduleResolutionCache.Get
    #[must_use]
    pub fn get(&self, key: &dyn ModuleKey) -> Option<Arc<ResolvedModule>> {
        self.cache.borrow().get(key).cloned()
    }

    // Go: module/cache.go:27 moduleResolutionCache.Set
    // PORT: Go `LoadOrStore`: the first stored value wins.
    pub fn set(&self, key: ModuleResolutionCacheKey, value: Arc<ResolvedModule>) {
        self.cache.borrow_mut().entry(key).or_insert(value);
    }
}

// Go: module/cache.go:31 typeRefDirectiveResolutionCacheKey
// PORT: no `redirectConfigName` (see `ModuleResolutionCacheKey`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct TypeRefDirectiveResolutionCacheKey {
    pub containing_directory: String,
    pub type_reference_name: String,
    pub resolution_mode: ResolutionMode,
    pub from_inferred_types_containing_file: bool,
}

// Go: module/cache.go:39 typeRefDirectiveResolutionCache
// PORT: see `ModuleResolutionCache`.
#[derive(Default)]
pub struct TypeRefDirectiveResolutionCache {
    pub cache:
        RefCell<FxHashMap<TypeRefDirectiveResolutionCacheKey, Rc<ResolvedTypeReferenceDirective>>>,
}

impl TypeRefDirectiveResolutionCache {
    // Go: module/cache.go:43 typeRefDirectiveResolutionCache.Get
    #[must_use]
    pub fn get(
        &self,
        key: &TypeRefDirectiveResolutionCacheKey,
    ) -> Option<Rc<ResolvedTypeReferenceDirective>> {
        self.cache.borrow().get(key).cloned()
    }

    // Go: module/cache.go:47 typeRefDirectiveResolutionCache.Set
    // PORT: Go `Store`: the last stored value wins.
    pub fn set(
        &self,
        key: TypeRefDirectiveResolutionCacheKey,
        value: Rc<ResolvedTypeReferenceDirective>,
    ) {
        self.cache.borrow_mut().insert(key, value);
    }
}

// Go: module/cache.go:51 parsedPatternsCache
// PORT: Go keys the `SyncMap` by the `*OrderedMap` of `paths`, and the key
// keeps that map alive. The Rust `paths` map is a field of the
// `CompilerOptions`, so the key is the address of that field (0 for a nil
// map), and the entry holds the options `Rc` that owns it.
#[derive(Default)]
pub struct ParsedPatternsCache {
    pub cache: RefCell<FxHashMap<usize, (Rc<CompilerOptions>, Rc<ParsedPatterns>)>>,
}

impl ParsedPatternsCache {
    // Go: module/cache.go:55 parsedPatternsCache.Get
    // PORT: Go takes `compilerOptions.Paths`; this takes the options that
    // own it (see the type).
    pub fn get(&self, compiler_options: &Rc<CompilerOptions>) -> Rc<ParsedPatterns> {
        let path_mappings = compiler_options.paths.as_ref();
        let key = path_mappings.map_or(0, |path_mappings| {
            std::ptr::from_ref(path_mappings) as usize
        });
        if let Some((_, patterns)) = self.cache.borrow().get(&key) {
            return patterns.clone();
        }
        let patterns = Rc::new(try_parse_patterns(path_mappings));
        self.cache
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| (compiler_options.clone(), patterns))
            .1
            .clone()
    }

    /// Drops the entries (`Caches::release`).
    // PORT: not in Go.
    fn clear(&self) {
        let entries = std::mem::take(&mut *self.cache.borrow_mut());
        drop(entries);
    }
}

// Go: module/cache.go:63 ResolutionData (ts#64519)
/// The part of a resolver that a program keeps and that later resolvers
/// share (`new_resolver`): the options and the package.json cache. It holds
/// no host and no resolution caches.
// PORT: Go `*packagejson.InfoCache` is shared between resolvers
// (`ResolverOptions.PackageJsonCache`), so it is `Rc<InfoCache>`. `InfoCache`
// has interior mutability, like the Go `SyncMap`. Go shares the
// `*ResolutionData`; here it is `Rc<ResolutionData>`.
pub struct ResolutionData {
    pub compiler_options: Rc<CompilerOptions>,
    pub typings_location: String,
    pub project_name: String,
    // tsgo#4712: the content mapper extensions.
    pub extra_extensions: Vec<String>,

    pub package_json_info_cache: Rc<InfoCache>,
}

// Go: module/cache.go:72 newResolutionData (ts#64519)
// PORT: Go keeps a nil `CompilerOptions` and panics at its first use; this
// panics now (as `new_resolver` did).
pub(crate) fn new_resolution_data(opts: &ResolverOptions) -> ResolutionData {
    let host = opts.host.as_ref().expect("module.NewResolver: nil Host");
    ResolutionData {
        compiler_options: opts
            .compiler_options
            .clone()
            .expect("module.NewResolver: nil CompilerOptions"),
        typings_location: opts.typings_location.clone(),
        project_name: opts.project_name.clone(),
        extra_extensions: opts.extra_extensions.clone(),
        package_json_info_cache: opts.package_json_cache.clone().unwrap_or_else(|| {
            Rc::new(new_info_cache(
                host.get_current_directory(),
                host.fs().use_case_sensitive_file_names(),
            ))
        }),
    }
}

// Go: module/cache.go:86 (*ResolutionData).Clone (ts#64519)
/// The same data with a copy of the package.json cache table
/// (`InfoCache::clone`).
impl Clone for ResolutionData {
    fn clone(&self) -> Self {
        ResolutionData {
            compiler_options: self.compiler_options.clone(),
            typings_location: self.typings_location.clone(),
            project_name: self.project_name.clone(),
            extra_extensions: self.extra_extensions.clone(),
            package_json_info_cache: Rc::new(self.package_json_info_cache.as_ref().clone()),
        }
    }
}

impl ResolutionData {
    // Go: module/cache.go:97 (*ResolutionData).PackageJsonCacheEntries (ts#64519)
    // PORT: the loader's resolver also lists the package.json lookups of the
    // parse worker answers that it took
    // (`DefaultResolver::package_json_cache_entries`). They are in its
    // `Caches`, not here.
    pub fn package_json_cache_entries(
        &self,
        mut f: impl FnMut(&Path, PackageJsonCacheEntry<'_>) -> bool,
    ) {
        self.package_json_info_cache.range(|key, entry| {
            f(
                key,
                PackageJsonCacheEntry {
                    package_directory: &entry.package_directory,
                    directory_exists: entry.directory_exists,
                    exists: entry.exists(),
                },
            )
        });
    }
}

// Go: module/resolver.go:335 DefaultResolver (the caches; ts#64519 moves
// them there from module/cache.go:62 caches at 673a5f17d713)
// PORT: the Go fields `moduleResolutionCache`, `typeRefDirectiveResolutionCache`
// and `parsedPatternsForPaths` of `DefaultResolver`, with the Rust-only
// caches of the parallel load. Each resolver has its own; a resolver that
// `ResolutionData::new_resolver` makes starts empty.
#[derive(Default)]
pub struct Caches {
    pub module_resolution_cache: ModuleResolutionCache,
    pub type_ref_directive_resolution_cache: TypeRefDirectiveResolutionCache,

    // Cached representations for `core.CompilerOptions.paths`, keyed by the
    // path mappings themselves. This does not handle other path patterns such
    // as `typesVersions`.
    pub parsed_patterns_for_paths: ParsedPatternsCache,

    /// The resolution caches that this resolver shares with the other
    /// resolvers of one program load (see `SharedResolutionCache`). `None`
    /// for a resolver that shares nothing.
    pub shared: Option<SharedResolutionLink>,

    /// A parse worker's resolver: the package.json lookups of the
    /// resolution that it runs now, published with its answer.
    pub package_json_log: RefCell<Vec<PackageJsonLookup>>,

    /// The loader's resolver: the package.json lookups of the worker
    /// answers that it took from `shared`. A read of all the package.json
    /// cache entries lists them too
    /// (`DefaultResolver::package_json_cache_entries`).
    pub worker_package_jsons: RefCell<Vec<Arc<[PackageJsonLookup]>>>,

    /// A parse worker's resolver (files_parser.rs `WorkerResolver`): the
    /// reads of its package.json cache entries (`WorkerPackageJsonReads`).
    /// `None` for other resolvers.
    pub worker_package_json_reads: Option<WorkerPackageJsonReads>,

    /// The loader's resolver in `tsc -b`: the file system lookups of the
    /// worker answers that it took from `shared` (`SharedResolution::lookups`).
    /// The load adds them to the build host's cache at its end
    /// (`DefaultResolver::take_worker_lookups`, `BuildStatCache::end_load`).
    pub worker_lookups: RefCell<Vec<Arc<[StatLookup]>>>,
}

/// The parts of a package scope (Go `GetPackageScopeForPath`) that Go
/// `loadSourceFileMetaData` reads: the directory of the package.json and
/// its `type` field. `None` (no scope) when no package.json exists in the
/// directory or above it.
// PORT: not in Go (perf). A parse worker sends these parts to the loader,
// as its package.json parses stay on the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageScope {
    /// Go `GetDirectory()` of the scope.
    pub package_directory: String,
    /// The `type` field, when it is there and valid.
    pub type_: Option<String>,
}

impl PackageScope {
    /// The parts of `entry`, a result of `get_package_scope_for_path`.
    #[must_use]
    pub fn of(entry: Option<&InfoCacheEntry>) -> Option<PackageScope> {
        let entry = entry.filter(|entry| entry.exists())?;
        let contents = entry
            .contents
            .as_ref()
            .expect("an existing package.json scope has contents");
        let (value, ok) = contents.fields.header_fields.type_.get_value();
        Some(PackageScope {
            package_directory: entry.package_directory.clone(),
            type_: ok.then_some(value),
        })
    }
}

impl Caches {
    /// Drops the cached resolutions when no program uses this resolver any
    /// more (`DefaultResolver::release_caches`).
    // PORT: not in Go. Go's GC frees the resolver with its last program.
    pub fn release(&self) {
        let modules = std::mem::take(&mut *self.module_resolution_cache.cache.borrow_mut());
        let type_ref_directives =
            std::mem::take(&mut *self.type_ref_directive_resolution_cache.cache.borrow_mut());
        self.parsed_patterns_for_paths.clear();
        let worker_package_jsons = std::mem::take(&mut *self.worker_package_jsons.borrow_mut());
        let worker_lookups = std::mem::take(&mut *self.worker_lookups.borrow_mut());
        drop((
            type_ref_directives,
            modules,
            worker_package_jsons,
            worker_lookups,
        ));
    }
}

// Go: module/cache.go:19 moduleResolutionCache and :40
// typeRefDirectiveResolutionCache, the `SyncMap`s themselves.
// PORT: Go shares one resolver, and so these maps, between all parse tasks
// of a program. The Rust loader resolves on one thread with `Rc` values
// (`Caches`), and each parse worker has its own resolver. This is the part
// they share: the loader's resolver reads what the workers resolved ahead
// of it. A resolution is a function of its key and of the file system, so
// any resolver stores the same answer that the loader would find; first
// answer wins, as in Go. Only a program that resolves on the plain OS file
// system, with no traced resolution, shares one (`process_all_program_files`).
//
// Go also shares one package.json cache, which the build info lists
// (`Program::package_json_cache_entries`). So each answer carries the
// package.json lookups that made it (`SharedResolution`), and the loader
// adds them to its own package.json cache.
#[derive(Default)]
pub struct SharedResolutionCache {
    modules: SharedMap<ModuleResolutionCacheKey, SharedResolution<Arc<ResolvedModule>>>,
    type_ref_directives: SharedMap<
        TypeRefDirectiveResolutionCacheKey,
        SharedResolution<Arc<ResolvedTypeReferenceDirective>>,
    >,
    /// The package scopes that parse workers found for the metadata of the
    /// files they parse, by directory (`store_scope`).
    scopes: SharedMap<String, SharedResolution<Option<PackageScope>>>,
    /// The first read of each package.json that a parse worker made in this
    /// load, by file name (`store_package_json_read`).
    package_json_reads: SharedMap<String, Arc<WorkerPackageJsonRead>>,
}

/// The shards of a `SharedMap`.
const SHARED_MAP_SHARDS: usize = 64;

/// One map of a `SharedResolutionCache`: Go `collections.SyncMap`, in
/// shards by the key hash (`shard`).
// PORT: a Go `SyncMap` reads a key with no lock, so the parse goroutines
// that look up and store answers at once do not wait for each other. One
// lock over the whole module map made the parse workers wait for it about
// 17,000 times in a VS Code load (syscut1, CI host: 45% of the futex calls
// of the load).
struct SharedMap<K, V> {
    shards: Box<[std::sync::Mutex<FxHashMap<K, V>>]>,
}

impl<K, V> Default for SharedMap<K, V> {
    fn default() -> Self {
        SharedMap {
            shards: (0..SHARED_MAP_SHARDS)
                .map(|_| std::sync::Mutex::default())
                .collect(),
        }
    }
}

impl<K, V> SharedMap<K, V> {
    /// The locked shard of the key whose hash is `hash` (`key_hash`).
    fn shard(&self, hash: u64) -> std::sync::MutexGuard<'_, FxHashMap<K, V>> {
        lock_shared(&self.shards[shard_index(hash)])
    }

    /// Takes every value out of the map.
    fn take_values(&self) -> Vec<V> {
        self.shards
            .iter()
            .flat_map(|shard| std::mem::take(&mut *lock_shared(shard)).into_values())
            .collect()
    }
}

/// The hash that picks the shard of `key` in a `SharedMap`. A borrowed
/// key must give the hash of its owned key (`Borrow`).
fn key_hash<Q: std::hash::Hash + ?Sized>(key: &Q) -> u64 {
    use std::hash::BuildHasher;
    rustc_hash::FxBuildHasher.hash_one(key)
}

/// The shard of a key whose Fx hash is `hash`, in a map of 64 shards:
/// bits 51 to 56. The map in the shard hashes the key with Fx too, and
/// hashbrown takes its 7-bit tag from the top bits (57 to 63) and its
/// bucket from the low bits. Shards by the top bits gave each shard's keys
/// nearly one tag, so a lookup compared many keys: 5 times slower than
/// one map (syscut1 round 2 bench, 50k module keys, one thread). Shared by
/// `StatMap::shard` (compiler/files_parser.rs).
pub(crate) fn shard_index(hash: u64) -> usize {
    const _: () = assert!(SHARED_MAP_SHARDS == 64);
    ((hash >> 51) & 63) as usize
}

/// A parse worker's answer in the `SharedResolutionCache`.
#[derive(Clone)]
pub struct SharedResolution<T> {
    pub value: T,
    /// The package.json lookups of the resolution (`package_json_log`).
    pub package_jsons: Arc<[PackageJsonLookup]>,
    /// The file system lookups of the resolution that the `tsc -b` host's
    /// cache did not have (`note_worker_lookup`). `None` when the worker
    /// does not log them (no `tsc -b` host).
    pub lookups: Option<Arc<[StatLookup]>>,
}

/// A lookup that Go `cachedvfs` caches (all but `Stat`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatKind {
    FileExists,
    DirectoryExists,
    Realpath,
    Entries,
}

/// One cached lookup of a parse worker's resolution, without its value.
/// The value is in the worker cache of the program load
/// (`BuildStatCache`).
#[derive(Clone, Debug)]
pub struct StatLookup {
    pub kind: StatKind,
    pub path: String,
}

thread_local! {
    /// True on a parse worker thread whose file system reads the `tsc -b`
    /// host's cache (`set_worker_lookup_log`).
    static WORKER_LOOKUP_LOG: Cell<bool> = const { Cell::new(false) };
    /// The lookups of the parse worker resolution that runs on this thread
    /// now (`Caches::start_package_json_log` to `take_package_json_log`).
    static WORKER_LOOKUPS: RefCell<Option<Vec<StatLookup>>> = const { RefCell::new(None) };
}

/// Makes the resolutions of this parse worker thread log their file system
/// lookups (`note_worker_lookup`) or not.
// PORT: not in Go. Go parse tasks share the host's cachedvfs, so the
// lookups of each resolution are in it. A `tsc -b` parse worker keeps its
// lookups out of the host's cache, and the loader adds the lookups of the
// answers it takes (`BuildStatCache`).
pub fn set_worker_lookup_log(on: bool) {
    WORKER_LOOKUP_LOG.with(|log| log.set(on));
}

/// Records a lookup of the parse worker resolution that runs on this
/// thread, if one runs and this thread logs lookups.
pub fn note_worker_lookup(kind: StatKind, path: &str) {
    WORKER_LOOKUPS.with(|log| {
        if let Some(log) = log.borrow_mut().as_mut() {
            log.push(StatLookup {
                kind,
                path: path.to_string(),
            });
        }
    });
}

/// One Go `getPackageJsonInfo` call of a parse worker's resolution: the
/// package.json cache entry that it read or stored. The parsed contents stay
/// on the worker; a lookup of the metadata scope walk carries the text of
/// the first read (`read`).
#[derive(Clone, Debug)]
pub struct PackageJsonLookup {
    pub package_directory: String,
    pub directory_exists: bool,
    /// The package.json file exists (`InfoCacheEntry::exists`).
    pub exists: bool,
    /// The first read of the load for the entry's package.json, which the
    /// loader keeps in its own cache when it takes the lookup
    /// (`Caches::adopt_worker_package_jsons`). Only the lookups of a parse
    /// worker's package scope walk for the metadata of a file have it
    /// (`WorkerPackageJsonReads::attach`); the loader keeps the other reads
    /// at the end of the load (`SharedResolutionCache::end_package_json_reads`).
    pub read: Option<Arc<WorkerPackageJsonRead>>,
}

/// A parse worker's reads of its package.json cache entries.
// PORT: not in Go (see `WorkerPackageJsonRead`).
#[derive(Default)]
pub struct WorkerPackageJsonReads {
    /// The read of the load for each entry
    /// (`SharedResolutionCache::store_package_json_read`), by the address of
    /// the entry. The worker's cache keeps each entry while the resolver
    /// lives, so an address names one entry.
    reads: RefCell<FxHashMap<usize, Arc<WorkerPackageJsonRead>>>,
    /// True while the worker finds the package scope of a file's directory
    /// for its metadata (Go `loadSourceFileMetaData`, which the loader runs
    /// in Go): the lookups then carry their reads, for the loader's cache.
    pub attach: Cell<bool>,
}

/// The first read of one package.json by the parse workers of a load (Go
/// `getPackageJsonInfo`, module/resolver.go:1755): the parts of the
/// package.json cache entry that it made, with the text of the file. The
/// lookups of the file that carry a read share it. A worker's entry has `Rc`
/// contents, which stay on the worker's thread, so the loader takes the
/// text (`adopt`), and its cache parses the text when a lookup first asks
/// for the entry (`InfoCache::get`).
// PORT: not in Go. Go's parse tasks share the resolver's one package.json
// cache, which keeps the first entry of each file (packagejson/cache.go:190
// `Set`).
pub struct WorkerPackageJsonRead {
    package_directory: String,
    directory_exists: bool,
    /// Set when the loader has taken the read.
    taken: std::sync::atomic::AtomicBool,
    /// The text of the package.json, until the loader takes it. `None`:
    /// the package.json does not exist.
    text: std::sync::Mutex<Option<Box<str>>>,
}

impl std::fmt::Debug for WorkerPackageJsonRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WorkerPackageJsonRead")
    }
}

impl WorkerPackageJsonRead {
    /// The text of the read, the first time: `Some(None)` when the
    /// package.json does not exist. `None` after the first time.
    fn take(&self) -> Option<Option<Box<str>>> {
        use std::sync::atomic::Ordering;
        if self.taken.load(Ordering::Relaxed) || self.taken.swap(true, Ordering::Relaxed) {
            return None;
        }
        Some(lock_shared(&self.text).take())
    }

    /// Gives the read to `cache`, the loader's package.json cache, the
    /// first time: the cache keeps it unless it has the entry
    /// (`InfoCache::add_pending`), and parses the text only when a lookup
    /// asks for the entry.
    fn adopt(&self, cache: &InfoCache) {
        let Some(text) = self.take() else {
            return;
        };
        cache.add_pending(
            &combine_paths(&self.package_directory, &["package.json"]),
            PendingInfo {
                package_directory: self.package_directory.clone(),
                directory_exists: self.directory_exists,
                text,
            },
        );
        #[cfg(test)]
        ADOPTED_PACKAGE_JSONS.with(|count| count.set(count.get() + 1));
    }
}

thread_local! {
    /// The last package.json that the resolver of the parse worker on this
    /// thread read (`note_worker_package_json_read`): its file name and
    /// text. `log_package_json` takes it for the entry that the read makes.
    static WORKER_PACKAGE_JSON_READ: RefCell<Option<(String, Box<str>)>> =
        const { RefCell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// The reads that loaders on this thread took from parse workers
    /// (`WorkerPackageJsonRead::adopt`), for tests.
    static ADOPTED_PACKAGE_JSONS: Cell<usize> = const { Cell::new(0) };
}

/// The reads that loaders on this thread took from parse workers so far
/// (`WorkerPackageJsonRead::adopt`), for tests.
#[cfg(test)]
pub(crate) fn adopted_package_jsons() -> usize {
    ADOPTED_PACKAGE_JSONS.with(Cell::get)
}

#[cfg(test)]
thread_local! {
    /// A test's choice to make the loads on this thread wait for the
    /// answers of the parse workers (`set_answer_wait`).
    static ANSWER_WAIT: Cell<bool> = const { Cell::new(false) };
}

/// Makes the loader's resolver on this thread wait in
/// `SharedResolutionCache::get_module` until a parse worker stores the
/// answer of the key (up to 60 s), so the loader takes the worker's answer
/// whatever the timing (tests). Only for keys that a worker resolves: a
/// key that none resolves waits the 60 s, then the loader resolves it.
#[cfg(test)]
pub(crate) fn set_answer_wait(on: bool) {
    ANSWER_WAIT.with(|wait| wait.set(on));
}

/// Keeps `text`, the text of the package.json `file_name` that the
/// resolver of the parse worker on this thread just read, for the entry
/// that the read makes (`Caches::worker_package_json_read`).
// PORT: not in Go (see `WorkerPackageJsonRead`).
pub fn note_worker_package_json_read(file_name: &str, text: &str) {
    WORKER_PACKAGE_JSON_READ
        .with(|read| *read.borrow_mut() = Some((file_name.to_string(), text.into())));
}

/// One entry of `DefaultResolver::package_json_cache_entries`: the parts
/// of a package.json cache entry (Go `*packagejson.InfoCacheEntry`) that the
/// build info reads.
// PORT: Go yields the cache entries. The entries of the parse workers'
// lookups (`Caches::worker_package_jsons`) have no contents here, so the
// callback gets these parts of each entry instead.
#[derive(Clone, Copy, Debug)]
pub struct PackageJsonCacheEntry<'e> {
    /// Go `GetDirectory()`.
    pub package_directory: &'e str,
    pub directory_exists: bool,
    /// Go `Exists()`: the package.json file was read.
    pub exists: bool,
}

/// A resolver's link to a `SharedResolutionCache`.
#[derive(Clone)]
pub struct SharedResolutionLink {
    pub cache: Arc<SharedResolutionCache>,
    /// True for a parse worker's resolver: it stores each answer it makes.
    /// The loader's resolver only reads, so its serial path does no extra
    /// copies.
    pub publish: bool,
}

fn lock_shared<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl SharedResolutionCache {
    /// Go `moduleResolutionCache.Get`.
    #[must_use]
    pub fn get_module(&self, key: &dyn ModuleKey) -> Option<SharedResolution<Arc<ResolvedModule>>> {
        #[cfg(test)]
        if ANSWER_WAIT.with(Cell::get) {
            return self.wait_for_module(key);
        }
        self.modules.shard(key_hash(&key.parts())).get(key).cloned()
    }

    /// `get_module` on a thread that waits for the answers of the parse
    /// workers (`set_answer_wait`): up to 60 s for a worker to store the
    /// answer of `key`.
    #[cfg(test)]
    fn wait_for_module(
        &self,
        key: &dyn ModuleKey,
    ) -> Option<SharedResolution<Arc<ResolvedModule>>> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_mins(1);
        loop {
            let found = self.modules.shard(key_hash(&key.parts())).get(key).cloned();
            if found.is_some() || std::time::Instant::now() > deadline {
                return found;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// The package scope of `directory` that a worker found.
    // PORT: not in Go (perf).
    #[must_use]
    pub fn get_scope(&self, directory: &str) -> Option<SharedResolution<Option<PackageScope>>> {
        self.scopes
            .shard(key_hash(directory))
            .get(directory)
            .cloned()
    }

    /// Stores `read()`, a parse worker's read of the package.json
    /// `file_name`, unless the load has one, and returns the one that the
    /// cache keeps: the first, as Go `InfoCache.Set` keeps the first entry.
    // PORT: not in Go (see `WorkerPackageJsonRead`).
    pub fn store_package_json_read(
        &self,
        file_name: &str,
        read: impl FnOnce() -> WorkerPackageJsonRead,
    ) -> Arc<WorkerPackageJsonRead> {
        self.package_json_reads
            .shard(key_hash(file_name))
            .entry(file_name.to_string())
            .or_insert_with(|| Arc::new(read()))
            .clone()
    }

    /// The read of the package.json `file_name` that the load keeps
    /// (`store_package_json_read`).
    // PORT: not in Go (see `WorkerPackageJsonRead`).
    #[must_use]
    pub fn package_json_read(&self, file_name: &str) -> Option<Arc<WorkerPackageJsonRead>> {
        self.package_json_reads
            .shard(key_hash(file_name))
            .get(file_name)
            .cloned()
    }

    /// True when the load has a read of the package.json `file_name`, so a
    /// worker that reads the file again need not keep its text.
    // PORT: not in Go (see `WorkerPackageJsonRead`).
    #[must_use]
    pub fn has_package_json_read(&self, file_name: &str) -> bool {
        self.package_json_reads
            .shard(key_hash(file_name))
            .contains_key(file_name)
    }

    /// Gives the package.json reads of the load that the loader did not
    /// take to `cache`, the program resolver's package.json cache, when the
    /// load ends: the reads of the worker module and type reference
    /// answers. Go's parse tasks put them into the program resolver's one
    /// cache, so a later lookup (Go `Program.GetPackageJsonInfo`) finds
    /// what the load read. The cache parses a text only when a lookup asks
    /// for it (`InfoCache::get`).
    // PORT: not in Go (see `WorkerPackageJsonRead`).
    pub fn end_package_json_reads(&self, cache: &InfoCache) {
        for read in self.package_json_reads.take_values() {
            read.adopt(cache);
        }
    }

    /// Publishes the package scope of `directory` (the first value wins),
    /// and returns the value that the cache keeps. A parse worker finds
    /// the metadata of a file with it, so every file of a directory gets
    /// one value and one lookup log (the loader notes each log once).
    // PORT: not in Go (loadpar1). Go's parse tasks share one package.json
    // cache, so the scope walk of a directory reads it from there.
    pub fn store_scope(
        &self,
        directory: &str,
        value: SharedResolution<Option<PackageScope>>,
    ) -> SharedResolution<Option<PackageScope>> {
        self.scopes
            .shard(key_hash(directory))
            .entry(directory.to_string())
            .or_insert(value)
            .clone()
    }

    /// Go `moduleResolutionCache.Set` (`LoadOrStore`: the first value wins).
    pub fn set_module(
        &self,
        key: ModuleResolutionCacheKey,
        value: SharedResolution<Arc<ResolvedModule>>,
    ) {
        self.modules
            .shard(key_hash(&key.parts()))
            .entry(key)
            .or_insert(value);
    }

    /// Go `typeRefDirectiveResolutionCache.Get`.
    #[must_use]
    pub fn get_type_ref_directive(
        &self,
        key: &TypeRefDirectiveResolutionCacheKey,
    ) -> Option<SharedResolution<Arc<ResolvedTypeReferenceDirective>>> {
        self.type_ref_directives
            .shard(key_hash(key))
            .get(key)
            .cloned()
    }

    /// Go `typeRefDirectiveResolutionCache.Set` (`Store`: the last value
    /// wins).
    pub fn set_type_ref_directive(
        &self,
        key: TypeRefDirectiveResolutionCacheKey,
        value: SharedResolution<Arc<ResolvedTypeReferenceDirective>>,
    ) {
        self.type_ref_directives
            .shard(key_hash(&key))
            .insert(key, value);
    }
}

impl Caches {
    /// True for a parse worker's resolver, which publishes its answers.
    #[must_use]
    pub fn publishes(&self) -> bool {
        self.shared.as_ref().is_some_and(|shared| shared.publish)
    }

    /// Records a package.json lookup of a parse worker's resolution
    /// (`publishes`). `entry` is the package.json cache entry that the
    /// lookup read or stored.
    ///
    /// The file system lookups of Go `getPackageJsonInfo` for the entry go
    /// into the resolution's lookup log too: an earlier resolution of the
    /// worker made them, but Go makes them in whichever resolution of the
    /// load reads the entry first, so each one that reads it lists them.
    pub fn log_package_json(&self, entry: &InfoCacheEntry) {
        if self.publishes() {
            self.package_json_log.borrow_mut().push(PackageJsonLookup {
                package_directory: entry.package_directory.clone(),
                directory_exists: entry.directory_exists,
                exists: entry.exists(),
                read: self.worker_package_json_read(entry),
            });
            if WORKER_LOOKUPS.with(|log| log.borrow().is_some()) {
                note_worker_lookup(StatKind::DirectoryExists, &entry.package_directory);
                if entry.directory_exists {
                    note_worker_lookup(
                        StatKind::FileExists,
                        &combine_paths(&entry.package_directory, &["package.json"]),
                    );
                }
            }
        }
    }

    /// The load's read of the package.json of `entry`, an entry of this
    /// parse worker's package.json cache (`worker_package_json_reads`), for
    /// a lookup of the package scope walk (`WorkerPackageJsonReads::attach`).
    /// The lookup that made an entry of a package.json file comes right
    /// after the worker read the file, in any resolution: when the worker
    /// kept the text (`note_worker_package_json_read`), the read goes into
    /// the shared cache, which keeps the first read of the load. Else the
    /// load had a read of the file already, and the scope walk takes that
    /// one. An entry of a missing package.json needs no text, so the scope
    /// walk stores its read when it first meets it. `None` for another
    /// lookup or resolver.
    fn worker_package_json_read(
        &self,
        entry: &InfoCacheEntry,
    ) -> Option<Arc<WorkerPackageJsonRead>> {
        let reads = self.worker_package_json_reads.as_ref()?;
        let address = std::ptr::from_ref(entry) as usize;
        let made = WORKER_PACKAGE_JSON_READ.with(|read| {
            let mut read = read.borrow_mut();
            if read.is_none() || !entry.exists() {
                return None;
            }
            let file_name = combine_paths(&entry.package_directory, &["package.json"]);
            read.take_if(|(read_name, _)| *read_name == file_name)
        });
        let read = match made {
            Some((file_name, text)) => self.store_package_json_read(entry, &file_name, Some(text)),
            None if !reads.attach.get() => return None,
            None => match reads.reads.borrow().get(&address) {
                Some(read) => return Some(read.clone()),
                None => {
                    let file_name = combine_paths(&entry.package_directory, &["package.json"]);
                    if entry.exists() {
                        self.shared
                            .as_ref()
                            .and_then(|shared| shared.cache.package_json_read(&file_name))
                    } else {
                        self.store_package_json_read(entry, &file_name, None)
                    }
                }
            },
        }?;
        reads.reads.borrow_mut().insert(address, read.clone());
        reads.attach.get().then_some(read)
    }

    /// Stores the read of `entry`, an entry of this parse worker's
    /// package.json cache for `file_name`, in the shared cache, and returns
    /// the read that the shared cache keeps.
    fn store_package_json_read(
        &self,
        entry: &InfoCacheEntry,
        file_name: &str,
        text: Option<Box<str>>,
    ) -> Option<Arc<WorkerPackageJsonRead>> {
        let shared = self.shared.as_ref()?;
        Some(
            shared
                .cache
                .store_package_json_read(file_name, || WorkerPackageJsonRead {
                    package_directory: entry.package_directory.clone(),
                    directory_exists: entry.directory_exists,
                    taken: std::sync::atomic::AtomicBool::new(false),
                    text: std::sync::Mutex::new(text),
                }),
        )
    }

    /// Starts the package.json log of a parse worker's resolution. The
    /// lookups before it (such as `source_file_meta_data`) are not part of
    /// a resolution; the loader makes them itself. It starts the file
    /// system lookup log too, on a thread that logs them
    /// (`set_worker_lookup_log`).
    pub fn start_package_json_log(&self) {
        if self.publishes() {
            self.package_json_log.borrow_mut().clear();
            if WORKER_LOOKUP_LOG.with(Cell::get) {
                WORKER_LOOKUPS.with(|log| *log.borrow_mut() = Some(Vec::new()));
            }
        }
    }

    /// Takes the package.json lookups of the resolution that just ended.
    pub fn take_package_json_log(&self) -> Arc<[PackageJsonLookup]> {
        std::mem::take(&mut *self.package_json_log.borrow_mut()).into()
    }

    /// Takes the file system lookups of the resolution that just ended
    /// (`note_worker_lookup`), and stops the log.
    pub fn take_worker_lookup_log(&self) -> Option<Arc<[StatLookup]>> {
        WORKER_LOOKUPS
            .with(|log| log.borrow_mut().take())
            .map(Into::into)
    }

    /// Keeps the package.json lookups of a worker answer that the loader's
    /// resolver took (`worker_package_jsons`).
    pub fn note_worker_package_jsons(&self, package_jsons: &Arc<[PackageJsonLookup]>) {
        if !package_jsons.is_empty() {
            self.worker_package_jsons
                .borrow_mut()
                .push(package_jsons.clone());
        }
    }

    /// Keeps the file system lookups of a worker answer that the loader's
    /// resolver took (`worker_lookups`).
    pub fn note_worker_lookups(&self, lookups: &Option<Arc<[StatLookup]>>) {
        if let Some(lookups) = lookups.as_ref().filter(|lookups| !lookups.is_empty()) {
            self.worker_lookups.borrow_mut().push(lookups.clone());
        }
    }
}

// PORT: the loader's resolver; the package.json cache is in its
// `ResolutionData` (ts#64519).
impl DefaultResolver {
    /// The loader's resolver: keeps the read of each lookup of
    /// `package_jsons` that has one, the lookups of the package scope walk
    /// of a file's metadata that a parse worker made, in its package.json
    /// cache, as the first read of the load made it
    /// (`PackageJsonLookup::read`), unless the cache has the entry: Go
    /// `InfoCache.Set` keeps the first. In Go the loader finds the metadata
    /// (fileloader.go:389 `loadSourceFileMetaData`) with the program's
    /// resolver, so a later lookup on the loading thread (the loader's own
    /// resolutions, Go `Program.GetPackageJsonInfo`) finds what the load
    /// read and does not read the file again. The cache parses a text only
    /// when a lookup asks for it (`InfoCache::get`), so the load does no
    /// extra parse.
    // PORT: not in Go (see `WorkerPackageJsonRead`). The reads of the other
    // worker answers go into the cache at the end of the load
    // (`SharedResolutionCache::end_package_json_reads`). Until then the
    // loader's own lookup of such a file reads it, and that read stays.
    pub fn adopt_worker_package_jsons(&self, package_jsons: &[PackageJsonLookup]) {
        for read in package_jsons
            .iter()
            .filter_map(|lookup| lookup.read.as_ref())
        {
            read.adopt(&self.package_json_info_cache);
        }
    }
}

// Go: module/cache.go:74 newCaches (at 673a5f17d713; removed by ts#64519,
// which makes it newResolutionData, module/cache.go:72 `new_resolution_data`)

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::vfs::osvfs_fs;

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

    /// A bundler resolver on the OS file system of this thread, linked to
    /// `shared` when given.
    fn test_resolver(dir: &str, shared: Option<SharedResolutionLink>) -> DefaultResolver {
        let host: Rc<dyn ResolutionHost> = Rc::new(TestHost {
            fs: osvfs_fs(),
            current_directory: dir.to_string(),
        });
        let options = Rc::new(CompilerOptions {
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            ..Default::default()
        });
        let mut resolver = new_resolver(ResolverOptions {
            host: Some(host),
            compiler_options: Some(options),
            ..Default::default()
        });
        resolver.caches.shared = shared;
        resolver
    }

    /// The imports of `src/deep/index.ts`. `@types/node` is a type
    /// reference directive.
    const NAMES: &[&str] = &[
        "pkg-a",
        "pkg-a/sub",
        "@scope/pkg-b",
        "missing-pkg",
        "@scope/missing",
        "./local",
        "@types/node",
    ];

    fn resolve(resolver: &DefaultResolver, dir: &str, names: &[&str]) {
        let containing_file = format!("{dir}/src/deep/index.ts");
        for name in names {
            if let Some(type_reference) = name.strip_prefix("@types/") {
                let _ = resolver.resolve_type_reference_directive(
                    type_reference,
                    &containing_file,
                    ModuleKind::ES_NEXT,
                );
            } else {
                let _ = resolver.resolve_module_name(name, &containing_file, ModuleKind::ES_NEXT);
            }
        }
    }

    /// The package.json cache entries that the build info reads, sorted.
    fn package_json_entries(resolver: &DefaultResolver) -> Vec<(String, String, bool, bool)> {
        let mut entries = Vec::new();
        resolver.package_json_cache_entries(|key, entry| {
            entries.push((
                key.0.clone(),
                entry.package_directory.to_string(),
                entry.directory_exists,
                entry.exists,
            ));
            true
        });
        crate::gostd::slices::stable_sort_by(&mut entries, Ord::cmp);
        entries
    }

    /// The loader's resolver takes every answer from parse workers on
    /// other threads, and its package.json cache then holds the same
    /// entries as a resolver that resolved all names itself (the one Go
    /// cache of all parse tasks).
    #[test]
    fn loader_takes_worker_package_json_lookups() {
        let root = std::env::temp_dir().join(format!(
            "ts_goport_shared_package_jsons_{}",
            std::process::id()
        ));
        let files = [
            ("src/deep/local.ts", "export {};"),
            (
                "node_modules/pkg-a/package.json",
                r#"{ "name": "pkg-a", "version": "1.0.0", "types": "index.d.ts" }"#,
            ),
            ("node_modules/pkg-a/index.d.ts", "export {};"),
            ("node_modules/pkg-a/sub/index.d.ts", "export {};"),
            (
                "node_modules/@scope/pkg-b/package.json",
                r#"{ "name": "@scope/pkg-b", "version": "2.0.0", "types": "lib/b.d.ts" }"#,
            ),
            ("node_modules/@scope/pkg-b/lib/b.d.ts", "export {};"),
            (
                "node_modules/@types/node/package.json",
                r#"{ "name": "@types/node", "version": "20.0.0" }"#,
            ),
            ("node_modules/@types/node/index.d.ts", "export {};"),
        ];
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let dir = root.to_string_lossy().replace('\\', "/");

        let alone = test_resolver(&dir, None);
        resolve(&alone, &dir, NAMES);
        let expected = package_json_entries(&alone);
        assert!(expected.iter().any(|entry| entry.3), "{expected:?}");
        assert!(
            expected
                .iter()
                .any(|entry| !entry.3 && entry.0.contains("/node_modules/")),
            "{expected:?}"
        );

        let shared = Arc::new(SharedResolutionCache::default());
        std::thread::scope(|scope| {
            for names in NAMES.chunks(3) {
                let link = SharedResolutionLink {
                    cache: shared.clone(),
                    publish: true,
                };
                let dir = dir.as_str();
                scope.spawn(move || resolve(&test_resolver(dir, Some(link)), dir, names));
            }
        });
        let loader = test_resolver(
            &dir,
            Some(SharedResolutionLink {
                cache: shared,
                publish: false,
            }),
        );
        resolve(&loader, &dir, NAMES);
        // Every answer came from a worker, so the loader made no lookup.
        let mut own = 0;
        loader.package_json_info_cache.range(|_, _| {
            own += 1;
            true
        });
        assert_eq!(own, 0);
        let entries = package_json_entries(&loader);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(entries, expected);
    }

    /// Go `InfoCache.Set` keeps the first entry of each package.json
    /// (packagejson/cache.go:190), and Go's parse tasks and loader share
    /// that one cache. The parse workers' shared cache keeps the first read
    /// of each file (`store_package_json_read`). The loader's cache keeps the
    /// entry that it has when it takes worker reads
    /// (`adopt_worker_package_jsons`): its own earlier read, or the first
    /// worker read that it took, in lookup order.
    #[test]
    fn package_json_reads_keep_the_first() {
        let root = std::env::temp_dir().join(format!(
            "ts_goport_package_json_first_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::write(root.join("b/package.json"), r#"{ "name": "b-loader" }"#).unwrap();
        let dir = root.to_string_lossy().replace('\\', "/");
        let read = |package: &str, name: &str| WorkerPackageJsonRead {
            package_directory: format!("{dir}/{package}"),
            directory_exists: true,
            taken: std::sync::atomic::AtomicBool::new(false),
            text: std::sync::Mutex::new(Some(format!(r#"{{ "name": "{name}" }}"#).into())),
        };
        let lookup = |read: Arc<WorkerPackageJsonRead>| PackageJsonLookup {
            package_directory: read.package_directory.clone(),
            directory_exists: true,
            exists: true,
            read: Some(read),
        };

        let shared = SharedResolutionCache::default();
        let a = format!("{dir}/a/package.json");
        let first = shared.store_package_json_read(&a, || read("a", "a-first"));
        let second = shared.store_package_json_read(&a, || read("a", "a-second"));
        assert!(
            Arc::ptr_eq(&first, &second),
            "the workers keep the first read"
        );

        let loader = test_resolver(&dir, None);
        let name = |package: &str| {
            loader
                .get_package_scope_for_path(&format!("{dir}/{package}"))
                .and_then(|entry| entry.contents.clone())
                .map(|contents| contents.fields.header_fields.name.get_value().0)
        };
        // The loader's own read of b comes before the adoption.
        assert_eq!(name("b").as_deref(), Some("b-loader"));
        std::fs::remove_dir_all(&root).unwrap();
        loader.adopt_worker_package_jsons(&[
            lookup(first),
            lookup(second),
            lookup(Arc::new(read("b", "b-worker"))),
            lookup(Arc::new(read("c", "c-first"))),
            lookup(Arc::new(read("c", "c-second"))),
        ]);
        assert_eq!(
            [name("a"), name("b"), name("c")],
            [
                Some("a-first".to_string()),
                Some("b-loader".to_string()),
                Some("c-first".to_string())
            ]
        );
    }
}
