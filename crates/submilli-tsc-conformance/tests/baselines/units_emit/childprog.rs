//! Programs on a map file system, for the tests that build one.

use crate::support::test_project::test_project_input;
use submilli_tsc::frontend::bundled;
use submilli_tsc::frontend::compiler::{ProgramInput, ProgramOptions, new_compiler_host};
use submilli_tsc::frontend::parser::ParsedSourceFile;
use submilli_tsc::frontend::vfs::Fs;
use submilli_tsc::prelude::*;

/// Runs `body` on a thread with the compile stack.
pub(crate) fn on_compile_thread(body: impl FnOnce() + Send + 'static) {
    let handle = std::thread::Builder::new()
        .stack_size(submilli_tsc::program::COMPILE_STACK_BYTES)
        .spawn(body)
        .expect("spawn the compile thread");
    if let Err(payload) = handle.join() {
        std::panic::resume_unwind(payload);
    }
}

/// The library of `new_program`: the bundled one at the checker's language
/// level.
const DEFAULT_LIBRARY: &str = "lib.esnext.full.d.ts";

/// Go `compiler.NewProgram(compiler.ProgramOptions{Config:
/// &tsoptions.ParsedCommandLine{ParsedConfig: &core.ParsedOptions{FileNames:
/// fileNames, CompilerOptions: options}}, Host: compiler.NewCompilerHost(cwd,
/// bundled.WrapFS(fs), bundled.LibPath(), nil, nil)})`.
pub(crate) fn new_program(
    fs: Rc<dyn Fs>,
    cwd: &str,
    file_names: &[&str],
    options: CompilerOptions,
) -> Program {
    let library = Some(vec![DEFAULT_LIBRARY.to_string()]);
    new_program_with_library(fs, cwd, file_names, options, library)
}

/// `new_program` of a program with no library.
pub(crate) fn new_program_without_library(
    fs: Rc<dyn Fs>,
    cwd: &str,
    file_names: &[&str],
) -> Program {
    new_program_with_library(fs, cwd, file_names, CompilerOptions::default(), None)
}

fn new_program_with_library(
    fs: Rc<dyn Fs>,
    cwd: &str,
    file_names: &[&str],
    options: CompilerOptions,
    library: Option<Vec<String>>,
) -> Program {
    let config = ProgramInput::new(
        Rc::new(options),
        file_names.iter().map(|name| name.to_string()).collect(),
        library,
        String::new(),
    );
    new_program_with_config(fs, cwd, Rc::new(config))
}

/// `new_program` of the project of the test's `config_file`.
pub(crate) fn new_program_of_project(fs: Rc<dyn Fs>, cwd: &str, config_file: &str) -> Program {
    let config = test_project_input(fs.as_ref(), config_file, &[]);
    new_program_with_config(fs, cwd, Rc::new(config))
}

/// `new_program` with its input.
pub(crate) fn new_program_with_config(
    fs: Rc<dyn Fs>,
    cwd: &str,
    config: Rc<ProgramInput>,
) -> Program {
    let host = new_compiler_host(cwd, bundled::wrap_fs(fs), &bundled::lib_path(), None);
    let program = Program::load(ProgramOptions {
        host,
        config,
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: None,
        skip_module_resolution: false,
    })
    .expect("a load gives new files");
    submilli_tsc_conformance::assert_no_failure(&program, "the load");
    program
}

/// Go `p.GetSourceFile(fileName)`.
pub(crate) fn source_file(p: &Program, file_name: &str) -> Rc<ParsedSourceFile> {
    p.get_source_file(file_name)
        .unwrap_or_else(|| panic!("program has no file {file_name}"))
}
