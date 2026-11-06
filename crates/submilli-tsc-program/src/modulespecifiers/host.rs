//! The Go `*compiler.Program` methods that implement
//! `ModuleSpecifierGenerationHost` (compiler/program.go).

use crate::prelude::*;

use super::packagejson::{InfoCacheEntry, PackageJson};
use super::symlinks::KnownSymlinks;
use super::tspath;
use super::types::ModuleSpecifierGenerationHost;
use std::rc::Rc;
use submilli_tsc_core::hashing::{KeyedHashMap, KeyedState};

/// A program as a `ModuleSpecifierGenerationHost`. It is a value of its own
/// because a host and the frontend's `Program` answer one question differently
/// under one name: `get_current_directory` is the host's directory here and the
/// base directory there.
#[derive(Clone, Copy)]
pub struct ProgramHost<'a> {
    program: &'a Program,
}

impl<'a> ProgramHost<'a> {
    #[must_use]
    pub fn new(program: &'a Program) -> Self {
        ProgramHost { program }
    }
}

/// The copies of the package.json files that module specifier generation found
/// in the frontend resolver's cache (`frontend_package_json_entry`), by the
/// `Path` of the package.json. That cache keeps the first entry of each path,
/// so a copy stays valid. The program holds this cache and frees it. The
/// table hashes under the program's keys (D-080).
pub(crate) struct PackageJsonCopies {
    copies: RefCell<KeyedHashMap<tspath::Path, Rc<PackageJson>>>,
}

impl PackageJsonCopies {
    /// An empty table under `keys`.
    pub(crate) fn new(keys: &KeyedState) -> Self {
        PackageJsonCopies {
            copies: RefCell::new(keys.hash_map()),
        }
    }

    /// The copy of `package_json` for `key`: the stored one, or a new one,
    /// which is then stored.
    fn copy_of(
        &self,
        key: tspath::Path,
        package_json: &crate::frontend::packagejson::PackageJson,
    ) -> Rc<PackageJson> {
        // A lent table keeps nothing; the copy is the same.
        self.copies
            .write(|copies| {
                Rc::clone(
                    copies
                        .entry(key.clone())
                        .or_insert_with(|| Rc::new(PackageJson::of_frontend(package_json))),
                )
            })
            .unwrap_or_else(|| Rc::new(PackageJson::of_frontend(package_json)))
    }
}

/// The typings location of a program (Go `p.opts.TypingsLocation`).
// PORT: only a language server program with type acquisition has one (Go
// project/project.go:391); Go gives "" for any other program.
const TYPINGS_LOCATION: &str = "";

/// The module specifier form of `entry`, a package.json entry of the
/// frontend resolver.
fn frontend_package_json_entry(
    program: &Program,
    entry: &crate::frontend::packagejson::InfoCacheEntry,
) -> Rc<InfoCacheEntry> {
    let contents = entry.contents.as_ref().map(|package_json| {
        let key = tspath::to_path(
            &tspath::combine_paths(&entry.package_directory, &["package.json"]),
            crate::program::get_current_directory(program),
            crate::program::use_case_sensitive_file_names(program),
        );
        program.package_json_copies.copy_of(key, package_json)
    });
    Rc::new(InfoCacheEntry {
        package_directory: entry.package_directory.clone(),
        directory_exists: entry.directory_exists,
        contents,
    })
}

impl ModuleSpecifierGenerationHost for ProgramHost<'_> {
    // Go: compiler/program.go:2343 GetSymlinkCache
    fn get_symlink_cache(&self) -> Option<Rc<KnownSymlinks>> {
        Some(self.program.get_symlink_cache())
    }

    // Go: compiler/program.go:164 GetGlobalTypingsCacheLocation
    fn get_global_typings_cache_location(&self) -> String {
        TYPINGS_LOCATION.to_string()
    }

    fn use_case_sensitive_file_names(&self) -> bool {
        crate::program::use_case_sensitive_file_names(self.program)
    }

    fn get_current_directory(&self) -> String {
        crate::program::get_current_directory(self.program).to_string()
    }

    // Go: compiler/program.go:199 GetRedirectTargets
    fn get_redirect_targets(&self, path: &tspath::Path) -> Vec<String> {
        self.program.get_redirect_targets(path)
    }

    fn file_exists(&self, path: &str) -> bool {
        self.program.file_exists(path)
    }

    // Go: compiler/program.go:169 GetNearestAncestorDirectoryWithPackageJson
    fn get_nearest_ancestor_directory_with_package_json(&self, dirname: &str) -> String {
        self.program
            .get_nearest_ancestor_directory_with_package_json(dirname)
    }

    // Go: compiler/program.go:178 GetPackageJsonInfo
    fn get_package_json_info(&self, pkg_json_path: &str) -> Option<Rc<InfoCacheEntry>> {
        self.program
            .get_package_json_info(pkg_json_path)
            .map(|entry| frontend_package_json_entry(self.program, &entry))
    }

    fn get_default_resolution_mode_for_file(&self, _ast: &Ast, file: Node) -> ResolutionMode {
        crate::program::get_default_resolution_mode_for_file(self.program, file)
    }

    fn fail(&self, message: &'static str) {
        self.program.ast().fail(message);
    }

    fn keys(&self) -> KeyedState {
        self.program.ast().keys().clone()
    }

    fn get_resolved_module_from_module_specifier(
        &self,
        _ast: &Ast,
        file: Node,
        module_specifier: Node,
    ) -> Option<ResolvedModule> {
        crate::program::get_resolved_module_from_module_specifier(
            self.program,
            file,
            module_specifier,
        )
    }

    fn get_mode_for_usage_location(
        &self,
        _ast: &Ast,
        file: Node,
        module_specifier: Node,
    ) -> ResolutionMode {
        crate::program::get_mode_for_usage_location(self.program, file, module_specifier)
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
    use super::*;

    // specstat1 skeptic: Go getPackageJsonInfo gives the cached entry the
    // caller's directory (packagejson/cache.go:158 WithPackageDirectory).
    // Two spellings of one directory have one cache key: here a trailing
    // separator, on a case-insensitive file system also another case.
    #[test]
    fn a_package_json_lookup_keeps_the_spelling_of_its_directory() {
        let dir = std::env::temp_dir().join(format!(
            "submilli-tsc-package-directory-spelling-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in [
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"types":[]},"files":["index.ts"]}"#,
            ),
            ("index.ts", "export const x = 1;\n"),
            ("node_modules/pkg/package.json", r#"{"name":"pkg"}"#),
        ] {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let dir = dir.to_string_lossy().replace('\\', "/");
        let program = crate::program::load_input(
            crate::frontend::compiler::test_config::input_of(&format!("{dir}/tsconfig.json"))
                .unwrap(),
        )
        .unwrap_or_else(|e| panic!("cannot load {dir}: {e}"));
        let pkg = format!("{dir}/node_modules/pkg");
        let host = ProgramHost::new(&program);
        let with_separator =
            host.get_nearest_ancestor_directory_with_package_json(&format!("{pkg}/"));
        let info = host
            .get_package_json_info(&format!("{pkg}/package.json"))
            .map(|entry| entry.package_directory.clone());
        let without_separator = host.get_nearest_ancestor_directory_with_package_json(&pkg);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(with_separator, format!("{pkg}/"));
        assert_eq!(info, Some(pkg.clone()));
        assert_eq!(without_separator, pkg);
    }

    // pkgimp1 (editfuzz5 PKG): Go's program finds package.json files with
    // its resolver (compiler/program.go:147-163), whose cache holds the
    // reads of the program load and which reads the program host's file
    // system: in the language server, the snapshot with the open files.
    // The port read the OS file system, so an "imports" map removed in the
    // editor still gave `#m/...` specifiers. Here the program load reads
    // the package.json, which then changes on disk: the program keeps the
    // read of the load, as Go does.
    #[test]
    fn a_lookup_reads_the_package_json_of_the_program() {
        let dir = std::env::temp_dir().join(format!(
            "submilli-tsc-package-json-program-read-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in [
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"module":"preserve","types":[]},"files":["src/a.ts"]}"#,
            ),
            (
                "package.json",
                r##"{"name":"imp","imports":{"#m/*":"./src/*.ts"}}"##,
            ),
            ("src/a.ts", "export const a = 1;\n"),
        ] {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let dir = dir.to_string_lossy().replace('\\', "/");
        let program = crate::program::load_input(
            crate::frontend::compiler::test_config::input_of(&format!("{dir}/tsconfig.json"))
                .unwrap(),
        )
        .unwrap_or_else(|e| panic!("cannot load {dir}: {e}"));
        std::fs::write(format!("{dir}/package.json"), r#"{"name":"imp"}"#).unwrap();
        let package_json = format!("{dir}/package.json");
        let has_imports = |entry: Option<Rc<InfoCacheEntry>>| {
            entry
                .and_then(|entry| entry.contents.clone())
                .map(|contents| contents.fields.imports.is_present())
        };
        let host = ProgramHost::new(&program);
        let found = (
            host.get_nearest_ancestor_directory_with_package_json(&format!("{dir}/src")),
            has_imports(host.get_package_json_info(&package_json)),
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found, (dir, Some(true)));
    }
}
