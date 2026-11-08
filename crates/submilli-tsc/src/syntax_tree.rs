//! This compiler's syntax tree at the API, where upstream passes its `Ast`
//! (CD-001, approved): what `ParsedScript` holds and what the `infer` entry
//! points take.
//!
//! A parsed file belongs to the `Ast` of the program that parsed it, which
//! is not `Send` and goes with its program (`docs/architecture.md`), while
//! a parsed script moves between threads (the runtime parses on a request
//! thread and compiles on a compiler thread). So the tree a caller holds is
//! the parse's result: the file, the source it was parsed from and the
//! module specifiers of its imports; the program that checks it parses the
//! source again, which gives the same tree (D-093).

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

use submilli_tsc_contract::compiler_error::{CompileError, CompilerStage};
use submilli_tsc_contract::source::SourceError;
use submilli_tsc_contract::{Diagnostic, FileId, Span};

/// A source file parsed by this compiler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxTree {
    file: FileId,
    source: String,
    imports: Vec<String>,
}

impl SyntaxTree {
    /// Parses `source` as the file `file`: the tree and its syntactic
    /// diagnostics, errors included. The parse runs on a compile thread
    /// (`compile_thread`).
    ///
    /// # Errors
    ///
    /// The parse's one failure: a limit, or an internal error.
    pub fn parse(
        source: &str,
        file: FileId,
    ) -> Result<(SyntaxTree, Vec<Diagnostic>), CompileError> {
        crate::compile_thread::run("submilli-tsc-parse", CompilerStage::Parse, || {
            crate::front_end::parse(source, file)
        })
        .unwrap_or_else(|failure| Err(failure.into()))
    }

    pub(crate) fn new(file: FileId, source: &str, imports: Vec<String>) -> Self {
        Self {
            file,
            source: source.to_string(),
            imports,
        }
    }

    /// The file the tree was parsed as.
    pub(crate) fn file(&self) -> FileId {
        self.file
    }

    /// The source the tree was parsed from.
    pub(crate) fn source(&self) -> &str {
        &self.source
    }

    /// The module specifiers of the top-level import declarations, in order.
    pub(crate) fn imports(&self) -> &[String] {
        &self.imports
    }

    /// Checks that the tree was parsed from `source` as `file`, as upstream's
    /// inference validates a caller's `Ast` against its source
    /// (`Ast::validate_source`).
    pub(crate) fn validate_source(&self, source: &str, file: FileId) -> Result<(), SourceError> {
        SourceError::check_source_len(source.len())?;
        if self.file != file || self.source != source {
            return Err(SourceError::InvalidSpan {
                span: Span::at(file),
                reason: "the syntax tree was not parsed from this source",
            });
        }
        Ok(())
    }
}
