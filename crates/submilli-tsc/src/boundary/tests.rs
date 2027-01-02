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
/// What `Counter::FlowLoopWork` spent on checking `dir` on the compile
/// stack (no limit met).
fn flow_loop_work_of(dir: &Source) -> u64 {
    flow_loop_spent(dir).0
}

/// What `Counter::FlowLoopWork` and `Counter::FlowLoopProgramWork` spent
/// on checking `dir` on the compile stack (no limit met).
fn flow_loop_spent(dir: &Source) -> (u64, u64) {
    let dir = dir.to_path_buf();
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            check_program_with_budget(options(&dir), Budget::new(), |program, diagnostics| {
                assert_eq!(diagnostics.len(), 0);
                let budget = program.ast().budget();
                (
                    budget.spent(Counter::FlowLoopWork),
                    budget.spent(Counter::FlowLoopProgramWork),
                )
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap()
}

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

/// Loops nested `depth` deep, each assigning three variables from one
/// another around the one inside it.
fn rotating_loops(depth: usize) -> String {
    let mut body = String::from("x = y;");
    for _ in 0..depth {
        body = format!("while (c()) {{ z = y; {body} y = x; x = z; }}");
    }
    format!(
        "declare function c(): boolean;\nlet x: number | string | boolean = 1;\n\
         let y: number | string | boolean = 'a';\nlet z: number | string | boolean = true;\n\
         {body}\nx; y; z;\n"
    )
}

// O-130 (D-974): a loop whose type read the union so far of an enclosing
// loop is not cached, so loops nested in loops that assign their variables
// from one another are analysed again at each change of an enclosing
// union, which multiplies at each level (before the limit, 14 levels took
// 30 s and each level about 3.5 times the one before). The steps of those
// walks count against `Counter::FlowLoopWork`: 8 levels check within it
// (and pass a limit of 1,000), 24 end in it within about a second, and
// `pin` mode, which caches each loop, checks 24 with no limit.
#[test]
fn nested_loops_analysed_again_meet_the_flow_loop_work() {
    let shallow = source(&rotating_loops(8));
    assert_eq!(check_on_compile_stack(&shallow, Budget::new()).unwrap(), "");
    let low = Budget::with_limits(Limits::PRODUCT.with_counter(Counter::FlowLoopWork, 1_000));
    assert_eq!(
        limit_of(check_on_compile_stack(&shallow, low)),
        (CompilerStage::Infer, Counter::FlowLoopWork.message(1_000))
    );
    let deep = source(&rotating_loops(24));
    let start = std::time::Instant::now();
    let failure = check_on_compile_stack(&deep, Budget::new());
    // Located at the read whose walk spent the rest of the allowance (review
    // round 2), in the program's file.
    let span = match &failure {
        Err(ProgramFailure {
            failure: CompilerFailure::Limit { span, .. },
            ..
        }) => *span,
        other => panic!("not a limit: {other:?}"),
    };
    assert!(
        span.is_some_and(|span| span.file != FileId::COMPILER && span.start < span.end),
        "{span:?}"
    );
    assert_eq!(
        limit_of(failure),
        (
            CompilerStage::Infer,
            Counter::FlowLoopWork.message(Counter::FlowLoopWork.maximum())
        )
    );
    assert!(
        start.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(
        pin_check_on_compile_stack(&deep, Budget::new()).unwrap(),
        ""
    );
}

/// `copies` functions, each a loop over `count` variables, each assigned
/// the next one's value at each turn, a jump between two assignments.
fn shifting_loop_copies(count: usize, copies: usize) -> String {
    let last = count.saturating_sub(1);
    let mut function = String::from("(c: boolean): string {\n");
    for i in 0..count {
        function.push_str(&format!("  let v{i}: string | number | boolean = {i};\n"));
    }
    function.push_str(&format!(
        "  let acc = ''; let i = 0;\n  while (i < 3) {{\n    i = i + 1;\n    if (c) {{ v{last} = 's'; }}\n"
    ));
    for i in 0..last {
        let next = i.saturating_add(1);
        function.push_str(&format!("    v{i} = v{next}; if (c) {{ i = i + 1; }}\n"));
    }
    function.push_str(&format!(
        "    v{last} = v0;\n  }}\n  acc = acc.concat(String(v0), String(v1));\n  return acc;\n}}\n"
    ));
    (0..copies)
        .map(|copy| format!("export function f{copy}{function}"))
        .collect()
}

// O-130 (D-976, D-978): a loop the pin would have cached is analysed
// again twice, and an analysis makes two passes, before its work counts
// against `Counter::FlowLoopWork`, so a program the change slows by a
// constant meets no limit: fifty copies of a function whose loop is
// analysed again where a jump moves a variable's value check, spending
// none of it (they met it when every step beyond the pin's counted,
// review round 3).
#[test]
fn copies_of_a_function_whose_loop_is_analysed_again_meet_no_limit() {
    let copies = source(&shifting_loop_copies(100, 50));
    let start = std::time::Instant::now();
    assert_eq!(check_on_compile_stack(&copies, Budget::new()).unwrap(), "");
    assert_eq!(flow_loop_work_of(&copies), 0);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
}

/// `do` loops nested `depth` deep in a function, each assigning three
/// variables from one another.
fn rotating_do_loops(depth: usize) -> String {
    format!(
        "declare function c(): boolean;\nexport function f() {{ let x: number | string | boolean = 1; \
         let y: number | string | boolean = 'a'; let z: number | string | boolean = true;\n\
         {}x = y; y = z; z = x; }} while (c()); {}\nreturn [x, y, z]; }}\n",
        "do { ".repeat(depth),
        "y = z; z = x; } while (c()); ".repeat(depth.saturating_sub(1))
    )
}

// O-130 (D-976): a loop whose entry is incomplete only where the walk to
// it met a type the pin had complete (a loop the pin cached, whose type
// read an enclosing union) is one the pin caches, so its analyses again
// are work beyond the pin's: nested `do` loops that assign from one
// another, whose analyses multiply at each level (counted as the pin's,
// 16 levels took 1.7 s and 22 more than 60, review round 3), end in
// `Counter::FlowLoopWork` at 16 levels within seconds; 12 check, and `pin`
// mode checks 16.
#[test]
fn nested_do_loops_analysed_again_meet_the_flow_loop_work() {
    let shallow = source(&rotating_do_loops(12));
    assert_eq!(check_on_compile_stack(&shallow, Budget::new()).unwrap(), "");
    let deep = source(&rotating_do_loops(16));
    let start = std::time::Instant::now();
    assert_eq!(
        limit_of(check_on_compile_stack(&deep, Budget::new())),
        (
            CompilerStage::Infer,
            Counter::FlowLoopWork.message(Counter::FlowLoopWork.maximum())
        )
    );
    assert!(
        start.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(
        pin_check_on_compile_stack(&deep, Budget::new()).unwrap(),
        ""
    );
}

// O-130 (D-975, D-977): a loop is analysed again while a read of its union
// saw less of it; an evolving variable wrapped in a new type at each turn
// (`x = wrap(x)`), whose union grows without end, ends in
// `Counter::FlowLoopWork` past 64 passes, located at the read; `pin` mode
// makes one pass.
#[test]
fn a_loop_whose_union_grows_without_end_meets_the_flow_loop_work() {
    let dir = source(
        "declare function c(): boolean;\ndeclare function wrap<T>(v: T): { v: T };\n\
         export function f() {\n  let x;\n  x = 0;\n  while (c()) { x = wrap(x); }\n  return x;\n}\n",
    );
    let failure = check_on_compile_stack(&dir, Budget::new());
    let span = match &failure {
        Err(ProgramFailure {
            failure: CompilerFailure::Limit { span, .. },
            ..
        }) => *span,
        other => panic!("not a limit: {other:?}"),
    };
    assert!(
        span.is_some_and(|span| span.file != FileId::COMPILER && span.start < span.end),
        "{span:?}"
    );
    assert_eq!(
        limit_of(failure),
        (
            CompilerStage::Infer,
            Counter::FlowLoopWork.message(Counter::FlowLoopWork.maximum())
        )
    );
    assert_eq!(pin_check_on_compile_stack(&dir, Budget::new()).unwrap(), "");
}

/// A state machine of `states` states: a variable of their union stepped
/// to the next state at each turn of a loop.
fn state_machine(states: usize) -> String {
    let literals: Vec<String> = (0..states).map(|i| i.to_string()).collect();
    let last = states.saturating_sub(1);
    let steps: Vec<String> = (0..states)
        .map(|i: usize| format!("{i}: {}", i.saturating_add(1).min(last)))
        .collect();
    format!(
        "type N = {};\ntype Next = {{ {} }};\ndeclare function next<T extends N>(v: T): Next[T];\n\
         declare function c(): boolean;\nlet x: N = 0;\nwhile (c()) {{ x = next(x); }}\nx;\n",
        literals.join(" | "),
        steps.join("; ")
    )
}

// O-130 (D-977, D-978): each pass of a loop's analysis but the last adds a
// type, and a variable of a declared union holds only its members, so the
// passes are bounded by them: state machines of 65, 200 and 300 states
// (each pass a type more than the one before) check, as in `pin` mode
// (past 64 passes they met the limit, review round 4; one of 400, whose
// passes gather the cube of its states, meets it since D-981).
#[test]
fn a_state_machine_of_more_states_than_the_passes_meets_no_limit() {
    for states in [65, 200, 300] {
        let dir = source(&state_machine(states));
        let start = std::time::Instant::now();
        assert_eq!(check_on_compile_stack(&dir, Budget::new()).unwrap(), "");
        assert!(
            start.elapsed() < std::time::Duration::from_secs(30),
            "{states}: {:?}",
            start.elapsed()
        );
        assert_eq!(pin_check_on_compile_stack(&dir, Budget::new()).unwrap(), "");
    }
}

// O-130 (D-978): past two passes an analysis is charged by what each pass
// builds, the union of each read and of each assignment's reduction of the
// declared union, which grow with the states, so the passes of a state
// machine cost the cube of its states (2,000 states took 223 s, review
// round 5): one of 2,000 states ends in `Counter::FlowLoopWork` within
// seconds, and `pin` mode checks it.
#[test]
fn a_state_machine_of_thousands_of_states_meets_the_flow_loop_work() {
    let dir = source(&state_machine(2_000));
    let start = std::time::Instant::now();
    assert_eq!(
        limit_of(check_on_compile_stack(&dir, Budget::new())),
        (
            CompilerStage::Infer,
            Counter::FlowLoopWork.message(Counter::FlowLoopWork.maximum())
        )
    );
    assert!(
        start.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(pin_check_on_compile_stack(&dir, Budget::new()).unwrap(), "");
}

/// A state machine of `states` states over a table, a loop body of
/// `statements` assignments of a counter before its step.
fn long_state_machine(states: usize, statements: usize) -> String {
    let steps: Vec<String> = (0..states)
        .map(|i: usize| {
            format!(
                "{i}: {}",
                i.saturating_add(1).checked_rem(states).unwrap_or(0)
            )
        })
        .collect();
    let body: String = (0..statements).map(|i| format!("k = k + {i}; ")).collect();
    format!(
        "declare function c(): boolean;
const t = {{ {} }} as const;
type S = keyof typeof t;
         export function f() {{ let s: S = 0; let k = 0;
 while (c()) {{ {body}s = t[s]; }}
          return [s, k]; }}
",
        steps.join(", ")
    )
}

// O-130 (D-978): the passes of a state machine walk its loop body once
// each, a constant of its states more than the pin: one of 40 states
// whose loop body is 8,000 statements checks within the limit (about 60
// times the pin's time; refused by the allowances of D-977, review round
// 5), as in `pin` mode.
#[test]
fn a_state_machine_with_a_long_loop_body_meets_no_limit() {
    let dir = source(&long_state_machine(40, 8_000));
    let start = std::time::Instant::now();
    assert_eq!(check_on_compile_stack(&dir, Budget::new()).unwrap(), "");
    assert!(
        start.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(pin_check_on_compile_stack(&dir, Budget::new()).unwrap(), "");
}

// O-130 (D-978 to D-983): every charge of a charged analysis counts, at
// its price: three variables rotated through nine nested loops spend
// 553,510 units for the nodes walked, 1,791,624 for the nodes that may
// narrow, 818,684 for the unions the walk builds (by the members they
// gather), 2,697,920 for the expressions checked, 505,468 for the
// members of unions its checks test, 770,717 for the types read and 18
// for the shared nodes scanned at the ends; a state machine of 20 states
// (a walk of weight 2) 7,480 of its 59,812 for the reductions of its
// assignments, 3,480 for the members of unions its checks map and
// filter, 566 for those they test, 13,152 for the types read, and the
// rest for the types, symbols and mappers made, the pairs related and
// the inferences of its call's checks, the unions its walk builds, the
// relation queries, the members its unions gather and the overloads its
// call tries; a rotation through a call returning an intersection with a
// fresh literal at each check adds 8,730 members to intersections within
// its charged analyses, of its 1,933,686 (294,224 for the types read,
// 2,982 of them to find whether a member of the held literal may keep it,
// asked of the type that each check makes of the literal, D-1230,
// 376 to find whether its target has an index signature, D-1330, 373
// to find whether `Object.values` lists the values of its target, a read
// for each relation of two object types, D-2126, and 372 to find whether
// one of them is an interface over an error class, D-2246);
// and a 20-state machine stepped through a method of 16 type parameters
// defaulted to its first, in a function generic in the interface's
// parameter, spends 648 units for the sources its mappers of 17 compare
// without finding the type (324 maps, traced), 180 for those its
// defaults' mappers to one type compare (288 maps), and 4,896 for those
// mappers made (18 of each length from 1 to 16), of its 114,037 (33,411
// for the types read).
#[test]
fn the_flow_loop_work_of_a_charged_analysis_is_its_priced_work() {
    let rotating = source(&rotating_function(9, ": string"));
    let states = source(&state_machine(20));
    let intersections = source(&rotating_assignments(
        5,
        "declare function h<T, U>(v: T, o: U): T & U;",
        &|right| format!("h({right}, {{ k: 1 }})"),
    ));
    let defaults = source(&defaulted_parameters_machine(20, 16));
    assert_eq!(
        [rotating, states, intersections, defaults].map(|source| flow_loop_work_of(&source)),
        [7_137_941, 59_812, 1_933_686, 114_037]
    );
}

/// A state machine of `states` states stepped through a method of a
/// generic interface whose type parameter `T` has `defaults` more
/// defaulted to it, in a function generic in the interface's `A`.
fn defaulted_parameters_machine(states: usize, defaults: usize) -> String {
    let members: Vec<String> = (0..states).map(|i| i.to_string()).collect();
    let steps: Vec<String> = (0..states)
        .map(|i: usize| format!("{i}: {}", i.saturating_add(1).min(states.saturating_sub(1))))
        .collect();
    let parameters: String = (0..defaults).map(|i| format!(", U{i} = T")).collect();
    format!(
        "type N = {};\ntype Next = {{ {} }};\ndeclare function c(): boolean;\n\
         interface Box<A> {{ m<T extends N{parameters}>(v: T): Next[T] & A; }}\n\
         export function f<A>(b: Box<A>) {{\n  let x: N = 0;\n  while (c()) {{ x = b.m(x); }}\n  \
         return x;\n}}\n",
        members.join(" | "),
        steps.join("; ")
    )
}

/// `copies` functions, each a state machine over one table of `states`
/// states with `statements` assignments of a counter in its loop.
fn state_machine_copies(copies: usize, states: usize, statements: usize) -> String {
    let steps: Vec<String> = (0..states)
        .map(|i: usize| {
            format!(
                "{i}: {}",
                i.saturating_add(1).checked_rem(states).unwrap_or(0)
            )
        })
        .collect();
    let body: String = (0..statements).map(|i| format!("k = k + {i}; ")).collect();
    let mut text = format!(
        "declare function c(): boolean;\nconst t = {{ {} }} as const;\ntype S = keyof typeof t;\n",
        steps.join(", ")
    );
    for copy in 0..copies {
        text.push_str(&format!(
            "export function f{copy}() {{ let s: S = 0; let k = 0;\n while (c()) {{ {body}s = t[s]; }}\n \
             return [s, k]; }}\n"
        ));
    }
    text
}

// O-130 (D-979): each function's charged work counts by itself, so copies
// of a function whose analysis is charged meet no limit however many
// there are: 200 copies of a 60-state machine with 20 statements in its
// loop check (they met the limit when the program's work counted as one,
// review round 6), as in `pin` mode.
#[test]
fn copies_of_a_charged_state_machine_meet_no_limit() {
    let dir = source(&state_machine_copies(200, 60, 20));
    let start = std::time::Instant::now();
    assert_eq!(check_on_compile_stack(&dir, Budget::new()).unwrap(), "");
    assert!(
        start.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(pin_check_on_compile_stack(&dir, Budget::new()).unwrap(), "");
}

/// Loops nested `depth` deep in a function after `declarations`, each
/// assigning three variables from one another, each value the variable
/// passed to `value`.
fn rotating_assignments(
    depth: usize,
    declarations: &str,
    value: &dyn Fn(&str) -> String,
) -> String {
    let assign = |left: &str, right: &str| format!("{left} = {}; ", value(right));
    let mut text = format!(
        "declare function c(): boolean;\n{declarations}\n\
         export function f() {{\nlet x: number | string | boolean = 1; let y: number | string | boolean = 'a'; \
         let z: number | string | boolean = true;\n"
    );
    let open = format!("while (c()) {{ {}", assign("z", "y"));
    let close = format!("}} {}{}", assign("y", "x"), assign("x", "z"));
    text.push_str(&open.repeat(depth));
    text.push_str(&format!(
        "{}{}{}",
        assign("x", "y"),
        assign("y", "x"),
        assign("x", "z")
    ));
    text.push_str(&close.repeat(depth));
    text.push_str("\nreturn [x, y, z]; }\n");
    text
}

/// An interface `name` of `properties` properties `p0`, `p1`, ... of type
/// `of`.
fn wide_interface(name: &str, properties: usize, of: &str) -> String {
    let fields: Vec<String> = (0..properties).map(|i| format!("p{i}: {of}")).collect();
    format!("interface {name} {{ {} }}", fields.join("; "))
}

/// A function of `loops` loops one after another, each a state machine
/// over one table of `states` states.
fn state_machine_loops(loops: usize, states: usize) -> String {
    let steps: Vec<String> = (0..states)
        .map(|i: usize| {
            format!(
                "{i}: {}",
                i.saturating_add(1).checked_rem(states).unwrap_or(0)
            )
        })
        .collect();
    let mut text = format!(
        "declare function c(): boolean;\nconst t = {{ {} }} as const;\ntype S = keyof typeof t;\n\
         export function f() {{ let s: S = 0; let r: S[] = [];\n",
        steps.join(", ")
    );
    for _ in 0..loops {
        text.push_str(" s = 0; while (c()) { s = t[s]; } r.push(s);\n");
    }
    text.push_str(" return r; }\n");
    text
}

// O-130 (D-981): the passes of a state machine's analysis each gather the
// unions of the passes before, the square of the states, which is charged
// by the members gathered: ten loops of a 240-state machine in one
// function (2.8 s with no limit where the unions were charged by their
// count, review round 8) end in `Counter::FlowLoopWork` within seconds,
// and 50 functions of one (13 s, 200 functions 54 s, 100 functions of 400
// states 92 s before the program's limit) in
// `Counter::FlowLoopProgramWork`; `pin` mode checks both.
#[test]
fn state_machines_of_hundreds_of_states_meet_the_flow_loop_work() {
    let loops = source(&state_machine_loops(10, 240));
    assert_meets_flow_loop_limit(&loops, Counter::FlowLoopWork);
    let copies = source(&state_machine_copies(50, 240, 0));
    assert_meets_flow_loop_limit(&copies, Counter::FlowLoopProgramWork);
}

// O-130 (D-981): the walks up to an object literal's contextual type are
// charged, which its checks make at each level of nesting: three
// variables rotated through 8 nested loops, each assignment through a
// call with a literal nested 300 deep (46 s before the limit where they
// were not charged, review round 8), end in `Counter::FlowLoopWork`
// within seconds, and `pin` mode checks them.
#[test]
fn rotating_loops_through_deep_literals_meet_the_flow_loop_work() {
    let literal = format!("{}{{}}{}", "{ a: ".repeat(300), " }".repeat(300));
    let dir = source(&rotating_assignments(
        8,
        "interface Nd { a?: Nd; b?: number }\ndeclare function h<T>(v: T, o: Nd): T;",
        &|right| format!("h({right}, {literal})"),
    ));
    assert_meets_flow_loop_limit(&dir, Counter::FlowLoopWork);
}

/// Loops nested `depth` deep in a function, each assigning three
/// variables from one another through a call with an object literal of
/// `properties` properties.
fn rotating_heavy_assignments(depth: usize, properties: usize) -> String {
    let props: Vec<String> = (0..properties).map(|i| format!("p{i}: {i}")).collect();
    let props = props.join(", ");
    let declarations = format!(
        "{}\ndeclare function h<T>(v: T, o: O): T;",
        wide_interface("O", properties, "number")
    );
    rotating_assignments(depth, &declarations, &|right| {
        format!("h({right}, {{ {props} }})")
    })
}

/// Asserts that checking `dir` meets `counter` within 30 seconds, and that
/// `pin` mode checks it.
fn assert_meets_flow_loop_limit(dir: &Source, counter: Counter) {
    let start = std::time::Instant::now();
    assert_eq!(
        limit_of(check_on_compile_stack(dir, Budget::new())),
        (CompilerStage::Infer, counter.message(counter.maximum()))
    );
    assert!(
        start.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(pin_check_on_compile_stack(dir, Budget::new()).unwrap(), "");
}

// O-130 (D-978): an assignment's right side is checked again at each pass
// of a charged analysis, charged by the expressions checked and the types
// made: three variables rotated through 12 nested loops, each assignment
// through a call with a literal of 200 properties (173 s and 22 GB with no
// limit, review round 6), end in `Counter::FlowLoopWork` within seconds,
// and `pin` mode checks them.
#[test]
fn rotating_loops_with_heavy_assignments_meet_the_flow_loop_work() {
    let dir = source(&rotating_heavy_assignments(12, 200));
    assert_meets_flow_loop_limit(&dir, Counter::FlowLoopWork);
}

// O-130 (D-980): the symbols a charged analysis makes are charged: three
// variables rotated through 8 nested loops, each assignment through a
// call with a spread of a `Readonly` object of 250 properties, whose
// check makes a symbol for each (0.7 s and 1 GB where only the types made
// were charged, 35 times the pin's time, and 7.5 s and 14.5 GB at 4,000
// properties, review round 7), end in `Counter::FlowLoopWork` within
// seconds, and `pin` mode checks them.
#[test]
fn rotating_loops_through_spreads_meet_the_flow_loop_work() {
    let declarations = format!(
        "{}\ndeclare const big: Readonly<O>;\ndeclare function h<T>(v: T, o: object): T;",
        wide_interface("O", 250, "number")
    );
    let dir = source(&rotating_assignments(8, &declarations, &|right| {
        format!("h({right}, {{ ...big }})")
    }));
    assert_meets_flow_loop_limit(&dir, Counter::FlowLoopWork);
}

// O-130 (D-980): the relations and inferences of a charged analysis's
// checks are charged: three variables rotated through 10 nested loops,
// each assignment through a call that infers a type argument from an
// object of 1,000 properties, member by member (12 s where only the
// expressions checked were charged, review round 7), end in
// `Counter::FlowLoopWork` within seconds, and `pin` mode checks them.
#[test]
fn rotating_loops_through_inferences_meet_the_flow_loop_work() {
    let declarations = format!(
        "{}\n{}\ndeclare const plain: O;\ndeclare function g<T, U>(v: T, o: R<U>): T;",
        wide_interface("O", 1_000, "number"),
        wide_interface("R<T>", 1_000, "T")
    );
    let dir = source(&rotating_assignments(10, &declarations, &|right| {
        format!("g({right}, plain)")
    }));
    assert_meets_flow_loop_limit(&dir, Counter::FlowLoopWork);
}

// O-130 (D-982): the inferences and mappers a charged analysis's calls
// make, and the mappers' scans, are charged: three variables rotated
// through 9 nested loops, each assignment through a call of a function of
// 501 type parameters, whose inference context holds 501 inferences and
// whose mapper scans them for each (5.6 s and 2.7 GB with no limit where
// they were not charged, review round 9), end in `Counter::FlowLoopWork`
// within seconds, and `pin` mode checks them.
#[test]
fn rotating_loops_through_many_type_parameters_meet_the_flow_loop_work() {
    let parameters: String = (0..500).map(|i| format!(", U{i}")).collect();
    let declarations = format!("declare function h<T{parameters}>(v: T): T;");
    let dir = source(&rotating_assignments(9, &declarations, &|right| {
        format!("h({right})")
    }));
    assert_meets_flow_loop_limit(&dir, Counter::FlowLoopWork);
}

// O-130 (D-982): the walks of a union's members a charged analysis's
// checks make are charged: three variables rotated through 9 nested
// loops, each assignment through a call with a literal of 250 properties
// whose parameter is a union of 251 object types, so that each property's
// contextual type and its excess-property check visit every member (51 s
// before the limit where they were not charged, review round 9), end in
// `Counter::FlowLoopWork` within seconds, and `pin` mode checks them.
#[test]
fn rotating_loops_through_literals_against_wide_unions_meet_the_flow_loop_work() {
    let members: Vec<String> = (0..250).map(|i| format!("{{ k{i}: number }}")).collect();
    let fields: Vec<String> = (0..250).map(|i| format!("p{i}: number")).collect();
    let values: Vec<String> = (0..250).map(|i| format!("p{i}: 1")).collect();
    let declarations = format!(
        "type Big = {} | {{ {} }};
declare function h<T>(v: T, o: Big): T;",
        members.join(" | "),
        fields.join("; ")
    );
    let literal = values.join(", ");
    let dir = source(&rotating_assignments(9, &declarations, &|right| {
        format!("h({right}, {{ {literal} }})")
    }));
    assert_meets_flow_loop_limit(&dir, Counter::FlowLoopWork);
}

// O-130 (D-983): every type a charged analysis's checks read is charged,
// whatever walk reads it: three variables rotated through 9 nested
// loops, each assignment through a call whose literal argument is tested
// against each member of its parameter's constraint, a union of 16,000
// string literals, by a walk of the members' flags that no other price
// counts (5.3 s with no limit where the reads were not charged, review
// round 10), end in `Counter::FlowLoopWork` within seconds, and `pin`
// mode checks them.
#[test]
fn rotating_loops_through_literals_against_wide_constraints_meet_the_flow_loop_work() {
    let members: Vec<String> = (0..16_000).map(|i| format!("\"s{i}\"")).collect();
    let declarations = format!(
        "type U = {};\ndeclare function h<T, K extends U>(v: T, k: K): T;",
        members.join(" | ")
    );
    let dir = source(&rotating_assignments(9, &declarations, &|right| {
        format!("h({right}, 's7')")
    }));
    assert_meets_flow_loop_limit(&dir, Counter::FlowLoopWork);
}

// O-130 (D-980): the overloads a charged analysis's calls try are
// charged: three variables rotated through 10 nested loops, each
// assignment through a call of 1,000 overloads whose first 999 have the
// wrong arity (6.7 s where they were not charged, review round 7), end in
// `Counter::FlowLoopWork` within seconds, and `pin` mode checks them.
#[test]
fn rotating_loops_through_overloads_meet_the_flow_loop_work() {
    let mut declarations: String = (0..999)
        .map(|i| format!("declare function o(a: number, b: {i}): number;\n"))
        .collect();
    declarations.push_str("declare function o<T>(a: T): T;");
    let dir = source(&rotating_assignments(10, &declarations, &|right| {
        format!("o({right})")
    }));
    assert_meets_flow_loop_limit(&dir, Counter::FlowLoopWork);
}

/// Loops nested `depth` deep in a function, each with `branches` jumps
/// before the assignment it makes, and the innermost assigning back.
fn branching_loops(depth: usize, branches: usize) -> String {
    let mut text = String::from(
        "export function f(c: boolean, k: number): string {\n  let x: string | number | boolean = 1;\n  \
         let y: string | number | boolean = 'a';\n",
    );
    for level in 0..depth {
        text.push_str(&format!("  while (k > {level}) {{\n"));
        for branch in 0..branches {
            text.push_str(&format!("    if (c) {{ k = k + {branch}; }}\n"));
        }
        text.push_str("    x = y;\n");
    }
    text.push_str("    y = x; if (c) { y = true; }\n");
    text.push_str(&"  }".repeat(depth));
    text.push_str("\n  return String(x);\n}\n");
    text
}

// O-130 (D-977, D-978): the analyses the pin caches but this walk does
// again are uncharged up to a count each, whatever their order: loops
// nested 24 deep with 150 jumps at each level, whose analyses again come
// before most of the pin's own steps, check (judged against the program's
// work so far, they met the limit, review round 4).
#[test]
fn branching_loops_whose_work_again_comes_first_meet_no_limit() {
    let dir = source(&branching_loops(24, 150));
    let start = std::time::Instant::now();
    assert_eq!(check_on_compile_stack(&dir, Budget::new()).unwrap(), "");
    assert!(
        start.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
}

/// A function of `loops` loops, each over `count` variables of its own,
/// each assigned the next one's value at each turn (the pin's own work);
/// the last loop's last variable is assigned `value` on a branch at the
/// turn's end (so that the walks of the others reach it before its
/// statement is checked, after the earlier loops' work).
fn shifting_loops(count: usize, loops: usize, value: &str) -> String {
    let last = count.saturating_sub(1);
    let mut function = String::from("export function s(c: boolean): string {\n  let acc = '';\n");
    for each in 0..loops {
        let assigned = if each.saturating_add(1) == loops {
            value
        } else {
            "'s'"
        };
        for i in 0..count {
            function.push_str(&format!(
                "  let l{each}v{i}: string | number | boolean = {i};\n"
            ));
        }
        function.push_str(&format!(
            "  let i{each} = 0;\n  while (i{each} < 3) {{\n    i{each} = i{each} + 1;\n"
        ));
        for i in 0..last {
            let next = i.saturating_add(1);
            function.push_str(&format!("    l{each}v{i} = l{each}v{next};\n"));
        }
        function.push_str(&format!(
            "    l{each}v{last} = l{each}v0;\n    if (c) {{ l{each}v{last} = {assigned}; }}\n  }}\n  \
             acc = acc.concat(String(l{each}v0));\n"
        ));
    }
    function.push_str("  return acc;\n}\n");
    function
}

/// A function `g` of loops nested `depth` deep, each assigning three
/// variables from one another, its return type `returns` (or inferred).
fn rotating_function(depth: usize, returns: &str) -> String {
    format!(
        "declare function c(): boolean;\n{}",
        rotating_named("g", depth, returns, "y")
    )
}

/// A function `name` of loops nested `depth` deep, each assigning three
/// variables from one another, the innermost first assigning `first` to
/// `x`, its return type `returns` (or inferred).
fn rotating_named(name: &str, depth: usize, returns: &str, first: &str) -> String {
    format!(
        "export function {name}(){returns} {{ let x: number | string | boolean = 1; \
         let y: number | string | boolean = 'a'; let z: number | string | boolean = true;\n\
         {}x = {first}; y = x; x = z; {}}}\nreturn String(x) + String(y) + String(z); }}\n",
        "while (c()) { z = y; ".repeat(depth),
        "} y = x; x = z; ".repeat(depth.saturating_sub(1))
    )
}

/// `copies` functions of loops nested `depth` deep, each assigning three
/// variables from one another.
fn rotating_copies(copies: usize, depth: usize) -> String {
    let mut text = String::from("declare function c(): boolean;\n");
    for copy in 0..copies {
        text.push_str(&rotating_named(&format!("g{copy}"), depth, ": string", "y"));
    }
    text
}

// O-130 (D-980): each function's charged work counts by itself against
// `Counter::FlowLoopWork`, and the whole program's against
// `Counter::FlowLoopProgramWork`, so copies of a function near the first
// limit do not grow the program's work without end (20 copies of one took
// 36 s and 7 GB, review round 7): two copies of a function of loops nested
// 12 deep, each about four fifths of the first limit, check, and end in the
// program's where that is one and a half functions' (its whole allowance is
// met by many functions each charged less: so few of this size meet
// `Counter::ProgramWork` before it, D-2112); `pin` mode checks them.
#[test]
fn copies_of_a_function_near_the_flow_loop_work_meet_the_program_flow_loop_work() {
    // (A comment gives the program's whole work room for both.)
    let room = "// ".repeat(40 << 10);
    let dir = source(&format!("{}{room}\n", rotating_copies(2, 12)));
    let (most, program) = flow_loop_spent(&dir);
    let most_allowed = Counter::FlowLoopWork.maximum();
    assert!(most < most_allowed, "{most}");
    let counter = Counter::FlowLoopProgramWork;
    let of_a_few = most_allowed.saturating_add(most_allowed / 2);
    assert!(program > of_a_few, "{program}");
    let budget = || Budget::with_limits(Limits::PRODUCT.with_counter(counter, of_a_few));
    assert_eq!(
        limit_of(check_on_compile_stack(&dir, budget())),
        (CompilerStage::Infer, counter.message(of_a_few))
    );
    assert_eq!(pin_check_on_compile_stack(&dir, budget()).unwrap(), "");
}

// I-2667: a result that is asked for before its body is checked, and a `this`
// that is before the first `super(...)`, are each a walk back through every join
// of the body. Go takes a frame for each, on a stack that grows; here the walks
// are loops, and 40,000 joins stand on a stack of 4 MiB.
#[test]
fn a_walk_back_through_many_joins_takes_no_stack() {
    let joins = "if (n) q(); else q();\n".repeat(40_000);
    for text in [
        format!(
            "declare function q(): boolean;\nexport const r = f(1);\nexport function f(n: number) {{\n{joins}}}\n"
        ),
        format!(
            "declare function q(): boolean;\nclass A {{ x = 1; }}\nexport class B extends A {{\n  constructor(n: number) {{\nsuper();\n{joins}this.x = n;\n  }}\n}}\n"
        ),
    ] {
        // (TypeScript's own limit of a reference's walk, and nothing else.)
        let found = check_on_stack(&source(&text), Budget::new(), 4 << 20).unwrap();
        assert!(found.contains("error TS2563: "), "{found}");
        assert_eq!(found.lines().count(), 1, "{found}");
    }
}

// O-130 (D-979): each function's charged work is its own account's, so
// two functions each near `Counter::FlowLoopWork` check, with more than
// the limit spent in all: `f`, whose innermost loop assigns `g()`, and
// `g`, each of loops nested 12 deep and about four fifths of the limit
// (`g`'s walks run where `f`'s first pass asks for its return type,
// before `f`'s analyses are charged).
#[test]
fn two_functions_each_near_the_flow_loop_work_are_charged_apart() {
    let text = format!(
        "declare function c(): boolean;\n{}{}",
        rotating_named("f", 12, ": string", "g()"),
        rotating_named("g", 12, "", "y")
    );
    let (most, program) = flow_loop_spent(&source(&text));
    assert!(most < Counter::FlowLoopWork.maximum(), "{most}");
    assert!(program > Counter::FlowLoopWork.maximum(), "{program}");
}

// O-130 (D-977, D-978): the pin's own work allows none of the work that
// multiplies: a function whose nested loops are analysed again 14 levels
// deep ends in `Counter::FlowLoopWork` beside a function of the pin's own
// work, 30 loops each over 200 variables (whose steps allowed it when the
// allowance was the program's, review round 4), and so does it where that
// function's walks ask for its return type after their own work; 12
// levels check, and `pin` mode checks 14.
#[test]
fn rotating_loops_beside_a_large_function_meet_the_flow_loop_work() {
    let large = shifting_loops(200, 30, "'s'");
    let shallow = source(&format!("{large}{}", rotating_function(12, ": string")));
    assert_eq!(check_on_compile_stack(&shallow, Budget::new()).unwrap(), "");
    let deep = source(&format!("{large}{}", rotating_function(14, ": string")));
    let start = std::time::Instant::now();
    assert_eq!(
        limit_of(check_on_compile_stack(&deep, Budget::new())),
        (
            CompilerStage::Infer,
            Counter::FlowLoopWork.message(Counter::FlowLoopWork.maximum())
        )
    );
    assert!(
        start.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(
        pin_check_on_compile_stack(&deep, Budget::new()).unwrap(),
        ""
    );
    // Its walks asked within that function's (whose last loop assigns
    // `g()`, its return type inferred from its body) are charged too.
    let nested = source(&format!(
        "{}{}",
        shifting_loops(200, 30, "g()"),
        rotating_function(14, "")
    ));
    assert_eq!(
        limit_of(check_on_compile_stack(&nested, Budget::new())),
        (
            CompilerStage::Infer,
            Counter::FlowLoopWork.message(Counter::FlowLoopWork.maximum())
        )
    );
    assert_eq!(
        pin_check_on_compile_stack(&nested, Budget::new()).unwrap(),
        ""
    );
}

/// A function whose loop over `count` variables, each assigned the next
/// one's value at each turn (the pin's own work), comes before loops
/// nested `depth` deep, each assigning three variables from one another.
fn rotating_after_shifting(count: usize, depth: usize) -> String {
    let last = count.saturating_sub(1);
    let mut text = String::from("declare function c(): boolean;\nexport function f() {\n");
    for i in 0..count {
        text.push_str(&format!("  let v{i}: string | number | boolean = {i};\n"));
    }
    text.push_str(&format!(
        "  let acc = ''; let i = 0;\n  while (i < 3) {{ i = i + 1; if (c()) {{ v{last} = 's'; }}\n"
    ));
    for i in 0..last {
        let next = i.saturating_add(1);
        text.push_str(&format!("    v{i} = v{next};\n"));
    }
    text.push_str(&format!("    v{last} = v0; }}\n"));
    for i in 0..count {
        text.push_str(&format!("  acc = acc.concat(String(v{i}));\n"));
    }
    text.push_str(
        "  let x: number | string | boolean = 1; let y: number | string | boolean = 'a'; \
         let z: number | string | boolean = true;\n",
    );
    text.push_str(&"while (c()) { z = y; ".repeat(depth));
    text.push_str("x = y; y = x; x = z; ");
    text.push_str(&"} y = x; x = z; ".repeat(depth));
    text.push_str("\n  return [acc, x, y, z];\n}\n");
    text
}

// O-130 (D-978): nor does the pin's own work in the same function: loops
// nested 16 deep after a loop over 1,500 variables in one function (49 s
// with no limit when the allowance was the function's, review round 5)
// end in `Counter::FlowLoopWork` within seconds, and `pin` mode checks
// them.
#[test]
fn rotating_loops_after_the_pins_own_work_in_one_function_meet_the_flow_loop_work() {
    let dir = source(&rotating_after_shifting(1_500, 16));
    let start = std::time::Instant::now();
    assert_eq!(
        limit_of(check_on_compile_stack(&dir, Budget::new())),
        (
            CompilerStage::Infer,
            Counter::FlowLoopWork.message(Counter::FlowLoopWork.maximum())
        )
    );
    assert!(
        start.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(pin_check_on_compile_stack(&dir, Budget::new()).unwrap(), "");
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

// A reference through a directory's link to itself names another file at each
// step, by 2 to the power of the steps through two of them, up to the system's
// limit of links (I-050). The files count up to `Counter::LoadedFiles`.
#[cfg(unix)]
#[test]
fn files_through_links_meet_the_loaded_files() {
    let low =
        |max: u64| Budget::with_limits(Limits::PRODUCT.with_counter(Counter::LoadedFiles, max));
    let dir = source(
        "/// <reference path=\"./l/a.ts\" />\n/// <reference path=\"./m/a.ts\" />\nexport {};\n",
    );
    for link in ["l", "m"] {
        std::os::unix::fs::symlink(".", dir.join(link)).unwrap();
    }
    let met = (CompilerStage::Parse, Counter::LoadedFiles.message(500));
    assert_eq!(limit_of(pin_check_on_compile_stack(&dir, low(500))), met);

    // At its edge: two files, beside the library's.
    let two = source("import \"./b\";\nexport {};\n");
    std::fs::write(two.join("b.ts"), "export {};\n").unwrap();
    let most = (1..500)
        .find(|max| pin_check_on_compile_stack(&two, low(*max)).is_ok())
        .unwrap();
    std::fs::write(two.join("b.ts"), "import \"./c\";\nexport {};\n").unwrap();
    std::fs::write(two.join("c.ts"), "export {};\n").unwrap();
    let met = (CompilerStage::Parse, Counter::LoadedFiles.message(most));
    assert_eq!(limit_of(pin_check_on_compile_stack(&two, low(most))), met);
    assert!(pin_check_on_compile_stack(&two, low(most + 1)).is_ok());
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
