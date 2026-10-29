//! Port of module/cache.go.

use crate::frontend::prelude::*;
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
// `DefaultResolver` methods can take `&self`. Cached Go pointers are `Arc`:
// the checker reads the program's resolutions with no copy
// (`GoSharedState`).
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
// and `parsedPatternsForPaths` of `DefaultResolver`. Each resolver has its
// own; a resolver that `ResolutionData::new_resolver` makes starts empty.
#[derive(Default)]
pub struct Caches {
    pub module_resolution_cache: ModuleResolutionCache,
    pub type_ref_directive_resolution_cache: TypeRefDirectiveResolutionCache,

    // Cached representations for `core.CompilerOptions.paths`, keyed by the
    // path mappings themselves. This does not handle other path patterns such
    // as `typesVersions`.
    pub parsed_patterns_for_paths: ParsedPatternsCache,
}

/// The parts of a package scope (Go `GetPackageScopeForPath`) that Go
/// `loadSourceFileMetaData` reads: the directory of the package.json and
/// its `type` field. `None` (no scope) when no package.json exists in the
/// directory or above it.
// PORT: not in Go (perf): the metadata reads only these parts.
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
        drop((type_ref_directives, modules));
    }
}

/// One entry of `DefaultResolver::package_json_cache_entries`: the parts
/// of a package.json cache entry (Go `*packagejson.InfoCacheEntry`) that the
/// build info reads.
// PORT: Go yields the cache entries; the callback gets these parts of each
// entry instead.
#[derive(Clone, Copy, Debug)]
pub struct PackageJsonCacheEntry<'e> {
    /// Go `GetDirectory()`.
    pub package_directory: &'e str,
    pub directory_exists: bool,
    /// Go `Exists()`: the package.json file was read.
    pub exists: bool,
}

// Go: module/cache.go:74 newCaches (at 673a5f17d713; removed by ts#64519,
// which makes it newResolutionData, module/cache.go:72 `new_resolution_data`)
