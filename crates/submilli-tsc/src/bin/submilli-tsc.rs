//! `submilli-tsc`: the command line of the compiler (DEL-004).
//!
//! ```text
//! submilli-tsc check <paths>... [--json]
//! ```
//!
//! `check` makes one program of the given source files, checks it and prints
//! its diagnostics. The options are fixed: `strict`, and the pin's defaults
//! at the newest language level for everything else; there is no
//! configuration file. The library is the bundled `lib.esnext.full.d.ts`
//! until INT-002 replaces it with the runtime's prelude. The text
//! output is the pin's `--pretty false` form (`file(line,col): error TS1234:
//! message`, Go `diagnosticwriter.WriteFormatDiagnostic`). `--json` prints
//! one JSON object instead (see `write_json`); `docs/diagnostics.md` is the
//! specification DIA-001 extends.
//!
//! Exit status: 0 when no diagnostic is an error, 1 when one is, 2 for a
//! command line it cannot read, 3 when the compiler fails (the program
//! cannot load, or the compile thread cannot start or panics). Nothing is
//! printed on stdout unless the check completes.
//!
//! The diagnostics are those of the pin's `tsc --noEmit --target esnext` on
//! the same files and options (Go `execute/tsc/emit.go` `EmitFilesAndReportErrors`, through
//! `GetDiagnosticsOfAnyProgram`), sorted and deduplicated.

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
use submilli_tsc::diagnostics::Category;
use submilli_tsc::frontend::bundled;
use submilli_tsc::frontend::compiler::{ProgramInput, ProgramOptions, new_cached_fs_compiler_host};
use submilli_tsc::frontend::diagnosticwriter::{
    AstDiagnostic, FormattingOptions, Writer, get_ecma_line_and_utf16_character_of_file_position,
    write_format_diagnostics_to,
};
use submilli_tsc::frontend::tspath::{
    ComparePathsOptions, convert_to_relative_path, normalize_path,
};
use submilli_tsc::frontend::vfs::os_current_dir;
use submilli_tsc::frontend::vfs::osvfs::osvfs_fs;
use submilli_tsc::prelude::{CompilerOptions, Diagnostic, Tristate};
use submilli_tsc::program::{self, CheckerPool, Program};
use submilli_tsc::scanner_util::go_string_bytes;

const CHECK_LIBRARY: &str = "lib.esnext.full.d.ts";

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

/// The output of a completed check.
struct Report {
    output: Vec<u8>,
    has_errors: bool,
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
            if report.has_errors {
                ExitCode::from(EXIT_ERRORS)
            } else {
                ExitCode::SUCCESS
            }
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
/// diagnostics. `Err` when the program cannot load.
fn run_check(check: &Check) -> Result<Report, String> {
    let current_directory = os_current_dir()
        .map(|dir| normalize_path(&dir))
        .map_err(|err| {
            format!(
                "cannot read the current directory: {}",
                submilli_tsc::frontend::syscall::io_error_text(&err)
            )
        })?;
    let fs = bundled::wrap_fs(osvfs_fs());
    let compare_paths_options = ComparePathsOptions {
        current_directory: current_directory.clone(),
        use_case_sensitive_file_names: fs.use_case_sensitive_file_names(),
    };
    let options = CompilerOptions {
        strict: Tristate::True,
        ..CompilerOptions::default()
    };
    // The library is the bundled one at the checker's language level until
    // INT-002 replaces it with the runtime's prelude.
    let input = ProgramInput::new(
        Rc::new(options),
        check.paths.clone(),
        Some(vec![CHECK_LIBRARY.to_string()]),
        current_directory.clone(),
    );
    // Go: execute/tsc.go:293 NewCachedFSCompilerHost and :321 NewProgram,
    // as `tsc` makes the program of a command line with file names.
    let host = new_cached_fs_compiler_host(&current_directory, fs, &bundled::lib_path(), None);
    let program = Program::load(ProgramOptions {
        host,
        config: Rc::new(input),
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: None,
        skip_module_resolution: false,
    })?;
    let ast = program.ast();
    let pool = RefCell::new(CheckerPool::new(&program));
    // Go: execute/tsc/emit.go:74 EmitFilesAndReportErrors without the emit:
    // the diagnostics of `GetDiagnosticsOfAnyProgram`, sorted and
    // deduplicated.
    let diagnostics = program::sort_and_deduplicate_diagnostics(
        ast,
        program::get_diagnostics_of_any_program(
            &program,
            None,
            &mut |file| program::get_bind_diagnostics(&program, file),
            &mut |file| program::get_semantic_diagnostics(&mut pool.borrow_mut(), file),
            &mut || program::get_global_diagnostics(&mut pool.borrow_mut()),
            true,
        ),
    );
    let has_errors = diagnostics
        .iter()
        .any(|diagnostic| diagnostic.category() == Category::Error);
    let format_options = FormattingOptions {
        new_line: "\n".to_string(),
        compare_paths_options,
    };
    let output = match check.format {
        Format::Text => {
            let buffer = Rc::new(RefCell::new(Vec::<u8>::new()));
            let writer: Writer = buffer.clone();
            write_format_diagnostics_to(ast, &writer, &diagnostics, &format_options);
            drop(writer);
            let text = buffer.take();
            // The writer keeps the port form (`scanner_util::GO_STRING_MARKER`).
            match String::from_utf8(text) {
                Ok(text) => go_string_bytes(&text).into_owned(),
                Err(err) => err.into_bytes(),
            }
        }
        Format::Json => write_json(ast, &diagnostics, &format_options).into_bytes(),
    };
    Ok(Report { output, has_errors })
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
/// - `related`: `[{"span", "line", "column", "message"}]`.
fn write_json(ast: &Ast, diagnostics: &[Diagnostic], format_options: &FormattingOptions) -> String {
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
        push_json_string(&mut out, &diagnostic.formatted_text());
        out.push_str(",\"chain\":[");
        for (chain_index, text) in flattened_chain(diagnostic).iter().enumerate() {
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
            push_json_string(&mut out, &related.formatted_text());
            out.push('}');
        }
        out.push_str("]}");
    }
    out.push_str("]}\n");
    out
}

/// The JSON severity of `category`. A program gives only the four named
/// categories; another value prints as its number.
fn severity(category: Category) -> String {
    match category {
        Category::Error => "error".to_string(),
        Category::Warning => "warning".to_string(),
        Category::Suggestion => "suggestion".to_string(),
        Category::Message => "message".to_string(),
        Category(other) => format!("category {other}"),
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
fn flattened_chain(diagnostic: &Diagnostic) -> Vec<String> {
    let mut texts = Vec::new();
    // An explicit stack: a chain can be as deep as the relation that made it.
    let mut stack: Vec<&Diagnostic> = diagnostic.message_chain().iter().rev().collect();
    while let Some(entry) = stack.pop() {
        texts.push(entry.formatted_text());
        stack.extend(entry.message_chain().iter().rev());
    }
    texts
}

/// Appends `text` (port form) as a JSON string. Bytes that are not UTF-8
/// become U+FFFD.
fn push_json_string(out: &mut String, text: &str) {
    let bytes = go_string_bytes(text);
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
    use super::{Format, parse_args, push_json_string};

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
