//! The `tsc -p` report of a program: what the deleted `tsc`
//! bin (the tsc command line with `--noEmit --pretty false`) printed for it,
//! from library calls (DEL-004).
//!
//! Go `execute/tsc/emit.go` `EmitFilesAndReportErrors`: the diagnostics of
//! `GetDiagnosticsOfAnyProgram`, sorted and deduplicated,
//! each written as `--pretty false` writes it (Go
//! `diagnosticwriter.WriteFormatDiagnostic`), then the `--listFiles` names;
//! the exit status of `EmitAndReportStatistics`.

use std::cell::RefCell;
use std::rc::Rc;

use submilli_tsc::frontend::bundled;
use submilli_tsc::frontend::compiler::ProgramInput;
use submilli_tsc::frontend::diagnosticwriter::{
    FormattingOptions, Writer, write_format_diagnostics_to,
};
use submilli_tsc::frontend::tspath::{ComparePathsOptions, combine_paths, normalize_path};
use submilli_tsc::frontend::vfs::{os_current_dir, osvfs_fs};
use submilli_tsc::prelude::*;
use submilli_tsc_conformance::go_panic::unported_report;

use super::test_project::test_project_input;

/// Go `ExitStatusDiagnosticsPresent_OutputsGenerated`.
const DIAGNOSTICS_PRESENT_OUTPUTS_GENERATED: i32 = 2;

/// The program input of the project `config`, a file or a directory
/// relative to the current directory.
pub fn project_input(config: &str) -> ProgramInput {
    let cwd = normalize_path(&os_current_dir().expect("current directory"));
    let fs = bundled::wrap_fs(osvfs_fs());
    let mut config_path = combine_paths(&cwd, &[config]);
    if fs.directory_exists(&config_path) {
        config_path = combine_paths(&config_path, &["tsconfig.json"]);
    }
    test_project_input(fs.as_ref(), &config_path, &[])
}

/// A new program of `config`.
pub fn load(config: &str) -> Program {
    let program =
        load_input(project_input(config)).unwrap_or_else(|e| panic!("load {config}: {e}"));
    submilli_tsc_conformance::assert_no_failure(&program, config);
    program
}

/// `load` with the checks of `program::load_input_checked`.
pub fn load_checked(config: &str) -> Program {
    let program =
        load_input_checked(project_input(config)).unwrap_or_else(|e| panic!("load {config}: {e}"));
    submilli_tsc_conformance::assert_no_failure(&program, config);
    program
}

/// The report of the program of `pool`: the stdout text (port form bytes) and
/// the exit code. Panics when any unported code was hit.
pub fn report(pool: &mut CheckerPool<'_>) -> (Vec<u8>, i32) {
    report_of(pool, false)
}

/// `report`, then the `--listFiles` names when `list_files`.
pub fn report_of(pool: &mut CheckerPool<'_>, list_files: bool) -> (Vec<u8>, i32) {
    let program = pool.program();
    let ast = program.ast();
    let pool = RefCell::new(pool);
    let diagnostics = get_diagnostics_of_any_program(
        program,
        None,
        &mut |file| get_bind_diagnostics(program, file),
        &mut |file| get_semantic_diagnostics(&mut pool.borrow_mut(), file),
        &mut || get_global_diagnostics(&mut pool.borrow_mut()),
        true,
    );
    let diagnostics = sort_and_deduplicate_diagnostics(ast, diagnostics);

    let cwd = normalize_path(&os_current_dir().expect("current directory"));
    let buffer: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let writer: Writer = buffer.clone();
    write_format_diagnostics_to(
        ast,
        &writer,
        &diagnostics,
        &FormattingOptions {
            new_line: "\n".to_string(),
            compare_paths_options: ComparePathsOptions {
                current_directory: cwd,
                use_case_sensitive_file_names: use_case_sensitive_file_names(program),
            },
        },
    );
    // Go: execute/tsc/emit.go:144 listFiles.
    if list_files {
        for file in source_files(program) {
            buffer
                .borrow_mut()
                .extend_from_slice(format!("{}\n", source_file_file_name(ast, file)).as_bytes());
        }
    }
    drop(writer);
    let hits = unported_report();
    assert!(hits.is_empty(), "the program hit unported code: {hits:?}");
    submilli_tsc_conformance::assert_no_failure(program, "the report");
    let status = if diagnostics.is_empty() {
        0
    } else {
        DIAGNOSTICS_PRESENT_OUTPUTS_GENERATED
    };
    (buffer.take(), status)
}
