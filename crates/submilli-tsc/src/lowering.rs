//! Lowering of a checked program to the contract's [`TypedAst`].
//!
//! INT-004 to INT-006 build the lowering. Until then it expresses no
//! construct: a source with no statement lowers to the empty typed AST of its
//! package (with, as upstream's, an entry of no exports in
//! `internal_modules` for each module of a package but the root), and each
//! top-level statement of a source is a lowering error naming its kind
//! (STC0025, `docs/diagnostics.md`). Until PRF-001 adds the
//! syntax gate, this is how a construct the lowering cannot express is
//! rejected: with a diagnostic, never a crash or a partial typed AST (D-087).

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

use submilli_tsc_contract::compiler_error::CompilerFailure;
use submilli_tsc_contract::typed_ast::InternalModuleExports;
use submilli_tsc_contract::{Diagnostic, ModulePath, Severity, TypedAst};

use crate::program::Program;
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;

/// The typed AST of the checked program `files` for `package_name`, whose
/// modules other than the root are `internal_modules`, or the lowering
/// errors of the constructs it cannot express (STC0025).
///
/// # Errors
///
/// An internal failure for a statement whose range does not fit its file.
pub fn lower(
    program: &Program,
    files: &Files<'_>,
    package_name: &str,
    internal_modules: &[&ModulePath],
) -> Result<Result<TypedAst, Vec<Diagnostic>>, CompilerFailure> {
    let ast = program.ast();
    let mut errors = Vec::new();
    for root in files.roots() {
        for statement in root.statements(ast).iter() {
            let start = get_token_pos_of_node(ast, statement, root, false);
            errors.push(Diagnostic {
                severity: Severity::Error,
                span: files.span(root, start, statement.end(ast))?,
                message: format!(
                    "this compiler cannot lower a `{:?}` to the runtime's typed AST yet",
                    statement.kind(ast)
                ),
                help: vec![
                    "the program type checks, but it cannot be compiled to run until the lowering supports this construct".to_string(),
                ],
                notes: Vec::new(),
            });
        }
    }
    if errors.is_empty() {
        // Upstream records each non-root module's exports (its
        // `infer_package_checked`); a module of no statement has none.
        let mut typed_ast = TypedAst::with_package(package_name);
        for module in internal_modules {
            typed_ast
                .internal_modules
                .insert((*module).clone(), InternalModuleExports::default());
        }
        Ok(Ok(typed_ast))
    } else {
        Ok(Err(errors))
    }
}
