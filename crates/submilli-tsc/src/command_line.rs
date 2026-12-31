//! The check of the command line (`submilli-tsc check`, a product path):
//! one program of the given files, checked in `submilli` mode with the
//! runtime's declarations, as the API checks a script (INT-011, D-129).
//!
//! The files are modules that import each other, as a package's modules do
//! (D-149): the program is checked and lowered as the package whose root
//! module is the first path named, by the core of the API's check
//! (`front_end::LoadedCompile`, I-052, D-1780), so `check` reports what the API
//! reports: the pin's diagnostics and their hints, the syntax gate and the rules
//! of the profile, and the lowering's own errors (STC0025), and rejects what the
//! runtime cannot compile. The tree is dropped.
//!
//! What it shares with the API besides: `submilli` mode's options
//! (`front_end::submilli_options`); the global scope rendered from
//! the runtime's prelude, host and standard-library declarations, checked
//! against the type limits first (`global_scope::RuntimeDeclarations`,
//! `typechecker::infer::check_declaration_types`), whose files the program
//! reads from memory under `global_scope::LIBRARY_DIRECTORY`; the per-program
//! boundary; and Submilli's module resolution (`modules`, I-053): a
//! relative import names a module by `ModulePath`, a bare one a package of
//! the runtime's declarations, and nothing else is read (no `node_modules`,
//! no JSON, no other extension, no directory index). What is its own: the
//! program's files are the file system's (the roots the caller names and
//! the `.ts` files they import, each the module of its path). A program
//! diagnostic (a root it cannot read) makes the pin skip its semantic phase, and
//! then nothing follows it, as nothing follows a syntax error. A program that
//! holds a declaration file of the caller's, which no Submilli source is, is
//! checked by the pin and the rules and is not lowered: what the file declares
//! is in no module.
//!
//! The diagnostics are structured (`diagnostic`, DIA-001), projected
//! through `sources::Files` as the API projects them, so a span is a byte
//! offset of its file's text as its author wrote it (I-054); the runtime's
//! declaration files have ids too, after the caller's, so a related
//! location there keeps its path (D-823). The caller renders them
//! ([`Checked`]).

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

use submilli_front_end::{FileId, ModulePath, PackageSurface, Span, mangle};

use crate::ast::source_file_info;
use crate::boundary::{self, ProgramFailure};
use crate::diagnostic::{Diagnostic, Stc};
use crate::features::Features;
use crate::front_end::{LoadedCompile, Stopped};
use crate::frontend::compiler::{ProgramInput, ProgramOptions, new_cached_fs_compiler_host};
use crate::frontend::diagnosticwriter::FileLike;
use crate::frontend::tspath::get_normalized_absolute_path;
use crate::frontend::vfs::{Entries, FileInfo, Fs, FsError};
use crate::global_scope::{GlobalScope, LIBRARY_DIRECTORY, RuntimeDeclarations, is_library_file};
use crate::lowering::Unit;
use crate::memory_fs::MemoryFs;
use crate::modules::{ModuleTable, Modules, Resolution};
use crate::prelude::CompilerOptions;
use crate::prelude::Node;
use crate::program::{self, CheckerPool, Program};
use crate::sources::{Files, SourceModule, literal_text, text_at_byte_offsets};
use submilli_tsc_core::budget::Budget;
use submilli_tsc_core::options::Profile;

/// The scheme of the library's paths: no path of the file system has it.
const LIBRARY_SCHEME: &str = "submilli:";

/// The diagnostics of a check, structured (`crate::diagnostic`), in the API's
/// order, and the files they locate. Spans are byte offsets of each file's text
/// as its author wrote it (I-054).
#[derive(Clone, Debug)]
pub struct Checked {
    /// The program's diagnostics; those before its failure and the failure's own
    /// ([`failure_diagnostic`]) where it has one.
    pub diagnostics: Vec<Diagnostic>,
    /// The program's files but the library's, in the program's order, then
    /// the library's (the runtime's declarations, where a related location
    /// may point): each file's id is its index.
    pub files: Vec<CheckedFile>,
    /// Whether the compiler failed: an internal error, not a limit.
    pub is_internal_failure: bool,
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
/// absolute) on `fs`, whose first is its root module. The host's file system
/// caches hash under `host_keys` (D-080).
///
/// # Errors
///
/// The failure of a program that is not loaded, or of the runtime's declarations
/// (which the facade's tests rule out). A failure after the load is
/// [`Checked`]'s.
pub fn check(
    paths: Vec<String>,
    current_directory: &str,
    fs: Rc<dyn Fs>,
    host_keys: &KeyedState,
) -> Result<Checked, ProgramFailure> {
    let runtime = RuntimeDeclarations::read().map_err(unlocated)?;
    let scope = runtime_scope(&runtime).map_err(unlocated)?;
    let first = paths
        .first()
        .map(|path| get_normalized_absolute_path(path, current_directory));
    let options = program_options(paths, current_directory, fs, &scope, host_keys);
    let program = boundary::load_program(options)?;
    let roots = caller_files(&program);
    let files = files_of(&program, &roots).map_err(unlocated)?;
    let checked = check_files(&program, &roots, &files, first.as_deref(), &scope);
    let (diagnostics, is_internal_failure) = match checked {
        Ok(diagnostics) => (diagnostics, false),
        Err(Stopped { failure, before }) => {
            let mut diagnostics = before;
            diagnostics.push(failure_diagnostic(&failure));
            let is_limit = matches!(failure, CompilerFailure::Limit { .. });
            (diagnostics, !is_limit)
        }
    };
    Ok(Checked {
        diagnostics,
        files,
        is_internal_failure,
    })
}

/// The diagnostics of the loaded `program` of the caller's files `roots`, which
/// `files` begins with. `first` is the path of its root module.
fn check_files(
    program: &Program,
    roots: &[Node],
    files: &[CheckedFile],
    first: Option<&str>,
    scope: &GlobalScope<'_>,
) -> Result<Vec<Diagnostic>, Stopped> {
    let located_in: Vec<SourceModule<'_>> = files
        .iter()
        .map(|file| SourceModule {
            path: &file.name,
            file: file.file,
            text: &file.text,
            edits: &[],
        })
        .collect();
    let failed = |failure| crate::front_end::located(failure, &located_in);
    let is_skipped = boundary::read_program(program, CompilerStage::Parse, |program| {
        semantic_phase_skipped(program, roots)
    })
    .map_err(failed)?;
    if is_skipped {
        let pool = CheckerPool::new(program);
        return boundary::check_loaded_with_pool(program, pool, |program, _, diagnostics| {
            // The parser's errors alone, as `front_end::parse` reports them.
            let sources = Files::of(program, &located_in, CompilerStage::Parse)?;
            let mut reported = sources.project_all(diagnostics)?;
            crate::hints::attach_syntax(program.ast(), &sources, diagnostics, &mut reported)?;
            Ok::<_, CompilerFailure>(reported)
        })
        .map_err(failed)?
        .map_err(Stopped::from);
    }
    // Each file is the module of its path below its root (D-139).
    let mut table = ModuleTable::default();
    let mut root_module = None;
    let ast = program.ast();
    for root in roots {
        let file = FileLike::Source(*root);
        if source_file_info(ast, *root).is_declaration_file {
            continue;
        }
        let name = file.file_name(ast);
        let module = ModulePath::from(literal_text(file_module(name)));
        if root_module.is_none() || Some(name) == first {
            root_module = Some(module.clone());
        }
        table.insert(module, name.to_string());
    }
    let has_declaration_file = roots
        .iter()
        .any(|root| source_file_info(ast, *root).is_declaration_file);
    let root_module = root_module.unwrap_or_else(|| ModulePath::from(""));
    let compile = LoadedCompile {
        package_name: mangle::USER_PACKAGE,
        // (The caller's files are the first.)
        modules: located_in.get(..roots.len()).unwrap_or(&located_in),
        located_in: &located_in,
        scope,
        resolution: &Resolution::new(Modules::Files, scope),
        unit: Unit::Package {
            table: &table,
            root: &root_module,
            surface: PackageSurface::Public,
        },
        is_lowered: !has_declaration_file,
        features: Features::BUILT,
    };
    let (_, _, diagnostics) = compile.check(program)?;
    Ok(diagnostics)
}

/// The caller's files `roots` of `program`, then the library's, each with its
/// index as its id.
fn files_of(program: &Program, roots: &[Node]) -> Result<Vec<CheckedFile>, CompilerFailure> {
    let ast = program.ast();
    let library = program::source_files(program)
        .into_iter()
        .filter(|file| is_library_file(FileLike::Source(*file).file_name(ast)));
    roots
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
        .collect()
}

/// The one diagnostic of `failure`, as the runtime's
/// `CompileError::into_diagnostics` makes it: a limit is `STC0002` with the
/// limit's message and help; an internal error is `STC0001` with the failure's
/// text and the runtime's help (an unavailable compiler, which the command
/// line's boundary makes none of, without the help). It is at the failure's
/// span, whose file is the caller's, or at none.
#[must_use]
pub fn failure_diagnostic(failure: &CompilerFailure) -> Diagnostic {
    let (code, span, message, help) = match failure {
        CompilerFailure::Limit {
            span,
            message,
            help,
            ..
        } => (Stc::CompilerLimit, *span, message.clone(), help.clone()),
        CompilerFailure::Internal { span, .. } => (
            Stc::InternalFailure,
            *span,
            failure.to_string(),
            vec!["report this compiler error with the source program".to_string()],
        ),
        CompilerFailure::Unavailable { .. } => {
            (Stc::InternalFailure, None, failure.to_string(), Vec::new())
        }
    };
    let span = span.unwrap_or(Span::at(FileId::COMPILER));
    Diagnostic::stc(code, span, message).with_notes(help)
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
