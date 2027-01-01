//! What the fuzzer does with an input, and what it takes for a defect.
//!
//! The input goes through the product as it ships (this binary has no
//! `test-support`): the API's [`TscFrontEnd`], a script or a package with
//! the runtime's declarations, which parses, binds, checks in `submilli`
//! mode and lowers; and the command line's check with its renderers. An
//! error, and a limit, is a right answer to any program. A defect is a panic
//! (caught by the API's backstop or not), an internal failure, a diagnostic
//! that the contract's renderer finds no place for, and an answer that
//! another run of the same program does not give. A hang, memory without end
//! and the process's death are the supervisor's to see (`supervise`).

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use submilli_front_end::compiler_error::{CompileError, CompilerFailure};
use submilli_front_end::{
    Diagnostic, FileId, FrontEnd, ModulePath, PackageDeclaration, PackageModule, PackageRequest,
    PackageSurface, ScriptRequest, Severity, Sources,
};
use submilli_tsc::TscFrontEnd;
use submilli_tsc::command_line;
use submilli_tsc::diagnostic::{SourceTable, json, text};
use submilli_tsc::frontend::vfs::osvfs::osvfs_fs;
use submilli_tsc::hashing::KeyedState;
use submilli_tsc::program::COMPILE_STACK_BYTES;

use crate::input::{Form, Input};

/// How far an input went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// It has a syntax error: TypeScript checks nothing of it.
    Syntax,
    /// It passes one of the compiler's limits.
    Limit,
    /// It is checked, and has an error.
    Errors,
    /// It compiles.
    Compiled,
}

impl Reach {
    pub const ALL: [Self; 4] = [Self::Syntax, Self::Limit, Self::Errors, Self::Compiled];

    pub fn name(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::Limit => "limit",
            Self::Errors => "errors",
            Self::Compiled => "compiled",
        }
    }

    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reach| reach.name() == name)
    }
}

/// A defect an input shows: its kind and what tells it from others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defect {
    pub kind: &'static str,
    pub message: String,
}

impl Defect {
    fn new(kind: &'static str, message: impl fmt::Display) -> Self {
        Self {
            kind,
            message: message.to_string(),
        }
    }
}

impl fmt::Display for Defect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind, self.message)
    }
}

/// How much is done with an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// The API, once.
    Once,
    /// The API twice, with the two answers compared, and the command line.
    Whole,
}

/// The place and the message of the last panic of the process, which the
/// API's backstop gives without its place.
static LAST_PANIC: Mutex<Option<String>> = Mutex::new(None);

/// Keeps the place of each panic for the defect's message. `is_quiet`
/// leaves out the report and the backtrace of it.
pub fn keep_panics(is_quiet: bool) {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        if !is_quiet {
            report(panic);
        }
        // (`{panic}` is `panicked at <file>:<line>:<column>:`, then the message.)
        let text = panic.to_string().replace('\n', " ");
        *LAST_PANIC.lock().unwrap_or_else(PoisonError::into_inner) = Some(text);
    }));
}

/// The runtime's declarations, and the directory of the command line's files,
/// which is this process's.
pub struct Exerciser {
    prelude: Vec<PackageDeclaration>,
    host: Vec<PackageDeclaration>,
    stdlib: Vec<PackageDeclaration>,
    directory: PathBuf,
}

/// The answer of the API: the diagnostics, and the tree and the declaration
/// as text (empty where they are not asked for, or there are none).
#[derive(PartialEq, Eq)]
struct Answer {
    reach: Reach,
    diagnostics: Vec<Diagnostic>,
    output: String,
}

impl Exerciser {
    /// An exerciser that writes in a directory of its own in `under`, which
    /// whoever made `under` removes with it.
    ///
    /// # Errors
    ///
    /// A declaration of the runtime that cannot be read.
    pub fn new(under: &Path) -> Result<Self, String> {
        Ok(Self {
            prelude: declarations("prelude")?,
            host: declarations("host")?,
            stdlib: declarations("stdlib")?,
            directory: under.join(std::process::id().to_string()),
        })
    }

    /// How far `input` goes.
    ///
    /// # Errors
    ///
    /// The first defect it shows.
    pub fn exercise(&self, input: &Input, depth: Depth) -> Result<Reach, Defect> {
        let answer = self.answer(input, depth)?;
        if depth == Depth::Whole {
            let again = self.answer(input, depth)?;
            if let Some(difference) = difference(&answer, &again) {
                return Err(Defect::new("unstable", difference));
            }
            self.command_line(input)?;
        }
        Ok(answer.reach)
    }

    fn answer(&self, input: &Input, depth: Depth) -> Result<Answer, Defect> {
        match input.form {
            Form::Script => self.script(&input.text, depth),
            Form::Package => self.package(input, depth),
        }
    }

    fn script(&self, source: &str, depth: Depth) -> Result<Answer, Defect> {
        let (sources, file) = Sources::single("script.ts", source).map_err(unusable)?;
        let parsed = TscFrontEnd.parse_script(source.to_string(), file);
        rendered(parsed.diagnostics(), &sources)?;
        parsed.imports().map_err(|error| failed(&error))?;
        let [prelude, host, stdlib] =
            [&self.prelude, &self.host, &self.stdlib].map(|group| group.iter().collect::<Vec<_>>());
        let request = ScriptRequest {
            stdlib: &stdlib,
            ..ScriptRequest::new(&prelude, &host)
        };
        let checked = parsed.check(&request).map(|checked| {
            let output = written(depth, &checked.typed_ast);
            (checked.diagnostics, output)
        });
        answer_of(checked, &sources)
    }

    fn package(&self, input: &Input, depth: Depth) -> Result<Answer, Defect> {
        let mut sources = Sources::new();
        let mut modules = Vec::new();
        for (path, text) in input.modules() {
            let path = ModulePath::from(path);
            let file = sources.add(path.clone(), text).map_err(unusable)?;
            modules.push((path, file));
        }
        let root = ModulePath::from("index");
        let modules: Vec<PackageModule<'_>> = modules
            .iter()
            .map(|(path, file)| PackageModule { path, file: *file })
            .collect();
        let [prelude, host, stdlib] =
            [&self.prelude, &self.host, &self.stdlib].map(|group| group.iter().collect::<Vec<_>>());
        let request = PackageRequest {
            name: "fuzzed",
            root_module: &root,
            modules: &modules,
            sources: &sources,
            prelude: &prelude,
            host: &host,
            stdlib: &stdlib,
            dependencies: &[],
            transitive: &[],
            config: None,
            surface: PackageSurface::Public,
        };
        let checked = TscFrontEnd.check_package(&request).map(|checked| {
            let output = written(depth, &(&checked.typed_ast, &checked.declaration));
            (checked.diagnostics, output)
        });
        answer_of(checked, &sources)
    }

    /// The check of the command line over the input's files, its diagnostics
    /// rendered as text and as JSON.
    fn command_line(&self, input: &Input) -> Result<(), Defect> {
        let modules = match input.form {
            Form::Script => vec![("index".to_string(), input.text.clone())],
            Form::Package => input.modules(),
        };
        // (A module's path is a file's name here: no other is written.)
        let is_name =
            |path: &str| path.chars().all(|part| part.is_ascii_alphanumeric()) && path.len() < 40;
        if !modules.iter().all(|(path, _)| is_name(path)) {
            return Ok(());
        }
        let unwritten = |error: std::io::Error| Defect::new("harness", error);
        std::fs::create_dir_all(&self.directory).map_err(unwritten)?;
        for (path, text) in &modules {
            std::fs::write(self.directory.join(format!("{path}.ts")), text).map_err(unwritten)?;
        }
        let directory = self.directory.to_string_lossy().into_owned();
        let check = std::thread::Builder::new()
            .stack_size(COMPILE_STACK_BYTES)
            .spawn(move || checked_by_command_line(&directory))
            .map_err(unwritten)?
            .join();
        for (path, _) in &modules {
            std::fs::remove_file(self.directory.join(format!("{path}.ts"))).map_err(unwritten)?;
        }
        check.unwrap_or_else(|_| Err(panicked("the command line panicked")))
    }
}

fn checked_by_command_line(directory: &str) -> Result<(), Defect> {
    let keys = KeyedState::from_entropy().map_err(|error| Defect::new("harness", error))?;
    let roots = vec!["index.ts".to_string()];
    let checked = match command_line::check(roots, directory, osvfs_fs(), &keys) {
        Ok(checked) => checked,
        Err(failure) => return of_failure(&failure.failure).map(|_| ()),
    };
    if checked.is_internal_failure {
        let last = checked
            .diagnostics
            .last()
            .map(|failure| failure.project().message);
        return Err(Defect::new("internal", last.unwrap_or_default()));
    }
    let mut sources = SourceTable::new();
    for file in &checked.files {
        sources.add(file.file, file.name.as_str(), file.text.as_str());
    }
    let (text, json) = (
        text::render(&checked.diagnostics, &sources),
        json::render(&checked.diagnostics, &sources),
    );
    let is_json = serde_json::from_str::<serde_json::Value>(&json).is_ok();
    if !is_json || text.is_empty() != checked.diagnostics.is_empty() {
        return Err(Defect::new("render", "the command line's output is broken"));
    }
    Ok(())
}

/// The declarations of a group of the runtime's.
fn declarations(group: &str) -> Result<Vec<PackageDeclaration>, String> {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../submilli-tsc/declarations")
        .join(group);
    let failed = |error: std::io::Error| format!("{}: {error}", directory.display());
    let mut files = std::fs::read_dir(&directory)
        .map_err(failed)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(failed)?;
    files.sort();
    files
        .iter()
        .map(|file| {
            let json = std::fs::read_to_string(file).map_err(failed)?;
            serde_json::from_str(&json).map_err(|error| format!("{}: {error}", file.display()))
        })
        .collect()
}

/// The text by which two outputs are compared, made only to be.
fn written(depth: Depth, output: &impl fmt::Debug) -> String {
    match depth {
        Depth::Once => String::new(),
        Depth::Whole => format!("{output:?}"),
    }
}

fn answer_of(
    checked: Result<(Vec<Diagnostic>, String), CompileError>,
    sources: &Sources,
) -> Result<Answer, Defect> {
    let (reach, diagnostics, output) = match checked {
        Ok((diagnostics, output)) => {
            let is_error = |diagnostic: &Diagnostic| diagnostic.severity == Severity::Error;
            let reach = if diagnostics.iter().any(is_error) {
                Reach::Errors
            } else {
                Reach::Compiled
            };
            (reach, diagnostics, output)
        }
        Err(error) => {
            let reach = match &error.fatal {
                Some(failure) => of_failure(failure)?,
                None => Reach::Syntax,
            };
            let diagnostics = error.into_diagnostics(FileId(0));
            (reach, diagnostics, String::new())
        }
    };
    rendered(&diagnostics, sources)?;
    Ok(Answer {
        reach,
        diagnostics,
        output,
    })
}

/// Where the two answers to one program part.
fn difference(first: &Answer, second: &Answer) -> Option<String> {
    if first == second {
        return None;
    }
    let parts = first.diagnostics.iter().zip(&second.diagnostics);
    let other = parts.into_iter().find(|(first, second)| first != second);
    Some(match other {
        Some((first, second)) => format!("{} / {}", first.message, second.message),
        None if first.diagnostics.len() != second.diagnostics.len() => {
            "another number of diagnostics".to_string()
        }
        None if first.reach != second.reach => "another end".to_string(),
        None => "another tree or declaration".to_string(),
    })
}

/// Renders `diagnostics` by the contract's renderer, which finds the place
/// of each span.
fn rendered(diagnostics: &[Diagnostic], sources: &Sources) -> Result<(), Defect> {
    submilli_front_end::diagnostics::render_collection(diagnostics, sources)
        .map(|_| ())
        .map_err(|error| {
            let invalid = diagnostics
                .iter()
                .find(|one| submilli_front_end::diagnostics::render_checked(one, sources).is_err())
                .map(|one| one.message.as_str());
            Defect::new("span", format!("{error}: {}", invalid.unwrap_or_default()))
        })
}

/// A limit's reach; any other failure is a defect.
fn of_failure(failure: &CompilerFailure) -> Result<Reach, Defect> {
    match failure {
        CompilerFailure::Limit { .. } => Ok(Reach::Limit),
        CompilerFailure::Internal { message, .. } => Err(Defect::new("internal", message)),
        CompilerFailure::Unavailable { message } => Err(panicked(message)),
    }
}

fn failed(error: &CompileError) -> Defect {
    match &error.fatal {
        Some(failure) => of_failure(failure)
            .err()
            .unwrap_or_else(|| Defect::new("internal", "a limit of the imports")),
        None => Defect::new("internal", "an error of the imports"),
    }
}

/// The defect of a panic: its place where the hook kept one.
fn panicked(message: &str) -> Defect {
    let kept = LAST_PANIC
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    Defect::new("panic", kept.unwrap_or_else(|| message.to_string()))
}

fn unusable(error: impl fmt::Display) -> Defect {
    Defect::new("harness", error)
}
