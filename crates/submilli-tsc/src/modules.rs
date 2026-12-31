//! Submilli module resolution (INT-003; R-15 and rows `static-esm`,
//! `import-cycles`, `type-only-transitive` of `docs/divergences.md`;
//! D-134 to D-137): which file a module specifier names in a program of the
//! API or of the command line, and the checks of a compile's imports that
//! TypeScript does not make.
//!
//! - A relative specifier (`./`, `../`: upstream's `is_relative_specifier`)
//!   names the module of the compile at the path upstream's
//!   `ModulePath::resolve_relative` gives against the importer's path: a
//!   trailing `.ts` or `.subm` and empty and `.` segments go, and a `..`
//!   that climbs above the package root names nothing. A script, and a
//!   file that is no module of the compile (a library file), resolves no
//!   relative specifier. For the API the modules are the package's
//!   ([`ModuleTable`]), or, for a package test, its owner's modules below
//!   `src/` ([`TestModuleTable`], row `test-visibility`, D-150); for the
//!   command line they are the `.ts` files of the file system, each the
//!   module of its path below its root ([`Modules::Files`], I-053, D-139).
//! - Any other specifier names a package of the compile by its exact name
//!   (D-140): the ambient module the global scope renders it as, which the
//!   checker finds before it asks a resolver, or, for a name the pin finds
//!   no ambient module of (a pattern, a rooted path), the module file the
//!   global scope renders instead (`GlobalScope::package_files`, D-138).
//!
//! Nothing else resolves: no `node_modules`, `package.json`,
//! `typesVersions`, `@types`, symlink, directory index, extension probe or
//! JSON file. The pin's Node resolution stays for `pin` mode only (D-134):
//! every program of the product resolves through [`SubmilliResolver`]. A
//! type reference directive names nothing (triple-slash directives are
//! PRF-001's, I-050).
//!
//! The module table gives each module of a package its program path
//! (D-135): `/<name>.ts` for a name the program reads as written, and
//! `/__submilli_modules/<n>.ts` for any other, so that every name upstream
//! accepts is checked.
//!
//! The import checks run after the pin's check and only add diagnostics:
//! an import from a type-only transitive package (STC0028, D-136; a
//! type-only package resolves, so no such import is a forgiven prelude
//! import, D-171) and the
//! first circular import of a package, found as upstream's `topo_order`
//! finds it (STC0029, D-137).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use submilli_front_end::ModulePath;
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::source::is_relative_specifier;

use crate::diagnostic::{Diagnostic, Stc};
use crate::global_scope::is_library_file;

use crate::ast::{Ast, source_file_imports};
use crate::frontend::compiler::CreateModuleResolver;
use crate::frontend::diagnosticwriter::FileLike;
use crate::frontend::module::{
    ModuleResolutionError, PackageJsonCacheEntry, ResolutionData, ResolutionHost,
    ResolvedTypeReferenceDirective, Resolver, ResolverOptions,
};
use crate::frontend::packagejson::{InfoCacheEntry, new_info_cache};
use crate::frontend::prelude::{DiagAndArgs, ResolutionMode};
use crate::frontend::tspath::{self, Path, is_declaration_file_name, to_file_name_lower_case};
use crate::frontend::vfs::Fs;
use crate::global_scope::GlobalScope;
use crate::prelude::{Node, SyntaxKind};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::sources::literal_text;
use submilli_tsc_core::byte_text::port_form_from_utf8;
use submilli_tsc_core::options::SubmilliScope;
use submilli_tsc_program::program::ResolvedModule;

/// The most segments a module name the program reads as written may have:
/// the program reads a file's every ancestor directory and keeps each
/// one's path, work quadratic in a name's depth (D-097), so a deeper name
/// has a program path of [`ENCODED_DIRECTORY`].
pub(crate) const MAX_MODULE_SEGMENTS: usize = 32;

/// The longest module name the program reads as written: the program and
/// the resolver read a file's path for each import of it, so a longer name
/// has a program path of [`ENCODED_DIRECTORY`], which keeps that work
/// within a constant per import.
pub(crate) const MAX_PLAIN_NAME_BYTES: usize = 1_024;

/// The directory of the program paths of the module names the program
/// cannot read as written. No name read as written is in it, under any
/// case: a name whose path folds to [`RESERVED_PATH`] is encoded too.
pub(crate) const ENCODED_DIRECTORY: &str = "/__submilli_modules";

/// The folded prefix of the program paths that only encoded names have.
const RESERVED_PATH: &str = "/__submilli_";

/// The scheme of the library files' paths (`global_scope::LIBRARY_DIRECTORY`).
const LIBRARY_SCHEME: &str = "submilli:";

/// The modules of one compile and their program paths, both ways, with
/// the tree of their paths' segments, which resolves a relative specifier
/// in work linear in the specifier, whatever the importer's depth.
#[derive(Debug)]
pub(crate) struct ModuleTable {
    /// The tree of the modules' paths: a node per prefix of whole
    /// segments (`a`, `a/b` for `a/b/c`), node [`ROOT`] the empty one.
    nodes: Vec<PathNode>,
    /// The tree's edges: the child of a node by its last segment, in one map
    /// for the whole tree, so that a segment costs one entry.
    children: BTreeMap<(PathNodeId, Box<str>), PathNodeId>,
    /// The node of each module's path, by program path.
    files: BTreeMap<String, PathNodeId>,
    /// The program path of each module (in the port form, as a program
    /// names its files).
    paths: BTreeMap<ModulePath, String>,
    /// The module of each program path.
    modules: BTreeMap<String, ModulePath>,
}

/// A node of [`ModuleTable::nodes`], by its index there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PathNodeId(usize);

/// The root of [`ModuleTable::nodes`]: the importer's directory of a module
/// of one segment, and the empty stack of `resolve_relative`.
const ROOT: PathNodeId = PathNodeId(0);

/// One prefix of a module's path in [`ModuleTable::nodes`].
#[derive(Debug, Default)]
struct PathNode {
    /// The prefix one segment shorter; none for the root.
    parent: Option<PathNodeId>,
    /// The last segment.
    name: Box<str>,
    /// The program path of the module of this path, if there is one.
    module: Option<Box<str>>,
}

impl Default for ModuleTable {
    fn default() -> Self {
        Self {
            nodes: vec![PathNode::default()],
            children: BTreeMap::new(),
            files: BTreeMap::new(),
            paths: BTreeMap::new(),
            modules: BTreeMap::new(),
        }
    }
}

impl ModuleTable {
    /// The table of a package's `modules`, in the caller's order: each
    /// module's program path is `/<name>.ts` where the program reads that
    /// path as written ([`plain_path`]) and no earlier module's path folds
    /// to the same text (the pin's `ToFileNameLowerCase`; it reports two
    /// files that differ only in case), and `/__submilli_modules/<n>.ts`
    /// for the module at position `n` otherwise. A repeated name keeps its
    /// first path.
    #[cfg(test)]
    pub(crate) fn package<'m>(modules: impl IntoIterator<Item = &'m ModulePath>) -> Self {
        Self::package_with_paths(modules).0
    }

    /// [`Self::package`], with the program path of each of `modules`, in
    /// their order.
    pub(crate) fn package_with_paths<'m>(
        modules: impl IntoIterator<Item = &'m ModulePath>,
    ) -> (Self, Vec<String>) {
        let mut table = Self::default();
        let mut folded = BTreeSet::new();
        let mut paths = Vec::new();
        for (index, module) in modules.into_iter().enumerate() {
            if let Some(path) = table.paths.get(module) {
                paths.push(path.clone());
                continue;
            }
            let path = plain_path(module.as_str())
                .filter(|path| folded.insert(to_file_name_lower_case(path)))
                .unwrap_or_else(|| format!("{ENCODED_DIRECTORY}/{index}.ts"));
            let path = port_form_from_utf8(path);
            paths.push(path.clone());
            table.insert(module.clone(), path);
        }
        (table, paths)
    }

    /// Adds `module`, whose program path is `path`.
    pub(crate) fn insert(&mut self, module: ModulePath, path: String) {
        let mut node = ROOT;
        for segment in module.as_str().split('/') {
            node = self.child_or_insert(node, segment);
        }
        if let Some(entry) = self.node_mut(node) {
            entry.module = Some(path.clone().into_boxed_str());
        }
        self.files.insert(path.clone(), node);
        self.modules.insert(path.clone(), module.clone());
        self.paths.insert(module, path);
    }

    /// The child `segment` of `node`, made if there is none.
    fn child_or_insert(&mut self, node: PathNodeId, segment: &str) -> PathNodeId {
        if let Some(child) = self.child(node, segment) {
            return child;
        }
        let child = PathNodeId(self.nodes.len());
        self.nodes.push(PathNode {
            parent: Some(node),
            name: segment.into(),
            module: None,
        });
        self.children.insert((node, segment.into()), child);
        child
    }

    /// The child `segment` of `node`.
    fn child(&self, node: PathNodeId, segment: &str) -> Option<PathNodeId> {
        self.children.get(&(node, Box::from(segment))).copied()
    }

    fn node(&self, node: PathNodeId) -> Option<&PathNode> {
        self.nodes.get(node.0)
    }

    fn node_mut(&mut self, node: PathNodeId) -> Option<&mut PathNode> {
        self.nodes.get_mut(node.0)
    }

    /// The program path of `module`.
    #[cfg(test)]
    pub(crate) fn path(&self, module: &ModulePath) -> Option<&str> {
        self.paths.get(module).map(String::as_str)
    }

    /// The module of the program's file `file_name`.
    pub(crate) fn module(&self, file_name: &str) -> Option<&ModulePath> {
        self.modules.get(file_name)
    }

    /// The modules of the table, in path order (the hints of TS2307,
    /// DIA-006).
    pub(crate) fn module_paths(&self) -> impl Iterator<Item = &ModulePath> {
        self.paths.keys()
    }

    /// The program path of the module the relative `specifier` (upstream's
    /// literal text) of the file `containing_file` names: the module at the
    /// path `ModulePath::resolve_relative` gives against the file's module,
    /// found by walking the tree from the importer's directory as that
    /// function walks its stack (an empty or `.` segment skipped, `..`
    /// popping, a climb above the root naming nothing, a trailing `.ts` or
    /// `.subm` of the result stripped), the segments past the tree kept
    /// apart, so that no step copies the importer's path.
    pub(crate) fn resolve(&self, containing_file: &str, specifier: &str) -> Option<&str> {
        let importer = *self.files.get(containing_file)?;
        let mut node = self.node(importer)?.parent?;
        // The segments pushed past the tree's paths, which only `..` can
        // take back into it.
        let mut beyond: Vec<&str> = Vec::new();
        for segment in specifier.split('/') {
            match segment {
                "" | "." => {}
                ".." => {
                    if beyond.pop().is_none() {
                        node = self.node(node)?.parent?;
                    }
                }
                name => match self.child(node, name) {
                    Some(child) if beyond.is_empty() => node = child,
                    _ => beyond.push(name),
                },
            }
        }
        // The result's directory and last segment, before the strip.
        let (directory, last) = match beyond.as_slice() {
            [] if node == ROOT => (ROOT, None),
            [] => {
                let entry = self.node(node)?;
                (entry.parent?, Some(&*entry.name))
            }
            [only] => (node, Some(*only)),
            _ => return None,
        };
        let name = last.map_or("", |last| {
            last.strip_suffix(".ts")
                .or_else(|| last.strip_suffix(".subm"))
                .unwrap_or(last)
        });
        let target = self.child(directory, name)?;
        self.node(target)?.module.as_deref()
    }
}

/// `/<module>.ts`, where the program reads that path as the module's own
/// file: a package-relative name (not empty, no empty, `.` or `..` segment,
/// no `\` or `:`), of at most [`MAX_MODULE_SEGMENTS`] segments and
/// [`MAX_PLAIN_NAME_BYTES`] bytes, whose path is no declaration file's
/// (`types.d`, `x.d.css`) and does not fold into [`RESERVED_PATH`].
fn plain_path(module: &str) -> Option<String> {
    if module.len() > MAX_PLAIN_NAME_BYTES {
        return None;
    }
    let relative = !module.is_empty()
        && !module.contains(['\\', ':'])
        && module
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."));
    let shallow = module.split('/').nth(MAX_MODULE_SEGMENTS).is_none();
    if !(relative && shallow) {
        return None;
    }
    let path = format!("/{module}.ts");
    let reserved = to_file_name_lower_case(&path).starts_with(RESERVED_PATH);
    (!reserved && !is_declaration_file_name(&path)).then_some(path)
}

/// The modules a relative specifier may name.
#[derive(Debug)]
pub(crate) enum Modules {
    /// A script's: none (upstream's single-file program has no sibling
    /// modules).
    Script,
    /// The modules of a package compile.
    Package(ModuleTable),
    /// A package test's: the non-entry modules of its owner, which it
    /// imports by relative path from its own (row `test-visibility`).
    Test(TestModuleTable),
    /// The command line's: every `.ts` file of the file system is the
    /// module of its path below its root (`/work/a.ts` is `work/a`), so
    /// that `./b` of `/work/a.ts` names `/work/b.ts` where that file is,
    /// by the exact case of the names the specifier writes, through no
    /// symbolic link it writes, and never a declaration file
    /// ([`file_target`], D-139).
    Files,
}

impl Default for Modules {
    fn default() -> Self {
        Self::Script
    }
}

/// The modules a package test imports (upstream's `TestModules` and
/// `populate_test_module_import`): its owner's non-entry modules, each the
/// module file of its exports the global scope renders
/// (`GlobalScope::test_module_files`). A relative specifier of the test
/// file names the module at the path `resolve_relative` gives against the
/// test's own path (`tests/paths.test`) when that path is below `src/` and
/// is no entry module (`src/lib`), which a test imports by its package's
/// name; anything else names nothing (upstream's refusals, here the pin's
/// TS2307 as for any specifier that names nothing, D-140).
#[derive(Debug)]
pub(crate) struct TestModuleTable {
    /// The test's path and its owner's modules as `src/<module>`, which
    /// resolves as a package's modules resolve.
    table: ModuleTable,
    /// The program path of the test file.
    importer: String,
    /// The module file of each owner's module, by the program path the
    /// table gives `src/<module>` (bounded, D-135).
    files: BTreeMap<String, String>,
    /// The test's own path (`tests/paths.test`) and the package under
    /// test, for the hints of TS2307 (DIA-006).
    facts: TestFacts,
}

/// What the hints of a package test's imports know of it (DIA-006): its
/// own path, its owner, and the names each of the owner's non-entry
/// modules declares without exporting (upstream's "`x` is not exported
/// from …").
#[derive(Debug)]
pub(crate) struct TestFacts {
    pub(crate) importer: ModulePath,
    pub(crate) owner: String,
    pub(crate) unexported: BTreeMap<ModulePath, BTreeSet<String>>,
}

impl TestModuleTable {
    /// The table of a test at `importer` of the modules `files` (paths
    /// under `src/` with their module files' program paths), with what the
    /// hints know of the test (`facts`).
    pub(crate) fn new(
        importer: &ModulePath,
        files: &BTreeMap<ModulePath, String>,
        facts: TestFacts,
    ) -> Self {
        let modules: Vec<(ModulePath, Option<&String>)> = std::iter::once((importer.clone(), None))
            .chain(
                files
                    .iter()
                    .filter(|(module, _)| module.as_str() != ENTRY_MODULE)
                    .map(|(module, file)| {
                        (
                            ModulePath::from(format!("{SOURCE_DIRECTORY}/{}", module.as_str())),
                            Some(file),
                        )
                    }),
            )
            .collect();
        let (table, paths) =
            ModuleTable::package_with_paths(modules.iter().map(|(module, _)| module));
        let importer = paths.first().cloned().unwrap_or_default();
        let files = modules
            .iter()
            .zip(paths)
            .filter_map(|((_, file), path)| Some((path, (*file)?.clone())))
            .collect();
        Self {
            table,
            importer,
            files,
            facts,
        }
    }

    /// The program path of the test file.
    pub(crate) fn importer(&self) -> &str {
        &self.importer
    }

    /// What the hints know of the test.
    pub(crate) fn facts(&self) -> &TestFacts {
        &self.facts
    }

    /// The module file the relative `specifier` (literal text) of the
    /// program's file `containing_file` names: one of the owner's modules,
    /// from the test file only.
    fn resolve(&self, containing_file: &str, specifier: &str) -> Option<&str> {
        if containing_file != self.importer {
            return None;
        }
        let path = self.table.resolve(containing_file, specifier)?;
        self.files.get(path).map(String::as_str)
    }
}

/// The directory of a package's modules, as a test's relative import
/// names them (`../src/paths`).
const SOURCE_DIRECTORY: &str = "src";

/// A package's entry module below [`SOURCE_DIRECTORY`], which a test
/// imports by its package's name.
const ENTRY_MODULE: &str = "lib";

/// What a program of the product resolves: the modules of the compile and
/// the packages the global scope renders as module files, by exact name
/// (program paths in the port form).
#[derive(Debug, Default)]
pub(crate) struct Resolution {
    pub(crate) modules: Modules,
    pub(crate) packages: BTreeMap<String, String>,
    /// The modules a library file alone names
    /// ([`GlobalScope::values_files`]).
    pub(crate) library: BTreeMap<String, String>,
}

impl Resolution {
    /// The resolution of a program of `modules` over `scope`.
    pub(crate) fn new(modules: Modules, scope: &GlobalScope<'_>) -> Rc<Self> {
        Rc::new(Self {
            modules,
            packages: scope.package_files().clone(),
            library: scope.values_files().clone(),
        })
    }

    /// The factory of the program's resolver.
    pub(crate) fn factory(self: &Rc<Self>) -> CreateModuleResolver {
        let resolution = Rc::clone(self);
        Rc::new(move |options: ResolverOptions| {
            let resolver: Rc<dyn Resolver> =
                Rc::new(SubmilliResolver::new(&options, Rc::clone(&resolution)));
            resolver
        })
    }

    /// The modules a relative specifier may name.
    pub(crate) fn modules(&self) -> &Modules {
        &self.modules
    }

    /// The modules of a package's compile by the API; none for a script's, a
    /// test's or the command line's.
    pub(crate) fn table(&self) -> Option<&ModuleTable> {
        match &self.modules {
            Modules::Package(table) => Some(table),
            Modules::Script | Modules::Test(_) | Modules::Files => None,
        }
    }

    /// The program path `specifier` (in the port form, as the program reads
    /// it) of the file `containing_file` names, if any; `is_file` tells
    /// whether a command line's target ([`FileTarget`]) is a file of its
    /// file system by the exact case of the names its specifier wrote.
    fn target(
        &self,
        specifier: &str,
        containing_file: &str,
        is_file: impl FnOnce(&FileTarget) -> bool,
    ) -> Option<String> {
        let text = literal_text(specifier);
        if !is_relative_specifier(&text) {
            let library = is_library_file(containing_file)
                .then(|| self.library.get(&text))
                .flatten();
            return library.or_else(|| self.packages.get(&text)).cloned();
        }
        match &self.modules {
            Modules::Script => None,
            Modules::Package(table) => table.resolve(containing_file, &text).map(str::to_string),
            Modules::Test(table) => table.resolve(containing_file, &text).map(str::to_string),
            // A file's path and the specifier stay in the port form, as the
            // program and the file system name files: a path is no string
            // literal (review round 3).
            Modules::Files => {
                let target = file_target(containing_file, specifier)?;
                is_file(&target).then_some(target.path)
            }
        }
    }
}

/// The `.ts` file of the module a relative specifier of the command line's
/// file names ([`file_target`]).
#[derive(Debug, PartialEq, Eq)]
struct FileTarget {
    /// Its path, in the port form.
    path: String,
    /// The length of its root (`/`, `c:/`).
    root: usize,
    /// How many of its segments below the root it shares with the
    /// importer's directory, as written there; the others are the
    /// specifier's, whose case must be the file system's.
    shared: usize,
}

/// The `.ts` file of the module the relative `specifier` of the command
/// line's file `containing_file` names ([`Modules::Files`]), both in the
/// port form: the file's path below its root is its module, and the target
/// is the module `resolve_relative` gives, below the same root. None for a
/// library file, which is no module, for a specifier that climbs above the
/// root, for a path the program would read as another (a `\`, which it
/// reads as `/`) and for a declaration file (`./c.d`, `./k.d.mts`), which
/// no Submilli source is (D-139).
fn file_target(containing_file: &str, specifier: &str) -> Option<FileTarget> {
    if containing_file.starts_with(LIBRARY_SCHEME) {
        return None;
    }
    let root = tspath::get_root_length(containing_file);
    let (prefix, below) = (containing_file.get(..root)?, containing_file.get(root..)?);
    let importer = ModulePath::from(below);
    let target = importer.resolve_relative(specifier).ok()?;
    if target.as_str().is_empty() || target.as_str().contains('\\') {
        return None;
    }
    let path = format!("{prefix}{}.ts", target.as_str());
    if tspath::normalize_path(&path) != path || is_declaration_file_name(&path) {
        return None;
    }
    let directory = below
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    // Only the target's directories can be the importer's: its file is
    // always the specifier's to name (`../w` of `w/a.ts` writes `w.ts`).
    let target_directory = target
        .as_str()
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let shared = if target_directory.is_empty() {
        0
    } else {
        directory
            .split('/')
            .zip(target_directory.split('/'))
            .take_while(|(written, wanted)| written == wanted)
            .count()
    };
    Some(FileTarget { path, root, shared })
}

/// Why the relative specifier of a command line's file names no file
/// where a file of its path is (I-059, DIA-006's hints of TS2307): the
/// resolver takes a module by the exact case of the names its specifier
/// writes, through no symbolic link (D-139).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FileMiss {
    /// The segment `written` of the target's path is `found` on disk, in
    /// another case; `last` when it is the file's own name.
    Case {
        written: String,
        found: String,
        last: bool,
    },
    /// The segment `segment` of the target's path is a symbolic link.
    Link { segment: String },
}

/// The [`FileMiss`] of the relative `specifier` (in the port form) of the
/// command line's file `containing_file`, read from `fs`: the first of the
/// segments the specifier writes (those [`FileTarget::shared`] leaves) that
/// is a link, or that no entry of its directory names but one in another
/// case does. `None` when the target is no module path, or each segment is
/// as written (the file is missing). With it, the number of directory
/// entries it read, which its caller charges.
pub(crate) fn file_miss(
    fs: &dyn Fs,
    containing_file: &str,
    specifier: &str,
) -> (Option<FileMiss>, usize) {
    let mut read_entries = 0_usize;
    let miss = file_miss_counting(fs, containing_file, specifier, &mut read_entries);
    (miss, read_entries)
}

/// [`file_miss`], adding each directory's entries to `read_entries`.
fn file_miss_counting(
    fs: &dyn Fs,
    containing_file: &str,
    specifier: &str,
    read_entries: &mut usize,
) -> Option<FileMiss> {
    let target = file_target(containing_file, specifier)?;
    let below = target.path.get(target.root..)?;
    let segments: Vec<&str> = below.split('/').collect();
    let last = segments.len().saturating_sub(1);
    let mut directory_end = target.root;
    for (index, segment) in segments.iter().enumerate() {
        let directory = target.path.get(..directory_end)?;
        if index >= target.shared {
            let read = fs.get_accessible_entries(directory);
            *read_entries = read_entries
                .saturating_add(read.files.len())
                .saturating_add(read.directories.len());
            let names = if index == last {
                &read.files
            } else {
                &read.directories
            };
            if read
                .symlinks
                .as_ref()
                .is_some_and(|links| links.contains(*segment))
            {
                return Some(FileMiss::Link {
                    segment: (*segment).to_string(),
                });
            }
            if !names.iter().any(|name| name == segment) {
                let lower = segment.to_lowercase();
                let found = names.iter().find(|name| name.to_lowercase() == lower)?;
                return Some(FileMiss::Case {
                    written: (*segment).to_string(),
                    found: found.clone(),
                    last: index == last,
                });
            }
        }
        let separator = usize::from(index > 0);
        directory_end = directory_end
            .saturating_add(separator)
            .saturating_add(segment.len());
    }
    None
}

/// The entries of each directory the command line's resolver looked in,
/// read once per directory (a module name is case sensitive, as upstream
/// compares `ModulePath`s, on a file system that is not), so that a lookup
/// is a set read whatever the number of imports.
#[derive(Default)]
struct DirectoryFiles(RefCell<BTreeMap<String, Rc<DirectoryEntries>>>);

/// The names of one directory's files, directories and symbolic links;
/// `symlinks` is `None` where the file system does not tell.
#[derive(Default)]
struct DirectoryEntries {
    files: BTreeSet<String>,
    directories: BTreeSet<String>,
    symlinks: Option<BTreeSet<String>>,
}

impl DirectoryFiles {
    /// Whether `target` is a file of `fs` whose segments the specifier
    /// wrote (past [`FileTarget::shared`]) are its directories' and its
    /// file's names as written, none of them a symbolic link (or of a file
    /// system that does not tell): a link names a file by another path, a
    /// module of its own, and a link to a directory above it makes paths
    /// without end (`./l/a` with `l -> .`, review round 3).
    fn is_file_of_exact_name(&self, fs: &dyn Fs, target: &FileTarget) -> bool {
        let Some(below) = target.path.get(target.root..) else {
            return false;
        };
        let segments: Vec<&str> = below.split('/').collect();
        let last = segments.len().saturating_sub(1);
        // The end of the segment's directory in the path: the root, with its
        // `/`, then each segment before it.
        let mut directory_end = target.root;
        for (index, segment) in segments.iter().enumerate() {
            let Some(directory) = target.path.get(..directory_end) else {
                return false;
            };
            if index >= target.shared {
                let entries = self.entries(fs, directory);
                let names = if index == last {
                    &entries.files
                } else {
                    &entries.directories
                };
                let linked = entries
                    .symlinks
                    .as_ref()
                    .is_none_or(|links| links.contains(*segment));
                if !names.contains(*segment) || linked {
                    return false;
                }
            }
            let separator = usize::from(index > 0);
            directory_end = directory_end
                .saturating_add(separator)
                .saturating_add(segment.len());
        }
        true
    }

    /// The entries of `directory`, read once.
    fn entries(&self, fs: &dyn Fs, directory: &str) -> Rc<DirectoryEntries> {
        let cached = self
            .0
            .try_borrow()
            .ok()
            .and_then(|cache| cache.get(directory).cloned());
        cached.unwrap_or_else(|| {
            let read = fs.get_accessible_entries(directory);
            let entries = Rc::new(DirectoryEntries {
                files: read.files.into_iter().collect(),
                directories: read.directories.into_iter().collect(),
                symlinks: read.symlinks,
            });
            if let Ok(mut cache) = self.0.try_borrow_mut() {
                cache.insert(directory.to_string(), Rc::clone(&entries));
            }
            entries
        })
    }
}

/// The resolver of every program of the product (see the module
/// documentation): the pin's loader asks it about each import of each file.
pub(crate) struct SubmilliResolver {
    resolution: Rc<Resolution>,
    host: Rc<dyn ResolutionHost>,
    directories: DirectoryFiles,
    data: Rc<ResolutionData>,
    current_directory: String,
    use_case_sensitive_file_names: bool,
}

impl SubmilliResolver {
    fn new(options: &ResolverOptions, resolution: Rc<Resolution>) -> Self {
        let current_directory = options.host.get_current_directory().to_string();
        let use_case_sensitive_file_names = options.host.fs().use_case_sensitive_file_names();
        // The program's data of a resolver: its options and an empty
        // package.json cache, which this resolver never fills.
        let data = Rc::new(ResolutionData {
            compiler_options: Rc::clone(&options.compiler_options),
            typings_location: options.typings_location.clone(),
            project_name: options.project_name.clone(),
            extra_extensions: options.extra_extensions.clone(),
            package_json_info_cache: Rc::new(new_info_cache(
                &current_directory,
                use_case_sensitive_file_names,
                &options.keys,
            )),
            keys: options.keys.clone(),
        });
        Self {
            resolution,
            host: Rc::clone(&options.host),
            directories: DirectoryFiles::default(),
            data,
            current_directory,
            use_case_sensitive_file_names,
        }
    }

    /// The resolution of `specifier` from `containing_file`: its target, as
    /// the API's own resolution (no disk-layout diagnostics, ts#64638), or
    /// nothing resolved.
    fn resolved(&self, specifier: &str, containing_file: &str) -> Rc<ResolvedModule> {
        let is_file = |target: &FileTarget| {
            self.directories
                .is_file_of_exact_name(self.host.fs(), target)
        };
        let Some(target) = self.resolution.target(specifier, containing_file, is_file) else {
            return Rc::new(ResolvedModule::default());
        };
        Rc::new(ResolvedModule {
            resolved_path: tspath::to_path(
                &target,
                &self.current_directory,
                self.use_case_sensitive_file_names,
            ),
            extension: tspath::try_get_extension_from_path(&target).to_string(),
            resolved_file_name: target,
            is_custom_resolution: true,
            ..ResolvedModule::default()
        })
    }
}

impl Resolver for SubmilliResolver {
    fn resolve_module_name(
        &self,
        module_name: &str,
        containing_file: &str,
        _resolution_mode: ResolutionMode,
    ) -> (
        Option<Rc<ResolvedModule>>,
        Vec<DiagAndArgs>,
        Option<ModuleResolutionError>,
    ) {
        (
            Some(self.resolved(module_name, containing_file)),
            Vec::new(),
            None,
        )
    }

    /// No program of the product asks by directory; a module is named from
    /// its importer's file.
    fn resolve_module_name_from_directory(
        &self,
        _module_name: &str,
        _containing_directory: &str,
        _resolution_mode: ResolutionMode,
    ) -> (
        Option<Rc<ResolvedModule>>,
        Vec<DiagAndArgs>,
        Option<ModuleResolutionError>,
    ) {
        (Some(Rc::new(ResolvedModule::default())), Vec::new(), None)
    }

    fn resolve_type_reference_directive(
        &self,
        _type_reference_directive_name: &str,
        _containing_file: &str,
        _resolution_mode: ResolutionMode,
    ) -> (Rc<ResolvedTypeReferenceDirective>, Vec<DiagAndArgs>) {
        (
            Rc::new(ResolvedTypeReferenceDirective::default()),
            Vec::new(),
        )
    }

    fn get_resolution_data(&self) -> Rc<ResolutionData> {
        Rc::clone(&self.data)
    }

    /// No file of the product is in a package scope: there is no
    /// `package.json`.
    fn get_package_scope_for_path(&self, _directory: &str) -> Option<Rc<InfoCacheEntry>> {
        None
    }

    fn package_json_cache_entries(
        &self,
        _f: &mut dyn FnMut(&Path, PackageJsonCacheEntry<'_>) -> bool,
    ) {
    }

    fn resolve_package_directory(
        &self,
        _module_name: &str,
        _containing_file: &str,
        _resolution_mode: ResolutionMode,
    ) -> Option<ResolvedModule> {
        None
    }
}

// ---- the import checks ------------------------------------------------

/// Upstream's help of an import from a type-only package
/// (`populate_imports`).
fn type_only_help(module: &str) -> String {
    format!(
        "`{module}` is in this package's dependency closure — a dependency depends on it — so its types resolve, but importing from it needs `{module}` in this package's own `dependencies`"
    )
}

/// The STC0028 errors of the caller's sources (row `type-only-transitive`,
/// D-136): every module specifier of a file (`SourceFile.imports`: import
/// and export declarations, import types and calls) that is not relative
/// and names a package of `type_only` exactly, with upstream's message and
/// help, at the specifier, in the caller's order and by position in each
/// file. The pin resolves it, to the package's types; upstream's
/// `populate_imports` rejects an import, and drops an `export … from` of
/// any package without a word (I-055), which here is rejected too. A
/// type-only package resolves, so no import of it is forgiven as naming
/// prelude namespaces (row `prelude-import-noop`, D-171).
///
/// # Errors
///
/// An internal failure for a specifier's range outside its file.
pub(crate) fn type_only_imports(
    files: &Files<'_>,
    package_name: &str,
    type_only: &BTreeSet<&str>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = files.ast();
    let mut found = Vec::new();
    if type_only.is_empty() {
        return Ok(found);
    }
    for root in files.roots() {
        for specifier in source_file_imports(ast, root).iter() {
            let module = literal_text(&specifier.text(ast));
            // A relative specifier names a module of the package, never a
            // package (upstream's `populate_relative_import`).
            if is_relative_specifier(&module) || !type_only.contains(module.as_str()) {
                continue;
            }
            found.push(
                Diagnostic::stc(
                    Stc::TypeOnlyPackageImport,
                    specifier_span(files, root, specifier)?,
                    format!("package `{module}` is not a dependency of `{package_name}`"),
                )
                .with_note(type_only_help(&module)),
            );
        }
    }
    Ok(found)
}

/// The contract's span of the specifier `node` of `root`, from its token.
fn specifier_span(
    files: &Files<'_>,
    root: Node,
    node: Node,
) -> Result<submilli_front_end::Span, CompilerFailure> {
    let ast = files.ast();
    files.span(
        root,
        get_token_pos_of_node(ast, node, root, false),
        node.end(ast),
    )
}

/// One edge of the module graph: the imported module, and the specifier
/// (to locate a cycle).
struct Edge<'t> {
    target: &'t ModulePath,
    specifier: Node,
}

/// The STC0029 error of the first circular import of a package (row
/// `import-cycles`, D-137), found as upstream's `import_graph::topo_order`
/// finds it: the edges are the relative specifiers of each module's
/// top-level import and export declarations, in order; the modules are
/// visited in the order of their names, depth first; the first edge to a
/// module still being visited closes the cycle, listed from that module.
/// As upstream, no cycle is looked for when a relative specifier names no
/// module of the package (the pin reports TS2307 there). The error is at
/// the specifier that closes the cycle. The walk keeps its own stack: a
/// chain of modules is as long as the package.
///
/// # Errors
///
/// An internal failure for a specifier's range outside its file.
pub(crate) fn cycle(
    files: &Files<'_>,
    table: &ModuleTable,
) -> Result<Option<Diagnostic>, CompilerFailure> {
    let ast = files.ast();
    let mut graph: BTreeMap<&ModulePath, (Node, Vec<Edge<'_>>)> = BTreeMap::new();
    for root in files.roots() {
        let file_name = FileLike::Source(root).file_name(ast);
        let Some(module) = table.module(file_name) else {
            continue;
        };
        let mut edges = Vec::new();
        for specifier in top_level_specifiers(ast, root) {
            let text = literal_text(&specifier.text(ast));
            if !is_relative_specifier(&text) {
                continue;
            }
            let target = table
                .resolve(file_name, &text)
                .and_then(|path| table.module(path));
            let Some(target) = target else {
                return Ok(None);
            };
            edges.push(Edge { target, specifier });
        }
        graph.entry(module).or_insert((root, edges));
    }
    let Some((closing, names)) = first_cycle(&graph) else {
        return Ok(None);
    };
    let (root, specifier) = closing;
    Ok(Some(
        Diagnostic::stc(
            Stc::CircularImport,
            specifier_span(files, root, specifier)?,
            format!("circular import: {}", names.join(" -> ")),
        )
        .with_note(
            "break the cycle by inlining one import or extracting shared declarations into a third module",
        ),
    ))
}

/// The module specifiers of `root`'s top-level import and export
/// declarations that are string literals, in order.
fn top_level_specifiers(ast: &Ast, root: Node) -> Vec<Node> {
    root.statements(ast)
        .iter()
        .filter(|statement| {
            matches!(
                statement.kind(ast),
                SyntaxKind::ImportDeclaration | SyntaxKind::ExportDeclaration
            )
        })
        .map(|statement| statement.module_specifier(ast))
        .filter(|specifier| specifier.is_some() && specifier.kind(ast) == SyntaxKind::StringLiteral)
        .collect()
}

/// Where a module of the walk is (upstream's `Mark`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Visiting,
    Done,
}

/// The first cycle of `graph` in upstream's order (see [`cycle`]): the
/// edge that closes it (its importer's file and specifier) and the names of
/// its modules, the first repeated at the end.
fn first_cycle<'t>(
    graph: &BTreeMap<&'t ModulePath, (Node, Vec<Edge<'t>>)>,
) -> Option<((Node, Node), Vec<&'t str>)> {
    let mut marks: BTreeMap<&ModulePath, Mark> = BTreeMap::new();
    // The modules being visited, each with the index of its next edge.
    let mut stack: Vec<(&ModulePath, usize)> = Vec::new();
    for &start in graph.keys() {
        if marks.contains_key(start) {
            continue;
        }
        marks.insert(start, Mark::Visiting);
        stack.push((start, 0));
        while let Some((module, next)) = stack.last_mut() {
            // A module of no file has no edges (upstream's `visit` of a
            // module without any).
            let Some((root, edges)) = graph.get(*module) else {
                marks.insert(*module, Mark::Done);
                stack.pop();
                continue;
            };
            let Some(edge) = edges.get(*next) else {
                marks.insert(*module, Mark::Done);
                stack.pop();
                continue;
            };
            *next = next.saturating_add(1);
            match marks.get(edge.target) {
                Some(Mark::Done) => {}
                Some(Mark::Visiting) => {
                    let from = stack
                        .iter()
                        .position(|(visiting, _)| *visiting == edge.target)
                        .unwrap_or(0);
                    let mut names: Vec<&str> = stack
                        .iter()
                        .skip(from)
                        .map(|(visiting, _)| visiting.as_str())
                        .collect();
                    names.push(edge.target.as_str());
                    return Some(((*root, edge.specifier), names));
                }
                None => {
                    marks.insert(edge.target, Mark::Visiting);
                    stack.push((edge.target, 0));
                }
            }
        }
    }
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<String> {
        let modules: Vec<ModulePath> = names.iter().map(|name| ModulePath::from(*name)).collect();
        let table = ModuleTable::package(&modules);
        modules
            .iter()
            .map(|module| table.path(module).unwrap().to_string())
            .collect()
    }

    #[test]
    fn a_name_the_program_reads_as_written_is_its_own_path() {
        assert_eq!(
            paths(&["lib", "internal/math", "a.d/b", "data.json", "x.D"]),
            [
                "/lib.ts",
                "/internal/math.ts",
                "/a.d/b.ts",
                "/data.json.ts",
                "/x.D.ts"
            ]
        );
        let deepest = vec!["d"; MAX_MODULE_SEGMENTS].join("/");
        assert_eq!(paths(&[&deepest]), [format!("/{deepest}.ts")]);
        let longest = "n".repeat(MAX_PLAIN_NAME_BYTES);
        assert_eq!(paths(&[&longest]), [format!("/{longest}.ts")]);
        assert_eq!(paths(&["a\u{FDD0}b"]), ["/a\u{FDD0}\u{FDD0}b.ts"]);
    }

    #[test]
    fn the_paths_come_in_the_modules_order() {
        let modules: Vec<ModulePath> = ["lib", "types.d", "lib", "a"]
            .iter()
            .map(|name| ModulePath::from(*name))
            .collect();
        let (table, paths) = ModuleTable::package_with_paths(&modules);
        assert_eq!(
            paths,
            ["/lib.ts", "/__submilli_modules/1.ts", "/lib.ts", "/a.ts"]
        );
        for (module, path) in modules.iter().zip(&paths) {
            assert_eq!(table.path(module), Some(path.as_str()));
        }
    }

    #[test]
    fn any_other_name_is_encoded_by_its_position() {
        let deeper = format!("{}/m", vec!["d"; MAX_MODULE_SEGMENTS].join("/"));
        let longer = "n".repeat(MAX_PLAIN_NAME_BYTES + 1);
        let names = [
            "lib",
            "",
            "/lib",
            "lib/",
            "a//b",
            "./lib",
            "../lib",
            "a/../b",
            "a\\b",
            "c:lib",
            "types.d",
            "x/types.d",
            "x.d.css",
            "__submilli_modules/0",
            "__SUBMILLI_x",
            deeper.as_str(),
            longer.as_str(),
        ];
        let found = paths(&names);
        assert_eq!(found[0], "/lib.ts");
        for (index, path) in found.iter().enumerate().skip(1) {
            assert_eq!(*path, format!("/__submilli_modules/{index}.ts"), "{index}");
        }
    }

    #[test]
    fn the_tree_resolves_as_resolve_relative_does() {
        // Every module and specifier of a small alphabet, against upstream's
        // `resolve_relative` and a lookup of its result.
        let names = [
            "", "a", "b", "a/b", "a/b/c", "a/", "a//b", "b.ts", "a/.ts", ".ts", "c.subm", "x/y",
            "lib", "a/b.d",
        ];
        let modules: Vec<ModulePath> = names.iter().map(|name| ModulePath::from(*name)).collect();
        let table = ModuleTable::package(&modules);
        let segments = [
            "", ".", "..", "a", "b", "b.ts", "c.subm", ".ts", "x", "y", "lib", "z",
        ];
        let mut specifiers = Vec::new();
        for first in [".", ".."] {
            for one in segments {
                specifiers.push(format!("{first}/{one}"));
                for two in segments {
                    specifiers.push(format!("{first}/{one}/{two}"));
                    for three in ["", "..", "a", "b.ts", "c"] {
                        specifiers.push(format!("{first}/{one}/{two}/{three}"));
                    }
                }
            }
        }
        let mut resolved = 0;
        for importer in &modules {
            let file = table.path(importer).unwrap();
            for specifier in &specifiers {
                let expected = importer
                    .resolve_relative(specifier)
                    .ok()
                    .and_then(|target| table.path(&target));
                assert_eq!(
                    table.resolve(file, specifier),
                    expected,
                    "{importer:?} {specifier}"
                );
                resolved += usize::from(expected.is_some());
            }
        }
        assert!(resolved > 1_000, "{resolved}");
    }

    #[test]
    fn a_relative_specifier_of_a_deep_importer_resolves_in_linear_time() {
        // A module 100,000 segments deep importing 20,000 names: no step
        // copies the importer's path.
        let deep = ModulePath::from(format!("{}/m", vec!["d"; 100_000].join("/")));
        let sibling = ModulePath::from(format!("{}/s", vec!["d"; 100_000].join("/")));
        let table = ModuleTable::package([&deep, &sibling]);
        let file = table.path(&deep).unwrap().to_string();
        let started = std::time::Instant::now();
        for index in 0..20_000 {
            assert_eq!(table.resolve(&file, &format!("./x{index}")), None);
        }
        assert_eq!(table.resolve(&file, "./s"), table.path(&sibling));
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_later_name_that_folds_into_an_earlier_one_is_encoded() {
        // The pin's fold: each character lowered on its own, U+0130 kept.
        assert_eq!(
            paths(&["a", "A", "a\u{3A3}", "a\u{3C3}", "\u{130}", "i\u{307}"]),
            [
                "/a.ts",
                "/__submilli_modules/1.ts",
                "/a\u{3A3}.ts",
                "/__submilli_modules/3.ts",
                "/\u{130}.ts",
                "/i\u{307}.ts"
            ]
        );
    }

    #[test]
    fn a_relative_specifier_resolves_by_module_path() {
        let modules: Vec<ModulePath> = ["lib", "util", "a/b", "a/c", "types.d"]
            .iter()
            .map(|name| ModulePath::from(*name))
            .collect();
        let table = ModuleTable::package(&modules);
        let lib = table.path(&modules[0]).unwrap().to_string();
        let nested = table.path(&modules[2]).unwrap().to_string();
        let (lib, nested) = (lib.as_str(), nested.as_str());
        let cases: [(&str, &str, Option<&str>); 17] = [
            (lib, "./util", Some("/util.ts")),
            (lib, "./util.ts", Some("/util.ts")),
            (lib, "./util.subm", Some("/util.ts")),
            (lib, "./util/", Some("/util.ts")),
            (lib, ".//util", Some("/util.ts")),
            (lib, "./x/../util", Some("/util.ts")),
            (lib, "./a/b", Some("/a/b.ts")),
            (lib, "./types.d", Some("/__submilli_modules/4.ts")),
            (nested, "./c", Some("/a/c.ts")),
            (nested, "../util", Some("/util.ts")),
            (nested, "../../util", None),
            (lib, "../util", None),
            (lib, "./util.js", None),
            (lib, "./UTIL", None),
            (lib, "./a", None),
            (lib, "./missing", None),
            ("/script.ts", "./util", None),
        ];
        for (from, specifier, expected) in cases {
            assert_eq!(
                table.resolve(from, specifier),
                expected,
                "{from} {specifier}"
            );
        }
    }

    #[test]
    fn a_command_line_file_is_the_module_of_its_path() {
        // (importer, specifier, target path, root length, shared segments)
        let cases: [(&str, &str, Option<(&str, usize, usize)>); 23] = [
            ("/w/a.ts", "./sub/b", Some(("/w/sub/b.ts", 1, 1))),
            ("/w/sub/b.ts", "../a.ts", Some(("/w/a.ts", 1, 1))),
            ("/w/sub/b.ts", "../a.subm", Some(("/w/a.ts", 1, 1))),
            ("/w/sub/b.ts", "./c", Some(("/w/sub/c.ts", 1, 2))),
            ("/w/a.ts", "./d.json", Some(("/w/d.json.ts", 1, 1))),
            ("/w/c.cts", "./b", Some(("/w/b.ts", 1, 1))),
            ("/w/a.ts", "../v/b", Some(("/v/b.ts", 1, 0))),
            ("c:/w/a.ts", "../x", Some(("c:/x.ts", 3, 0))),
            ("/w/a.ts", "../../x", None),
            ("/w/a.ts", "../", None),
            ("submilli:///declarations/a.d.ts", "./b", None),
            // Declaration files are no Submilli sources (D-139).
            ("/w/a.ts", "./c.d", None),
            ("/w/a.ts", "./c.d.ts", None),
            ("/w/a.ts", "./k.d.mts", None),
            ("/w/a.ts", "./x.d.css", None),
            // The program reads `\` as `/`: another file.
            ("/w/a.ts", "./a\\b", None),
            ("/w/a.ts", "./A", Some(("/w/A.ts", 1, 1))),
            // The target's file is the specifier's, even where its name is
            // the importer's directory (review round 2).
            ("/w/a.ts", "../w", Some(("/w.ts", 1, 0))),
            ("/p/w/a.ts", "./", Some(("/p/w.ts", 1, 1))),
            ("/p/w/a.ts", "../w/x", Some(("/p/w/x.ts", 1, 2))),
            ("/w/a.ts", "./a.D", Some(("/w/a.D.ts", 1, 1))),
            // A path is no literal text: U+10FFFE stays as it is.
            (
                "/x\u{10FFFE}/a.ts",
                "./b",
                Some(("/x\u{10FFFE}/b.ts", 1, 1)),
            ),
            (
                "/w/\u{FDD0}\u{FDD0}/a.ts",
                "./\u{FDD0}\u{FDD0}",
                Some(("/w/\u{FDD0}\u{FDD0}/\u{FDD0}\u{FDD0}.ts", 1, 2)),
            ),
        ];
        for (from, specifier, expected) in cases {
            let expected = expected.map(|(path, root, shared)| FileTarget {
                path: path.to_string(),
                root,
                shared,
            });
            assert_eq!(
                file_target(from, &specifier),
                expected,
                "{from} {specifier}"
            );
        }
    }

    #[test]
    fn a_relative_miss_reads_only_the_segments_the_specifier_wrote() {
        let fs = crate::memory_fs::MemoryFs::new([
            ("/w/a.ts".to_string(), String::new()),
            ("/w/x.ts".to_string(), String::new()),
        ]);
        // The importer's directory `W` is `w` on disk, but the specifier
        // `./x` wrote no directory: the shared segment is not read.
        assert_eq!(file_miss(&fs, "/W/a.ts", "./x").0, None);
        // `../w/X` wrote `w` and `X.ts`: both are read, `X.ts` is `x.ts`.
        assert_eq!(
            file_miss(&fs, "/W/a.ts", "../w/X"),
            (
                Some(FileMiss::Case {
                    written: "X.ts".to_string(),
                    found: "x.ts".to_string(),
                    last: true,
                }),
                3
            )
        );
        // `../W/x` names the importer's own directory as it is written there.
        assert_eq!(file_miss(&fs, "/W/a.ts", "../W/x").0, None);
        // From `w/a.ts`, `../W/x` wrote the directory in another case.
        assert_eq!(
            file_miss(&fs, "/w/a.ts", "../W/x").0,
            Some(FileMiss::Case {
                written: "W".to_string(),
                found: "w".to_string(),
                last: false,
            })
        );
        // Each segment as written, the file missing: no miss to explain.
        assert_eq!(file_miss(&fs, "/w/a.ts", "./nope").0, None);
    }

    #[test]
    fn a_command_line_module_is_its_file_by_the_exact_case_of_its_names() {
        let fs = crate::memory_fs::MemoryFs::new([
            ("/w/a.ts".to_string(), String::new()),
            ("/w/B.ts".to_string(), String::new()),
            ("/w/Sub/c.ts".to_string(), String::new()),
            ("/top.ts".to_string(), String::new()),
        ]);
        let target = |path: &str, shared: usize| FileTarget {
            path: path.to_string(),
            root: 1,
            shared,
        };
        let directories = DirectoryFiles::default();
        for _ in 0..2 {
            assert!(directories.is_file_of_exact_name(&fs, &target("/w/a.ts", 1)));
            assert!(directories.is_file_of_exact_name(&fs, &target("/w/B.ts", 1)));
            assert!(directories.is_file_of_exact_name(&fs, &target("/top.ts", 0)));
            assert!(directories.is_file_of_exact_name(&fs, &target("/w/Sub/c.ts", 1)));
            assert!(directories.is_file_of_exact_name(&fs, &target("/w/Sub/c.ts", 0)));
            assert!(!directories.is_file_of_exact_name(&fs, &target("/w/b.ts", 1)));
            assert!(!directories.is_file_of_exact_name(&fs, &target("/w", 0)));
            assert!(!directories.is_file_of_exact_name(&fs, &target("/w/c.ts", 1)));
            assert!(!directories.is_file_of_exact_name(&fs, &target("/w/Sub", 1)));
            // A directory the specifier wrote in another case.
            assert!(!directories.is_file_of_exact_name(&fs, &target("/w/sub/c.ts", 1)));
            assert!(!directories.is_file_of_exact_name(&fs, &target("/W/a.ts", 0)));
        }
        assert_eq!(directories.0.borrow().len(), 3);
    }
}
