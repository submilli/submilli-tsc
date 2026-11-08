//! The thread a compile runs on, and the API's one panic backstop.
//!
//! Every entry point of the API (`compile`, `typechecker::infer`,
//! `SyntaxTree::parse`) runs its compile through [`run`] (the command line
//! keeps its own thread, D-091): on a new thread with
//! [`COMPILE_STACK_BYTES`] of stack (D-005, D-043), whose work is wrapped in
//! the one `catch_unwind` the product keeps (`AGENTS.md`, "No panic, no
//! unsafe, no leak"). A panic is a compiler defect, never an expected result:
//! it becomes [`CompilerFailure::Internal`] for the stage that ran, the
//! caller's process and thread go on, and every test treats a caught panic as
//! a failure. All compile state is made on the thread and dropped there, so
//! nothing a panic interrupted is observed afterwards.
//!
//! This module is the one exempt site of `std::panic::catch_unwind` and
//! `std::thread::Builder::stack_size` (`lints/exemptions.tsv`, D-091).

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

use std::any::Any;
use std::panic::AssertUnwindSafe;

use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};

pub use crate::program::COMPILE_STACK_BYTES;

/// Runs `work` on a new thread of [`COMPILE_STACK_BYTES`] named `name` and
/// returns its result. `work` borrows from the caller, which waits for it;
/// what it owns drops on the new thread, or on the caller's when the thread
/// cannot start.
///
/// # Errors
///
/// [`CompilerFailure::Internal`] at `stage` when the thread cannot start or
/// `work` panics.
pub fn run<T: Send>(
    name: &str,
    stage: CompilerStage,
    work: impl FnOnce() -> T + Send,
) -> Result<T, CompilerFailure> {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .name(name.to_string())
            .stack_size(COMPILE_STACK_BYTES)
            .spawn_scoped(scope, || std::panic::catch_unwind(AssertUnwindSafe(work)))
            .map_err(|error| {
                internal(stage, format!("cannot start the compile thread: {error}"))
            })?;
        match thread.join() {
            Ok(Ok(value)) => Ok(value),
            // A panic that `catch_unwind` did not catch, such as one in the
            // drop of the work's result, ends the thread; its join holds it.
            Ok(Err(payload)) | Err(payload) => Err(internal(stage, panic_message(&*payload))),
        }
    })
}

fn internal(stage: CompilerStage, message: String) -> CompilerFailure {
    CompilerFailure::Internal {
        stage,
        span: None,
        message,
    }
}

/// The message of a caught panic: its text when it has one.
fn panic_message(payload: &(dyn Any + Send)) -> String {
    let text = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str));
    match text {
        Some(text) => format!("the compiler panicked: {text}"),
        None => "the compiler panicked".to_string(),
    }
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_work_runs_on_its_own_named_thread() {
        let caller = std::thread::current().id();
        let (name, other) = run("compile-probe", CompilerStage::Parse, || {
            (
                std::thread::current().name().map(str::to_string),
                std::thread::current().id() != caller,
            )
        })
        .unwrap();
        assert_eq!(name.as_deref(), Some("compile-probe"));
        assert!(other);
    }

    #[test]
    fn the_work_borrows_from_the_caller() {
        let text = String::from("borrowed");
        assert_eq!(
            run("compile-probe", CompilerStage::Infer, || text.len()),
            Ok(8)
        );
    }

    /// The backstop's own test: the one panic a test may cause on purpose.
    #[test]
    fn a_panic_is_an_internal_failure_of_the_stage() {
        let failure = run("compile-probe", CompilerStage::Infer, || -> u8 {
            panic!("probe {}", 1)
        });
        assert_eq!(
            failure,
            Err(CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "the compiler panicked: probe 1".to_string(),
            })
        );
        let failure = run("compile-probe", CompilerStage::Parse, || -> u8 {
            std::panic::panic_any(7_u8)
        });
        assert_eq!(
            failure,
            Err(CompilerFailure::Internal {
                stage: CompilerStage::Parse,
                span: None,
                message: "the compiler panicked".to_string(),
            })
        );
    }
}
