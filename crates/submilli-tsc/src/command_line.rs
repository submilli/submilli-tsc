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
//! `unavailable`) and the exports of a forgiven prelude import (STC0033,
//! `bindings`); the profile hooks of `submilli` mode (the
//! checker's `profile`); and Submilli's module resolution (`modules`, I-053): a
//! relative import names a module by `ModulePath`, a bare one a package of
//! the runtime's declarations, and nothing else is read (no `node_modules`,
//! no JSON, no other extension, no directory index). What is its own: the
//! program's files are the file system's (the roots the caller names and
//! the `.ts` files they import, each the module of its path), and every one
//! of them is checked for STC0027 and STC0033, as the pin checks every one
//! of them, unless a program diagnostic made the pin skip its semantic
//! phase. Its files are modules that import each other, as a package's
//! modules do, so a script's rule (STC0032) is not its (D-149).
//! The
//! lowering is not run: `check` is a type check, and until INT-098 the
//! lowering rejects most constructs (STC0025, `lowering`; I-052).
//!
//! The diagnostics are structured (`diagnostic`, DIA-001), projected
//! through `sources::Files` as the API projects them, so a span is a byte
//! offset of its file's text as its author wrote it (I-054); the runtime's
//! declaration files have ids too, after the caller's, so a related
//! location there keeps its path (D-823). The caller renders them
//! ([`Checked`]); the pin's own diagnostics come with them, for the pin's
//! form.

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

use submilli_front_end::FileId;

use crate::boundary::{self, ProgramFailure};
use crate::checker::ToldValues;
use crate::frontend::compiler::{ProgramInput, ProgramOptions, new_cached_fs_compiler_host};
use crate::frontend::diagnosticwriter::FileLike;
use crate::frontend::vfs::{Entries, FileInfo, Fs, FsError};
use crate::global_scope::{GlobalScope, LIBRARY_DIRECTORY, RuntimeDeclarations, is_library_file};
use crate::lowering::ValueTellings;
use crate::memory_fs::MemoryFs;
use crate::modules::{Modules, Resolution};
use crate::prelude::CompilerOptions;
use crate::prelude::{Diagnostic, Node};
use crate::program::{self, CheckerPool, Program};
use crate::sources::{Files, SourceModule, text_at_byte_offsets};
use submilli_tsc_core::budget::Budget;
use submilli_tsc_core::options::Profile;

/// The scheme of the library's paths: no path of the file system has it.
const LIBRARY_SCHEME: &str = "submilli:";

/// The diagnostics of a check, structured (`crate::diagnostic`): the pin's,
/// sorted and deduplicated, with the STC0027 errors among them (each before
/// the first of the pin's errors that follows from it, I-038), then the
/// STC0033 errors by file name and position; and the caller's files they
/// locate. Spans are byte offsets of each file's text as its author wrote
/// it (I-054).
#[derive(Clone, Debug)]
pub struct Checked {
    pub diagnostics: Vec<crate::diagnostic::Diagnostic>,
    /// The program's files but the library's, in the program's order, then
    /// the library's (the runtime's declarations, where a related location
    /// may point): each file's id is its index.
    pub files: Vec<CheckedFile>,
}

/// A file of a check: its id in the spans, its name as the program has it
/// and its text as its author wrote it, one `?` for each byte that is not
/// UTF-8 (`sources::text_at_byte_offsets`), so its byte offsets are the
/// spans'.
#[derive(Clone, Debug)]
pub struct CheckedFile {
    pub file: FileId,
    pub name: String,
    pub text: String,
}

impl Checked {
    /// The file of the id `file` (its index).
    #[must_use]
    pub fn file(&self, file: FileId) -> Option<&CheckedFile> {
        usize::try_from(file.0)
            .ok()
            .and_then(|index| self.files.get(index))
    }
}

/// Checks the program of `paths` (relative to `current_directory` or
/// absolute) on `fs` and gives `render` the pin's diagnostics, sorted and
/// deduplicated, and the check's structured diagnostics ([`Checked`]).
/// The host's file system caches hash under `host_keys` (D-080).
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
    render: impl FnOnce(&Program, &[Diagnostic], &Checked) -> R,
) -> Result<R, ProgramFailure> {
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
    render: impl FnOnce(&Program, &[Diagnostic], &Checked) -> R,
) -> Result<R, ProgramFailure> {
    let runtime = RuntimeDeclarations::read().map_err(unlocated)?;
    let scope = runtime_scope(&runtime).map_err(unlocated)?;
    let options = program_options(paths, current_directory, fs, &scope, host_keys);
    let program = boundary::load_program_with_budget(options, budget)?;
    let loaded = program.ast().budget().spent_so_far();
    let mut told_values = ValueTellings::default();
    let mut render = render;
    // As `front_end`'s: a check that guessed what a write by a key puts into the
    // value of an `Object.assign` is followed by one that is told (D-1686).
    loop {
        let pool = CheckerPool::new(&program).with_told_values(told_values.told());
        match check_once(&program, pool, &scope, render)? {
            Round::Done(rendered) => return Ok(rendered),
            Round::TellAgain(told, unused) => {
                told_values.tell(told);
                program.ast().budget().return_to(&loaded);
                render = unused;
            }
        }
    }
}

/// What a check of the program ends with.
enum Round<R, F> {
    Done(R),
    /// What the next check is given of the values of `Object.assign`, and what is to
    /// render that one.
    TellAgain(ToldValues, F),
}

/// One check of `program`, by the checker that `pool` makes.
fn check_once<'p, R, F: FnOnce(&Program, &[Diagnostic], &Checked) -> R>(
    program: &'p Program,
    pool: CheckerPool<'p>,
    scope: &GlobalScope<'_>,
    render: F,
) -> Result<Round<R, F>, ProgramFailure> {
    let checked = boundary::check_loaded_with_pool(program, pool, |program, pool, diagnostics| {
        let ast = program.ast();
        let roots: Vec<Node> = caller_files(program);
        let library = program::source_files(program)
            .into_iter()
            .filter(|file| is_library_file(FileLike::Source(*file).file_name(ast)));
        let files = roots
            .iter()
            .copied()
            .chain(library)
            .enumerate()
            .map(|(index, root)| {
                let file = FileLike::Source(root);
                Ok(CheckedFile {
                    file: FileId(u32::try_from(index).map_err(|_| too_many_files())?),
                    name: file.file_name(ast).to_string(),
                    text: text_at_byte_offsets(&file.text(ast)),
                })
            })
            .collect::<Result<Vec<CheckedFile>, CompilerFailure>>()?;
        let modules: Vec<SourceModule<'_>> = files
            .iter()
            .map(|file| SourceModule {
                path: &file.name,
                file: file.file,
                text: &file.text,
                edits: &[],
            })
            .collect();
        // The rules check the caller's files; a diagnostic is located in
        // any file, the library's too.
        let callers = modules.get(..roots.len()).unwrap_or(&modules);
        let sources = Files::of(program, callers, CompilerStage::Infer)?;
        let mut reported =
            Files::of(program, &modules, CompilerStage::Infer)?.project_all(diagnostics)?;
        if !semantic_phase_skipped(program, &roots) {
            // As `front_end::check`: the check is over (D-392), and the
            // pin's diagnostics in the caller's files get their hints
            // (DIA-002) before anything is added.
            pool.checker().settle_typed_facts();
            let has_errors = !diagnostics.is_empty();
            if let Some(told) = pool.checker().values_for_another_check(has_errors) {
                return Ok(Round::TellAgain(told, render));
            }
            // (The command line's modules are its files, D-139.)
            let resolution = Resolution::new(Modules::Files, scope);
            crate::hints::attach(
                program,
                pool,
                &sources,
                scope,
                &resolution,
                diagnostics,
                &mut reported,
            )?;
            crate::hints::drop_repeats(program, pool, &sources, &mut reported)?;
            // (A file's id is its index.)
            let name = |file: FileId| {
                usize::try_from(file.0)
                    .ok()
                    .and_then(|index| files.get(index))
                    .map(|checked| checked.name.as_str())
            };
            // By file name, as the pin sorts its diagnostics, then by
            // position: the order of those no error follows from.
            let mut unavailable = crate::unavailable::check(program, pool, &sources, scope)?;
            unavailable.sort_by(|(one, _), (other, _)| {
                (name(one.span.file), one.span.start)
                    .cmp(&(name(other.span.file), other.span.start))
            });
            crate::unavailable::relate(&mut reported, unavailable);
            // Each file is the module of its path below its root (D-139).
            let mut exports = roots
                .iter()
                .flat_map(|root| {
                    let module = file_module(FileLike::Source(*root).file_name(ast));
                    crate::bindings::forgiven_exports(ast, *root, module, scope.submilli_scope())
                })
                .map(|finding| finding.diagnostic(&sources))
                .collect::<Result<Vec<_>, CompilerFailure>>()?;
            // By file name, as the pin sorts its diagnostics, then by position.
            exports.sort_by(|one, other| {
                (name(one.span.file), one.span.start)
                    .cmp(&(name(other.span.file), other.span.start))
            });
            reported.extend(exports);
            crate::hints::repair(program, pool, &sources, &mut reported)?;
        } else {
            // The parser's errors alone, as `front_end::parse` reports them.
            crate::hints::attach_syntax(ast, &sources, diagnostics, &mut reported)?;
        }
        let checked = Checked {
            diagnostics: reported,
            files,
        };
        Ok(Round::Done(render(program, diagnostics, &checked)))
    })?;
    checked.map_err(unlocated)
}

/// The failure of a program of more files than a file id counts.
fn too_many_files() -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: "command_line::check: more files than a file id counts".to_string(),
    }
}

/// The program's files but the library's, in the program's order.
fn caller_files(program: &Program) -> Vec<Node> {
    let ast = program.ast();
    program::source_files(program)
        .into_iter()
        .filter(|file| !is_library_file(FileLike::Source(*file).file_name(ast)))
        .collect()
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

/// The module of the command line's file `file_name`: its path below its
/// root, without its `.ts` (`/work/a.ts` is `work/a`, D-139).
fn file_module(file_name: &str) -> &str {
    let below_root = match file_name.strip_prefix('/') {
        Some(rest) => rest,
        None => file_name
            .split_once(":/")
            .map_or(file_name, |(_, rest)| rest),
    };
    // A declaration file's module is its name without `.d.ts` (I-072).
    below_root
        .strip_suffix(".d.ts")
        .or_else(|| below_root.strip_suffix(".ts"))
        .unwrap_or(below_root)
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

    #[test]
    fn a_files_module_is_its_path_below_its_root() {
        assert_eq!(file_module("/work/a.ts"), "work/a");
        assert_eq!(file_module("c:/work/a.ts"), "work/a");
        assert_eq!(file_module("/work/a.d.css"), "work/a.d.css");
        // A declaration file's module has no `.d` (I-072).
        assert_eq!(file_module("/work/g.d.ts"), "work/g");
    }
}
