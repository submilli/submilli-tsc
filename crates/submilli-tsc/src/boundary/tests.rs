//! The boundary on real programs: files on disk, the bundled library, the
//! command line's options.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use submilli_tsc_core::budget::{Bound, Limits};
use submilli_tsc_core::failure::{FileId, InternalError};

use super::*;
use crate::frontend::bundled;
use crate::frontend::compiler::{ProgramInput, new_cached_fs_compiler_host};
use crate::frontend::tspath::normalize_path;
use crate::frontend::vfs::osvfs::osvfs_fs;
use crate::prelude::{CompilerOptions, Tristate};

/// A new directory holding `a.ts` with `text`, removed when the value drops.
struct Source(PathBuf);

impl std::ops::Deref for Source {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn source(text: &str) -> Source {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "submilli-tsc-boundary-{}-{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.ts"), text).unwrap();
    Source(dir)
}

/// The options the command line makes for `dir/a.ts`.
fn options(dir: &std::path::Path) -> ProgramOptions {
    let current_directory = normalize_path(dir.to_str().unwrap());
    let fs = bundled::wrap_fs(osvfs_fs());
    let compiler_options = CompilerOptions {
        strict: Tristate::True,
        ..CompilerOptions::default()
    };
    let input = ProgramInput::new(
        Rc::new(compiler_options),
        vec![format!("{current_directory}/a.ts")],
        Some(vec!["lib.esnext.full.d.ts".to_string()]),
        current_directory.clone(),
    );
    ProgramOptions {
        host: new_cached_fs_compiler_host(&current_directory, fs, &bundled::lib_path(), None),
        config: Rc::new(input),
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: None,
        skip_module_resolution: false,
    }
}

/// The codes of `diagnostics`.
fn codes(diagnostics: &[Diagnostic]) -> Vec<i32> {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

// A program within its budget gives `render` its diagnostics.
#[test]
fn a_program_within_its_budget_is_rendered() {
    let dir = source("let x: number = \"a\";\n");
    let rendered = check_program(options(&dir), |_, diagnostics| codes(diagnostics));
    assert_eq!(rendered, Ok(vec![2322]));
    // Each program draws keys of its own.
    let one = Program::load(options(&dir)).unwrap();
    let other = Program::load(options(&dir)).unwrap();
    assert_ne!(one.ast().names.table_key(), other.ast().names.table_key());
}

// A limit that runs out during the load ends the program in `Parse`, with the
// limit's message and help, and `render` never runs: not even the diagnostics
// reported before the limit leave the boundary.
#[test]
fn a_limit_in_the_load_is_one_failure() {
    let dir = source("let x: number = \"a\";\n");
    let budget = Budget::with_limits(Limits::PRODUCT.with_bound(Bound::NameCount, 600));
    let result = check_program_with_budget(options(&dir), budget, |_, _| {
        panic!("a failed program is not rendered")
    });
    let Err(ProgramFailure {
        failure:
            CompilerFailure::Limit {
                stage,
                span,
                message,
                help,
            },
        location,
    }) = result
    else {
        panic!("not a limit: {result:?}");
    };
    assert_eq!(stage, CompilerStage::Parse);
    assert_eq!((span, location), (None, None));
    assert_eq!(message, Bound::NameCount.message(600));
    assert_eq!(help, Bound::NameCount.help());
}

// A limit just at a program's names lets it be checked; one name less, and
// the same program fails, in the check when the names it lacks are the
// check's and in the load when they are its source's.
#[test]
fn a_program_past_its_names_fails_and_at_them_is_checked() {
    let names: String = (0..200).map(|i| format!("let name{i} = {i};\n")).collect();
    let dir = source(&names);
    let budget = |max| Budget::with_limits(Limits::PRODUCT.with_bound(Bound::NameCount, max));
    let loaded = Program::load(options(&dir)).unwrap();
    let after_load = u64::from(loaded.ast().names.next_sequence()) - 1;
    drop(loaded);
    let after_check = check_program(options(&dir), |program, diagnostics| {
        assert!(diagnostics.is_empty());
        u64::from(program.ast().names.next_sequence()) - 1
    })
    .unwrap();
    assert!(after_check > after_load, "the check makes names of its own");
    let at = check_program_with_budget(options(&dir), budget(after_check), |_, d| d.len());
    assert_eq!(at, Ok(0));
    let stage_past = |max| match check_program_with_budget(options(&dir), budget(max), |_, _| ()) {
        Err(ProgramFailure {
            failure: CompilerFailure::Limit { stage, .. },
            ..
        }) => stage,
        other => panic!("not a limit: {other:?}"),
    };
    assert_eq!(stage_past(after_check - 1), CompilerStage::Infer);
    assert_eq!(stage_past(after_load - 1), CompilerStage::Parse);
}

// A program whose bind passes `Bound::BindDepth` (D-072) ends in one limit in
// `Infer`, located where the bind stopped, and the checker does not run: on the
// stack the runtime documents, a call chain that the checker would walk call by
// call (100,000 calls, far past the bound) ends in the binder's limit.
#[test]
fn a_bind_limit_ends_the_program_before_the_check() {
    let text = format!(
        "declare const a: any;\nlet x = a{};\n",
        "()".repeat(100_000)
    );
    let dir = source(&text);
    let failure = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            let result = check_program(options(&dir), |_, _| {
                panic!("a failed program is not rendered")
            });
            drop(dir);
            result
        })
        .unwrap()
        .join()
        .unwrap();
    let Err(ProgramFailure {
        failure:
            CompilerFailure::Limit {
                stage,
                message,
                help,
                ..
            },
        location: Some(location),
    }) = failure
    else {
        panic!("not a located limit: {failure:?}");
    };
    assert_eq!(stage, CompilerStage::Infer);
    assert_eq!(
        message,
        Bound::BindDepth.message(Bound::BindDepth.maximum())
    );
    assert_eq!(help, Bound::BindDepth.help());
    // The chain's links start where it does, after `let x =` on line 1.
    assert!(location.file_name.ends_with("/a.ts"));
    assert_eq!((location.line, location.column), (1, 7));
}

// Once the budget holds a failure the boundary collects no bind diagnostics:
// a program that failed publishes none, and they are not copied and sorted.
#[test]
fn no_bind_diagnostics_are_collected_after_a_failure() {
    let dir = source("var x;\nlet x;\n");
    let program = Program::load(options(&dir)).unwrap();
    let ast = program.ast();
    let file = ast
        .source_file_order()
        .iter()
        .copied()
        .find_map(|file| {
            try_loaded_file(ast, file)
                .filter(|loaded| {
                    FileLike::Source(loaded.root)
                        .file_name(ast)
                        .ends_with("/a.ts")
                })
                .map(|loaded| loaded.root)
        })
        .unwrap();
    assert!(!bind_diagnostics(&program, file).is_empty());
    let _ = ast
        .budget()
        .fail(InternalError::new("a site met a broken invariant"));
    assert!(bind_diagnostics(&program, file).is_empty());
}

// An internal error latched while the check or the rendering runs ends the
// program in `Infer`, and what `render` made is dropped.
#[test]
fn an_internal_error_in_the_check_drops_the_rendering() {
    let dir = source("let x: number = \"a\";\n");
    let program = Program::load(options(&dir)).unwrap();
    let result = check_loaded(&program, |program, diagnostics| {
        let _ = program
            .ast()
            .budget()
            .fail(InternalError::new("a site met a broken invariant"));
        codes(diagnostics)
    });
    assert_eq!(
        result,
        Err(ProgramFailure {
            failure: CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "a site met a broken invariant".to_string(),
            },
            location: None,
        })
    );
    // The latch holds: the program cannot be checked again.
    assert!(check_loaded(&program, |_, _| ()).is_err());
}

// A located failure names its file, line and column, read before the program
// goes.
#[test]
fn a_located_failure_names_its_file_line_and_column() {
    let dir = source("let x = 1;\nlet y = 2;\n");
    let program = Program::load(options(&dir)).unwrap();
    let ast = program.ast();
    let file = ast
        .source_file_order()
        .iter()
        .copied()
        .find(|&file| {
            try_loaded_file(ast, file).is_some_and(|loaded| {
                FileLike::Source(loaded.root)
                    .file_name(ast)
                    .ends_with("/a.ts")
            })
        })
        .unwrap();
    let span = Span {
        file: FileId(u32::try_from(file).unwrap()),
        start: 15,
        end: 16,
    };
    let _ = ast
        .budget()
        .fail(InternalError::new("located").with_span(span));
    let Err(failure) = check_loaded(&program, |_, _| ()) else {
        panic!("no failure");
    };
    let location = failure.location.unwrap();
    assert!(location.file_name.ends_with("/a.ts"), "{location:?}");
    assert_eq!((location.start, location.end), (15, 16));
    assert_eq!((location.line, location.column), (1, 4));
    // A span of no file of the program has no location.
    let unknown = Span::at(FileId::COMPILER);
    assert_eq!(locate(ast, unknown), None);
    // Nor has a span past its file's text, or one that starts after its end:
    // the boundary reports it without a location instead of panicking.
    let file_id = FileId(u32::try_from(file).unwrap());
    let text_len = u32::try_from("let x = 1;\nlet y = 2;\n".len()).unwrap();
    let at_end = Span {
        file: file_id,
        start: text_len,
        end: text_len,
    };
    assert_eq!(locate(ast, at_end).map(|location| location.line), Some(2));
    for bad in [
        Span {
            file: file_id,
            start: 5000,
            end: 5001,
        },
        Span {
            file: file_id,
            start: 3,
            end: text_len + 1,
        },
        Span {
            file: file_id,
            start: 4,
            end: 3,
        },
        Span {
            file: file_id,
            start: u32::MAX,
            end: u32::MAX,
        },
    ] {
        assert_eq!(locate(ast, bad), None, "{bad:?}");
    }
}

// A located failure whose span is past its file's text is one failure with no
// location, not a panic of the boundary.
#[test]
fn a_failure_past_its_file_has_no_location() {
    let dir = source("let x = 1;\n");
    let program = Program::load(options(&dir)).unwrap();
    let ast = program.ast();
    let file = ast
        .source_file_order()
        .iter()
        .copied()
        .find(|&file| {
            try_loaded_file(ast, file).is_some_and(|loaded| {
                FileLike::Source(loaded.root)
                    .file_name(ast)
                    .ends_with("/a.ts")
            })
        })
        .unwrap();
    let span = Span {
        file: FileId(u32::try_from(file).unwrap()),
        start: 5000,
        end: 5001,
    };
    let _ = ast
        .budget()
        .fail(InternalError::new("bogus").with_span(span));
    let Err(failure) = check_loaded(&program, |_, _| ()) else {
        panic!("no failure");
    };
    assert_eq!(failure.location, None);
    assert!(matches!(
        failure.failure,
        CompilerFailure::Internal { span: Some(_), .. }
    ));
}
