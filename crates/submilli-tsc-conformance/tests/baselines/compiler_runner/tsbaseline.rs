//! Go: internal/testutil/tsbaseline: error_baseline.go,
//! module_resolution_baseline.go, util.go and the `testing` wrappers of
//! type_symbol_baseline.go (`DoTypeAndSymbolBaseline`, `checkBaselines`,
//! `isTypeBaselineNodeReuseLine`). The walker itself is
//! `submilli_tsc_conformance::baseline::type_symbol`.
//!
//! PORT: Go `baseline.Run` reports through `t`. Here each `do_*` function
//! returns `Err` with the messages of a failed comparison or check.
//! `assert.Check` failures (the error baseline counts) are collected in
//! `checks` and fail the subtest after the comparison, as in Go.

use std::collections::BTreeMap;
use std::sync::Arc;

use submilli_tsc::frontend::diagnosticwriter::{
    FormattingOptions, write_error_summary_text, write_flattened_diagnostic_message, write_location,
};
use submilli_tsc::frontend::diagnosticwriter::{Writer, write_str};
use submilli_tsc::frontend::prelude::*;
use submilli_tsc_conformance::baseline::type_symbol::{
    TestFile, generate_baseline, new_type_writer_walker,
};
use submilli_tsc_conformance::baseline::util::{
    is_default_library_file, remove_test_path_prefixes,
};

use super::patterns;
use crate::support::baseline::{self, NO_CONTENT, Options};
use crate::support::testutil::{
    capture_writer, format_diagnostics_with_color_and_context, write_format_diagnostics,
};

// ---------------------------------------------------------------------------
// util.go
// ---------------------------------------------------------------------------

// Go: util.go:19 libFolder, builtFolder
const LIB_FOLDER: &str = "built/local/";
const BUILT_FOLDER: &str = "/.ts";

// Go: util.go:56 isBuiltFile
fn is_built_file(file_path: &str) -> bool {
    file_path.starts_with(LIB_FOLDER)
        || file_path.starts_with(&ensure_trailing_directory_separator(BUILT_FOLDER))
}

// Go: util.go:60 isTsConfigFile
fn is_ts_config_file(path: &str) -> bool {
    // !!! fix to check for just prefixes/suffixes
    path.contains("tsconfig") && path.contains("json")
}

// Go: util.go:65 sanitizeTestFilePath
fn sanitize_test_file_path(name: &str) -> String {
    let path = patterns::replace_test_path_characters(name);
    let path = normalize_slashes(&path);
    let path = patterns::replace_dot_dot_slash(&path);
    // ts#64159 (util.go:69): `CaseInsensitive.Canonicalize(NormalizePath(path))`.
    // N used `ToPath(path, "", false)`, which also resolved a relative name
    // against "".
    let path = to_file_name_lower_case(&normalize_path(&path));
    path.strip_prefix('/').unwrap_or(&path).to_string()
}

// ---------------------------------------------------------------------------
// error_baseline.go
// ---------------------------------------------------------------------------

// Go: error_baseline.go:24 harnessNewLine
// IO
const HARNESS_NEW_LINE: &str = "\r\n";

// Go: error_baseline.go:26 formatOpts
fn format_opts() -> FormattingOptions {
    FormattingOptions {
        new_line: HARNESS_NEW_LINE.to_string(),
        ..FormattingOptions::default()
    }
}

// Go: error_baseline.go:35 DoErrorBaseline
pub fn do_error_baseline(
    ast: &Ast,
    baseline_path: &str,
    input_files: &[TestFile],
    errors: &[Diagnostic],
    pretty: bool,
    opts: &Options,
) -> Result<(), String> {
    let baseline_path = patterns::replace_ts_extension(baseline_path, ".errors.txt");
    let mut checks = Vec::new();
    let error_baseline = if errors.is_empty() {
        NO_CONTENT.to_string()
    } else {
        get_error_baseline(ast, &mut checks, input_files, errors, pretty)
    };
    let result = baseline::run(&baseline_path, &error_baseline, opts);
    let result = finish_checks(result, checks);
    // PORT: Go `t.Fatalf` after the comparison, so its message comes last.
    if errors.iter().any(|d| d.code() == -1) {
        let message = "Found diagnostic with code -1, which is used to log critical assertion violations in the baseline. Inspect and fix those failures.";
        return Err(match result {
            Ok(()) => message.to_string(),
            Err(previous) => format!("{previous}\n{message}"),
        });
    }
    result
}

/// Joins a comparison result with the Go `assert.Check` failures.
pub fn finish_checks(result: Result<(), String>, checks: Vec<String>) -> Result<(), String> {
    if checks.is_empty() {
        return result;
    }
    let mut messages = checks;
    if let Err(message) = result {
        messages.push(message);
    }
    Err(messages.join("\n"))
}

// Go: error_baseline.go:51 minimalDiagnosticsToString
fn minimal_diagnostics_to_string(ast: &Ast, diagnostics: &[Diagnostic], pretty: bool) -> String {
    let mut output = String::new();
    if pretty {
        format_diagnostics_with_color_and_context(ast, &mut output, diagnostics, &format_opts());
    } else {
        write_format_diagnostics(ast, &mut output, diagnostics, &format_opts());
    }
    output
}

// Go: error_baseline.go:61 GetErrorBaseline
pub fn get_error_baseline(
    ast: &Ast,
    checks: &mut Vec<String>,
    input_files: &[TestFile],
    diagnostics: &[Diagnostic],
    pretty: bool,
) -> String {
    let mut output_lines = iterate_error_baseline(ast, checks, input_files, diagnostics, pretty);

    if pretty {
        let summary = capture_writer(|w| {
            write_error_summary_text(ast, w, diagnostics, &format_opts());
        });
        let summary = remove_test_path_prefixes(&summary, false);
        output_lines.push(summary);
    }
    output_lines.concat()
}

/// Go `diagnosticwriter.FlattenDiagnosticMessage(d, newLine, locale.Default)`.
fn flatten_diagnostic_message(ast: &Ast, diagnostic: &Diagnostic, new_line: &str) -> String {
    capture_writer(|w| {
        write_flattened_diagnostic_message(ast, w, diagnostic, new_line);
    })
}

/// The Go `formatLocation` writer: `fmt.Fprint(output, text)`.
fn write_plain(output: &Writer, text: &str, _format_style: &str) {
    write_str(output, text);
}

// Go: error_baseline.go:276 formatLocation
fn format_location(ast: &Ast, file: Node, pos: i32, format_opts: &FormattingOptions) -> String {
    capture_writer(|w| write_location(ast, w, file, pos, Some(format_opts), write_plain))
}

/// Go `diag.File().FileName()` for an `*ast.Diagnostic` with a file: the
/// file's own name.
pub fn diagnostic_file_name(ast: &Ast, diagnostic: &Diagnostic) -> Option<String> {
    diagnostic
        .file
        .is_some()
        .then(|| source_file_file_name(ast, diagnostic.file).to_string())
}

/// Go `diag.File().FileName()` for a wrapped `*diagnosticwriter.ASTDiagnostic`
/// with a file (the error baseline, ts#63936).
fn wrapped_diagnostic_file_name<'a>(ast: &'a Ast, diagnostic: &Diagnostic) -> Option<&'a str> {
    diagnostic
        .file
        .is_some()
        .then(|| ast_diagnostic_file_name(ast, diagnostic.file))
}

// Go: diagnosticwriter/diagnosticwriter.go:64 ASTDiagnostic.File (ts#63936)
// The file name of `File()`: the file's own name. Go gives a supplemental
// mapper output its canonical source file's name; DEL-001 deleted the
// content mappers.
// PORT: the port writes diagnostics without the wrapper, so this is the part
// of `File()` that `FileName()` reads.
fn ast_diagnostic_file_name(ast: &Ast, file: Node) -> &str {
    source_file_file_name(ast, file)
}

/// The Go `newLine` closure of `iterateErrorBaseline`.
fn new_line(first_line: &mut bool) -> &'static str {
    if *first_line {
        *first_line = false;
        return "";
    }
    "\r\n"
}

/// Go `line[a:b]` of a port form line. Offsets are unit boundaries unless
/// a diagnostic starts inside a char; then the slice is empty.
fn slice(line: &str, a: usize, b: usize) -> &str {
    line.get(a..b).unwrap_or("")
}

// Go: error_baseline.go:78 iterateErrorBaseline
fn iterate_error_baseline(
    ast: &Ast,
    checks: &mut Vec<String>,
    input_files: &[TestFile],
    input_diagnostics: &[Diagnostic],
    pretty: bool,
) -> Vec<String> {
    let mut diagnostics: Vec<Diagnostic> = input_diagnostics.to_vec();
    diagnostics.sort_by(|a, b| compare_diagnostics(ast, a, b).cmp(&0));

    let mut output_lines = String::new();
    // Count up all errors that were found in files other than lib.d.ts so we don't miss any
    let mut total_errors_reported_in_non_library_non_tsconfig_files: i64 = 0;
    let mut errors_reported: i64 = 0;

    let mut first_line = true;

    let mut result: Vec<String> = Vec::new();

    let output_error_text = |diag: &Diagnostic,
                             output_lines: &mut String,
                             first_line: &mut bool,
                             errors_reported: &mut i64,
                             total: &mut i64| {
        let message = flatten_diagnostic_message(ast, diag, HARNESS_NEW_LINE);

        let mut err_lines: Vec<String> = Vec::new();
        for line in remove_test_path_prefixes(&message, false).split('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.is_empty() {
                continue;
            }
            err_lines.push(format!(
                "!!! {} TS{}: {line}",
                diag.category.name(),
                diag.code
            ));
        }

        for info in &diag.related_information {
            let mut location = String::new();
            if info.file.is_some() {
                location = format!(
                    " {}",
                    format_location(ast, info.file, info.pos, &format_opts())
                );
            }
            location = remove_test_path_prefixes(&location, false);
            if !location.is_empty()
                && is_default_library_file(ast_diagnostic_file_name(ast, info.file))
            {
                location = patterns::replace_diagnostics_location_pattern(&location);
            }
            err_lines.push(format!(
                "!!! related TS{}{location}: {}",
                info.code,
                flatten_diagnostic_message(ast, info, HARNESS_NEW_LINE)
            ));
        }

        for e in &err_lines {
            output_lines.push_str(new_line(first_line));
            output_lines.push_str(e);
        }

        *errors_reported += 1;

        // do not count errors from lib.d.ts here, they are computed separately as numLibraryDiagnostics
        // if lib.d.ts is explicitly included in input files and there are some errors in it (i.e. because of duplicate identifiers)
        // then they will be added twice thus triggering 'total errors' assertion with condition
        // Similarly for tsconfig, which may be in the input files and contain errors.
        // 'totalErrorsReportedInNonLibraryNonTsconfigFiles + numLibraryDiagnostics + numTsconfigDiagnostics, diagnostics.length

        match wrapped_diagnostic_file_name(ast, diag) {
            None => *total += 1,
            Some(name) => {
                if !is_default_library_file(name) && !is_ts_config_file(name) {
                    *total += 1;
                }
            }
        }
    };

    let top_diagnostics = minimal_diagnostics_to_string(ast, &diagnostics, pretty);
    let top_diagnostics = remove_test_path_prefixes(&top_diagnostics, false);
    let top_diagnostics = patterns::replace_diagnostics_location_prefix(&top_diagnostics);

    result.push(format!(
        "{top_diagnostics}{HARNESS_NEW_LINE}{HARNESS_NEW_LINE}"
    ));

    // Report global errors
    for error in &diagnostics {
        if error.file.is_nil() {
            output_error_text(
                error,
                &mut output_lines,
                &mut first_line,
                &mut errors_reported,
                &mut total_errors_reported_in_non_library_non_tsconfig_files,
            );
        }
    }

    result.push(std::mem::take(&mut output_lines));
    errors_reported = 0;

    // 'merge' the lines of each input file with any errors associated with it
    let dupe_case: BTreeMap<String, i32> = BTreeMap::new();
    for input_file in input_files {
        // Filter down to the errors in the file
        let unit_name = remove_test_path_prefixes(&input_file.unit_name, false);
        let file_errors: Vec<&Diagnostic> = diagnostics
            .iter()
            .filter(|e| {
                e.file.is_some()
                    && compare_paths(
                        &remove_test_path_prefixes(ast_diagnostic_file_name(ast, e.file), false),
                        &unit_name,
                        &ComparePathsOptions::default(),
                    ) == 0
            })
            .collect();

        // Header
        output_lines.push_str(&format!(
            "{}==== {} ({} errors) ====",
            new_line(&mut first_line),
            unit_name,
            file_errors.len()
        ));

        // Make sure we emit something for every error
        let mut marked_error_count = 0usize;
        // For each line, emit the line followed by any error squiggles matching this line

        let line_starts = compute_ecma_line_starts(&input_file.content);
        let lines = patterns::split_line_delimiter(&input_file.content);

        for (line_index, line) in lines.iter().enumerate() {
            let line: &str = line.strip_suffix('\r').unwrap_or(line);

            let this_line_start = line_starts[line_index] as i64;
            // On the last line of the file, fake the next line start number so that we handle errors on the last character of the file correctly
            let next_line_start = if line_index == lines.len() - 1 {
                input_file.content.len() as i64
            } else {
                line_starts[line_index + 1] as i64
            };
            // Emit this line from the original file
            output_lines.push_str(new_line(&mut first_line));
            output_lines.push_str("    ");
            output_lines.push_str(line);
            for err_diagnostic in &file_errors {
                // Does any error start or continue on to this line? Emit squiggles
                let err_start = err_diagnostic.pos() as i64;
                let end = err_start + err_diagnostic.len() as i64;
                if end >= this_line_start
                    && (err_start < next_line_start || line_index == lines.len() - 1)
                {
                    // How many characters from the start of this line the error starts at (could be positive or negative)
                    let relative_offset = err_start - this_line_start;
                    // How many characters of the error are on this line (might be longer than this line in reality)
                    let length = (end - err_start) - 0.max(this_line_start - err_start);
                    // Calculate the start of the squiggle
                    let squiggle_start = 0.max(relative_offset) as usize;
                    // TODO/REVIEW: this doesn't work quite right in the browser if a multi file test has files whose names are just the right length relative to one another
                    output_lines.push_str(new_line(&mut first_line));
                    output_lines.push_str("    ");
                    if squiggle_start > line.len() {
                        panic!(
                            "runtime error: slice bounds out of range [:{squiggle_start}] with length {}",
                            line.len()
                        );
                    }
                    output_lines.push_str(&patterns::replace_non_whitespace(slice(
                        line,
                        0,
                        squiggle_start,
                    )));
                    // This was `new Array(count).join("~")`; which maps 0 to "", 1 to "", 2 to "~", 3 to "~~", etc.
                    let squiggle_end = (squiggle_start as i64)
                        .max((squiggle_start as i64 + length).min(line.len() as i64))
                        as usize;
                    output_lines.push_str(&"~".repeat(patterns::count_runes(slice(
                        line,
                        squiggle_start,
                        squiggle_end,
                    ))));
                    // If the error ended here, or we're at the end of the file, emit its message
                    if line_index == lines.len() - 1 || next_line_start > end {
                        output_error_text(
                            err_diagnostic,
                            &mut output_lines,
                            &mut first_line,
                            &mut errors_reported,
                            &mut total_errors_reported_in_non_library_non_tsconfig_files,
                        );
                        marked_error_count += 1;
                    }
                }
            }
        }

        // Verify we didn't miss any errors in this file
        if marked_error_count != file_errors.len() {
            checks.push(format!(
                "assertion failed: {marked_error_count} (markedErrorCount int) != {} (len(fileErrors) int): count of errors in {}",
                file_errors.len(),
                input_file.unit_name
            ));
        }
        let is_dupe = dupe_case.contains_key(&sanitize_test_file_path(&input_file.unit_name));
        result.push(std::mem::take(&mut output_lines));
        if is_dupe {
            // Case-duplicated files on a case-insensitive build will have errors reported in both the dupe and the original
            // thanks to the canse-insensitive path comparison on the error file path - We only want to count those errors once
            // for the assert below, so we subtract them here.
            total_errors_reported_in_non_library_non_tsconfig_files -= errors_reported;
        }
        errors_reported = 0;
    }

    let num_library_diagnostics = diagnostics
        .iter()
        .filter(|d| {
            wrapped_diagnostic_file_name(ast, d)
                .is_some_and(|name| is_default_library_file(name) || is_built_file(name))
        })
        .count() as i64;
    let num_tsconfig_diagnostics = diagnostics
        .iter()
        .filter(|d| wrapped_diagnostic_file_name(ast, d).is_some_and(is_ts_config_file))
        .count() as i64;
    // PORT: Go also counts the diagnostics of content mapper supplemental
    // files (error_baseline.go:255, tsgo#4712, ts#63936); DEL-001 deleted
    // the content mappers.
    // Verify we didn't miss any errors in total
    let total = total_errors_reported_in_non_library_non_tsconfig_files
        + num_library_diagnostics
        + num_tsconfig_diagnostics;
    if total != diagnostics.len() as i64 {
        checks.push(format!(
            "assertion failed: {total} (int) != {} (int): total number of errors",
            diagnostics.len()
        ));
    }

    result
}

// PORT: Go's contentmapper_baseline.go (tsgo#4712) went with the content
// mappers (DEL-001).

// PORT: Go's js_emit_baseline.go, sourcemap_baseline.go and
// sourcemap_record_baseline.go went with emit (DEL-003).

// ---------------------------------------------------------------------------
// module_resolution_baseline.go
// ---------------------------------------------------------------------------

// Go: module_resolution_baseline.go:9 DoModuleResolutionBaseline
pub fn do_module_resolution_baseline(
    baseline_path: &str,
    trace: &str,
    opts: &Options,
) -> Result<(), String> {
    let baseline_path = patterns::replace_ts_extension(baseline_path, ".trace.json");
    let error_baseline = if !trace.is_empty() {
        trace.to_string()
    } else {
        NO_CONTENT.to_string()
    };
    baseline::run(&baseline_path, &error_baseline, opts)
}

// ---------------------------------------------------------------------------
// type_symbol_baseline.go
// ---------------------------------------------------------------------------

/// The results of `DoTypeAndSymbolBaseline`: the `type` and the `symbol`
/// subtests.
pub struct TypeAndSymbolResults {
    pub types: Result<(), String>,
    pub symbols: Result<(), String>,
}

// Go: type_symbol_baseline.go:30 DoTypeAndSymbolBaseline
// A panic in one subtest is caught by `catch`, as Go `RecoverAndFail`.
pub fn do_type_and_symbol_baseline(
    pool: &mut CheckerPool<'_>,
    baseline_path: &str,
    header: &str,
    all_files: &[TestFile],
    opts: &Options,
    has_error_baseline: bool,
    catch: impl Fn(&str, &mut dyn FnMut() -> Result<(), String>) -> Result<(), String>,
) -> TypeAndSymbolResults {
    // The full walker simulates the types that you would get from doing a full
    // compile.  The pull walker simulates the types you get when you just do
    // a type query for a random node (like how the LS would do it).  Most of the
    // time, these will be the same.  However, occasionally, they can be different.
    // Specifically, when the compiler internally depends on symbol IDs to order
    // things, then we may see different results because symbols can be created in a
    // different order with 'pull' operations, and thus can produce slightly differing
    // output.
    //
    // For example, with a full type check, we may see a type displayed as: number | string
    // But with a pull type check, we may see it as:                        string | number
    //
    // These types are equivalent, but depend on what order the compiler observed
    // certain parts of the program.

    let full_walker = std::cell::RefCell::new(new_type_writer_walker(pool, has_error_baseline));

    let types = catch(
        &format!("Panic on creating type baseline for test {header}"),
        &mut || {
            // !!! Remove once the type baselines print node reuse lines
            let mut types_opts = opts.clone();
            types_opts.diff_fixup_old = Some(Arc::new(types_diff_fixup_old));

            check_baselines(
                baseline_path,
                all_files,
                &mut full_walker.borrow_mut(),
                header,
                &types_opts,
                false, /*isSymbolBaseline*/
            )
        },
    );
    let symbols = catch(
        &format!("Panic on creating symbol baseline for test {header}"),
        &mut || {
            check_baselines(
                baseline_path,
                all_files,
                &mut full_walker.borrow_mut(),
                header,
                opts,
                true, /*isSymbolBaseline*/
            )
        },
    );
    TypeAndSymbolResults { types, symbols }
}

/// The `DiffFixupOld` of the `type` subtest.
fn types_diff_fixup_old(s: &str) -> String {
    let mut sb = String::with_capacity(s.len());

    let mut perf_stats = false;
    for line in s.split('\n') {
        if is_type_baseline_node_reuse_line(line) {
            continue;
        }

        if !perf_stats && line.starts_with("=== Performance Stats ===") {
            perf_stats = true;
            continue;
        } else if perf_stats {
            if line.starts_with("=== ") {
                perf_stats = false;
            } else {
                continue;
            }
        }

        const RELATIVE_PREFIX_NEW: &str = "=== ";
        const RELATIVE_PREFIX_OLD: &str = "=== ./";
        let fixed;
        let line = if let Some(rest) = line.strip_prefix(RELATIVE_PREFIX_OLD) {
            fixed = format!("{RELATIVE_PREFIX_NEW}{rest}");
            fixed.as_str()
        } else {
            line
        };

        sb.push_str(line);
        sb.push('\n');
    }

    sb.truncate(sb.len().saturating_sub(1));
    sb
}

// Go: type_symbol_baseline.go:107 isTypeBaselineNodeReuseLine
fn is_type_baseline_node_reuse_line(line: &str) -> bool {
    let Some(line) = line.strip_prefix('>') else {
        return false;
    };
    // Go `line[1:]` panics on an empty rest. A slice inside a char starts
    // with a continuation byte, so the checks below fail on it.
    if line.is_empty() {
        panic!("runtime error: slice bounds out of range [1:0]");
    }
    let Some(rest) = line.get(1..) else {
        return false;
    };
    let line = rest.trim_start_matches(' ');
    let Some(line) = line.strip_prefix(':') else {
        return false;
    };

    line.chars().all(|c| matches!(c, ' ' | '^' | '\r'))
}

// Go: type_symbol_baseline.go:129 checkBaselines
fn check_baselines(
    baseline_path: &str,
    all_files: &[TestFile],
    full_walker: &mut submilli_tsc_conformance::baseline::type_symbol::TypeWriterWalker<'_, '_>,
    header: &str,
    opts: &Options,
    is_symbol_baseline: bool,
) -> Result<(), String> {
    let full_extension = if is_symbol_baseline {
        ".symbols"
    } else {
        ".types"
    };
    let output_file_name = patterns::replace_ts_extension(baseline_path, full_extension);
    let full_baseline = generate_baseline(all_files, full_walker, header, is_symbol_baseline);
    baseline::run(&output_file_name, &full_baseline, opts)
}

/// The Go `DiffFixupOld` of the `error` subtest (compiler_runner.go:350).
pub fn error_diff_fixup_old(old: &str) -> String {
    let mut sb = String::with_capacity(old.len());

    for line in old.split('\n') {
        const RELATIVE_PREFIX_NEW: &str = "==== ";
        const RELATIVE_PREFIX_OLD: &str = "==== ./";
        if let Some(rest) = line.strip_prefix(RELATIVE_PREFIX_OLD) {
            sb.push_str(RELATIVE_PREFIX_NEW);
            sb.push_str(rest);
        } else {
            sb.push_str(line);
        }
        sb.push('\n');
    }

    sb.truncate(sb.len().saturating_sub(1));
    sb
}
