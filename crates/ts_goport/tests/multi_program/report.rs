//! The `goport -p` report of a program version: what the deleted `goport`
//! bin (the tsc command line with `--noEmit --pretty false`) printed for it,
//! from library calls (DEL-004).
//!
//! Go `execute/tsc/emit.go` `EmitFilesAndReportErrors`: the diagnostics of
//! `GetDiagnosticsOfAnyProgram`, then the emit's, sorted and deduplicated,
//! each written as `--pretty false` writes it (Go
//! `diagnosticwriter.WriteFormatDiagnostic`), then the `--listFiles` names;
//! the exit status of `EmitAndReportStatistics`.

use std::cell::RefCell;
use std::rc::Rc;

use ts_goport::frontend::diagnosticwriter::{
    FormattingOptions, Writer, write_format_diagnostics_to,
};
use ts_goport::frontend::tspath::{ComparePathsOptions, normalize_path};
use ts_goport::frontend::vfs::os_current_dir;
use ts_goport::prelude::*;
use ts_goport::program::emit_result::{EmitOptions, EmitResult, emit};

/// Go `ExitStatusDiagnosticsPresent_OutputsSkipped`.
const DIAGNOSTICS_PRESENT_OUTPUTS_SKIPPED: i32 = 1;
/// Go `ExitStatusDiagnosticsPresent_OutputsGenerated`.
const DIAGNOSTICS_PRESENT_OUTPUTS_GENERATED: i32 = 2;

/// The `goport` command line edits: `--noEmit --pretty false`.
pub fn goport_options(options: &mut CompilerOptions) {
    options.no_emit = Tristate::True;
    options.pretty = Tristate::False;
}

/// A new program version of `config` with the `goport` options.
pub fn load(config: &str) -> &'static GoProgram {
    try_load_version(config, goport_options).unwrap_or_else(|e| panic!("load {config}: {e}"))
}

/// `load` with the checks of `program::try_load_version_checked`.
pub fn load_checked(config: &str) -> &'static GoProgram {
    ts_goport::program::try_load_version_checked(config, goport_options)
        .unwrap_or_else(|e| panic!("load {config}: {e}"))
}

/// The report of `p`: the stdout text (port form bytes) and the exit code.
/// Panics when any unported code was hit.
pub fn report(p: &'static GoProgram) -> (Vec<u8>, i32) {
    let _scope = enter_program(Some(p));
    let options = options();
    let mut diagnostics = get_diagnostics_of_any_program(
        None,
        &mut get_bind_diagnostics,
        &mut get_semantic_diagnostics,
        &mut get_global_diagnostics,
        true,
    );
    let emit_result = if options.list_files_only.is_true() {
        EmitResult {
            emit_skipped: true,
            ..EmitResult::default()
        }
    } else {
        emit(EmitOptions::default())
    };
    diagnostics.extend(emit_result.diagnostics.iter().cloned());
    let diagnostics = sort_and_deduplicate_diagnostics(diagnostics);

    let cwd = normalize_path(&os_current_dir().expect("current directory"));
    let buffer: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let writer: Writer = buffer.clone();
    write_format_diagnostics_to(
        &writer,
        &diagnostics,
        &FormattingOptions {
            new_line: "\n".to_string(),
            compare_paths_options: ComparePathsOptions {
                current_directory: cwd,
                use_case_sensitive_file_names: use_case_sensitive_file_names(),
            },
            locale: ts_goport::locale::DEFAULT,
        },
    );
    // Go: execute/tsc/emit.go:144 listFiles.
    if options.list_files.is_true() || options.list_files_only.is_true() {
        for file in source_files() {
            buffer
                .borrow_mut()
                .extend_from_slice(format!("{}\n", source_file_file_name(file)).as_bytes());
        }
    }
    drop(writer);
    let hits = unported_report();
    assert!(
        hits.is_empty(),
        "program {} hit unported code: {hits:?}",
        p.id
    );
    let status = if diagnostics.is_empty() {
        0
    } else if emit_result.emit_skipped {
        DIAGNOSTICS_PRESENT_OUTPUTS_SKIPPED
    } else {
        DIAGNOSTICS_PRESENT_OUTPUTS_GENERATED
    };
    (buffer.take(), status)
}
