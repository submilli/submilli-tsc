//! The per-program boundary: loads a program, checks it and hands its
//! diagnostics to the caller, or gives one failure and nothing else.
//!
//! A program fails when its load fails, or when a limit of its budget runs
//! out or an internal error is latched there (`Ast::budget`,
//! `submilli_tsc_core::budget`): the code that meets either goes on with a
//! neutral value where it cannot return a `Result` yet, so what it computed
//! after that point is not the program's. The boundary reads the budget after
//! each phase and, once a failure is latched, publishes nothing that the
//! phase made, not even the diagnostics reported before it: the result is
//! one `CompilerFailure` with the stage that ran (`Parse` for the load,
//! `Infer` for the check and the caller's rendering), which the command line
//! renders as one diagnostic (`STC0001`, `STC0002`, `docs/diagnostics.md`),
//! after those of the phases that ended.
//!
//! A panic is not caught here. It ends the thread that compiles, whose join
//! is the backstop of the command line; the API's compile thread holds the
//! one `catch_unwind` (`compile_thread`, D-091).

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

use rustc_hash::FxHashSet;
use submilli_tsc_core::budget::Budget;
use submilli_tsc_core::byte_text::text_byte_offset;
use submilli_tsc_core::failure::{CompilerFailure, CompilerStage, InternalError, Span};

use crate::ast::{Ast, try_loaded_file};
use crate::frontend::compiler::ProgramOptions;
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::{Diagnostic, Node};
use crate::program::{self, CheckerPool, Program};

/// Where a failure's span points, read while its program was alive: a
/// `Span` names a file of the program's `Ast`, which goes with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailureLocation {
    /// The file name, as the program has it.
    pub file_name: String,
    /// The pin's offsets of the span in the file.
    pub start: u32,
    pub end: u32,
    /// The 0-based line and UTF-16 column of `start`.
    pub line: i32,
    pub column: i32,
    /// `start` and `end` as byte offsets of `text`.
    pub byte_start: u32,
    pub byte_end: u32,
    /// The file's text as its author wrote it
    /// (`sources::text_at_byte_offsets`: one `?` a byte that is not UTF-8), for
    /// an excerpt.
    pub text: String,
}

/// A program that failed at its boundary: the one failure, and where its
/// span points when it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramFailure {
    pub failure: CompilerFailure,
    pub location: Option<FailureLocation>,
}

/// [`check_program`] whose `render` also reads the checker
/// ([`check_loaded_with_checker`]).
///
/// # Errors
///
/// The program's one failure.
pub fn check_program_with_checker<R>(
    options: ProgramOptions,
    render: impl FnOnce(&Program, &mut CheckerPool<'_>, &[Diagnostic]) -> R,
) -> Result<R, ProgramFailure> {
    let program = load_program_with_budget(options, Budget::new())?;
    check_loaded_with_checker(&program, render)
}

/// Loads the program of `options` with the product's limits, checks it and
/// gives `render` its diagnostics (the pin's `GetDiagnosticsOfAnyProgram`,
/// sorted and deduplicated). `render`'s result is the program's, unless a
/// failure is latched before `render` returns.
///
/// # Errors
///
/// The program's one failure (see the module documentation).
pub fn check_program<R>(
    options: ProgramOptions,
    render: impl FnOnce(&Program, &[Diagnostic]) -> R,
) -> Result<R, ProgramFailure> {
    check_program_with_budget(options, Budget::new(), render)
}

/// `check_program` with `budget`, whose limits may be lower than the
/// product's.
///
/// # Errors
///
/// The program's one failure.
pub fn check_program_with_budget<R>(
    options: ProgramOptions,
    budget: Budget,
    render: impl FnOnce(&Program, &[Diagnostic]) -> R,
) -> Result<R, ProgramFailure> {
    let program = load_program_with_budget(options, budget)?;
    check_loaded(&program, render)
}

/// Loads the program of `options` with the product's limits, without
/// checking it: its files parsed, its modules resolved.
///
/// # Errors
///
/// The program's one failure, at `Parse`.
pub fn load_program(options: ProgramOptions) -> Result<Program, ProgramFailure> {
    load_program_with_budget(options, Budget::new())
}

/// [`load_program`] with `budget`, whose limits may be lower than the
/// product's.
///
/// # Errors
///
/// The program's one failure, at `Parse`.
pub(crate) fn load_program_with_budget(
    options: ProgramOptions,
    budget: Budget,
) -> Result<Program, ProgramFailure> {
    let program = Program::load_with_budget(options, budget).map_err(|error| ProgramFailure {
        failure: error.into_compiler_failure(CompilerStage::Parse),
        location: None,
    })?;
    checkpoint(program.ast(), CompilerStage::Parse)?;
    Ok(program)
}

/// `read`'s result on a loaded program, unless a failure is latched in the
/// program's budget before `read` returns.
///
/// # Errors
///
/// The program's one failure, at `stage`.
pub fn read_program<R>(
    program: &Program,
    stage: CompilerStage,
    read: impl FnOnce(&Program) -> R,
) -> Result<R, ProgramFailure> {
    checkpoint(program.ast(), stage)?;
    let result = read(program);
    checkpoint(program.ast(), stage)?;
    Ok(result)
}

/// The check of a loaded program whose load passed its checkpoint: its
/// diagnostics, then `render`, each phase followed by a checkpoint.
///
/// # Errors
///
/// The program's one failure.
pub fn check_loaded<R>(
    program: &Program,
    render: impl FnOnce(&Program, &[Diagnostic]) -> R,
) -> Result<R, ProgramFailure> {
    check_loaded_with_checker(program, |program, _, diagnostics| {
        render(program, diagnostics)
    })
}

/// [`check_loaded`] whose `render` also reads the checker that checked the
/// program (a query after the check, such as the API's names that only the
/// checker may use).
///
/// # Errors
///
/// The program's one failure.
pub fn check_loaded_with_checker<R>(
    program: &Program,
    render: impl FnOnce(&Program, &mut CheckerPool<'_>, &[Diagnostic]) -> R,
) -> Result<R, ProgramFailure> {
    check_loaded_with_undefined_reads(program, FxHashSet::default(), render)
}

/// [`check_loaded_with_checker`] by a new checker that types each of the
/// reads `undefined_reads` with `undefined` (row `missing-read-storage`,
/// INT-147): a program may be checked so after another check of it, which
/// leaves the program as it was loaded and bound, but for what its budget
/// has spent (`Budget::return_to`).
///
/// # Errors
///
/// The program's one failure.
pub(crate) fn check_loaded_with_undefined_reads<R>(
    program: &Program,
    undefined_reads: FxHashSet<Node>,
    render: impl FnOnce(&Program, &mut CheckerPool<'_>, &[Diagnostic]) -> R,
) -> Result<R, ProgramFailure> {
    check_loaded_with_pool(
        program,
        CheckerPool::with_undefined_reads(program, undefined_reads),
        render,
    )
}

/// [`check_loaded_with_checker`] by the checker that `pool` makes, a new one
/// of `program`, which it leaves as [`check_loaded_with_undefined_reads`]
/// does.
///
/// # Errors
///
/// The program's one failure.
pub(crate) fn check_loaded_with_pool<'p, R>(
    program: &'p Program,
    pool: CheckerPool<'p>,
    render: impl FnOnce(&Program, &mut CheckerPool<'_>, &[Diagnostic]) -> R,
) -> Result<R, ProgramFailure> {
    let ast = program.ast();
    let pool = RefCell::new(pool);
    // Go: execute/tsc/emit.go:74 EmitFilesAndReportErrors without the emit:
    // the diagnostics of `GetDiagnosticsOfAnyProgram`, sorted and
    // deduplicated.
    let diagnostics = program::get_diagnostics_of_any_program(
        program,
        None,
        &mut |file| bind_diagnostics(program, file),
        &mut |file| {
            with_pool(ast, &pool, |pool| {
                program::get_semantic_diagnostics(pool, file)
            })
        },
        &mut || with_pool(ast, &pool, program::get_global_diagnostics),
        true,
    );
    // Before the sort: a program that failed publishes none of them.
    checkpoint(ast, CompilerStage::Infer)?;
    let diagnostics = program::sort_and_deduplicate_diagnostics(ast, diagnostics);
    // Every reader of the pool above has returned its borrow.
    let mut pool = pool.into_inner();
    let rendered = render(program, &mut pool, &diagnostics);
    checkpoint(ast, CompilerStage::Infer)?;
    Ok(rendered)
}

/// The bind diagnostics of `file`, after the program's bind. Once the budget
/// holds a failure (a bind past one of its limits, D-072) none: the program
/// publishes nothing, and the bind's diagnostics, which the work allowance
/// lets grow to about 2^19 objects, are not copied and sorted for nothing.
fn bind_diagnostics(program: &Program, file: crate::prelude::Node) -> Vec<Diagnostic> {
    program::bind_all(program);
    if program.ast().budget().failure().is_some() {
        return Vec::new();
    }
    program::get_bind_diagnostics(program, file)
}

/// `read` of the checker pool. The two readers of the pool run one after the
/// other, so its borrow does not fail; were it to, that is an internal error,
/// latched, and no diagnostics.
///
/// Once the budget holds a failure (a bind past `Bound::BindDepth`, D-072,
/// or an internal error) nothing that the checker computes is published, so
/// `read` does not run: the checker would walk the syntax that the failure
/// left unbound, as deep as the binder refused to go.
fn with_pool<'a>(
    ast: &Ast,
    pool: &RefCell<CheckerPool<'a>>,
    read: impl FnOnce(&mut CheckerPool<'a>) -> Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    if ast.budget().failure().is_some() {
        return Vec::new();
    }
    match pool.try_borrow_mut() {
        Ok(mut pool) => read(&mut pool),
        Err(_) => {
            let _ = ast.budget().fail(InternalError::new(
                "boundary::check_loaded: the checker pool is borrowed by another reader",
            ));
            Vec::new()
        }
    }
}

/// The failure latched in `ast`'s budget, if any, as a failure of `stage`.
fn checkpoint(ast: &Ast, stage: CompilerStage) -> Result<(), ProgramFailure> {
    ast.budget().checkpoint().map_err(|fatal| {
        let failure = fatal.into_compiler_failure(stage);
        let span = match &failure {
            CompilerFailure::Limit { span, .. } | CompilerFailure::Internal { span, .. } => *span,
            CompilerFailure::Unavailable { .. } => None,
        };
        ProgramFailure {
            location: span.and_then(|span| locate(ast, span)),
            failure,
        }
    })
}

/// Where `span` points in `ast`, or `None` for a span of no published file or
/// outside its file's text. The span comes with a broken invariant, so it is
/// not trusted: a span that does not fit its file has no location.
fn locate(ast: &Ast, span: Span) -> Option<FailureLocation> {
    let file = try_loaded_file(ast, usize::try_from(span.file.0).ok()?)?;
    let file = FileLike::Source(file.root);
    let text = file.text(ast);
    let end = usize::try_from(span.end).ok()?;
    if span.start > span.end || end > text.len() {
        return None;
    }
    // A span of a node starts at its leading trivia (`node.Pos()`), where
    // the pin's diagnostics start at its token (I-021).
    let start = crate::scanner_util::skip_trivia(&text, i32::try_from(span.start).ok()?)
        .min(i32::try_from(span.end).ok()?);
    let byte = |pos: i32| u32::try_from(text_byte_offset(&text, pos)).ok();
    // The program's budget holds the failure, so its position conversion
    // walks nothing (`Counter::LineWalk`); this one walk, within one line of
    // the file, has a budget of its own.
    let (line, column) = crate::scanner_util::ecma_line_and_utf16_character_of_text_position(
        &Budget::new(),
        &file.ecma_line_map(ast),
        &text,
        start,
    );
    Some(FailureLocation {
        file_name: file.file_name(ast).to_string(),
        start: u32::try_from(start).ok()?,
        end: span.end,
        line,
        column,
        byte_start: byte(start)?,
        byte_end: byte(i32::try_from(span.end).ok()?)?,
        text: crate::sources::text_at_byte_offsets(&text),
    })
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
mod tests;
