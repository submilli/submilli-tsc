//! `submilli-tsc`: the command line of the compiler (DEL-004).
//!
//! ```text
//! submilli-tsc check <paths>... [--json | --pin]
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
//! declarations (no `lib.*.d.ts`, D-025), and beside the pin's diagnostics
//! come the errors of Submilli's rules: STC0027 for the names only the
//! checker may use, STC0033 for an export of a forgiven prelude import.
//! There is no configuration file.
//!
//! The output is one of the renderers of `docs/diagnostics.md`
//! ("Renderers", DIA-001): by default the text renderer (rustc style,
//! `submilli_tsc::diagnostic::text`); `--json` the versioned JSON
//! (`submilli_tsc::diagnostic::json`, schema 1); `--pin` the pin's
//! `--pretty false` form (`file(line,col): error TS1234: message`, Go
//! `diagnosticwriter.WriteFormatDiagnostic`) of the pin's diagnostics, then
//! each STC error as `file(line,col): error STC0027: message` with a
//! `help:` line per help.
//!
//! The check runs through the per-program boundary (`submilli_tsc::boundary`).
//! A program that fails there, at a compiler limit or an internal error,
//! prints one diagnostic instead of its diagnostics: `STC0002` for a limit,
//! `STC0001` for an internal error, with the message and help of the
//! runtime's `CompileError::into_diagnostics` (`docs/diagnostics.md`).
//!
//! Exit status: 0 when no diagnostic is an error, 1 when one is (a limit
//! included), 2 for a command line it cannot read (a path of the library
//! included), 3 when the compiler fails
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
use std::io::Write as _;
use std::process::ExitCode;
use std::rc::Rc;

use submilli_front_end::{FileId, Span};
use submilli_tsc::boundary::ProgramFailure;
use submilli_tsc::command_line::{self, Checked};
use submilli_tsc::diagnostic::{self, SourceTable, Stc};
use submilli_tsc::frontend::diagnosticwriter::{
    FormattingOptions, Writer, write_format_diagnostics_to,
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

const USAGE: &str = "usage: submilli-tsc check <paths>... [--json | --pin]\n";

const EXIT_ERRORS: u8 = 1;
const EXIT_USAGE: u8 = 2;
const EXIT_INTERNAL: u8 = 3;

/// What `check` prints.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    /// The text renderer (rustc style).
    Text,
    /// The versioned JSON.
    Json,
    /// The pin's `--pretty false` form, then the STC errors.
    Pin,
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
        Ok(Ok(report)) => {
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
        let format = match arg.as_str() {
            "--json" => Some(Format::Json),
            "--pin" => Some(Format::Pin),
            _ => None,
        };
        if let Some(format) = format {
            if check.format != Format::Text && check.format != format {
                return Err("'--json' and '--pin' name two outputs".to_string());
            }
            check.format = format;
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
fn run_check(check: &Check) -> Result<Report, String> {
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
        |program, diagnostics, checked| {
            render_diagnostics(program, diagnostics, checked, check.format, &format_options)
        },
    );
    Ok(match checked {
        Ok(report) => report,
        Err(failure) => render_failure(&failure, check.format, &format_options),
    })
}

/// The output of a check that completed with the pin's `diagnostics` and
/// the structured ones `checked`.
fn render_diagnostics(
    program: &Program,
    diagnostics: &[Diagnostic],
    checked: &Checked,
    format: Format,
    format_options: &FormattingOptions,
) -> Report {
    let mut sources = SourceTable::new();
    for file in &checked.files {
        sources.add(
            file.file,
            relative(&file.name, format_options),
            file.text.as_str(),
        );
    }
    let output = match format {
        Format::Text => diagnostic::text::render(&checked.diagnostics, &sources).into_bytes(),
        Format::Json => diagnostic::json::render(&checked.diagnostics, &sources).into_bytes(),
        Format::Pin => {
            let buffer = Rc::new(RefCell::new(Vec::<u8>::new()));
            let writer: Writer = buffer.clone();
            write_format_diagnostics_to(program.ast(), &writer, diagnostics, format_options);
            drop(writer);
            let text = buffer.take();
            // The writer keeps the port form (`scanner_util::UNIT_MARKER`).
            let mut output = match String::from_utf8(text) {
                Ok(text) => text_bytes(&text).into_owned(),
                Err(err) => err.into_bytes(),
            };
            output.extend_from_slice(
                diagnostic::pin::render_stc(&checked.diagnostics, &sources, |file| {
                    checked.file(file).map(|checked| checked.name.as_str())
                })
                .as_bytes(),
            );
            output
        }
    };
    Report {
        output,
        status: if diagnostic::has_errors(&checked.diagnostics) {
            EXIT_ERRORS
        } else {
            0
        },
    }
}

/// `file_name` as the output names it: relative to the current directory.
fn relative(file_name: &str, format_options: &FormattingOptions) -> String {
    convert_to_relative_path(file_name, &format_options.compare_paths_options)
}

/// The output of a program that failed at its boundary: one diagnostic, as
/// the runtime's `CompileError::into_diagnostics` makes it. A limit is
/// `STC0002` with the limit's message and help and exits 1, as a source error
/// the author can fix; an internal error is `STC0001` with the failure's text
/// and the runtime's help, and exits 3 (an unavailable compiler too, without
/// the help). The location is the failure's span, or none.
fn render_failure(
    failure: &ProgramFailure,
    format: Format,
    format_options: &FormattingOptions,
) -> Report {
    let (code, message, help, status) = match &failure.failure {
        CompilerFailure::Limit { message, help, .. } => (
            Stc::CompilerLimit,
            message.clone(),
            help.clone(),
            EXIT_ERRORS,
        ),
        CompilerFailure::Internal { .. } => (
            Stc::InternalFailure,
            failure.failure.to_string(),
            vec!["report this compiler error with the source program".to_string()],
            EXIT_INTERNAL,
        ),
        // Said of a compiler that did not run, as `into_diagnostics` says it:
        // the failure's text and no help. The command line's boundary makes
        // none (it latches limits and internal errors only).
        CompilerFailure::Unavailable { .. } => (
            Stc::InternalFailure,
            failure.failure.to_string(),
            Vec::new(),
            EXIT_INTERNAL,
        ),
    };
    let mut sources = SourceTable::new();
    // The failing file is the one file of the output.
    let file = FileId(0);
    let span = match &failure.location {
        Some(location) => {
            sources.add(
                file,
                relative(&location.file_name, format_options),
                location.text.as_str(),
            );
            Span::new(file, location.byte_start, location.byte_end)
                .unwrap_or(Span::at(FileId::COMPILER))
        }
        None => Span::at(FileId::COMPILER),
    };
    let diagnostic = diagnostic::Diagnostic::stc(code, span, message).with_notes(help);
    let diagnostics = [diagnostic];
    let output = match format {
        Format::Text => diagnostic::text::render(&diagnostics, &sources),
        Format::Json => diagnostic::json::render(&diagnostics, &sources),
        Format::Pin => diagnostic::pin::render_stc(&diagnostics, &sources, |_| None),
    };
    Report {
        output: output.into_bytes(),
        status,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EXIT_ERRORS, EXIT_INTERNAL, Format, FormattingOptions, ProgramFailure, parse_args,
        render_failure,
    };
    use submilli_tsc::boundary::FailureLocation;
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

    fn limit() -> ProgramFailure {
        ProgramFailure {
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
                byte_start: 15,
                byte_end: 16,
                text: "let a = 1;\nlet b = 2;\n".to_string(),
            }),
        }
    }

    // A limit is one STC0002 diagnostic with its help, and exits 1, in each
    // output; located, with the excerpt of its file.
    #[test]
    fn a_limit_renders_as_one_stc0002_diagnostic() {
        let failure = limit();
        assert_eq!(
            rendered(&failure, Format::Text),
            (
                "error[STC0002]: too many\n\
                 \x20--> a.ts:2:5\n\
                 \x20 |\n\
                 1 | let a = 1;\n\
                 2 | let b = 2;\n\
                 \x20 |     ^\n\
                 3 | \n\
                 \x20 |\n\
                 help: split it\n"
                    .to_string(),
                EXIT_ERRORS
            )
        );
        assert_eq!(
            rendered(&failure, Format::Pin),
            (
                "a.ts(2,5): error STC0002: too many\n  help: split it\n".to_string(),
                EXIT_ERRORS
            )
        );
        assert_eq!(
            rendered(&failure, Format::Json),
            (
                "{\"schema\":1,\"diagnostics\":[{\"code\":\"STC0002\",\"severity\":\"error\",\
                 \"span\":{\"file\":\"a.ts\",\"start\":15,\"end\":16},\
                 \"start\":{\"line\":2,\"column\":5},\"end\":{\"line\":2,\"column\":6},\
                 \"message\":\"too many\",\"chain\":[],\"related\":[],\
                 \"help\":[{\"kind\":\"note\",\"text\":\"split it\"}],\"rule\":null}]}\n"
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
            rendered(&failure, Format::Pin),
            (
                "error STC0001: internal compiler failure during Infer: unknown name id 9\n\
                 \x20 help: report this compiler error with the source program\n"
                    .to_string(),
                EXIT_INTERNAL
            )
        );
        let (text, status) = rendered(&failure, Format::Text);
        assert_eq!(status, EXIT_INTERNAL);
        assert_eq!(
            text,
            "error[STC0001]: internal compiler failure during Infer: unknown name id 9\n\
             \x20--> <compiler>\n\
             \x20 |\n\
             help: report this compiler error with the source program\n"
        );
        let (json, status) = rendered(&failure, Format::Json);
        assert_eq!(status, EXIT_INTERNAL);
        assert!(
            json.starts_with(
                "{\"schema\":1,\"diagnostics\":[{\"code\":\"STC0001\",\"severity\":\"error\",\
                 \"span\":null,\"start\":null,\"end\":null,\"message\":\"internal compiler \
                 failure during Infer: unknown name id 9\""
            ),
            "{json}"
        );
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
            rendered(&load, Format::Pin),
            (
                "error STC0001: internal compiler failure during Parse: a host gave a parse of \
                 another program\n  help: report this compiler error with the source program\n"
                    .to_string(),
                EXIT_INTERNAL
            )
        );
    }

    // A location whose offsets do not fit its text (a broken invariant)
    // renders at no file rather than failing.
    #[test]
    fn a_location_past_its_text_renders_without_an_excerpt() {
        let mut failure = limit();
        if let Some(location) = failure.location.as_mut() {
            location.byte_start = 30;
            location.byte_end = 20;
        }
        let (text, status) = rendered(&failure, Format::Text);
        assert_eq!(status, EXIT_ERRORS);
        assert!(
            text.starts_with("error[STC0002]: too many\n --> <compiler>\n"),
            "{text}"
        );
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_string()).collect()
    }

    #[test]
    fn parse_args_reads_check_paths_and_the_output() {
        let check = parse_args(&args(&["check", "a.ts", "--json", "b.ts"]));
        assert!(
            check
                .as_ref()
                .is_ok_and(|check| check.paths == ["a.ts", "b.ts"] && check.format == Format::Json)
        );
        let check = parse_args(&args(&["check", "--pin", "a.ts", "--pin"]));
        assert!(
            check
                .as_ref()
                .is_ok_and(|check| check.format == Format::Pin)
        );
        let check = parse_args(&args(&["check", "a.ts"]));
        assert!(
            check
                .as_ref()
                .is_ok_and(|check| check.format == Format::Text)
        );
        for bad in [
            &[][..],
            &["build", "a.ts"][..],
            &["check"][..],
            &["check", "--pretty", "a.ts"][..],
            &["check", "--json", "--pin", "a.ts"][..],
            &["check", "--pin", "--json", "a.ts"][..],
            &["check", "submilli:///declarations/submilli.globals.d.ts"][..],
        ] {
            assert!(parse_args(&args(bad)).is_err(), "{bad:?}");
        }
    }
}
