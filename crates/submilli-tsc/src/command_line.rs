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
//! `unavailable`). What is its own: the program's other files are the file
//! system's (the roots the caller names and what they import), and every one
//! of them is checked for STC0027, as the pin checks every one of them,
//! unless a program diagnostic made the pin skip its semantic phase. The
//! lowering is not run: `check` is a type check, and until INT-006 the
//! lowering rejects every statement (STC0025, `lowering`).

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

use std::rc::Rc;
use std::time::SystemTime;

use submilli_tsc_core::failure::{CompilerFailure, CompilerStage};
use submilli_tsc_core::hashing::KeyedState;

use crate::boundary::{self, FailureLocation, ProgramFailure};
use crate::frontend::compiler::{ProgramInput, ProgramOptions, new_cached_fs_compiler_host};
use crate::frontend::diagnosticwriter::{
    FileLike, get_ecma_line_and_utf16_character_of_file_position,
};
use crate::frontend::vfs::{Entries, FileInfo, Fs, FsError};
use crate::global_scope::{GlobalScope, LIBRARY_DIRECTORY, RuntimeDeclarations};
use crate::memory_fs::MemoryFs;
use crate::prelude::{Diagnostic, Node};
use crate::program::{self, Program};

/// The scheme of the library's paths: no path of the file system has it.
const LIBRARY_SCHEME: &str = "submilli:";

/// One STC0027 error (`docs/diagnostics.md`): a reference to a name only the
/// checker may use, located in its file as the program has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unavailable {
    pub location: FailureLocation,
    pub message: String,
    pub help: Vec<String>,
}

/// Checks the program of `paths` (relative to `current_directory` or
/// absolute) on `fs` and gives `render` its diagnostics, sorted and
/// deduplicated, and then its STC0027 errors, by file name, as the pin
/// sorts its diagnostics, and by position in each. The host's file system caches hash under
/// `host_keys` (D-080).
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
    render: impl FnOnce(&Program, &[Diagnostic], &[Unavailable]) -> R,
) -> Result<R, ProgramFailure> {
    let runtime = RuntimeDeclarations::read().map_err(unlocated)?;
    let scope = runtime_scope(&runtime).map_err(unlocated)?;
    let options = program_options(paths, current_directory, fs, &scope, host_keys);
    let checked = boundary::check_program_with_checker(options, |program, pool, diagnostics| {
        let ast = program.ast();
        let files: Vec<Node> = program::source_files(program)
            .into_iter()
            .filter(|file| !is_library_file(FileLike::Source(*file).file_name(ast)))
            .collect();
        let mut unavailable = if semantic_phase_skipped(program, &files) {
            Vec::new()
        } else {
            crate::unavailable::find(program, pool, files, &scope)
                .into_iter()
                .map(|reference| located(program, &reference))
                .collect::<Result<Vec<Unavailable>, CompilerFailure>>()?
        };
        // By file name, as the pin sorts its diagnostics; the sort is
        // stable, so each file's stay in position order.
        unavailable.sort_by(|one, other| one.location.file_name.cmp(&other.location.file_name));
        Ok(render(program, diagnostics, &unavailable))
    })?;
    checked.map_err(unlocated)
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
    let input = ProgramInput::new(
        Rc::new(crate::front_end::submilli_options()),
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
        create_module_resolver: None,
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
    reference: &crate::unavailable::Reference,
) -> Result<Unavailable, CompilerFailure> {
    let ast = program.ast();
    let file = FileLike::Source(reference.root);
    let offset = |pos: i32| {
        u32::try_from(pos).map_err(|_| CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: format!(
                "command_line::located: a reference to `{}` at {pos}, before its file's start",
                reference.name
            ),
        })
    };
    let (start, end) = (offset(reference.start)?, offset(reference.end)?);
    let (line, column) =
        get_ecma_line_and_utf16_character_of_file_position(ast, &file, reference.start);
    Ok(Unavailable {
        location: FailureLocation {
            file_name: file.file_name(ast).to_string(),
            start,
            end,
            line,
            column,
        },
        message: reference.message(),
        help: crate::unavailable::help(),
    })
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
}
