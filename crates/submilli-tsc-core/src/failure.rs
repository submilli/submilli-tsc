//! Fatal failures of a program's compilation, and their mapping onto the
//! runtime's `CompilerFailure`.
//!
//! Two causes end a compilation: an [`InternalError`], where the compiler
//! meets a state that the pin asserts is impossible (a Go `panic`, a
//! `Debug.assert`, a nil dereference), and a [`LimitExceeded`], where a
//! bound or allowance of the program's [`Budget`](crate::budget::Budget)
//! runs out. Either one propagates with `?`, alone or as a [`Fatal`], or is
//! latched in the program's budget where the code that meets it cannot
//! return a `Result` yet; the per-program boundary turns it into one
//! [`CompilerFailure`] with the stage it ran and publishes nothing partial.
//!
//! [`CompilerStage`], [`CompilerFailure`], [`FileId`] and [`Span`] have the
//! runtime's shape, field for field (`compiler_error.rs` and `span.rs` of
//! the interpreter crate of `submilli-public`, `docs/runtime-contract.md`
//! §1.3). They are this compiler's own copies until INT-001 moves them into
//! the contract crate and completes the mirror (the reserved file ids,
//! `Span::new`, `Span::text`, `Span::first_line_of`, serde, `CompileError`).
//! `InternalError`, `LimitExceeded` and `Fatal` are submilli-tsc2's
//! (`crates/core/src/failure.rs` at `5dd7095`); they are not contract types.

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

use std::borrow::Cow;

use crate::budget::{Bound, Counter};

/// The runtime's `FileId`: the file a [`Span`] points at. Here it is the file
/// id of the program's `Ast`, which means nothing once the program drops.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileId(pub u32);

impl FileId {
    /// The first id the runtime reserves for files with no source text.
    pub const FIRST_RESERVED: u32 = u32::MAX - 24;
    /// The virtual location of a failure that has no source span.
    pub const COMPILER: FileId = FileId(Self::FIRST_RESERVED);
}

/// The runtime's `Span`: a byte range of one file.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
}

impl Span {
    /// The runtime's zero-length placeholder anchored to `file`.
    #[must_use]
    pub const fn at(file: FileId) -> Self {
        Self {
            file,
            start: 0,
            end: 0,
        }
    }
}

/// The runtime's compiler stages; this compiler runs `Parse` and `Infer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompilerStage {
    Parse,
    Infer,
    Codegen,
}

/// The runtime's fatal compiler failure, field for field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompilerFailure {
    Limit {
        stage: CompilerStage,
        span: Option<Span>,
        message: String,
        help: Vec<String>,
    },
    Internal {
        stage: CompilerStage,
        span: Option<Span>,
        message: String,
    },
}

impl std::fmt::Display for CompilerFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (category, stage, message) = match self {
            Self::Limit { stage, message, .. } => ("compiler limit", stage, message),
            Self::Internal { stage, message, .. } => ("internal compiler failure", stage, message),
        };
        write!(f, "{category} during {stage:?}: {message}")
    }
}

impl std::error::Error for CompilerFailure {}

/// A broken internal invariant: the compiler met a state the pin asserts is
/// impossible. Never a source error; the message is for the compiler's
/// maintainers and names the function, the invariant and the ids involved.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InternalError {
    message: Cow<'static, str>,
    span: Option<Span>,
}

impl InternalError {
    pub fn new(message: impl Into<Cow<'static, str>>) -> Self {
        Self {
            message: message.into(),
            span: None,
        }
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    #[must_use]
    pub const fn span(&self) -> Option<Span> {
        self.span
    }

    /// Locates the error at `span` unless it is already located.
    pub fn with_span(mut self, span: Span) -> Self {
        self.span.get_or_insert(span);
        self
    }

    pub fn into_compiler_failure(self, stage: CompilerStage) -> CompilerFailure {
        CompilerFailure::Internal {
            stage,
            span: self.span,
            message: self.message.into_owned(),
        }
    }
}

impl std::fmt::Display for InternalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for InternalError {}

/// Which limit ran out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LimitReason {
    /// A measured size or depth above its bound.
    Bound { bound: Bound, max: u64 },
    /// A cumulative allowance spent.
    Counter { counter: Counter, max: u64 },
}

impl LimitReason {
    #[must_use]
    pub fn message(self) -> String {
        match self {
            Self::Bound { bound, max } => bound.message(max),
            Self::Counter { counter, max } => counter.message(max),
        }
    }

    /// The help for this limit, the runtime's where it has the limit.
    #[must_use]
    pub fn help(self) -> Vec<String> {
        match self {
            Self::Bound { bound, .. } => bound.help(),
            Self::Counter { counter, .. } => counter.help(),
        }
    }
}

/// A limit that ran out, located once a caller knows where.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LimitExceeded {
    reason: LimitReason,
    span: Option<Span>,
}

impl LimitExceeded {
    pub const fn new(reason: LimitReason) -> Self {
        Self { reason, span: None }
    }

    #[must_use]
    pub const fn reason(&self) -> LimitReason {
        self.reason
    }

    #[must_use]
    pub const fn span(&self) -> Option<Span> {
        self.span
    }

    /// Locates the failure at `span` unless it is already located: the
    /// first location recorded wins.
    pub fn with_span(mut self, span: Span) -> Self {
        self.span.get_or_insert(span);
        self
    }

    pub fn into_compiler_failure(self, stage: CompilerStage) -> CompilerFailure {
        CompilerFailure::Limit {
            stage,
            span: self.span,
            message: self.reason.message(),
            help: self.reason.help(),
        }
    }
}

impl std::fmt::Display for LimitExceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason.message())
    }
}

impl std::error::Error for LimitExceeded {}

/// Either fatal cause, for code that can meet both.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fatal {
    Limit(LimitExceeded),
    Internal(InternalError),
}

impl Fatal {
    /// Locates the failure at `span` unless it is already located.
    pub fn with_span(self, span: Span) -> Self {
        match self {
            Self::Limit(limit) => Self::Limit(limit.with_span(span)),
            Self::Internal(internal) => Self::Internal(internal.with_span(span)),
        }
    }

    pub fn into_compiler_failure(self, stage: CompilerStage) -> CompilerFailure {
        match self {
            Self::Limit(limit) => limit.into_compiler_failure(stage),
            Self::Internal(internal) => internal.into_compiler_failure(stage),
        }
    }
}

impl From<LimitExceeded> for Fatal {
    fn from(limit: LimitExceeded) -> Self {
        Self::Limit(limit)
    }
}

impl From<InternalError> for Fatal {
    fn from(internal: InternalError) -> Self {
        Self::Internal(internal)
    }
}

impl std::fmt::Display for Fatal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Limit(limit) => limit.fmt(f),
            Self::Internal(internal) => internal.fmt(f),
        }
    }
}

impl std::error::Error for Fatal {}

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

    // The runtime's `Display` of a failure (`compiler_error.rs`).
    #[test]
    fn a_failure_displays_its_category_stage_and_message() {
        let internal =
            InternalError::new("unknown name id 9").into_compiler_failure(CompilerStage::Infer);
        assert_eq!(
            internal.to_string(),
            "internal compiler failure during Infer: unknown name id 9"
        );
        let limit = LimitExceeded::new(LimitReason::Bound {
            bound: Bound::NameCount,
            max: 3,
        })
        .into_compiler_failure(CompilerStage::Parse);
        let CompilerFailure::Limit { message, help, .. } = &limit else {
            panic!("not a limit: {limit:?}");
        };
        assert_eq!(
            limit.to_string(),
            format!("compiler limit during Parse: {message}")
        );
        assert!(!help.is_empty());
    }

    // The first location recorded wins.
    #[test]
    fn the_first_span_stays() {
        let first = Span::at(FileId(1));
        let second = Span::at(FileId(2));
        let error = InternalError::new("x").with_span(first).with_span(second);
        assert_eq!(error.span(), Some(first));
        let fatal = Fatal::from(LimitExceeded::new(LimitReason::Counter {
            counter: Counter::TypeWork,
            max: 1,
        }))
        .with_span(first)
        .with_span(second);
        let CompilerFailure::Limit { span, .. } = fatal.into_compiler_failure(CompilerStage::Infer)
        else {
            panic!("not a limit");
        };
        assert_eq!(span, Some(first));
    }
}
