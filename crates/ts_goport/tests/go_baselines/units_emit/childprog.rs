//! Programs on a map file system, for the tests that build one.
//!
//! PORT: Go tests make any number of programs in one process. In the port a
//! program's parse threads read the OS file system (`osvfs_fs()`), which a
//! test process replaces once (`install_os_override`), and the current
//! program is process state. So each test that builds a program runs in a
//! child process of its own (`in_child`) and installs the override for its
//! map file system there.

use crate::support::child::run_test_in_child;
use crate::support::test_project::test_project_input;
use crate::support::vfstest::MapFs;
use std::sync::Arc;
use ts_goport::frontend::bundled;
use ts_goport::frontend::compiler::{NewProgram, ProgramInput, ProgramOptions, new_compiler_host};
use ts_goport::frontend::parser::ParsedSourceFile;
use ts_goport::frontend::vfs::{Fs, OsOverride, install_os_override};
use ts_goport::prelude::*;
use ts_goport::program::ls_program;

/// Runs `body` in a child process of its own. `module_path` is the
/// `module_path!()` of the test and `name` its function name.
pub(crate) fn in_child(module_path: &str, name: &str, body: impl FnOnce() + Send + 'static) {
    // libtest names have no crate name.
    let module = module_path.split_once("::").map_or("", |(_, rest)| rest);
    run_test_in_child(&format!("{module}::{name}"), body);
}

/// Makes `map_fs` the OS file system and `cwd` the OS current directory of
/// this process (a child of `in_child`).
pub(crate) fn install_map_fs(map_fs: &MapFs, cwd: &str) {
    let shared = map_fs.clone();
    install_os_override(OsOverride {
        fs: Arc::new(move || -> Rc<dyn Fs> { shared.fs() }),
        current_directory: cwd.to_string(),
    });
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
) -> Rc<NewProgram> {
    let library = Some(vec![DEFAULT_LIBRARY.to_string()]);
    new_program_with_library(fs, cwd, file_names, options, library)
}

/// `new_program` of a program with no library.
pub(crate) fn new_program_without_library(
    fs: Rc<dyn Fs>,
    cwd: &str,
    file_names: &[&str],
) -> Rc<NewProgram> {
    new_program_with_library(fs, cwd, file_names, CompilerOptions::default(), None)
}

fn new_program_with_library(
    fs: Rc<dyn Fs>,
    cwd: &str,
    file_names: &[&str],
    options: CompilerOptions,
    library: Option<Vec<String>>,
) -> Rc<NewProgram> {
    let config = ProgramInput::new(
        Rc::new(options),
        file_names.iter().map(|name| name.to_string()).collect(),
        library,
        String::new(),
    );
    new_program_with_config(fs, cwd, Rc::new(config))
}

/// `new_program` of the project of the test's `config_file`.
pub(crate) fn new_program_of_project(
    fs: Rc<dyn Fs>,
    cwd: &str,
    config_file: &str,
) -> Rc<NewProgram> {
    let config = test_project_input(fs.as_ref(), config_file, &[]);
    new_program_with_config(fs, cwd, Rc::new(config))
}

/// `new_program` with its input.
pub(crate) fn new_program_with_config(
    fs: Rc<dyn Fs>,
    cwd: &str,
    config: Rc<ProgramInput>,
) -> Rc<NewProgram> {
    let host = new_compiler_host(cwd, bundled::wrap_fs(fs), &bundled::lib_path(), None);
    ls_program::new_program(ProgramOptions {
        host,
        config,
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: None,
        skip_module_resolution: false,
    })
}

/// Go `p.GetSourceFile(fileName)`.
pub(crate) fn source_file(p: &NewProgram, file_name: &str) -> Rc<ParsedSourceFile> {
    p.get_source_file(file_name)
        .unwrap_or_else(|| panic!("program has no file {file_name}"))
}
