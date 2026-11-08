//! The runtime's front-end entry points of `compile.rs` (upstream
//! `submilli-engine` at the contract pin, `docs/runtime-contract.md` §1.2):
//! `parse_script` with `ParsedScript` and `ScriptImports`,
//! `typecheck_checked` and `typecheck_to_typed_ast`, with upstream's
//! signatures and behavior except the approved rows of
//! `docs/contract-divergences.md` (CD-001: the syntax tree is this
//! compiler's, `SyntaxTree`).
//!
//! Each entry point runs its compile on a compile thread behind the one
//! panic backstop (`compile_thread`); callers need not give it a big stack.
//! Until INT-002 the global scope is the bundled library, not the runtime's
//! prelude, host and standard-library declarations (D-092), and until
//! INT-008 no Submilli rule runs after the check.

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

use submilli_tsc_contract::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_tsc_contract::{Diagnostic, FileId, PackageDeclaration, Severity, TypedAst};

use crate::front_end::has_errors;
use crate::syntax_tree::SyntaxTree;

/// Upstream's `runtime::TOOLS_PACKAGE` (`runtime/tools.rs:36`): the package
/// of the session's application tools.
const TOOLS_PACKAGE: &str = "@tools";

/// The package names of upstream's core standard library,
/// `stdlib_package_declarations()` (`stdlib/mod.rs:201-217` at the pin),
/// and of its optional packages (`OptionalPackage::ALL`). INT-002 replaces
/// them with the declarations themselves.
const STDLIB_PACKAGES: [&str; 13] = [
    "submilli:code",
    "submilli:crypto",
    "submilli:embedding",
    "submilli:fs",
    "submilli:git",
    "submilli:http",
    "submilli:llm",
    "submilli:secrets",
    "submilli:security",
    "submilli:session",
    "submilli:url",
    "submilli:uuid",
    "submilli:variables",
];
const OPTIONAL_PACKAGES: [&str; 2] = ["submilli:agents", "submilli:skills"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptImports {
    pub stdlib: BTreeSet<String>,
    pub registry_packages: BTreeSet<String>,
    pub mcp_servers: BTreeSet<String>,
    /// The script imports `@tools`, the session's application tools.
    pub tools: bool,
}

#[derive(Clone, Debug)]
pub struct ParsedScript {
    file: FileId,
    source: String,
    failure: Option<CompileError>,
    ast: SyntaxTree,
    diagnostics: Vec<Diagnostic>,
}

impl ParsedScript {
    pub fn external_imports(&self) -> Result<ScriptImports, CompileError> {
        let stdlib: Vec<PackageDeclaration> = STDLIB_PACKAGES
            .iter()
            .map(|name| PackageDeclaration::with_package(*name))
            .collect();
        self.external_imports_with_stdlib(&stdlib)
    }

    /// Classify imports using declarations the caller already prepared, without
    /// constructing the standard library a second time.
    pub fn external_imports_with_stdlib(
        &self,
        stdlib: &[PackageDeclaration],
    ) -> Result<ScriptImports, CompileError> {
        let stdlib_names: BTreeSet<&str> = stdlib
            .iter()
            .map(|defs| defs.package_name.as_str())
            .collect();
        let mut imports = ScriptImports::default();
        for module in self.ast.imports() {
            if submilli_tsc_contract::source::is_relative_specifier(module) {
                continue;
            }
            if let Some(server) = module.strip_prefix("@mcp/") {
                imports.mcp_servers.insert(server.to_string());
            } else if module == TOOLS_PACKAGE {
                imports.tools = true;
            } else if stdlib_names.contains(module.as_str())
                || OPTIONAL_PACKAGES.contains(&module.as_str())
            {
                // An optional package counts as stdlib whether or not the embedder
                // enables it: a disabled one is reported as unavailable, never
                // looked up as a registry package.
                imports.stdlib.insert(module.clone());
            } else {
                imports.registry_packages.insert(module.clone());
            }
        }
        Ok(imports)
    }

    pub fn has_errors(&self) -> bool {
        self.failure.is_some() || has_errors(&self.diagnostics)
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
}

pub fn parse_script(source: &str, file: FileId) -> ParsedScript {
    crate::compile_thread::run("submilli-tsc-parse", CompilerStage::Parse, || {
        parse_script_here(source, file)
    })
    .unwrap_or_else(|failure| failed_parse(source, file, failure.into()))
}

/// `parse_script` on the calling thread.
fn parse_script_here(source: &str, file: FileId) -> ParsedScript {
    match crate::front_end::parse(source, file) {
        Ok((ast, diagnostics)) => ParsedScript {
            file,
            source: source.to_owned(),
            failure: None,
            ast,
            diagnostics,
        },
        Err(error) => failed_parse(source, file, error),
    }
}

/// The parsed script of a parse that failed with `error`.
fn failed_parse(source: &str, file: FileId, error: CompileError) -> ParsedScript {
    ParsedScript {
        file,
        source: source.to_owned(),
        diagnostics: error.clone().into_diagnostics(file),
        failure: Some(error),
        ast: SyntaxTree::new(file, "", Vec::new()),
    }
}

/// Run the front-end (infer → check) and return the typed AST alongside the
/// accumulated diagnostics. Shared by [`typecheck_checked`] and
/// [`typecheck_to_typed_ast`]; the typed AST is only meaningful when the
/// diagnostics are error-free.
fn front_end(
    source: &str,
    parsed: &ParsedScript,
    packages: &[&PackageDeclaration],
) -> Result<(TypedAst, Vec<Diagnostic>), CompileError> {
    if source != parsed.source {
        return Err(CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "parsed script does not belong to the supplied source".into(),
        }
        .into());
    }
    if let Some(error) = &parsed.failure {
        return Err(error.clone());
    }
    let mut diags = parsed.diagnostics.clone();
    let (ta, infer_diags) = crate::typechecker::infer::infer_script(
        source,
        submilli_tsc_contract::mangle::USER_PACKAGE,
        &parsed.ast,
        packages,
        &[],
    )
    .map_err(|error| error.with_prior_diagnostics(&diags))?;
    diags.extend(infer_diags);
    Ok((ta, diags))
}

/// Typecheck only — runs the front-end and stops before codegen. Returns
/// `Ok(warnings)` when the program is error-free (warnings are non-fatal),
/// `Err(diagnostics)` if any phase errors. Backs `submilli check`.
pub fn typecheck_checked(source: &str, file: FileId) -> Result<Vec<Diagnostic>, CompileError> {
    crate::compile_thread::run("submilli-tsc-typecheck", CompilerStage::Infer, || {
        typecheck_script(source, file)
    })
    .unwrap_or_else(|failure| Err(failure.into()))
    .map_err(|error| with_limit_span_cut(error, |span_file| (span_file == file).then_some(source)))
}

fn typecheck_script(source: &str, file: FileId) -> Result<Vec<Diagnostic>, CompileError> {
    let parsed = parse_script_here(source, file);
    let (_ta, diags) = front_end(source, &parsed, &[])?;
    if has_errors(&diags) {
        return Err(diags.into());
    }
    Ok(warnings_only(diags))
}

/// Typecheck and return the typed AST together with every diagnostic, errors
/// included. For tools that inspect what the typechecker inferred — the
/// TypeScript baseline comparison in `crates/conformance` — rather than compile.
/// The typed AST is only meaningful where the diagnostics are error-free.
pub fn typecheck_to_typed_ast(source: &str, file: FileId) -> (TypedAst, Vec<Diagnostic>) {
    let result = crate::compile_thread::run("submilli-tsc-typecheck", CompilerStage::Infer, || {
        let parsed = parse_script_here(source, file);
        front_end(source, &parsed, &[])
    })
    .unwrap_or_else(|failure| Err(failure.into()));
    match result {
        Ok((ta, diags)) => (ta, diags),
        Err(error) => (
            TypedAst::new(),
            with_limit_span_cut(error, |span_file| (span_file == file).then_some(source))
                .into_diagnostics(file),
        ),
    }
}

/// Upstream's `CompileError::with_limit_span_cut` (`compiler_error.rs`, crate
/// private there): cuts a limit failure's span to its first line. `text_of`
/// returns a file's source.
fn with_limit_span_cut<'a>(
    mut error: CompileError,
    text_of: impl Fn(FileId) -> Option<&'a str>,
) -> CompileError {
    if let Some(CompilerFailure::Limit {
        span: Some(span), ..
    }) = &mut error.fatal
        && let Some(text) = text_of(span.file)
    {
        *span = span.first_line_of(text);
    }
    error
}

fn warnings_only(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Warning)
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use submilli_tsc_contract::Span;

    use super::*;

    fn limit(span: Option<Span>) -> CompileError {
        CompilerFailure::Limit {
            stage: CompilerStage::Infer,
            span,
            message: "too big".to_string(),
            help: Vec::new(),
        }
        .into()
    }

    #[test]
    fn a_limit_span_is_cut_to_its_first_line_in_its_own_file() {
        let text = "let a = [\n  1,\n];";
        let file = FileId(2);
        let whole = Span::new(file, 8, 16).unwrap();
        let cut = with_limit_span_cut(limit(Some(whole)), |span_file| {
            (span_file == file).then_some(text)
        });
        assert_eq!(cut, limit(Some(Span::new(file, 8, 9).unwrap())));
        let elsewhere = Span::new(FileId(3), 8, 16).unwrap();
        let kept = with_limit_span_cut(limit(Some(elsewhere)), |span_file| {
            (span_file == file).then_some(text)
        });
        assert_eq!(kept, limit(Some(elsewhere)));
        let internal: CompileError = CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: Some(whole),
            message: "broken".to_string(),
        }
        .into();
        assert_eq!(
            with_limit_span_cut(internal.clone(), |_| Some(text)),
            internal
        );
    }
}
