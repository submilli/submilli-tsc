//! Port-only test of `handle_file_delete` (Go
//! `incremental/programtosnapshot.go:170 handleFileDelete`).
//!
//! PORT: before ts#64845 Go stopped at the first gone file of a
//! random-order `SyncMap`, so Go took the global branch with chance (gone
//! global files) / (gone files), and the port took Go's more likely answer.
//! Since ts#64845 (pin 3e9236361fa9) Go visits every gone file and takes the
//! global branch when any of them affects global scope. These tests fix that
//! answer. Two test names are the names of the old answer (protected names);
//! their comments give the answer at 3e9236361fa9 and the Go runs.

use ts_goport::execute::tsc::ExitStatus;

use crate::support::child::run_command_in_child;
use crate::support::runner::TscInput;
use crate::support::test_sys::{TSC_LIB_PATH, TestSys, new_test_sys};

const PROJECT: &str = "/home/src/workspaces/project";

/// The tsconfig with `lib` set to `lib`.
fn config(lib: &str) -> String {
    format!(r#"{{"compilerOptions":{{"incremental":true,"lib":["{lib}"]}},"files":["a.ts"]}}"#)
}

/// `tsc -p tsconfig.json --pretty false` in a command child.
fn build(sys: &TestSys) -> ExitStatus {
    build_with(sys, &[])
}

/// `tsc -p tsconfig.json --pretty false` and `extra` in a command child.
fn build_with(sys: &TestSys, extra: &[&str]) -> ExitStatus {
    let mut args = ["-p", "tsconfig.json", "--pretty", "false"]
        .map(String::from)
        .to_vec();
    args.extend(extra.iter().map(|arg| arg.to_string()));
    let result = run_command_in_child(sys, &args).unwrap_or_else(|err| panic!("tsgo: {err}"));
    assert!(result.unported.is_none(), "unported {:?}", result.unported);
    result.status
}

// `lib` goes from es2016 to es2015. Two lib files leave the program:
// `lib.es2016.d.ts` (only `/// <reference lib>` lines, so it does not
// affect global scope) and then `lib.es2016.array.include.d.ts` (a global
// declaration). `lib` does not affect semantic diagnostics, so only the
// gone global file makes the program check `a.ts` again.
#[test]
fn lib_change_rechecks_when_a_later_gone_file_affects_global_scope() {
    let es2016 = format!("{TSC_LIB_PATH}/lib.es2016.d.ts");
    let include = format!("{TSC_LIB_PATH}/lib.es2016.array.include.d.ts");
    let input = TscInput {
        files: [
            (
                format!("{PROJECT}/a.ts"),
                "const x: number = fromInclude;\n".into(),
            ),
            (format!("{PROJECT}/tsconfig.json"), config("es2016").into()),
            (
                es2016,
                "/// <reference lib=\"es2015\" />\n/// <reference lib=\"es2016.array.include\" />\n"
                    .into(),
            ),
            (include, "declare const fromInclude: number;\n".into()),
        ]
        .into_iter()
        .collect(),
        ..Default::default()
    };
    let sys = new_test_sys(&input, false);
    let fs = sys.fs_from_file_map();

    assert_eq!(build(&sys), ExitStatus::Success, "{}", sys.output_text());

    // The non-global gone file comes first in the build info, so a walk
    // that stops at the first gone file would keep the old diagnostics.
    let (build_info, ok) = fs.read_file(&format!("{PROJECT}/tsconfig.tsbuildinfo"));
    assert!(ok, "no build info");
    let start = build_info.find(r#""fileNames":["#).expect("fileNames");
    let file_names = &build_info[start..start + build_info[start..].find(']').expect("]")];
    let position = |name: &str| {
        file_names
            .find(&format!("\"{name}\""))
            .unwrap_or_else(|| panic!("{name} not in {file_names}"))
    };
    assert!(position("lib.es2016.d.ts") < position("lib.es2016.array.include.d.ts"));

    fs.write_file(&format!("{PROJECT}/tsconfig.json"), &config("es2015"))
        .expect("write tsconfig.json");
    sys.clear_output();
    let status = build(&sys);
    let output = sys.output_text();
    assert_eq!(
        status,
        ExitStatus::DiagnosticsPresentOutputsGenerated,
        "{output}"
    );
    assert!(
        output.contains("error TS2304: Cannot find name 'fromInclude'."),
        "{output}"
    );
}

// PORT: `gone_files_mostly_modules_do_not_change_all_files` read emitted outputs and went with emit (DEL-003).

// PORT: `gone_files_mostly_global_change_all_files` read emitted outputs and went with emit (DEL-003).

// PORT: `gone_files_half_global_change_all_files` read emitted outputs and went with emit (DEL-003).

// PORT: `lib_dom_removal_does_not_recheck_when_most_gone_libs_have_no_statements` read emitted outputs and went with emit (DEL-003).
