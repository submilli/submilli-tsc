//! Tests of the program's publish (the program crate) that check the program
//! they load. The program crate cannot make a checker, so they are here
//! (ARC-007).

use crate::diagnostics::Message;
use crate::frontend::compiler::{ProgramOptions, test_config::write_project};
use crate::frontend::parser::{ParsedSourceFile, SourceFileParseOptions};
use crate::prelude::*;
use crate::program::publish::{current_directory, program_options_of};

/// A host that keeps the parses of the program it first loads, as a parse
/// cache would, and gives them to every later load.
struct ParseKeepingHost {
    inner: Rc<dyn crate::frontend::compiler::CompilerHost>,
    kept: RefCell<FxHashMap<String, Rc<ParsedSourceFile>>>,
}

impl crate::frontend::compiler::CompilerHost for ParseKeepingHost {
    fn fs(&self) -> Rc<dyn crate::frontend::vfs::Fs> {
        self.inner.fs()
    }
    fn default_library_path(&self) -> String {
        self.inner.default_library_path()
    }
    fn get_current_directory(&self) -> String {
        self.inner.get_current_directory()
    }
    fn trace(&self, msg: &'static Message, args: Vec<String>) {
        self.inner.trace(msg, args);
    }
    fn get_source_file(
        &self,
        ast: &Ast,
        opts: &SourceFileParseOptions,
    ) -> Option<Rc<ParsedSourceFile>> {
        if let Some(file) = self.kept.borrow().get(&opts.file_name) {
            return Some(Rc::clone(file));
        }
        let file = self.inner.get_source_file(ast, opts)?;
        if !opts.file_name.ends_with("/other.ts") {
            self.kept
                .borrow_mut()
                .insert(opts.file_name.clone(), Rc::clone(&file));
        }
        Some(file)
    }
}

// File ids start at 0 in each `Ast`, so a kept parse can have the id of a
// new one: `other.ts` is parsed again and takes the first id, which
// `index.ts` kept from the first load. The load refuses it before it reads a
// node of it: its import names no node of this `Ast`.
#[test]
fn a_parse_of_an_earlier_program_is_refused_among_new_parses() {
    let dir = write_project(
        "submilli-tsc-kept-parse",
        &[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"types":[],"noLib":true},"files":["other.ts","index.ts"]}"#,
            ),
            ("other.ts", "export const o: number = 1;\n"),
            (
                "index.ts",
                "import { o } from \"./other\";\nexport const x: number = o;\n",
            ),
        ],
    )
    .unwrap();
    let config = format!("{dir}/tsconfig.json");
    std::thread::spawn(move || {
        let cwd = current_directory().unwrap();
        let options = || {
            program_options_of(
                crate::frontend::compiler::test_config::input_of(&config).unwrap(),
                &cwd,
            )
            .unwrap()
        };
        let keeping: Rc<dyn crate::frontend::compiler::CompilerHost> = Rc::new(ParseKeepingHost {
            inner: options().host,
            kept: RefCell::default(),
        });
        let with_host = || ProgramOptions {
            host: Rc::clone(&keeping),
            ..options()
        };
        let _first = Program::load(with_host()).expect("the first program");
        let Err(refused) = Program::load(with_host()) else {
            panic!("the second program is not refused");
        };
        assert!(
            refused
                .message()
                .ends_with("/index.ts belongs to an earlier program"),
            "{refused}"
        );
    })
    .join()
    .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

// A program loads its own files: a load that a host gives a parse of an
// earlier program is refused before anything is published or bound, and
// the first program stays.
#[test]
fn a_parse_of_an_earlier_program_is_refused() {
    let dir = write_project(
        "submilli-tsc-second-program",
        &[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"types":[],"noLib":true},"files":["index.ts"]}"#,
            ),
            ("index.ts", "export const x: number = 1;\n"),
        ],
    )
    .unwrap();
    let config = format!("{dir}/tsconfig.json");
    std::thread::spawn(move || {
        let cwd = current_directory().unwrap();
        let options = || {
            program_options_of(
                crate::frontend::compiler::test_config::input_of(&config).unwrap(),
                &cwd,
            )
            .unwrap()
        };
        let keeping: Rc<dyn crate::frontend::compiler::CompilerHost> = Rc::new(ParseKeepingHost {
            inner: options().host,
            kept: RefCell::default(),
        });
        let with_host = || ProgramOptions {
            host: Rc::clone(&keeping),
            ..options()
        };
        let program = Program::load(with_host()).expect("the first program");
        let Err(refused) = Program::load(with_host()) else {
            panic!("the second program is not refused");
        };
        assert!(
            refused
                .message()
                .ends_with("/index.ts belongs to an earlier program"),
            "{refused}"
        );
        let mut pool = CheckerPool::new(&program);
        let diagnostics = source_files(&program)
            .into_iter()
            .flat_map(|file| get_semantic_diagnostics(&mut pool, file))
            .count();
        assert_eq!(diagnostics, 0, "the first program stays");
    })
    .join()
    .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

// A host may keep a program in a thread-local, so the drop of the program
// can come after the compiler's thread-locals are gone. It frees what it
// owns and does not panic, which would abort the process.
#[test]
fn a_program_drops_after_the_thread_locals() {
    thread_local! {
        static HELD: RefCell<Option<Program>> = const { RefCell::new(None) };
    }
    let dir = write_project(
        "submilli-tsc-held-program",
        &[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"types":[],"noLib":true},"files":["index.ts"]}"#,
            ),
            ("index.ts", "export const x: string = 1;\n"),
        ],
    )
    .unwrap();
    let config = format!("{dir}/tsconfig.json");
    std::thread::spawn(move || {
        // First on the thread, so that it is the last to go.
        HELD.with(|held| held.borrow_mut().take());
        let program = crate::program::load_input(
            crate::frontend::compiler::test_config::input_of(&config).unwrap(),
        )
        .unwrap();
        let mut pool = CheckerPool::new(&program);
        let diagnostics = source_files(&program)
            .into_iter()
            .flat_map(|file| get_semantic_diagnostics(&mut pool, file))
            .count();
        assert_eq!(diagnostics, 1);
        drop(pool);
        HELD.with(|held| *held.borrow_mut() = Some(program));
    })
    .join()
    .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

// followups82 (R238 reviewer, loadparity2): Go builds the include
// processor diagnostics at their first read (includeprocessor.go:37
// getDiagnostics, a sync.Once that any goroutine can run). A checker
// reads them only after the bind that its creation runs (checker.go:936
// NewChecker calls BindSourceFiles), so that first read gives the bound
// collection. The port builds that same collection after the bind and
// before the checker reads it (`CheckerPool::checker`). This pins the
// rule: a load builds nothing, the check builds, and the checker reads
// the built copy, which equals the frontend collection (`load_input_checked`).
#[test]
fn include_diagnostics_are_built_before_the_checker_reads() {
    let dir =
        std::env::temp_dir().join(format!("submilli-tsc-include-diags-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let globals = "interface Array<T> {}\ninterface Boolean {}\ninterface CallableFunction {}\n\
                   interface Function {}\ninterface IArguments {}\ninterface NewableFunction {}\n\
                   interface Number {}\ninterface Object {}\ninterface RegExp {}\n\
                   interface String {}\n";
    let files = [
        ("globals.d.ts", globals),
        (
            "a.ts",
            "/// <reference path=\"missing.ts\" />\nexport const a = 1;\n",
        ),
        ("b.ts", "export const b = 2;\n"),
    ];
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let config_of = |name: &str, single_threaded: bool| -> String {
        let config = dir.join(format!("{name}.json"));
        std::fs::write(
            &config,
            format!(
                r#"{{ "compilerOptions": {{ "noLib": true, "types": [], "noEmit": true,
                     "singleThreaded": {single_threaded} }},
                     "files": ["globals.d.ts", "a.ts", "b.ts"] }}"#
            ),
        )
        .unwrap();
        config.to_string_lossy().replace('\\', "/")
    };
    // tsc: `CheckerPool::checker` builds them after its bind, with and
    // without `singleThreaded` (which changes nothing since DEL-006).
    for (name, single_threaded) in [("tsc-single", true), ("tsc", false)] {
        let config = config_of(name, single_threaded);
        let messages = std::thread::spawn(move || {
            let program = crate::program::load_input_checked(
                crate::frontend::compiler::test_config::input_of(&config).unwrap(),
            )
            .unwrap_or_else(|e| panic!("cannot load {config}: {e}"));
            let built = || program.include_diagnostics_built();
            let mut pool = CheckerPool::new(&program);
            assert!(!built(), "{config}: the load built them");
            crate::program::with_checker(&mut pool, |_| ());
            assert!(built(), "{config}: the pool did not build them");
            let messages: Vec<String> = source_files(&program)
                .into_iter()
                .flat_map(|file| get_semantic_diagnostics(&mut pool, file))
                .map(|d| format_diagnostic(&program, &d))
                .collect();
            messages
        })
        .join()
        .unwrap();
        assert!(
            messages.len() == 1 && messages[0].contains("TS6053"),
            "{name}: the checker reads the include diagnostic: {messages:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
