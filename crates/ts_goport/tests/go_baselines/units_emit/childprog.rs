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
use ts_goport::frontend::compiler::{
    NewProgram, ProgramInput, ProgramOptions, new_compiler_host,
    new_program as new_frontend_program,
};
use ts_goport::frontend::parser::ParsedSourceFile;
use ts_goport::frontend::vfs::{Fs, OsOverride, install_os_override};
use ts_goport::prelude::*;
use ts_goport::program::new_program_version;

/// Runs `body` in a child process of its own. `module_path` is the
/// `module_path!()` of the test and `name` its function name.
pub(crate) fn in_child(module_path: &str, name: &str, body: impl FnOnce() + Send + 'static) {
    // libtest names have no crate name.
    let module = module_path.split_once("::").map_or("", |(_, rest)| rest);
    run_test_in_child(&format!("{module}::{name}"), body);
}

/// A program of a test: the frontend program and its program version. Read
/// the checker and diagnostics of the version inside `enter`.
pub(crate) struct ChildProgram {
    frontend: Rc<NewProgram>,
    version: &'static GoProgram,
}

impl ChildProgram {
    /// Makes this program current until the scope drops.
    pub(crate) fn enter(&self) -> ProgramScope {
        enter_program(Some(self.version))
    }
}

impl std::ops::Deref for ChildProgram {
    type Target = NewProgram;

    fn deref(&self) -> &NewProgram {
        &self.frontend
    }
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
    ast: &'static Ast,
    fs: Rc<dyn Fs>,
    cwd: &str,
    file_names: &[&str],
    options: CompilerOptions,
) -> ChildProgram {
    let library = Some(vec![DEFAULT_LIBRARY.to_string()]);
    new_program_with_library(ast, fs, cwd, file_names, options, library)
}

/// `new_program` of a program with no library.
pub(crate) fn new_program_without_library(
    ast: &'static Ast,
    fs: Rc<dyn Fs>,
    cwd: &str,
    file_names: &[&str],
) -> ChildProgram {
    new_program_with_library(ast, fs, cwd, file_names, CompilerOptions::default(), None)
}

fn new_program_with_library(
    ast: &'static Ast,
    fs: Rc<dyn Fs>,
    cwd: &str,
    file_names: &[&str],
    options: CompilerOptions,
    library: Option<Vec<String>>,
) -> ChildProgram {
    let config = ProgramInput::new(
        Rc::new(options),
        file_names.iter().map(|name| name.to_string()).collect(),
        library,
        String::new(),
    );
    new_program_with_config(ast, fs, cwd, Rc::new(config))
}

/// `new_program` of the project of the test's `config_file`.
pub(crate) fn new_program_of_project(
    ast: &'static Ast,
    fs: Rc<dyn Fs>,
    cwd: &str,
    config_file: &str,
) -> ChildProgram {
    let config = test_project_input(fs.as_ref(), config_file, &[]);
    new_program_with_config(ast, fs, cwd, Rc::new(config))
}

/// `new_program` with its input.
pub(crate) fn new_program_with_config(
    ast: &'static Ast,
    fs: Rc<dyn Fs>,
    cwd: &str,
    config: Rc<ProgramInput>,
) -> ChildProgram {
    let host = new_compiler_host(cwd, bundled::wrap_fs(fs), &bundled::lib_path(), None);
    let frontend = {
        let _scope = enter_program(None);
        Rc::new(new_frontend_program(
            ast,
            ProgramOptions {
                host,
                config,
                typings_location: String::new(),
                project_name: String::new(),
                create_module_resolver: None,
                skip_module_resolution: false,
            },
        ))
    };
    let version = new_program_version(ast, &frontend).expect("a load gives new files");
    ChildProgram { frontend, version }
}

/// Go `p.GetSourceFile(fileName)`.
pub(crate) fn source_file(p: &NewProgram, file_name: &str) -> Rc<ParsedSourceFile> {
    p.get_source_file(file_name)
        .unwrap_or_else(|| panic!("program has no file {file_name}"))
}
