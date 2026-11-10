//! `submilli-tsc`: the command line of the compiler (DEL-004).
//!
//! ```text
//! submilli-tsc check <paths>... [--json]
//! ```
//!
//! `check` makes one program of the given source files, which import each
//! other by relative paths and the runtime's packages by name (Submilli's
//! module resolution, I-053), checks it in `submilli` mode with the
//! runtime's declarations, as the API checks a script
//! (`submilli_tsc::command_line`, D-129), and prints its
//! diagnostics: the options are `submilli` mode's (`strict`, every file a
//! module, the library not checked), the library is the global scope
//! rendered from the runtime's prelude, host and standard-library
//! declarations (no `lib.*.d.ts`, D-025), and after the pin's diagnostics
//! come the errors of Submilli's rules: STC0027 for the names only the
//! checker may use, STC0030 for a namespace import's member read as a
//! value, STC0033 for an export of a forgiven prelude import, STC0034 and
//! STC0035 for an import named as the prelude's namespace, value or type.
//! There is no configuration file. The text
//! output is the pin's `--pretty false` form (`file(line,col): error TS1234:
//! message`, Go `diagnosticwriter.WriteFormatDiagnostic`), and an STC
//! diagnostic is `file(line,col): error STC0027: message` with a `help:`
//! line per help. `--json` prints
//! one JSON object instead (see `write_json`); `docs/diagnostics.md` is the
//! specification DIA-001 extends.
//!
//! The check runs through the per-program boundary (`submilli_tsc::boundary`).
//! A program that fails there, at a compiler limit or an internal error,
//! prints one diagnostic instead of its diagnostics: `STC0002` for a limit,
//! `STC0001` for an internal error, with the message and help of the
//! runtime's `CompileError::into_diagnostics` (`docs/diagnostics.md`).
//!
//! Exit status: 0 when no diagnostic is an error, 1 when one is (a limit
//! included), 2 for a command line it cannot read (a path of the library
//! included) or a program it does not check (one holding a file the program
//! reads as a declaration file, D-139, D-142), 3 when the compiler fails
//! (an internal error, or the compile thread cannot start or panics). On a
//! panic nothing is printed on stdout.
//!
//! The pin's diagnostics are those of `tsc --noEmit` on the same files,
//! options and library (Go `execute/tsc/emit.go` `EmitFilesAndReportErrors`,
//! through `GetDiagnosticsOfAnyProgram`), sorted and deduplicated.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::exit
)]

use std::cell::RefCell;
use std::fmt::Write as _;
use std::io::Write as _;
use std::process::ExitCode;
use std::rc::Rc;

use submilli_tsc::ast::Ast;
use submilli_tsc::boundary::{FailureLocation, ProgramFailure};
use submilli_tsc::command_line::{self, StcError};
use submilli_tsc::diagnostics::Category;
use submilli_tsc::frontend::diagnosticwriter::{
    AstDiagnostic, FormattingOptions, Writer, get_ecma_line_and_utf16_character_of_file_position,
    write_format_diagnostics_to,
};
use submilli_tsc::frontend::tspath::{
    ComparePathsOptions, convert_to_relative_path, normalize_path,
};
use submilli_tsc::frontend::vfs::os_current_dir;
use submilli_tsc::frontend::vfs::osvfs::osvfs_fs;
use submilli_tsc::prelude::Diagnostic;
use submilli_tsc::program::{self, Program};
use submilli_tsc::scanner_util::text_bytes;
use submilli_tsc_core::failure::CompilerFailure;
use submilli_tsc_core::hashing::KeyedState;

const USAGE: &str = "usage: submilli-tsc check <paths>... [--json]\n";

const EXIT_ERRORS: u8 = 1;
const EXIT_USAGE: u8 = 2;
const EXIT_INTERNAL: u8 = 3;

/// What `check` prints.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Text,
    Json,
}

/// A command line `submilli-tsc` can run.
struct Check {
    paths: Vec<String>,
    format: Format,
}

/// The output of a check: the program's diagnostics, or its one failure.
struct Report {
    output: Vec<u8>,
    status: u8,
}

/// What `check` ends in: a report on stdout, or a program it does not
/// check (one holding a declaration file), with the message for stderr
/// (in the port form, as the program names files).
enum Outcome {
    Report(Report),
    Refused(String),
}

fn main() -> ExitCode {
    // Port form strings (Go `osutil.Args`), as the program reads paths.
    let args = submilli_tsc::frontend::osutil::args();
    let check = match parse_args(args.get(1..).unwrap_or_default()) {
        Ok(check) => check,
        Err(message) => {
            let _ = write!(std::io::stderr(), "submilli-tsc: {message}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    // The program runs on one thread with the stack size of a compile
    // (`program::COMPILE_STACK_BYTES`); a panic there ends that thread, not
    // the process.
    let worker = std::thread::Builder::new()
        .name("submilli-tsc".to_string())
        .stack_size(program::COMPILE_STACK_BYTES)
        .spawn(move || run_check(&check));
    let report = match worker {
        Ok(handle) => handle.join(),
        Err(err) => {
            let _ = writeln!(
                std::io::stderr(),
                "submilli-tsc: cannot start the compile thread: {err}"
            );
            return ExitCode::from(EXIT_INTERNAL);
        }
    };
    match report {
        Ok(Ok(Outcome::Refused(message))) => {
            let mut stderr = std::io::stderr().lock();
            let _ = stderr.write_all(b"submilli-tsc: ");
            let _ = stderr.write_all(&text_bytes(&message));
            let _ = stderr.write_all(b"\n");
            ExitCode::from(EXIT_USAGE)
        }
        Ok(Ok(Outcome::Report(report))) => {
            // A closed stdout does not change the result.
            let mut stdout = std::io::stdout().lock();
            let _ = stdout.write_all(&report.output);
            let _ = stdout.flush();
            ExitCode::from(report.status)
        }
        Ok(Err(message)) => {
            let _ = writeln!(std::io::stderr(), "submilli-tsc: {message}");
            ExitCode::from(EXIT_INTERNAL)
        }
        Err(_) => {
            let _ = writeln!(std::io::stderr(), "submilli-tsc: internal compiler error");
            ExitCode::from(EXIT_INTERNAL)
        }
    }
}

/// Reads the arguments after the program name.
fn parse_args(args: &[String]) -> Result<Check, String> {
    let Some((command, rest)) = args.split_first() else {
        return Err("no command".to_string());
    };
    if command != "check" {
        return Err(format!("unknown command '{command}'"));
    }
    let mut check = Check {
        paths: Vec::new(),
        format: Format::Text,
    };
    for arg in rest {
        if arg == "--json" {
            check.format = Format::Json;
        } else if arg.starts_with('-') {
            return Err(format!("unknown option '{arg}'"));
        } else if command_line::is_library_path(arg) {
            return Err(format!(
                "'{arg}' names the runtime's declarations, not a file to check"
            ));
        } else {
            check.paths.push(arg.clone());
        }
    }
    if check.paths.is_empty() {
        return Err("no paths to check".to_string());
    }
    Ok(check)
}

/// Loads the program of `check.paths`, checks it and renders its
/// diagnostics, or its one failure. `Err` when the current directory cannot
/// be read or the OS gives no hash keys for the host.
fn run_check(check: &Check) -> Result<Outcome, String> {
    let current_directory = os_current_dir()
        .map(|dir| normalize_path(&dir))
        .map_err(|err| {
            format!(
                "cannot read the current directory: {}",
                submilli_tsc::frontend::syscall::io_error_text(&err)
            )
        })?;
    let fs = osvfs_fs();
    let compare_paths_options = ComparePathsOptions {
        current_directory: current_directory.clone(),
        use_case_sensitive_file_names: fs.use_case_sensitive_file_names(),
    };
    // The host's file system caches hash under keys of its own (D-080).
    let host_keys = KeyedState::from_entropy().map_err(|err| err.to_string())?;
    let format_options = FormattingOptions {
        new_line: "\n".to_string(),
        compare_paths_options,
    };
    let checked = command_line::check(
        check.paths.clone(),
        &current_directory,
        fs,
        &host_keys,
        |program, diagnostics, errors| {
            render_diagnostics(program, diagnostics, errors, check.format, &format_options)
        },
    );
    Ok(match checked {
        Ok(Ok(report)) => Outcome::Report(report),
        Ok(Err(declaration)) => {
            let relative =
                |name: &str| convert_to_relative_path(name, &format_options.compare_paths_options);
            let file_name = relative(&declaration.file_name);
            let directive = declaration.referenced_by.as_ref().map(|reference| {
                format!(
                    "remove the `/// <reference path>` at {}({},{})",
                    relative(&reference.file_name),
                    i64::from(reference.line).saturating_add(1),
                    i64::from(reference.column).saturating_add(1)
                )
            });
            let fix = match (declaration.root, directive) {
                (true, Some(directive)) => {
                    format!("check Submilli sources (`.ts`), and {directive}")
                }
                (false, Some(directive)) => directive,
                (_, None) => "check Submilli sources (`.ts`)".to_string(),
            };
            Outcome::Refused(format!(
                "'{file_name}' is a declaration file, which no Submilli source is: {fix}"
            ))
        }
        Err(failure) => Outcome::Report(render_failure(&failure, check.format, &format_options)),
    })
}

/// The output of a check that completed with `diagnostics` and the errors
/// of Submilli's rules `errors` (STC0027, STC0030, STC0033 to STC0035), in
/// that order.
fn render_diagnostics(
    program: &Program,
    diagnostics: &[Diagnostic],
    errors: &[StcError],
    format: Format,
    format_options: &FormattingOptions,
) -> Report {
    let ast = program.ast();
    let has_errors = !errors.is_empty()
        || diagnostics
            .iter()
            .any(|diagnostic| diagnostic.category() == Category::Error);
    let stc_errors: Vec<StcDiagnostic<'_>> = errors
        .iter()
        .map(|error| StcDiagnostic {
            code: error.code,
            location: Some(located(&error.location, format_options)),
            message: &error.message,
            help: &error.help,
        })
        .collect();
    let output = match format {
        Format::Text => {
            let buffer = Rc::new(RefCell::new(Vec::<u8>::new()));
            let writer: Writer = buffer.clone();
            write_format_diagnostics_to(ast, &writer, diagnostics, format_options);
            drop(writer);
            let text = buffer.take();
            let mut stc = String::new();
            for error in &stc_errors {
                push_stc_text(&mut stc, error);
            }
            // The writer keeps the port form (`scanner_util::UNIT_MARKER`).
            let mut output = match String::from_utf8(text) {
                Ok(text) => text_bytes(&text).into_owned(),
                Err(err) => err.into_bytes(),
            };
            output.extend_from_slice(&text_bytes(&stc));
            output
        }
        Format::Json => write_json(ast, diagnostics, &stc_errors, format_options).into_bytes(),
    };
    Report {
        output,
        status: if has_errors { EXIT_ERRORS } else { 0 },
    }
}

/// One STC diagnostic (`docs/diagnostics.md`): its code, its location (the
/// file name as the text output names it), its message and its help.
struct StcDiagnostic<'a> {
    code: &'a str,
    location: Option<(String, &'a FailureLocation)>,
    message: &'a str,
    help: &'a [String],
}

/// `location` with its file name as the text output names it.
fn located<'a>(
    location: &'a FailureLocation,
    format_options: &FormattingOptions,
) -> (String, &'a FailureLocation) {
    let file_name =
        convert_to_relative_path(&location.file_name, &format_options.compare_paths_options);
    (file_name, location)
}

/// Appends `diagnostic` in the text form: `file(line,col): error CODE:
/// message` and a `help:` line per help.
fn push_stc_text(out: &mut String, diagnostic: &StcDiagnostic<'_>) {
    if let Some((file_name, location)) = &diagnostic.location {
        let _ = write!(
            out,
            "{file_name}({},{}): ",
            i64::from(location.line).saturating_add(1),
            i64::from(location.column).saturating_add(1)
        );
    }
    let _ = writeln!(out, "error {}: {}", diagnostic.code, diagnostic.message);
    for line in diagnostic.help {
        let _ = writeln!(out, "  help: {line}");
    }
}

/// Appends `diagnostic` as one JSON object of `--json`'s list, with a
/// `help` list.
fn push_stc_json(out: &mut String, diagnostic: &StcDiagnostic<'_>) {
    out.push_str("{\"code\":");
    push_json_string(out, diagnostic.code);
    out.push_str(",\"severity\":\"error\",");
    match &diagnostic.location {
        Some((file_name, location)) => push_failure_location(out, file_name, location),
        None => out.push_str("\"span\":null,\"line\":null,\"column\":null"),
    }
    out.push_str(",\"message\":");
    push_json_string(out, diagnostic.message);
    out.push_str(",\"chain\":[],\"related\":[],\"help\":[");
    for (index, line) in diagnostic.help.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        push_json_string(out, line);
    }
    out.push_str("]}");
}

/// The output of a program that failed at its boundary: one diagnostic, as
/// the runtime's `CompileError::into_diagnostics` makes it. A limit is
/// `STC0002` with the limit's message and help and exits 1, as a source error
/// the author can fix; an internal error is `STC0001` with the failure's text
/// and the runtime's help, and exits 3. The location is the failure's span,
/// or none.
fn render_failure(
    failure: &ProgramFailure,
    format: Format,
    format_options: &FormattingOptions,
) -> Report {
    let (code, message, help, status) = match &failure.failure {
        CompilerFailure::Limit { message, help, .. } => {
            ("STC0002", message.clone(), help.clone(), EXIT_ERRORS)
        }
        CompilerFailure::Internal { .. } => (
            "STC0001",
            failure.failure.to_string(),
            vec!["report this compiler error with the source program".to_string()],
            EXIT_INTERNAL,
        ),
    };
    let diagnostic = StcDiagnostic {
        code,
        location: failure
            .location
            .as_ref()
            .map(|location| located(location, format_options)),
        message: &message,
        help: &help,
    };
    let mut out = String::new();
    match format {
        Format::Text => push_stc_text(&mut out, &diagnostic),
        Format::Json => {
            out.push_str("{\"diagnostics\":[");
            push_stc_json(&mut out, &diagnostic);
            out.push_str("]}\n");
        }
    }
    Report {
        output: text_bytes(&out).into_owned(),
        status,
    }
}

/// Appends `"span":...,"line":...,"column":...` for a failure's location.
fn push_failure_location(out: &mut String, file_name: &str, location: &FailureLocation) {
    out.push_str("\"span\":{\"file\":");
    push_json_string(out, file_name);
    let _ = write!(
        out,
        ",\"start\":{},\"end\":{}}},\"line\":{},\"column\":{}",
        location.start,
        location.end,
        i64::from(location.line).saturating_add(1),
        i64::from(location.column).saturating_add(1),
    );
}

/// The `--json` output: `{"diagnostics":[...]}` with one object per
/// diagnostic, in the text output's order:
///
/// - `code`: `"TS2551"`;
/// - `severity`: `"error"`, `"warning"`, `"suggestion"` or `"message"`;
/// - `span`: `{"file", "start", "end"}`, the file as the text output names
///   it and the pin's offsets, or `null` for a diagnostic without a file;
/// - `line`, `column`: 1-based, the column in UTF-16 code units, or `null`;
/// - `message`: the pin's message text;
/// - `chain`: the pin's message chain, flattened depth first;
/// - `related`: `[{"span", "line", "column", "message"}]`;
///
/// then one object per STC diagnostic (`push_stc_json`), with the same
/// fields and a `help` list of strings.
fn write_json(
    ast: &Ast,
    diagnostics: &[Diagnostic],
    stc: &[StcDiagnostic<'_>],
    format_options: &FormattingOptions,
) -> String {
    let mut out = String::from("{\"diagnostics\":[");
    for (index, diagnostic) in diagnostics.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str("{\"code\":");
        let wrapped = AstDiagnostic(diagnostic);
        let prefix = if wrapped.source().is_empty() {
            "TS"
        } else {
            wrapped.source()
        };
        push_json_string(&mut out, &format!("{prefix}{}", diagnostic.code()));
        out.push_str(",\"severity\":");
        push_json_string(&mut out, &severity(diagnostic.category()));
        out.push(',');
        push_location(ast, &mut out, diagnostic, format_options);
        out.push_str(",\"message\":");
        push_json_string(&mut out, &diagnostic.formatted_text_or_fail(ast));
        out.push_str(",\"chain\":[");
        for (chain_index, text) in flattened_chain(ast, diagnostic).iter().enumerate() {
            if chain_index > 0 {
                out.push(',');
            }
            push_json_string(&mut out, text);
        }
        out.push_str("],\"related\":[");
        for (related_index, related) in diagnostic.related_information().iter().enumerate() {
            if related_index > 0 {
                out.push(',');
            }
            out.push('{');
            push_location(ast, &mut out, related, format_options);
            out.push_str(",\"message\":");
            push_json_string(&mut out, &related.formatted_text_or_fail(ast));
            out.push('}');
        }
        out.push_str("]}");
    }
    for (index, diagnostic) in stc.iter().enumerate() {
        if index > 0 || !diagnostics.is_empty() {
            out.push(',');
        }
        push_stc_json(&mut out, diagnostic);
    }
    out.push_str("]}\n");
    out
}

/// The JSON severity of `category`.
fn severity(category: Category) -> String {
    match category {
        Category::Error => "error".to_string(),
        Category::Warning => "warning".to_string(),
        Category::Suggestion => "suggestion".to_string(),
        Category::Message => "message".to_string(),
    }
}

/// Appends `"span":...,"line":...,"column":...` for `diagnostic`.
fn push_location(
    ast: &Ast,
    out: &mut String,
    diagnostic: &Diagnostic,
    format_options: &FormattingOptions,
) {
    let wrapped = AstDiagnostic(diagnostic);
    let Some(file) = wrapped.file(ast) else {
        out.push_str("\"span\":null,\"line\":null,\"column\":null");
        return;
    };
    let (line, column) =
        get_ecma_line_and_utf16_character_of_file_position(ast, &file, wrapped.pos());
    let file_name =
        convert_to_relative_path(file.file_name(ast), &format_options.compare_paths_options);
    out.push_str("\"span\":{\"file\":");
    push_json_string(out, &file_name);
    let _ = write!(
        out,
        ",\"start\":{},\"end\":{}}},\"line\":{},\"column\":{}",
        wrapped.pos(),
        wrapped.end(),
        i64::from(line).saturating_add(1),
        i64::from(column).saturating_add(1),
    );
}

/// The message chain of `diagnostic`, depth first, as Go's
/// `flattenDiagnosticMessageChain` visits it, without the indentation.
fn flattened_chain(ast: &Ast, diagnostic: &Diagnostic) -> Vec<String> {
    let mut texts = Vec::new();
    // An explicit stack: a chain can be as deep as the relation that made it.
    let mut stack: Vec<&Diagnostic> = diagnostic.message_chain().iter().rev().collect();
    while let Some(entry) = stack.pop() {
        texts.push(entry.formatted_text_or_fail(ast));
        stack.extend(entry.message_chain().iter().rev());
    }
    texts
}

/// Appends `text` (port form) as a JSON string. Bytes that are not UTF-8
/// become U+FFFD.
fn push_json_string(out: &mut String, text: &str) {
    let bytes = text_bytes(text);
    let text = String::from_utf8_lossy(&bytes);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::{
        EXIT_ERRORS, EXIT_INTERNAL, FailureLocation, Format, FormattingOptions, ProgramFailure,
        parse_args, push_json_string, render_failure,
    };
    use submilli_tsc::frontend::tspath::ComparePathsOptions;
    use submilli_tsc_core::failure::{CompilerFailure, CompilerStage};

    fn format_options() -> FormattingOptions {
        FormattingOptions {
            new_line: "\n".to_string(),
            compare_paths_options: ComparePathsOptions {
                current_directory: "/work".to_string(),
                use_case_sensitive_file_names: true,
            },
        }
    }

    fn rendered(failure: &ProgramFailure, format: Format) -> (String, u8) {
        let report = render_failure(failure, format, &format_options());
        (
            String::from_utf8(report.output).unwrap_or_default(),
            report.status,
        )
    }

    // A limit is one STC0002 diagnostic with its help, and exits 1; with a
    // location, the text form is the pin's `file(line,col)` prefix.
    #[test]
    fn a_limit_renders_as_one_stc0002_diagnostic() {
        let failure = ProgramFailure {
            failure: CompilerFailure::Limit {
                stage: CompilerStage::Parse,
                span: None,
                message: "too many".to_string(),
                help: vec!["split it".to_string()],
            },
            location: Some(FailureLocation {
                file_name: "/work/a.ts".to_string(),
                start: 15,
                end: 16,
                line: 1,
                column: 4,
            }),
        };
        assert_eq!(
            rendered(&failure, Format::Text),
            (
                "a.ts(2,5): error STC0002: too many\n  help: split it\n".to_string(),
                EXIT_ERRORS
            )
        );
        assert_eq!(
            rendered(&failure, Format::Json),
            (
                "{\"diagnostics\":[{\"code\":\"STC0002\",\"severity\":\"error\",\
                 \"span\":{\"file\":\"a.ts\",\"start\":15,\"end\":16},\"line\":2,\"column\":5,\
                 \"message\":\"too many\",\"chain\":[],\"related\":[],\"help\":[\"split it\"]}]}\n"
                    .to_string(),
                EXIT_ERRORS
            )
        );
    }

    // An internal error is one STC0001 diagnostic with the runtime's text and
    // help, and exits 3; with no span it has no location.
    #[test]
    fn an_internal_error_renders_as_one_stc0001_diagnostic() {
        let failure = ProgramFailure {
            failure: CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "unknown name id 9".to_string(),
            },
            location: None,
        };
        assert_eq!(
            rendered(&failure, Format::Text),
            (
                "error STC0001: internal compiler failure during Infer: unknown name id 9\n\
                 \x20 help: report this compiler error with the source program\n"
                    .to_string(),
                EXIT_INTERNAL
            )
        );
        let (json, status) = rendered(&failure, Format::Json);
        assert_eq!(status, EXIT_INTERNAL);
        // A load that fails is an internal failure of the parse stage.
        let load = ProgramFailure {
            failure: CompilerFailure::Internal {
                stage: CompilerStage::Parse,
                span: None,
                message: "a host gave a parse of another program".to_string(),
            },
            location: None,
        };
        assert_eq!(
            rendered(&load, Format::Text),
            (
                "error STC0001: internal compiler failure during Parse: a host gave a parse of \
                 another program\n  help: report this compiler error with the source program\n"
                    .to_string(),
                EXIT_INTERNAL
            )
        );
        assert!(
            json.starts_with(
                "{\"diagnostics\":[{\"code\":\"STC0001\",\"severity\":\"error\",\"span\":null,\
                 \"line\":null,\"column\":null,\"message\":\"internal compiler failure during \
                 Infer: unknown name id 9\""
            ),
            "{json}"
        );
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_string()).collect()
    }

    #[test]
    fn parse_args_reads_check_paths_and_json() {
        let check = parse_args(&args(&["check", "a.ts", "--json", "b.ts"]));
        assert!(
            check
                .as_ref()
                .is_ok_and(|check| check.paths == ["a.ts", "b.ts"] && check.format == Format::Json)
        );
        for bad in [
            &[][..],
            &["build", "a.ts"][..],
            &["check"][..],
            &["check", "--pretty", "a.ts"][..],
            &["check", "submilli:///declarations/submilli.globals.d.ts"][..],
        ] {
            assert!(parse_args(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn json_strings_escape_quotes_and_control_characters() {
        let mut out = String::new();
        push_json_string(&mut out, "a \"b\"\\\n\u{1}é");
        assert_eq!(out, "\"a \\\"b\\\"\\\\\\n\\u0001é\"");
    }
}
