//! The check of the command line (`submilli-tsc check`, a product path):
//! one program of the given files, checked in `submilli` mode with the
//! runtime's declarations, as the API checks a script (INT-011, D-129).
//!
//! What it shares with the API (`compile`, `front_end`): `submilli` mode's
//! options (`front_end::submilli_options`); the global scope rendered from
//! the runtime's prelude, host and standard-library declarations, checked
//! against the type limits first (`global_scope::RuntimeDeclarations`,
//! `typechecker::infer::check_declaration_types`), whose files the program
//! reads from memory under `global_scope::LIBRARY_DIRECTORY`; the pin's
//! diagnostics through the per-program boundary; and, when no file has a
//! syntactic diagnostic, the names only the checker may use (STC0027,
//! `unavailable`), the members of a namespace import read as values
//! (STC0030), the exports of a forgiven prelude import (STC0033) and the
//! imports named as the prelude's namespaces, values or types (STC0034,
//! STC0035, `bindings`); the profile hooks of `submilli` mode (the
//! checker's `profile`); and Submilli's module resolution (`modules`, I-053): a
//! relative import names a module by `ModulePath`, a bare one a package of
//! the runtime's declarations, and nothing else is read (no `node_modules`,
//! no JSON, no other extension, no directory index). What is its own: the
//! program's files are the file system's (the roots the caller names and
//! the `.ts` files they import, each the module of its path), and every one
//! of them is checked for STC0027, STC0030 and STC0033 to STC0035, as the pin checks every one
//! of them, unless a program diagnostic made the pin skip its semantic
//! phase. Its files are modules that import each other, as a package's
//! modules do, so a script's rules (STC0031, STC0032) are not its (D-149).
//! The
//! lowering is not run: `check` is a type check, and until INT-006 the
//! lowering rejects most constructs (STC0025, `lowering`; I-052).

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

use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::SystemTime;

use submilli_tsc_core::failure::{CompilerFailure, CompilerStage};
use submilli_tsc_core::hashing::KeyedState;

use crate::boundary::{self, FailureLocation, ProgramFailure};
use crate::frontend::compiler::{ProgramInput, ProgramOptions, new_cached_fs_compiler_host};
use crate::frontend::diagnosticwriter::{
    FileLike, get_ecma_line_and_utf16_character_of_file_position,
};
use crate::frontend::tspath::{
    get_directory_path, get_normalized_absolute_path,
    resolve_path_without_trailing_directory_separator,
};
use crate::frontend::vfs::{Entries, FileInfo, Fs, FsError};
use crate::global_scope::{GlobalScope, LIBRARY_DIRECTORY, RuntimeDeclarations};
use crate::memory_fs::MemoryFs;
use crate::modules::{Modules, Resolution};
use crate::prelude::CompilerOptions;
use crate::prelude::{Diagnostic, Node};
use crate::program::{self, Program};
use submilli_tsc_core::budget::Budget;
use submilli_tsc_core::options::Profile;

/// The scheme of the library's paths: no path of the file system has it.
const LIBRARY_SCHEME: &str = "submilli:";

/// One error of a Submilli rule (`docs/diagnostics.md`), located in its
/// file as the program has it: STC0027, a reference to a name only the
/// checker may use, STC0030, a namespace import's member read as a value,
/// STC0033, an export of a name a forgiven prelude import binds, STC0034,
/// a namespace import named as a prelude namespace, or STC0035, an import
/// named as a prelude value or type (`bindings`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StcError {
    pub code: &'static str,
    pub location: FailureLocation,
    pub message: String,
    pub help: Vec<String>,
}

/// Checks the program of `paths` (relative to `current_directory` or
/// absolute) on `fs` and gives `render` its diagnostics, sorted and
/// deduplicated, and then its STC0027, STC0030 and STC0033 to STC0035 errors, by file name, as
/// the pin sorts its diagnostics, and by position in each. The host's file system caches hash under
/// `host_keys` (D-080).
///
/// A program that holds a file the program reads as a declaration file
/// (`g.d.ts`, however its root is spelled, or one a `/// <reference path>`
/// names) is not checked: `Ok(Err(..))` names the first such file. No
/// Submilli source is one, and one would declare globals and ambient
/// modules the runtime lacks (D-139, D-142).
///
/// # Errors
///
/// The program's one failure, or the failure of the runtime's declarations
/// (which the facade's tests rule out).
pub fn check<R>(
    paths: Vec<String>,
    current_directory: &str,
    fs: Rc<dyn Fs>,
    host_keys: &KeyedState,
    render: impl FnOnce(&Program, &[Diagnostic], &[StcError]) -> R,
) -> Result<Result<R, RefusedDeclarationFile>, ProgramFailure> {
    check_with_budget(
        paths,
        current_directory,
        fs,
        host_keys,
        Budget::new(),
        render,
    )
}

/// [`check`] with `budget`, whose limits may be lower than the product's.
///
/// # Errors
///
/// As [`check`]'s.
pub(crate) fn check_with_budget<R>(
    paths: Vec<String>,
    current_directory: &str,
    fs: Rc<dyn Fs>,
    host_keys: &KeyedState,
    budget: Budget,
    render: impl FnOnce(&Program, &[Diagnostic], &[StcError]) -> R,
) -> Result<Result<R, RefusedDeclarationFile>, ProgramFailure> {
    let runtime = RuntimeDeclarations::read().map_err(unlocated)?;
    let scope = runtime_scope(&runtime).map_err(unlocated)?;
    let roots: BTreeSet<String> = paths
        .iter()
        .map(|path| get_normalized_absolute_path(path, current_directory))
        .collect();
    let options = program_options(paths, current_directory, fs, &scope, host_keys);
    // The refusal comes before the check, which a declaration file is not
    // given (review round 4).
    let program = boundary::load_program_with_budget(options, budget)?;
    if let Some(file) = declaration_file(&program, &roots) {
        return Ok(Err(file));
    }
    let checked = boundary::check_loaded_with_checker(&program, |program, pool, diagnostics| {
        let ast = program.ast();
        let files: Vec<Node> = caller_files(program);
        let mut errors = if semantic_phase_skipped(program, &files) {
            Vec::new()
        } else {
            let crate::bindings::NamespaceFindings {
                members: namespaces,
                shadows,
                collisions,
            } = crate::bindings::namespace_members(pool, ast, &files, scope.submilli_scope());
            // Each file is the module of its path below its root (D-139).
            let exports: Vec<_> = files
                .iter()
                .flat_map(|file| {
                    let file_name = FileLike::Source(*file).file_name(ast);
                    let module = file_module(file_name);
                    crate::bindings::forgiven_exports(ast, *file, module, scope.submilli_scope())
                })
                .collect();
            crate::unavailable::find(program, pool, files, &scope)
                .into_iter()
                .map(|reference| {
                    located(
                        program,
                        STC_UNAVAILABLE,
                        Range {
                            root: reference.root,
                            start: reference.start,
                            end: reference.end,
                        },
                        reference.message(),
                        crate::unavailable::help(),
                    )
                })
                .chain(
                    namespaces
                        .into_iter()
                        .map(|finding| (STC_NAMESPACE_MEMBER, finding))
                        .chain(
                            exports
                                .into_iter()
                                .map(|finding| (STC_FORGIVEN_EXPORT, finding)),
                        )
                        .chain(
                            shadows
                                .into_iter()
                                .map(|finding| (STC_PRELUDE_SHADOW, finding)),
                        )
                        .chain(
                            collisions
                                .into_iter()
                                .map(|finding| (STC_PRELUDE_COLLISION, finding)),
                        )
                        .map(|(code, finding)| {
                            located(
                                program,
                                code,
                                Range {
                                    root: finding.root,
                                    start: finding.start,
                                    end: finding.end,
                                },
                                finding.message,
                                finding.help,
                            )
                        }),
                )
                .collect::<Result<Vec<StcError>, CompilerFailure>>()?
        };
        // By file name, as the pin sorts its diagnostics, then by position.
        errors.sort_by(|one, other| {
            (&one.location.file_name, one.location.start)
                .cmp(&(&other.location.file_name, other.location.start))
        });
        Ok(Ok(render(program, diagnostics, &errors)))
    })?;
    checked.map_err(unlocated)
}

/// The program's files but the library's, in the program's order.
fn caller_files(program: &Program) -> Vec<Node> {
    let ast = program.ast();
    program::source_files(program)
        .into_iter()
        .filter(|file| !is_library_file(FileLike::Source(*file).file_name(ast)))
        .collect()
}

/// The first of the program's files (but the library's) that the program
/// reads as a declaration file, whether it is one of the `roots` (the
/// command line's paths as the program names them), and the first
/// `/// <reference path>` of another file that names it, if one does.
fn declaration_file(program: &Program, roots: &BTreeSet<String>) -> Option<RefusedDeclarationFile> {
    let ast = program.ast();
    let files = caller_files(program);
    let declaration = files
        .iter()
        .copied()
        .find(|file| crate::ast::source_file_info(ast, *file).is_declaration_file)?;
    let file_name = FileLike::Source(declaration).file_name(ast).to_string();
    let referenced_by = files.iter().find_map(|file| {
        let referencing = FileLike::Source(*file);
        let directory = get_directory_path(referencing.file_name(ast));
        crate::ast::source_file_info(ast, *file)
            .referenced_files
            .iter()
            .find(|reference| {
                resolve_path_without_trailing_directory_separator(
                    &directory,
                    &[reference.file_name.as_str()],
                ) == file_name
            })
            .map(|reference| {
                let (line, column) = get_ecma_line_and_utf16_character_of_file_position(
                    ast,
                    &referencing,
                    reference.range.pos(),
                );
                Reference {
                    file_name: referencing.file_name(ast).to_string(),
                    line,
                    column,
                }
            })
    });
    Some(RefusedDeclarationFile {
        root: roots.contains(&file_name),
        file_name,
        referenced_by,
    })
}

/// Whether the pin's `GetDiagnosticsOfAnyProgram` skipped its semantic
/// phase for a syntactic diagnostic of `files` or a program diagnostic (a
/// root it cannot read, a file of another extension, two roots of one
/// path), where STC0027, a query of the checker, is not reported either. A
/// global diagnostic does not skip it here, as the API reports STC0027
/// beside the pin's global diagnostics (`front_end::check`).
fn semantic_phase_skipped(program: &Program, files: &[Node]) -> bool {
    files
        .iter()
        .any(|file| !program::get_syntactic_diagnostics(program, *file).is_empty())
        || !program::get_program_diagnostics(program).is_empty()
}

/// The global scope of the runtime's declarations, as the API's `compile`
/// entry points infer with it.
fn runtime_scope(runtime: &RuntimeDeclarations) -> Result<GlobalScope<'_>, CompilerFailure> {
    let packages = runtime.packages();
    crate::typechecker::infer::check_declaration_types(packages.iter().copied())?;
    GlobalScope::new(&packages, &[])
}

/// The options of the command line's program of `paths`: `submilli` mode's
/// options, the rendered files of `scope` as its library, and `fs` for
/// every other path.
pub(crate) fn program_options(
    paths: Vec<String>,
    current_directory: &str,
    fs: Rc<dyn Fs>,
    scope: &GlobalScope<'_>,
    host_keys: &KeyedState,
) -> ProgramOptions {
    let library = MemoryFs::new(scope.files().iter().map(|file| {
        (
            format!("{LIBRARY_DIRECTORY}/{}", file.name),
            file.text.clone(),
        )
    }));
    let fs: Rc<dyn Fs> = Rc::new(LibraryOverlay { library, fs });
    // A relative import names a `.ts` file by `ModulePath`, a bare one a
    // package of the runtime's declarations (I-053, `modules`).
    let resolution = Resolution::new(Modules::Files, scope);
    let input = ProgramInput::new(
        Rc::new(CompilerOptions {
            profile: Profile::Submilli(scope.submilli_scope().clone()),
            ..crate::front_end::submilli_options()
        }),
        paths,
        Some(scope.files().iter().map(|file| file.name.clone()).collect()),
        current_directory.to_string(),
    );
    // Go: execute/tsc.go:293 NewCachedFSCompilerHost and :321 NewProgram,
    // as `tsc` makes the program of a command line with file names.
    ProgramOptions {
        host: new_cached_fs_compiler_host(
            current_directory,
            fs,
            LIBRARY_DIRECTORY,
            None,
            host_keys,
        ),
        config: Rc::new(input),
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: Some(resolution.factory()),
        skip_module_resolution: false,
    }
}

/// [`program_options`] with the runtime's declarations, for the boundary's
/// tests of real programs.
#[cfg(test)]
pub(crate) fn runtime_program_options(
    paths: Vec<String>,
    current_directory: &str,
    fs: Rc<dyn Fs>,
    host_keys: &KeyedState,
) -> Result<ProgramOptions, CompilerFailure> {
    let runtime = RuntimeDeclarations::read()?;
    let scope = runtime_scope(&runtime)?;
    Ok(program_options(
        paths,
        current_directory,
        fs,
        &scope,
        host_keys,
    ))
}

/// Whether the program's file `file_name` is a library file.
fn is_library_file(file_name: &str) -> bool {
    file_name
        .strip_prefix(LIBRARY_DIRECTORY)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// `reference` with its location in the program.
///
/// # Errors
///
/// An internal failure for a range before its file's start, which the
/// syntax tree rules out.
fn located(
    program: &Program,
    code: &'static str,
    range: Range,
    message: String,
    help: Vec<String>,
) -> Result<StcError, CompilerFailure> {
    let ast = program.ast();
    let file = FileLike::Source(range.root);
    let offset = |pos: i32| {
        u32::try_from(pos).map_err(|_| CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: format!(
                "command_line::located: an {code} error at {pos}, before its file's start"
            ),
        })
    };
    let (start, end) = (offset(range.start)?, offset(range.end)?);
    let (line, column) =
        get_ecma_line_and_utf16_character_of_file_position(ast, &file, range.start);
    Ok(StcError {
        code,
        location: FailureLocation {
            file_name: file.file_name(ast).to_string(),
            start,
            end,
            line,
            column,
        },
        message,
        help,
    })
}

/// A range of a file of the program, from a token's start.
struct Range {
    root: Node,
    start: i32,
    end: i32,
}

/// The code of a reference to a name only the checker may use.
const STC_UNAVAILABLE: &str = "STC0027";

/// The code of a namespace import's member read as a value.
const STC_NAMESPACE_MEMBER: &str = "STC0030";

/// The code of an export of a name a forgiven prelude import binds.
const STC_FORGIVEN_EXPORT: &str = "STC0033";

/// The code of a namespace import named as a prelude namespace.
const STC_PRELUDE_SHADOW: &str = "STC0034";

/// The code of an import named as a value or type the prelude puts in scope.
const STC_PRELUDE_COLLISION: &str = "STC0035";

/// The module of the command line's file `file_name`: its path below its
/// root, without its `.ts` (`/work/a.ts` is `work/a`, D-139).
fn file_module(file_name: &str) -> &str {
    let below_root = match file_name.strip_prefix('/') {
        Some(rest) => rest,
        None => file_name
            .split_once(":/")
            .map_or(file_name, |(_, rest)| rest),
    };
    below_root.strip_suffix(".ts").unwrap_or(below_root)
}

/// A failure before the program loads: no location.
fn unlocated(failure: CompilerFailure) -> ProgramFailure {
    ProgramFailure {
        failure,
        location: None,
    }
}

/// The rooted form of [`LIBRARY_SCHEME`], which `tspath` reads as a URL
/// root (`submilli:///declarations/...`).
const LIBRARY_ROOT: &str = "submilli://";

/// A declaration file of the command line's program, which it does not
/// check ([`check`]): its path as the program names it, whether the command
/// line names it, and the directive that names it, if one does (the fixes:
/// drop it from the command line, remove the directive).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedDeclarationFile {
    pub file_name: String,
    pub root: bool,
    pub referenced_by: Option<Reference>,
}

/// Where a `/// <reference path>` is (a `RefusedDeclarationFile`'s): its file as the program names it, and
/// its 0-based line and UTF-16 column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub file_name: String,
    pub line: i32,
    pub column: i32,
}

/// Whether the command line's argument `path` names a path of the library,
/// which the command line refuses: as a root it would be a library file
/// checked as the caller's, served from memory by [`LibraryOverlay`]. A
/// relative name that merely begins with the scheme (`submilli:x.ts`) is a
/// file of the current directory, and is checked.
#[must_use]
pub fn is_library_path(path: &str) -> bool {
    path.starts_with(LIBRARY_ROOT)
}

/// The file system of the command line's program: the library files in
/// memory, at the paths of [`LIBRARY_SCHEME`], and every other path the
/// inner file system's. No path of an operating system's file system has
/// the scheme: a relative `submilli:x.ts` is joined to the current
/// directory first, and the command line refuses a root of the scheme's
/// rooted form ([`is_library_path`]).
struct LibraryOverlay {
    library: MemoryFs,
    fs: Rc<dyn Fs>,
}

impl LibraryOverlay {
    /// The file system that holds `path`.
    fn of(&self, path: &str) -> &dyn Fs {
        if path.starts_with(LIBRARY_SCHEME) {
            &self.library
        } else {
            &*self.fs
        }
    }
}

impl Fs for LibraryOverlay {
    fn use_case_sensitive_file_names(&self) -> bool {
        self.fs.use_case_sensitive_file_names()
    }

    fn file_exists(&self, path: &str) -> bool {
        self.of(path).file_exists(path)
    }

    fn read_file(&self, path: &str) -> (String, bool) {
        self.of(path).read_file(path)
    }

    fn write_file(&self, path: &str, data: &str) -> Result<(), FsError> {
        self.of(path).write_file(path, data)
    }

    fn append_file(&self, path: &str, data: &str) -> Result<(), FsError> {
        self.of(path).append_file(path, data)
    }

    fn remove(&self, path: &str) -> Result<(), FsError> {
        self.of(path).remove(path)
    }

    fn chtimes(
        &self,
        path: &str,
        a_time: Option<SystemTime>,
        m_time: Option<SystemTime>,
    ) -> Result<(), FsError> {
        self.of(path).chtimes(path, a_time, m_time)
    }

    fn directory_exists(&self, path: &str) -> bool {
        self.of(path).directory_exists(path)
    }

    fn get_accessible_entries(&self, path: &str) -> Entries {
        self.of(path).get_accessible_entries(path)
    }

    fn stat(&self, path: &str) -> Option<FileInfo> {
        self.of(path).stat(path)
    }

    fn realpath(&self, path: &str) -> String {
        self.of(path).realpath(path)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn library_paths_are_the_memorys_and_the_rest_the_inner_file_systems() {
        let library = MemoryFs::new([(
            format!("{LIBRARY_DIRECTORY}/a.d.ts"),
            "declare const a: 1;".to_string(),
        )]);
        let inner: Rc<dyn Fs> = Rc::new(MemoryFs::new([(
            "/work/b.ts".to_string(),
            "export {};".to_string(),
        )]));
        let fs = LibraryOverlay { library, fs: inner };
        let a = format!("{LIBRARY_DIRECTORY}/a.d.ts");
        assert_eq!(fs.read_file(&a), ("declare const a: 1;".to_string(), true));
        assert!(fs.directory_exists(LIBRARY_DIRECTORY));
        assert_eq!(
            fs.get_accessible_entries(LIBRARY_DIRECTORY).files,
            ["a.d.ts"]
        );
        assert!(fs.file_exists("/work/b.ts"));
        assert!(!fs.file_exists("/work/a.d.ts"));
        assert!(!fs.file_exists(&format!("{LIBRARY_DIRECTORY}/b.ts")));
        assert!(fs.stat("/work").unwrap().is_dir());
        assert!(fs.write_file(&a, "").is_err());
        assert!(is_library_file(&a));
        assert!(is_library_path(&a));
        assert!(is_library_path("submilli://x"));
        assert!(!is_library_path("submilli:x.ts"));
        assert!(!is_library_path("./submilli:///x.ts"));
        assert!(!is_library_file(LIBRARY_DIRECTORY));
        assert!(!is_library_file(&format!("{LIBRARY_DIRECTORY}x/a.d.ts")));
        assert!(!is_library_file("/work/b.ts"));
    }

    // The refusal of a declaration file comes before the check (review
    // rounds 4 and 5): with names enough for the load alone, a source of the
    // same text fails in the check, while the declaration file is refused.
    #[test]
    fn a_declaration_file_is_refused_before_the_check() {
        use submilli_tsc_core::budget::{Bound, Limits};
        let dir = std::env::temp_dir().join(format!("submilli-tsc-refusal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text: String = (0..200)
            .map(|i| format!("declare const name{i}: number;\n"))
            .collect();
        std::fs::write(dir.join("g.d.ts"), &text).unwrap();
        std::fs::write(dir.join("s.ts"), format!("{text}export {{}};\n")).unwrap();
        let current_directory = crate::frontend::tspath::normalize_path(dir.to_str().unwrap());
        let keys = KeyedState::for_tests();
        let fs = crate::frontend::vfs::osvfs::osvfs_fs;
        let names_of_load = |file: &str| {
            let options = runtime_program_options(
                vec![format!("{current_directory}/{file}")],
                &current_directory,
                fs(),
                &keys,
            )
            .unwrap();
            let loaded = Program::load(options).unwrap();
            u64::from(loaded.ast().names.next_sequence()).saturating_sub(1)
        };
        let checked = |file: &str| {
            let budget = Budget::with_limits(
                Limits::PRODUCT.with_bound(Bound::NameCount, names_of_load(file)),
            );
            check_with_budget(
                vec![format!("{current_directory}/{file}")],
                &current_directory,
                fs(),
                &keys,
                budget,
                |_, _, _| (),
            )
        };
        assert!(
            matches!(
                checked("s.ts"),
                Err(ProgramFailure {
                    failure: CompilerFailure::Limit {
                        stage: CompilerStage::Infer,
                        ..
                    },
                    ..
                })
            ),
            "the source fails in the check"
        );
        assert!(
            matches!(checked("g.d.ts"), Ok(Err(RefusedDeclarationFile { .. }))),
            "the declaration file is refused before it"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_files_module_is_its_path_below_its_root() {
        assert_eq!(file_module("/work/a.ts"), "work/a");
        assert_eq!(file_module("c:/work/a.ts"), "work/a");
        assert_eq!(file_module("/work/a.d.css"), "work/a.d.css");
    }
}
