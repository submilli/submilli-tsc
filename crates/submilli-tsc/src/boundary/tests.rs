//! The boundary on real programs: files on disk, the command line's options
//! and library (`submilli` mode, the runtime's declarations). The tests of
//! module resolution put the pin's Node resolution in place of the command
//! line's own (`modules`, `pin_options`): they bound the pin's resolver,
//! which `pin` mode keeps (R-15, D-134), on `node_modules` and
//! `package.json` files on disk, and show what it keeps of features deleted
//! elsewhere (`.tsx`, JavaScript and JSON imports), which the command line
//! showed before INT-003.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use submilli_tsc_core::budget::{Bound, Counter, Limits};
use submilli_tsc_core::failure::{FileId, InternalError};

use super::*;
use crate::frontend::tspath::normalize_path;
use crate::frontend::vfs::osvfs::osvfs_fs;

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
    crate::command_line::runtime_program_options(
        vec![format!("{current_directory}/a.ts")],
        &current_directory,
        osvfs_fs(),
        &submilli_tsc_core::hashing::KeyedState::for_tests(),
    )
    .unwrap()
}

/// [`options`] resolving with the pin's Node resolution in place of the
/// command line's own (see the module documentation), and checking in `pin`
/// mode: what the pin's resolution keeps is the pin's to check, with none of
/// `submilli` mode's profile hooks (a default import of a JSON file is the
/// pin's TS1192, not a namespace, row `default-import-namespace`).
fn pin_options(dir: &std::path::Path) -> ProgramOptions {
    let options = options(dir);
    let mut input = (*options.config).clone();
    input.compiler_options = Rc::new(crate::prelude::CompilerOptions {
        profile: submilli_tsc_core::options::Profile::Pin,
        ..(*input.compiler_options).clone()
    });
    ProgramOptions {
        create_module_resolver: None,
        config: Rc::new(input),
        ..options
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
    // The chain's links start where it does, after `let x = ` on line 1: at
    // its first token, past the space before it (I-021; the base gave
    // column 7, the space).
    assert!(location.file_name.ends_with("/a.ts"));
    assert_eq!((location.line, location.column), (1, 8));
}

// The binder's work limit latches where no node is at hand (a scan's
// charge): it is located where the bind stopped, the next node it entered
// (I-027; the base gave no location, rendered at `<compiler>`).
#[test]
fn a_bind_work_limit_is_located_where_the_bind_stopped() {
    let text = format!("declare const x: any;\nlet a = x{};\n", "?.y".repeat(2_000));
    let dir = source(&text);
    let budget = Budget::with_limits(Limits::PRODUCT.with_counter(Counter::BindWork, 100_000));
    let result = check_program_with_budget(options(&dir), budget, |_, _| {
        panic!("a failed program is not rendered")
    });
    let Err(ProgramFailure {
        failure: CompilerFailure::Limit { message, span, .. },
        location: Some(location),
    }) = result
    else {
        panic!("not a located limit: {result:?}");
    };
    assert_eq!(message, Counter::BindWork.message(100_000));
    assert!(span.is_some());
    assert!(location.file_name.ends_with("/a.ts"), "{location:?}");
    // At the chain, past the space before it, on line 2.
    assert_eq!((location.line, location.column), (1, 8), "{location:?}");
    let byte = usize::try_from(location.byte_start).unwrap();
    assert!(
        location
            .text
            .get(byte..)
            .is_some_and(|rest| rest.starts_with("x?.y?.y")),
        "{location:?}"
    );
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

// A span that holds trivia alone keeps its start where the next token is
// past its end: it starts at its end (I-021's skip is clamped), never after.
#[test]
fn a_span_of_trivia_alone_starts_at_its_end() {
    let text = "let x = 1;\n\n\nlet y = 2;\n";
    let dir = source(text);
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
    let file = FileId(u32::try_from(file).unwrap());
    // The first line break of three: the next token is at 13.
    let location = locate(
        ast,
        Span {
            file,
            start: 10,
            end: 11,
        },
    )
    .unwrap();
    assert_eq!((location.start, location.end), (11, 11), "{location:?}");
    // (0-based, as the pin's positions.)
    assert_eq!((location.line, location.column), (1, 0));
    assert_eq!((location.byte_start, location.byte_end), (11, 11));
    // A span that reaches the token starts at it.
    let location = locate(
        ast,
        Span {
            file,
            start: 10,
            end: 16,
        },
    )
    .unwrap();
    assert_eq!((location.start, location.line, location.column), (13, 3, 0));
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

#[test]
fn a_switchs_clause_ends_past_calls_meet_the_pins_limit() {
    // Row `narrowing-across-own-calls` (O-132): 160,000 clauses `case i:
    // void h(); break;` of a narrowing `switch`, then a read. Each clause's
    // end is a call node past its own clause, where the pin's end is the
    // clause: the bind is charged the pin's scan of the label's list and
    // meets the pin's limit (it went on to a quadratic walk of the
    // clauses, 6.7 s, in PRF-005's review round 12).
    let clauses: String = (0..160_000)
        .map(|i| format!("case {i}: void h(); break;\n"))
        .collect();
    let dir = source(&format!(
        "declare function gb(): boolean;\ndeclare function h(): number;\ndeclare const k: number;\nlet y: string | number = gb() ? \"s\" : 1;\nif (typeof y === \"string\") {{\nswitch (k) {{\n{clauses}default: break;\n}}\ny.length;\n}}\nexport {{}};\n"
    ));
    let start = std::time::Instant::now();
    let limit = limit_of(check_on_compile_stack(&dir, Budget::new()));
    let elapsed = start.elapsed();
    assert_eq!(
        limit,
        limit_of(pin_check_on_compile_stack(&dir, Budget::new()))
    );
    assert!(limit.1.contains("declaring names"), "{limit:?}");
    assert!(
        elapsed < std::time::Duration::from_millis(2_500),
        "{elapsed:?}"
    );
}

/// The limit of a failed program, or a panic naming what it was.
fn limit_of<R: std::fmt::Debug>(result: Result<R, ProgramFailure>) -> (CompilerStage, String) {
    match result {
        Err(ProgramFailure {
            failure: CompilerFailure::Limit { stage, message, .. },
            ..
        }) => (stage, message),
        other => panic!("not a limit: {other:?}"),
    }
}

/// `check_program_with_budget` on a 16 MiB thread, the documented compile
/// stack (`docs/architecture.md`), with the rendered text of the
/// diagnostics, which locates each one.
fn check_on_compile_stack(dir: &Source, budget: Budget) -> Result<String, ProgramFailure> {
    check_on_stack_with(dir, budget, 16 << 20, options)
}

/// [`check_on_compile_stack`] with the pin's resolver ([`pin_options`]).
fn pin_check_on_compile_stack(dir: &Source, budget: Budget) -> Result<String, ProgramFailure> {
    check_on_stack_with(dir, budget, 16 << 20, pin_options)
}

/// `check_on_compile_stack` on a thread of `stack` bytes.
fn check_on_stack(dir: &Source, budget: Budget, stack: usize) -> Result<String, ProgramFailure> {
    check_on_stack_with(dir, budget, stack, options)
}

/// [`check_on_stack`] with the options `make` makes.
fn check_on_stack_with(
    dir: &Source,
    budget: Budget,
    stack: usize,
    make: fn(&std::path::Path) -> ProgramOptions,
) -> Result<String, ProgramFailure> {
    let dir = dir.to_path_buf();
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            check_program_with_budget(make(&dir), budget, |program, diagnostics| {
                let bytes: Rc<RefCell<Vec<u8>>> = Rc::default();
                let writer: crate::frontend::diagnosticwriter::Writer = bytes.clone();
                crate::frontend::diagnosticwriter::write_format_diagnostics_to(
                    program.ast(),
                    &writer,
                    diagnostics,
                    &crate::frontend::diagnosticwriter::FormattingOptions {
                        new_line: "\n".to_string(),
                        ..Default::default()
                    },
                );
                let text = String::from_utf8_lossy(&bytes.borrow()).into_owned();
                text
            })
        })
        .unwrap()
        .join()
        .unwrap()
}

// I-014: a package.json `imports` target that names itself resolved again
// without end and overflowed the stack. Each resolution that such a target
// starts counts against `Bound::NestedModuleResolutions` within the outermost
// one (D-076), so a cycle and a chain of 300 targets end there; a chain of 20
// resolves, and so do 30 specifiers that each take it (the count starts anew
// for each).
#[test]
fn a_cycle_of_imports_targets_ends_in_the_nested_resolution_bound() {
    let message = Bound::NestedModuleResolutions.message(Bound::NestedModuleResolutions.maximum());
    let dir = source("import { v } from \"#a\";\n");
    std::fs::write(
        dir.join("package.json"),
        r##"{"name": "p", "imports": {"#a": "#a"}}"##,
    )
    .unwrap();
    let result = pin_check_on_compile_stack(&dir, Budget::new());
    assert_eq!(limit_of(result), (CompilerStage::Parse, message.clone()));

    let chain = |length: usize| {
        let entries: Vec<String> = (0..length)
            .map(|i| format!("\"#a{i}\": \"#a{}\"", i + 1))
            .chain(std::iter::once(format!("\"#a{length}\": \"./b.ts\"")))
            .collect();
        let dir = source("import { v } from \"#a0\";\n");
        std::fs::write(dir.join("b.ts"), "export const v = 1;\n").unwrap();
        std::fs::write(
            dir.join("package.json"),
            format!(
                "{{\"name\": \"p\", \"imports\": {{{}}}}}",
                entries.join(", ")
            ),
        )
        .unwrap();
        dir
    };
    let long = chain(300);
    assert_eq!(
        limit_of(pin_check_on_compile_stack(&long, Budget::new())),
        (CompilerStage::Parse, message)
    );
    let short = chain(20);
    let text = pin_check_on_compile_stack(&short, Budget::new()).unwrap();
    assert!(!text.contains("TS2307"), "{text}");

    // Each resolution leaves its levels: 30 specifiers that each resolve
    // through the 20-target chain (630 levels in all) stay within the bound.
    let many = chain(20);
    let aliases: Vec<String> = (0..30).map(|i| format!("\"#c{i}\": \"#a0\"")).collect();
    let package_json = std::fs::read_to_string(many.join("package.json")).unwrap();
    std::fs::write(
        many.join("package.json"),
        package_json.replace(
            "\"imports\": {",
            &format!("\"imports\": {{{}, ", aliases.join(", ")),
        ),
    )
    .unwrap();
    let imports: String = (0..30)
        .map(|i| format!("import {{ v as v{i} }} from \"#c{i}\";\n"))
        .collect();
    std::fs::write(many.join("a.ts"), imports).unwrap();
    let text = pin_check_on_compile_stack(&many, Budget::new()).unwrap();
    assert!(!text.contains("TS2307"), "{text}");
}

// The loader's walk over the program's files recursed once per file of the
// depth-first walk of the import graph, which grows with the program; it is a
// work stack now (SAF-006), so a chain of 6,000 files that import each other
// loads and checks on a 1 MiB stack (a 16th of the documented one), which the
// recursive walk overflows.
#[test]
fn a_long_chain_of_imports_loads_on_the_compile_stack() {
    let dir = source("import \"./f1\";\n");
    let length = 6_000;
    for i in 1..length {
        let text = if i + 1 < length {
            format!("import \"./f{}\";\nexport const v{i} = 1;\n", i + 1)
        } else {
            "export {};\n".to_string()
        };
        std::fs::write(dir.join(format!("f{i}.ts")), text).unwrap();
    }
    assert_eq!(check_on_stack(&dir, Budget::new(), 1 << 20).unwrap(), "");
}

// I-022: each rendered column walks its line from the start, so many
// diagnostics on one long line read it many times; the walks count against
// `Counter::LineWalk`, which a program within it does not notice.
#[test]
fn diagnostics_on_a_long_line_meet_the_line_walk() {
    let dir = source(&format!("export {{}};{}", "y;".repeat(200)));
    let text = check_on_compile_stack(&dir, Budget::new()).unwrap();
    assert_eq!(text.matches("TS2304").count(), 200);
    assert!(text.contains("a.ts(1,409): error TS2304"), "{text}");
    let low = Budget::with_limits(Limits::PRODUCT.with_counter(Counter::LineWalk, 10_000));
    assert_eq!(
        limit_of(check_on_compile_stack(&dir, low)),
        (CompilerStage::Infer, Counter::LineWalk.message(10_000))
    );
}

// Within one resolution an array of targets that do not resolve doubles the
// resolutions it starts: `"#aN": ["#aN+1", "#aN+1"]` started 2^N (N = 22,
// 20 s; each as costly as any, D-076). Three steps (14 resolutions) resolve;
// five (62) and forty end in `Bound::NestedModuleResolutions`.
#[test]
fn a_fan_out_of_imports_targets_ends_in_the_nested_resolution_bound() {
    let fan_out = |steps: usize| {
        let dir = source("import { v } from \"#a0\";\nexport {};\n");
        let entries: Vec<String> = (0..steps)
            .map(|i| format!("\"#a{i}\": [\"#a{}\", \"#a{}\"]", i + 1, i + 1))
            .chain(std::iter::once(format!("\"#a{steps}\": \"./missing.js\"")))
            .collect();
        std::fs::write(
            dir.join("package.json"),
            format!(
                "{{\"name\": \"p\", \"imports\": {{{}}}}}",
                entries.join(", ")
            ),
        )
        .unwrap();
        dir
    };
    let maximum = Bound::NestedModuleResolutions.maximum();
    let message = Bound::NestedModuleResolutions.message(maximum);
    let text = pin_check_on_compile_stack(&fan_out(3), Budget::new()).unwrap();
    assert!(text.contains("TS2307"), "{text}");
    for steps in [5, 40] {
        assert_eq!(
            limit_of(pin_check_on_compile_stack(&fan_out(steps), Budget::new())),
            (CompilerStage::Parse, message.clone())
        );
    }
}

// Conditions nested inside one target recurse once per level of the JSON
// (the decoder admits 10,000): each level counts against
// `Bound::ModuleResolutionDepth`; 200 levels resolve, 300 do not.
#[test]
fn nested_conditions_meet_the_module_resolution_depth() {
    let nested = |levels: usize| {
        let dir = source("import { v } from \"#a\";\nexport {};\n");
        std::fs::write(dir.join("b.ts"), "export const v = 1;\n").unwrap();
        let target = format!(
            "{}\"./b.ts\"{}",
            "{\"default\": ".repeat(levels),
            "}".repeat(levels)
        );
        std::fs::write(
            dir.join("package.json"),
            format!("{{\"name\": \"p\", \"imports\": {{\"#a\": {target}}}}}"),
        )
        .unwrap();
        dir
    };
    let text = pin_check_on_compile_stack(&nested(200), Budget::new()).unwrap();
    assert!(!text.contains("TS2307"), "{text}");
    let maximum = Bound::ModuleResolutionDepth.maximum();
    assert_eq!(
        limit_of(pin_check_on_compile_stack(&nested(300), Budget::new())),
        (
            CompilerStage::Parse,
            Bound::ModuleResolutionDepth.message(maximum)
        )
    );
}

// A pattern target puts the subpath at each of its stars, an `imports` target
// naming another specifier passes the result on, and an array of targets makes
// a name for each: `"#kN/*": "#kN+1/**"` doubled the name at each step (24
// steps took 1.2 GB), one target of 20,000 stars made a 400 MB name, and an
// array of 30,000 targets made, normalized and probed a 30,000-byte name for
// each (1.3 T instructions). The bytes of the names one resolution makes count
// against `Bound::ResolutionNameBytes` before each is made; a one-star pattern
// and a short array resolve.
#[test]
fn pattern_targets_meet_the_resolution_name_bytes() {
    let message = Bound::ResolutionNameBytes.message(Bound::ResolutionNameBytes.maximum());
    let with_imports = |import: &str, imports: &str| {
        let dir = source(&format!(
            "import {{ v }} from \"{import}\";\nexport {{}};\n"
        ));
        std::fs::write(
            dir.join("package.json"),
            format!("{{\"name\": \"p\", \"imports\": {{{imports}}}}}"),
        )
        .unwrap();
        dir
    };
    let doubling: Vec<String> = (0..24)
        .map(|i| format!("\"#k{i}/*\": \"#k{}/**\"", i + 1))
        .chain(std::iter::once(
            "\"#k24/*\": \"./missing/*.js\"".to_string(),
        ))
        .collect();
    let long = "x".repeat(2_000);
    let array = |targets: usize| format!("\"#a/*\": [{}]", vec!["\"./*.js\""; targets].join(", "));
    for dir in [
        with_imports("#k0/xxxxxxxxxx", &doubling.join(", ")),
        with_imports(
            &format!("#a/{long}"),
            &format!("\"#a/*\": \"./{}.js\"", "*".repeat(1_000)),
        ),
        with_imports(&format!("#a/{long}"), &array(1_000)),
    ] {
        assert_eq!(
            limit_of(pin_check_on_compile_stack(&dir, Budget::new())),
            (CompilerStage::Parse, message.clone())
        );
    }
    let short_array = with_imports(&format!("#a/{long}"), &array(10));
    let text = pin_check_on_compile_stack(&short_array, Budget::new()).unwrap();
    assert!(text.contains("TS2307"), "{text}");

    // The bytes count within one resolution: 20 specifiers that each make
    // about 60 KB (1.2 MB in all) resolve.
    let many = with_imports(&format!("#a/0{long}"), &array(30));
    let imports: String = (0..20)
        .map(|i| format!("import {{ v as v{i} }} from \"#a/{i}{long}\";\n"))
        .collect();
    std::fs::write(many.join("a.ts"), imports).unwrap();
    let text = pin_check_on_compile_stack(&many, Budget::new()).unwrap();
    assert_eq!(text.matches("TS2307").count(), 20, "{text}");

    let one = with_imports("#a/b", "\"#a/*\": \"./*.ts\"");
    std::fs::write(one.join("b.ts"), "export const v = 1;\n").unwrap();
    let text = pin_check_on_compile_stack(&one, Budget::new()).unwrap();
    assert!(!text.contains("TS2307"), "{text}");
}

// Each diagnostic walks back over the blank and comment lines above its line
// looking for a comment directive (Go `getDiagnosticsWithPrecedingDirectives`),
// so n diagnostics on a line below B blank lines walked n × B lines (8,000 and
// 512,000: 166 G instructions in the base). Each line costs units of
// `Counter::LineWalk`.
#[test]
fn the_walk_back_to_a_directive_meets_the_line_walk() {
    let file = |blank_lines: usize, diagnostics: usize| {
        source(&format!(
            "export {{}};{}{}\n// @ts-expect-error\nlet z: number = 1;\n",
            "\n".repeat(blank_lines),
            "y;".repeat(diagnostics)
        ))
    };
    let low = || Budget::with_limits(Limits::PRODUCT.with_counter(Counter::LineWalk, 100_000));
    let text = check_on_compile_stack(&file(10, 5), low()).unwrap();
    assert_eq!(text.matches("TS2304").count(), 5, "{text}");
    assert_eq!(
        limit_of(check_on_compile_stack(&file(2_000, 50), low())),
        (CompilerStage::Infer, Counter::LineWalk.message(100_000))
    );
}

/// `dir` with `node_modules/pkg/package.json` mapping every subpath through
/// `typesVersions` to the substitutions `substitutions`.
fn with_types_versions(dir: &Source, substitutions: &[&str]) {
    let package = dir.join("node_modules/pkg");
    std::fs::create_dir_all(&package).unwrap();
    let substitutions: Vec<String> = substitutions.iter().map(|s| format!("\"{s}\"")).collect();
    std::fs::write(
        package.join("package.json"),
        format!(
            "{{\"name\": \"pkg\", \"version\": \"1.0.0\", \"typesVersions\": {{\"*\": {{\"*\": [{}]}}}}}}",
            substitutions.join(", ")
        ),
    )
    .unwrap();
}

// Each `typesVersions` substitution loads the package's directory, which tries
// every substitution again, so m substitutions made m² candidates within one
// resolution (m = 20,000: 3.65 T instructions in the base). Each candidate's
// bytes count against `Bound::ResolutionNameBytes` before it is made (D-076),
// and the count starts anew with each resolution, so many that each map a long
// name through one substitution resolve.
#[test]
fn types_versions_substitutions_meet_the_resolution_name_bytes() {
    let message = Bound::ResolutionNameBytes.message(Bound::ResolutionNameBytes.maximum());
    let name = "n".repeat(100);
    let fan_out = source(&format!("import \"pkg/{name}\";\nexport {{}};\n"));
    with_types_versions(&fan_out, &vec!["*"; 2_000]);
    assert_eq!(
        limit_of(pin_check_on_compile_stack(&fan_out, Budget::new())),
        (CompilerStage::Parse, message.clone())
    );

    // An empty substitution, or one that is not a string (read as empty),
    // makes an empty name that still loads the package's directory: each
    // name counts its probes beside its length (review round 8).
    for substitution in ["\"\"", "0"] {
        let empty = source("import \"pkg/index\";\nexport {};\n");
        let package = empty.join("node_modules/pkg");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(
            package.join("package.json"),
            format!(
                "{{\"name\": \"pkg\", \"version\": \"1.0.0\", \"typesVersions\": {{\"*\": {{\"index\": [{}]}}}}}}",
                vec![substitution; 1_000].join(", ")
            ),
        )
        .unwrap();
        assert_eq!(
            limit_of(pin_check_on_compile_stack(&empty, Budget::new())),
            (CompilerStage::Parse, message.clone()),
            "{substitution}"
        );
    }

    let one = source("import { v } from \"pkg/b\";\nexport {};\n");
    with_types_versions(&one, &["types/*"]);
    std::fs::create_dir_all(one.join("node_modules/pkg/types")).unwrap();
    std::fs::write(
        one.join("node_modules/pkg/types/b.d.ts"),
        "export declare const v: number;\n",
    )
    .unwrap();
    let text = pin_check_on_compile_stack(&one, Budget::new()).unwrap();
    assert_eq!(text, "");

    let long = "x".repeat(30_000);
    let many = source(
        &(0..40)
            .map(|i| format!("import \"pkg/{i}{long}\";\n"))
            .collect::<String>(),
    );
    with_types_versions(&many, &["*"]);
    let text = pin_check_on_compile_stack(&many, Budget::new()).unwrap();
    assert_eq!(text.matches("TS2882").count(), 40, "{text}");
}

// Each casing of a file's name reports the file with every reason it is
// included: the loader copies the reasons to check the casing, and the
// diagnostic explains them, so n casings of a name imported k times made n
// diagnostics of about k reasons (n = k = 4,000: 18.8 GB in the base). The
// reasons count against `Counter::IncludeReasonCopies`. The files of each
// casing are written, so a file system that tells casings apart sees n files
// whose names differ only in casing, each reported with the k reasons of the
// first.
#[test]
fn file_name_casings_meet_the_include_reason_copies() {
    let low = |max: u64| {
        Budget::with_limits(Limits::PRODUCT.with_counter(Counter::IncludeReasonCopies, max))
    };
    let casings = |imports: usize, casings: usize| {
        let name = "abcdefghij";
        let casing = |i: usize| -> String {
            name.chars()
                .enumerate()
                .map(|(bit, c)| {
                    if (i >> bit) & 1 == 1 {
                        c.to_ascii_uppercase()
                    } else {
                        c
                    }
                })
                .collect()
        };
        let mut text = format!("import \"./{name}\";\n").repeat(imports);
        let dir = source("");
        for i in 1..=casings {
            text.push_str(&format!("import \"./{}\";\n", casing(i)));
        }
        text.push_str("export {};\n");
        std::fs::write(dir.join("a.ts"), text).unwrap();
        for i in 0..=casings {
            std::fs::write(dir.join(format!("{}.ts", casing(i))), "export {};\n").unwrap();
        }
        dir
    };
    let text = pin_check_on_compile_stack(&casings(3, 3), low(1_000)).unwrap();
    assert!(text.contains("only in casing"), "{text}");
    // The loader's copies end the load; with room for them, the
    // explanations end the program after the check.
    assert_eq!(
        limit_of(pin_check_on_compile_stack(&casings(50, 50), low(1_000))),
        (
            CompilerStage::Parse,
            Counter::IncludeReasonCopies.message(1_000)
        )
    );
    assert_eq!(
        limit_of(pin_check_on_compile_stack(&casings(50, 50), low(4_000))),
        (
            CompilerStage::Infer,
            Counter::IncludeReasonCopies.message(4_000)
        )
    );
    assert!(pin_check_on_compile_stack(&casings(50, 50), Budget::new()).is_ok());
}

// One resolution walks the `node_modules` of each ancestor directory, and in
// each a package's `exports` target may fail, which enters and leaves a
// target level, before `@types` maps the name through `typesVersions`. The
// names count over the whole resolution (`begin_resolution` alone starts the
// count): restarting it when the outermost level was left gave each ancestor
// a fresh allowance (review round 7), so the names one resolution made grew
// with the depth of its directory.
#[test]
fn a_resolution_counts_its_names_across_ancestors() {
    let message = Bound::ResolutionNameBytes.message(Bound::ResolutionNameBytes.maximum());
    let dir = source("import \"./d/d/d/d/d/d/d/b\";\nexport {};\n");
    let mut ancestor = dir.to_path_buf();
    for level in 0..8 {
        let exports = ancestor.join("node_modules/pkg");
        std::fs::create_dir_all(&exports).unwrap();
        std::fs::write(
            exports.join("package.json"),
            "{\"name\": \"pkg\", \"exports\": {\"./*\": \"./missing/*\"}}",
        )
        .unwrap();
        let types = ancestor.join("node_modules/@types/pkg");
        std::fs::create_dir_all(&types).unwrap();
        let substitutions = vec!["\"*\""; 60].join(", ");
        std::fs::write(
            types.join("package.json"),
            format!(
                "{{\"name\": \"@types/pkg\", \"version\": \"1.0.0\", \"typesVersions\": {{\"*\": {{\"*\": [{substitutions}]}}}}}}"
            ),
        )
        .unwrap();
        if level < 7 {
            ancestor = ancestor.join("d");
        }
    }
    std::fs::write(
        ancestor.join("b.ts"),
        format!("import \"pkg/{}\";\nexport {{}};\n", "n".repeat(100)),
    )
    .unwrap();
    assert_eq!(
        limit_of(pin_check_on_compile_stack(&dir, Budget::new())),
        (CompilerStage::Parse, message)
    );
    // One ancestor's names are within the bound.
    std::fs::write(
        dir.join("a.ts"),
        format!("import \"pkg/{}\";\nexport {{}};\n", "n".repeat(100)),
    )
    .unwrap();
    let text = pin_check_on_compile_stack(&dir, Budget::new()).unwrap();
    assert!(text.contains("TS2882"), "{text}");
}

// Each load of a package's directory builds and scans its whole
// `typesVersions` table again (Go `TryParsePatterns(versionPaths.GetPaths())`),
// and each substitution loads the directory, so a table of K keys cost about
// 4,096 × K within one resolution (review round 9: K = 160,000, 1.36 T
// instructions). Each load counts the table's size with the resolution's
// names: 30 substitutions beside 10,000 other keys reach the bound, and
// beside none they do not.
#[test]
fn a_types_versions_table_counts_at_each_load() {
    let message = Bound::ResolutionNameBytes.message(Bound::ResolutionNameBytes.maximum());
    let table = |keys: usize, substitutions: usize| {
        let dir = source("import \"pkg/x/foo\";\nexport {};\n");
        let package = dir.join("node_modules/pkg");
        std::fs::create_dir_all(&package).unwrap();
        let mut entries = vec![format!(
            "\"x/*\": [{}]",
            vec!["\"\""; substitutions].join(", ")
        )];
        entries.extend((0..keys).map(|k| format!("\"k{k}/*\": []")));
        std::fs::write(
            package.join("package.json"),
            format!(
                "{{\"name\": \"pkg\", \"version\": \"1.0.0\", \"typesVersions\": {{\"*\": {{{}}}}}}}",
                entries.join(", ")
            ),
        )
        .unwrap();
        dir
    };
    let text = pin_check_on_compile_stack(&table(0, 30), Budget::new()).unwrap();
    assert!(text.contains("TS2882"), "{text}");
    assert_eq!(
        limit_of(pin_check_on_compile_stack(
            &table(10_000, 30),
            Budget::new()
        )),
        (CompilerStage::Parse, message)
    );
    // The lookup that maps the specifier counts the table too: a
    // substitution that names a file loads no directory (a bound lowered
    // below the table's 12 KB).
    let resolved = |keys: usize| {
        let dir = source("import { v } from \"pkg/x/foo\";\nexport {};\n");
        let package = dir.join("node_modules/pkg");
        std::fs::create_dir_all(package.join("types")).unwrap();
        std::fs::write(
            package.join("types/foo.d.ts"),
            "export declare const v: number;\n",
        )
        .unwrap();
        let mut entries = vec!["\"x/*\": [\"types/*\"]".to_string()];
        entries.extend((0..keys).map(|k| format!("\"k{k}/*\": []")));
        std::fs::write(
            package.join("package.json"),
            format!(
                "{{\"name\": \"pkg\", \"version\": \"1.0.0\", \"typesVersions\": {{\"*\": {{{}}}}}}}",
                entries.join(", ")
            ),
        )
        .unwrap();
        dir
    };
    let low = || Budget::with_limits(Limits::PRODUCT.with_bound(Bound::ResolutionNameBytes, 4_096));
    assert_eq!(pin_check_on_compile_stack(&resolved(0), low()).unwrap(), "");
    assert_eq!(
        limit_of(pin_check_on_compile_stack(&resolved(1_000), low())),
        (
            CompilerStage::Parse,
            Bound::ResolutionNameBytes.message(4_096)
        )
    );
}

/// The pin's diagnostics of `dir/a.ts`.
fn pin_diagnostics(dir: &std::path::Path) -> Vec<String> {
    check_program(pin_options(dir), |program, diagnostics| {
        diagnostics
            .iter()
            .map(|diagnostic| {
                format!(
                    "TS{}: {}",
                    diagnostic.code,
                    diagnostic.formatted_text_or_fail(program.ast())
                )
            })
            .collect()
    })
    .unwrap()
}

// DEL-008 (D-046): the pin's resolution still finds `c.tsx`, which it reports
// with TS6142 when `jsx` is unset, and does not add to the program; DEL-010
// (R-13): an imported JS file is untyped (TS7016), and a JSON file keeps the
// synthetic default rule it shared with JS files (Go `canHaveSyntheticDefault`:
// an `__esModule` key takes the default away). Before INT-003 the command line
// showed these; its own resolution reads none of these files (I-053).
#[test]
fn the_pins_resolution_keeps_what_deleted_features_shared() {
    let dir = source(
        "import { c } from \"./c\";\nimport d from \"./d.json\";\nimport { j } from \"./j\";\nexport const x: number = c + d.a + j;\n",
    );
    std::fs::write(dir.join("c.tsx"), "export const c: number = \"x\";\n").unwrap();
    std::fs::write(dir.join("d.json"), "{ \"__esModule\": true, \"a\": 1 }\n").unwrap();
    std::fs::write(dir.join("j.js"), "export const j = 1;\n").unwrap();
    let found = pin_diagnostics(&dir);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found[0].starts_with("TS6142: Module './c' was resolved to '"),
        "{found:?}"
    );
    assert!(
        found[0].ends_with("/c.tsx', but '--jsx' is not set."),
        "{found:?}"
    );
    assert!(found[1].starts_with("TS1192: Module '"), "{found:?}");
    assert!(
        found[2].starts_with("TS7016: Could not find a declaration file for module './j'. '"),
        "{found:?}"
    );
}

// The crash corpus's `package-json-deep-nesting` and
// `package-exports-array-of-targets` shapes, which ran through the command
// line's Node resolution before INT-003 (D-134): a `package.json` value
// nested just below the JSON decoder's 10,000 levels, which the loader's
// unmarshalers read (D-079), is read on the compile stack and meets
// `Bound::ModuleResolutionDepth` when resolved; an `imports` array
// whose targets name a package whose `exports` array holds 30,000 targets of
// a 30,000-byte subpath meets `Bound::ResolutionNameBytes`.
#[test]
fn the_pins_resolver_ends_on_the_crash_corpus_package_shapes() {
    let deep = source("import { v } from \"#a\";\nimport { w } from \"#b\";\nexport {};\n");
    std::fs::write(
        deep.join("package.json"),
        format!(
            "{{\"name\": \"p\", \"imports\": {{\"#a\": {}\"./a.ts\"{}, \"#b\": {}\"./a.ts\"{}}}}}\n",
            "[".repeat(9_998),
            "]".repeat(9_998),
            "{\"x\": ".repeat(9_997),
            "}".repeat(9_997)
        ),
    )
    .unwrap();
    let depth = Bound::ModuleResolutionDepth.maximum();
    assert_eq!(
        limit_of(pin_check_on_compile_stack(&deep, Budget::new())),
        (
            CompilerStage::Parse,
            Bound::ModuleResolutionDepth.message(depth)
        )
    );

    let targets = source(&format!(
        "import {{ v }} from \"#x/{}\";\nexport {{}};\n",
        "y".repeat(30_000)
    ));
    std::fs::write(
        targets.join("package.json"),
        format!(
            "{{\"imports\": {{\"#x/*\": [{}]}}}}\n",
            vec!["\"p/*\""; 32].join(", ")
        ),
    )
    .unwrap();
    std::fs::create_dir_all(targets.join("node_modules/p")).unwrap();
    std::fs::write(
        targets.join("node_modules/p/package.json"),
        format!(
            "{{\"name\": \"p\", \"exports\": {{\"./*\": [{}]}}}}\n",
            vec!["\"./*\""; 30_000].join(", ")
        ),
    )
    .unwrap();
    assert_eq!(
        limit_of(pin_check_on_compile_stack(&targets, Budget::new())),
        (
            CompilerStage::Parse,
            Bound::ResolutionNameBytes.message(Bound::ResolutionNameBytes.maximum())
        )
    );
}
