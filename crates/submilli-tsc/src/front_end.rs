//! The front end behind the API (`compile`, `typechecker::infer`): one
//! program over the caller's sources in memory, checked by the pin's checker
//! in `submilli` mode, its diagnostics projected onto the contract's
//! [`Diagnostic`], and the checked program lowered to the contract's
//! [`TypedAst`] (`lowering`).
//!
//! The program's options are `submilli` mode's: `strict`, and the pin's
//! defaults at the newest language level for everything else. Its library is
//! the bundled `lib.esnext.full.d.ts`, as the command line's, until INT-002
//! builds the global scope from the runtime's declarations (D-092). Each
//! source is a root file of the program at a path the front end gives it
//! ([`SCRIPT_PATH`], or `/<module>.ts` for a package module), so a
//! package's relative imports resolve between its modules.
//!
//! The projection of the pin's diagnostics is `sources`' (D-096). A
//! program that fails at its boundary gives one [`CompileError`] with the
//! failure, located in the caller's file when its span is in one.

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

use submilli_tsc_contract::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_tsc_contract::{Diagnostic, FileId, ModulePath, Severity, Span, TypedAst};

use crate::ast::Ast;
use crate::boundary::{self, ProgramFailure};
use crate::flags::ModuleDetectionKind;
use crate::frontend::bundled;
use crate::frontend::compiler::{ProgramInput, ProgramOptions, new_cached_fs_compiler_host};
use crate::hashing::KeyedState;
use crate::memory_fs::MemoryFs;
use crate::prelude::{CompilerOptions, Node, SyntaxKind, Tristate};
use crate::program::{self, Program};
use crate::sources::Files;
pub use crate::sources::SourceModule;
use crate::syntax_tree::SyntaxTree;
use submilli_tsc_core::byte_text::{
    decode_js_string_rune_with_byte_len, port_form_from_utf8, text_byte_offset,
};

/// The program path of a script.
pub const SCRIPT_PATH: &str = "/script.ts";

/// The library of a checked program until INT-002 (the command line's).
pub const LIBRARY: &str = "lib.esnext.full.d.ts";

/// The most segments a package module's name may have (D-097): the
/// program reads a file's every ancestor directory (its package scope) and
/// keeps each one's path, work quadratic in a name's depth.
pub const MAX_MODULE_SEGMENTS: usize = 32;

/// The program path of the package module `module` (`util`,
/// `internal/math`): `/<module>.ts`. `None` for a module this mapping cannot
/// give a path of its own until INT-003 resolves modules by `ModulePath`
/// (D-097): a path that is not package-relative (empty, with an empty, `.`
/// or `..` segment, a `\` or a `:`), and a name the program would read as a
/// TypeScript declaration file (a last segment ending in `.d` or holding
/// `.d.`, as `types.d` or `x.d.css`), or a name of more than
/// [`MAX_MODULE_SEGMENTS`] segments. The path is in the port form, as a
/// program names its files (`byte_text::UNIT_MARKER`): an import of the
/// module, read from the importer's text in that form, finds it.
pub fn module_path(module: &str) -> Option<String> {
    let relative = !module.is_empty()
        && !module.contains(['\\', ':'])
        && module
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."));
    let shallow = module.split('/').nth(MAX_MODULE_SEGMENTS).is_none();
    let last = module.rsplit('/').next().unwrap_or(module);
    let declaration = last.ends_with(".d") || last.contains(".d.");
    (relative && shallow && !declaration).then(|| port_form_from_utf8(format!("/{module}.ts")))
}

/// Parses `source` alone: its syntactic diagnostics and the module
/// specifiers of its top-level import declarations, in order.
///
/// # Errors
///
/// The program's one failure.
pub fn parse(source: &str, file: FileId) -> Result<(SyntaxTree, Vec<Diagnostic>), CompileError> {
    let module = SourceModule {
        path: SCRIPT_PATH,
        file,
        text: source,
    };
    let modules = [module];
    let options = program_options(&modules, Library::None)?;
    let program = boundary::load_program(options).map_err(|failure| located(failure, &modules))?;
    let read = boundary::read_program(&program, CompilerStage::Parse, |program| {
        parsed_facts(program, &modules)
    })
    .map_err(|failure| located(failure, &modules))?;
    let (imports, diagnostics) = read.map_err(CompileError::from)?;
    Ok((SyntaxTree::new(file, source, imports), diagnostics))
}

/// The import specifiers and the projected syntactic diagnostics of the one
/// source of a parse.
fn parsed_facts(
    program: &Program,
    modules: &[SourceModule<'_>],
) -> Result<(Vec<String>, Vec<Diagnostic>), CompilerFailure> {
    let files = Files::of(program, modules, CompilerStage::Parse)?;
    let root = files.only()?;
    let diagnostics = files.project_all(&program::get_syntactic_diagnostics(program, root))?;
    Ok((import_specifiers(program.ast(), root), diagnostics))
}

/// Checks `modules` as one program and lowers it for `package_name`, whose
/// modules other than the root are `internal_modules` (none for a script):
/// the diagnostics of the check (not the syntactic ones, which are the
/// parse's), and the typed AST, which is empty, never partial, when the
/// check or the lowering reports an error.
///
/// # Errors
///
/// The program's one failure.
pub fn check(
    package_name: &str,
    modules: &[SourceModule<'_>],
    internal_modules: &[&ModulePath],
) -> Result<(TypedAst, Vec<Diagnostic>), CompileError> {
    let options = program_options(modules, Library::Bundled)?;
    let checked = boundary::check_program(
        options,
        |program, diagnostics| -> Result<_, CompilerFailure> {
            let files = Files::of(program, modules, CompilerStage::Infer)?;
            // With a syntactic diagnostic anywhere, the pin's diagnostics are
            // the syntactic ones only: those of the caller's files are the
            // parse's to report, and nothing was checked.
            let syntax_errors = files
                .roots()
                .any(|root| !program::get_syntactic_diagnostics(program, root).is_empty());
            let reported: Vec<_> = diagnostics
                .iter()
                .filter(|diagnostic| !(syntax_errors && files.is_source(diagnostic.file)))
                .cloned()
                .collect();
            let mut projected = files.project_all(&reported)?;
            if syntax_errors || has_errors(&projected) {
                return Ok((TypedAst::with_package(package_name), projected));
            }
            match crate::lowering::lower(program, &files, package_name, internal_modules)? {
                Ok(typed_ast) => Ok((typed_ast, projected)),
                Err(errors) => {
                    projected.extend(errors);
                    Ok((TypedAst::with_package(package_name), projected))
                }
            }
        },
    )
    .map_err(|failure| located(failure, modules))?;
    checked.map_err(CompileError::from)
}

/// Whether `diagnostics` has an error.
pub fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
}

/// Which library a program loads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Library {
    /// None, and no module resolution: a parse.
    None,
    /// [`LIBRARY`].
    Bundled,
}

/// The options of a program of `modules` in `submilli` mode.
fn program_options(
    modules: &[SourceModule<'_>],
    library: Library,
) -> Result<ProgramOptions, CompilerFailure> {
    // The `noembed` build reads the library from files next to the
    // executable, which an API compile never reads (D-006): it has no
    // library to check with until INT-002 (D-092).
    if library == Library::Bundled && !bundled::EMBEDDED {
        return Err(CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "this build has no embedded library to check with (the `noembed` \
                      feature); the API checks only in the default build until INT-002"
                .to_string(),
        });
    }
    let fs = bundled::wrap_fs(Rc::new(MemoryFs::new(
        modules
            .iter()
            .map(|module| (module.path.to_string(), module.text.to_string())),
    )));
    // A Submilli script or module is a module, as upstream's are: its top
    // level is its own, never the global scope (D-092).
    let compiler_options = CompilerOptions {
        strict: Tristate::True,
        module_detection: ModuleDetectionKind::FORCE,
        ..CompilerOptions::default()
    };
    let input = ProgramInput::new(
        Rc::new(compiler_options),
        modules
            .iter()
            .map(|module| module.path.to_string())
            .collect(),
        Some(match library {
            Library::None => Vec::new(),
            Library::Bundled => vec![LIBRARY.to_string()],
        }),
        "/".to_string(),
    );
    // The host's file system caches hash under keys of their own (D-080).
    let keys = KeyedState::from_entropy()
        .map_err(|error| error.into_compiler_failure(CompilerStage::Parse))?;
    Ok(ProgramOptions {
        host: new_cached_fs_compiler_host("/", fs, &library_directory(), None, &keys),
        config: Rc::new(input),
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: None,
        skip_module_resolution: library == Library::None,
    })
}

/// The embedded library's directory, `bundled:///libs`; none in the
/// `noembed` build, whose directory is the executable's, which an API
/// compile does not ask the operating system for (D-006).
fn library_directory() -> String {
    if bundled::EMBEDDED {
        bundled::lib_path()
    } else {
        String::new()
    }
}

/// The module specifiers of the top-level import declarations of `root`
/// that are string literals (another specifier is an error the check
/// reports, TS1141, and names no module).
fn import_specifiers(ast: &Ast, root: Node) -> Vec<String> {
    root.statements(ast)
        .iter()
        .filter(|statement| statement.kind(ast) == SyntaxKind::ImportDeclaration)
        .map(|statement| statement.module_specifier(ast))
        .filter(|specifier| specifier.kind(ast) == SyntaxKind::StringLiteral)
        .map(|specifier| literal_text(specifier.text(ast)))
        .collect()
}

/// Upstream's escape of a lone surrogate in literal text (its
/// `literal_units`): the marker, then the code point naming the surrogate.
const LITERAL_MARKER: char = '\u{10FFFE}';
/// The code point after [`LITERAL_MARKER`] that names U+D800.
const LITERAL_SURROGATE_BASE: u32 = 0x10_0000;
const SURROGATES: std::ops::RangeInclusive<u32> = 0xD800..=0xDFFF;
const HIGH_SURROGATES: std::ops::RangeInclusive<u32> = 0xD800..=0xDBFF;
const LOW_SURROGATES: std::ops::RangeInclusive<u32> = 0xDC00..=0xDFFF;

/// The value of a string literal, given in the port form, as upstream's
/// lexer writes literal text: each lone surrogate as [`LITERAL_MARKER`] and
/// the code point naming it, a low half after a lone high half joined into
/// one character, and a genuine [`LITERAL_MARKER`] written twice (upstream's
/// `push_lone_surrogate` and `push_literal_char`). An import specifier is
/// this text, so the facade classifies imports as upstream does.
pub fn literal_text(port: &str) -> String {
    let mut out = String::with_capacity(port.len());
    let mut rest = port;
    while !rest.is_empty() {
        let (rune, size, _) = decode_js_string_rune_with_byte_len(rest);
        let Some(after) = rest.get(size..).filter(|_| size > 0) else {
            break;
        };
        rest = after;
        if SURROGATES.contains(&rune) {
            push_lone_surrogate(&mut out, rune);
        } else {
            push_literal_char(
                &mut out,
                char::from_u32(rune).unwrap_or(char::REPLACEMENT_CHARACTER),
            );
        }
    }
    out
}

/// Upstream's `push_lone_surrogate` for the surrogate `unit`.
fn push_lone_surrogate(out: &mut String, unit: u32) {
    let named = unit
        .checked_sub(0xD800)
        .and_then(|offset| LITERAL_SURROGATE_BASE.checked_add(offset))
        .and_then(char::from_u32)
        .unwrap_or(char::REPLACEMENT_CHARACTER);
    if LOW_SURROGATES.contains(&unit)
        && let Some(high) = trailing_high_surrogate(out)
        && let Ok(low) = u16::try_from(unit)
        && let Some(Ok(pair)) = char::decode_utf16([high, low]).next()
    {
        // Drop the marker and the name the high half was written as.
        out.pop();
        out.pop();
        push_literal_char(out, pair);
        return;
    }
    out.push(LITERAL_MARKER);
    out.push(named);
}

/// Upstream's `trailing_high_surrogate`: the lone high surrogate that ends
/// `out`, named after an odd run of markers.
fn trailing_high_surrogate(out: &str) -> Option<u16> {
    let mut tail = out.chars().rev();
    let high = tail.next().and_then(named_surrogate)?;
    if !HIGH_SURROGATES.contains(&u32::from(high)) {
        return None;
    }
    let markers = tail.take_while(|c| *c == LITERAL_MARKER).count();
    (markers & 1 == 1).then_some(high)
}

/// Upstream's `push_literal_char`: `c`, with [`LITERAL_MARKER`] escaped.
fn push_literal_char(out: &mut String, c: char) {
    out.push(c);
    if c == LITERAL_MARKER {
        out.push(LITERAL_MARKER);
    }
}

/// Upstream's `named_surrogate`: the surrogate a code point after
/// [`LITERAL_MARKER`] names.
fn named_surrogate(named: char) -> Option<u16> {
    u32::from(named)
        .checked_sub(LITERAL_SURROGATE_BASE)
        .and_then(|offset| offset.checked_add(0xD800))
        .filter(|unit| SURROGATES.contains(unit))
        .and_then(|unit| u16::try_from(unit).ok())
}

/// A program failure as the caller's: its span, which names a file of the
/// program's `Ast`, mapped to the caller's file id when the failure is
/// located in one of `modules`, and dropped otherwise.
fn located(failure: ProgramFailure, modules: &[SourceModule<'_>]) -> CompileError {
    let ProgramFailure { failure, location } = failure;
    let span = location.and_then(|location| {
        let module = modules
            .iter()
            .find(|module| module.path == location.file_name)?;
        let start = byte_offset(module.text, location.start)?;
        let end = byte_offset(module.text, location.end)?;
        Span::new(module.file, start, end).ok()
    });
    CompileError::from(match failure {
        CompilerFailure::Limit {
            stage,
            message,
            help,
            ..
        } => CompilerFailure::Limit {
            stage,
            span,
            message,
            help,
        },
        CompilerFailure::Internal { stage, message, .. } => CompilerFailure::Internal {
            stage,
            span,
            message,
        },
    })
}

/// The byte offset in `text` of the program's offset `offset`, which counts
/// in the port form of `text`.
fn byte_offset(text: &str, offset: u32) -> Option<u32> {
    let port = port_form_from_utf8(text.to_string());
    let offset = text_byte_offset(&port, i32::try_from(offset).ok()?);
    u32::try_from(offset).ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn a_package_module_has_a_path_below_the_root() {
        assert_eq!(module_path("lib").as_deref(), Some("/lib.ts"));
        assert_eq!(
            module_path("internal/math").as_deref(),
            Some("/internal/math.ts")
        );
        assert_eq!(module_path("a.d/b").as_deref(), Some("/a.d/b.ts"));
        assert_eq!(module_path("data.json").as_deref(), Some("/data.json.ts"));
        let deepest = vec!["d"; MAX_MODULE_SEGMENTS].join("/");
        assert_eq!(module_path(&deepest), Some(format!("/{deepest}.ts")));
        assert_eq!(module_path(&format!("{deepest}/m")), None);
        assert_eq!(
            module_path("a\u{FDD0}b").as_deref(),
            Some("/a\u{FDD0}\u{FDD0}b.ts")
        );
        for unsupported in [
            "",
            "/lib",
            "lib/",
            "a//b",
            "./lib",
            "../lib",
            "a/../b",
            "a\\b",
            "c:lib",
            "types.d",
            "x/types.d",
            "x.d.css",
        ] {
            assert_eq!(module_path(unsupported), None, "{unsupported:?}");
        }
    }

    #[test]
    fn a_program_offset_is_a_byte_offset_of_the_callers_text() {
        assert_eq!(byte_offset("a\u{FDD0}b", 7), Some(4));
        assert_eq!(byte_offset("a\u{FDD0}b", u32::MAX), None);
    }

    #[test]
    fn only_the_embedded_library_is_checked_with() {
        // The default build checks with the embedded library; the `noembed`
        // build has none for the API and asks the system for no directory.
        let options = program_options(&[], Library::Bundled);
        if bundled::EMBEDDED {
            assert!(options.is_ok());
            assert_eq!(library_directory(), "bundled:///libs");
        } else {
            assert!(matches!(
                options,
                Err(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    ..
                })
            ));
            assert_eq!(library_directory(), "");
        }
        assert!(program_options(&[], Library::None).is_ok());
    }

    #[test]
    fn a_module_the_program_has_no_file_of_is_an_internal_failure() {
        let module = SourceModule {
            path: "/lib.ts",
            file: FileId(0),
            text: "export {};",
        };
        let modules = [module];
        let program =
            boundary::load_program(program_options(&modules, Library::None).unwrap()).unwrap();
        assert!(Files::of(&program, &modules, CompilerStage::Parse).is_ok());
        let missing = SourceModule {
            path: "/missing.ts",
            file: FileId(3),
            text: "",
        };
        let failure = Files::of(&program, &[module, missing], CompilerStage::Infer).err();
        assert!(
            matches!(
                failure,
                Some(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: Some(span),
                    ..
                }) if span == Span::at(FileId(3))
            ),
            "{failure:?}"
        );
    }

    #[test]
    fn literal_text_is_upstreams() {
        // Upstream's lexer: `"\uD800x"` is the marker, the name of U+D800
        // and `x`; a genuine marker is doubled; halves join.
        let lone = format!(
            "{}x",
            submilli_tsc_core::byte_text::encode_js_string_rune(0xD800)
        );
        assert_eq!(literal_text(&lone), "\u{10FFFE}\u{100000}x");
        let low = submilli_tsc_core::byte_text::encode_js_string_rune(0xDFFF);
        assert_eq!(literal_text(&low), "\u{10FFFE}\u{1007FF}");
        let halves = format!(
            "{}{}",
            submilli_tsc_core::byte_text::encode_js_string_rune(0xD83D),
            submilli_tsc_core::byte_text::encode_js_string_rune(0xDE00)
        );
        assert_eq!(literal_text(&halves), "\u{1F600}");
        assert_eq!(literal_text("a\u{10FFFE}"), "a\u{10FFFE}\u{10FFFE}");
        assert_eq!(
            literal_text(&port_form_from_utf8("\u{FDD0}".to_string())),
            "\u{FDD0}"
        );
        assert_eq!(literal_text("submilli:fs"), "submilli:fs");
        assert_eq!(literal_text(""), "");
    }
}
