//! Go: internal/testutil/harnessutil/harnessutil.go (the parts the compiler
//! runner uses that `support::harnessutil` does not have: `CompileFiles`,
//! the option setup, `CompilationResult`, the file based test
//! configurations, `SkipUnsupportedCompilerOptions`, `EnumerateFiles`).
//!
//! PORT: a compilation owns its `Program`s, so `CompileFiles` runs its caller
//! inside the frame that holds them (`compile_files`'s `body`). The OS override
//! is for the whole process, so every compilation of one test shares one
//! `MapFs` (`GLOBAL_FS`): a compilation imports its files into it, and
//! `CompilationResult::enter` imports the files of that compilation again. A
//! test process runs one test configuration (see child.rs).
//!
//! PORT: Go `t.Fatalf` and `t.Skipf` are panics here (`fatal`, `skip`); the
//! child catches them per subtest.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use ts_goport::baseline::type_symbol::TestFile;
use ts_goport::frontend::bundled;
use ts_goport::frontend::compiler::{
    CompilerHost, ProgramInput, ProgramOptions, new_compiler_host,
};
use ts_goport::frontend::diagnosticwriter::Writer;
use ts_goport::frontend::prelude::*;
use ts_goport::frontend::tspath::{
    get_encoded_root_length, get_normalized_absolute_path, get_root_length, has_rooted_url_suffix,
    has_trailing_directory_separator, has_url_root,
};
use ts_goport::frontend::vfs::{OsOverride, install_os_override};
use ts_goport::program::{self as tsprogram, CheckerPool, Program};

use crate::support::baseline::{is_merged_layout, test_data_path};
use crate::support::directives::{Directive, Kind, TestOptions, Value, get_directive, parse_list};
use crate::support::harnessutil::TracerForBaselining;
use crate::support::testutil::type_script_submodule_path;
use crate::support::vfstest::{self, MapFile, MapFs};

// Go: harnessutil.go:41 testLibFolder
// Posix-style path to additional test libraries
const TEST_LIB_FOLDER: &str = "/.lib";

// Go: harnessutil.go:57 TestConfiguration
// This maps a compiler setting to its string value, after splitting by commas,
// handling inclusions and exclusions, and deduplicating.
// For example, if a test file contains:
//
//	// @target: esnext, es2015
//
// Then the map will map "target" to "esnext", and another map will map "target" to "es2015".
pub type TestConfiguration = BTreeMap<String, String>;

// Go: harnessutil.go:59 NamedTestConfiguration
#[derive(Clone, Debug)]
pub struct NamedTestConfiguration {
    pub name: String,
    pub config: TestConfiguration,
}

// Go: harnessutil.go:64 HarnessOptions
// PORT: Go `CaseSensitivity` (ts#64159) is the bool
// `use_case_sensitive_file_names`; Go `CurrentDirectory` is a rooted
// directory path.
#[derive(Clone, Debug, Default)]
pub struct HarnessOptions {
    pub use_case_sensitive_file_names: bool,
    pub baseline_file: String,
    pub include_built_file: String,
    pub file_name: String,
    pub lib_files: Vec<String>,
    pub no_implicit_references: bool,
    pub current_directory: String,
    pub symlink: String,
    pub link: String,
    pub no_types_and_symbols: bool,
    pub full_emit_paths: bool,
    pub report_diagnostics: bool,
    pub capture_suggestions: bool,
    pub typescript_version: String,
}

/// Go `t.Fatalf`: fails the running subtest.
pub fn fatal(message: String) -> ! {
    panic!("{message}");
}

/// The panic payload of Go `t.Skipf` (see `skip`).
pub struct SkipPayload(pub String);

/// Go `t.Skipf`: skips the running test.
pub fn skip(message: String) -> ! {
    std::panic::panic_any(SkipPayload(message));
}

// Go: harnessutil.go:81 CompileFiles
pub fn compile_files<R>(
    input_files: &[TestFile],
    other_files: &[TestFile],
    test_config: Option<&TestConfiguration>,
    current_directory: &str,
    symlinks: &BTreeMap<String, String>,
    body: impl FnOnce(CompilationResult<'_>) -> R,
) -> R {
    let (options, harness_options) = options_of_config(test_config, current_directory);
    compile_files_ex(
        input_files,
        other_files,
        &harness_options,
        &options,
        current_directory,
        symlinks,
        body,
    )
}

/// The options that Go `CompileFiles` sets up: the test defaults, then the
/// harness and compiler options of the test configuration.
pub fn options_of_config(
    test_config: Option<&TestConfiguration>,
    current_directory: &str,
) -> (TestOptions, HarnessOptions) {
    let mut options = TestOptions::default();
    // Set default options for tests
    options.compiler.skip_default_lib_check = Tristate::True;
    options.compiler.no_error_truncation = Tristate::True;
    let mut harness_options = HarnessOptions {
        use_case_sensitive_file_names: true,
        current_directory: current_directory.to_string(),
        ..HarnessOptions::default()
    };

    // Parse harness and compiler options from the test configuration
    if let Some(test_config) = test_config {
        set_options_from_test_config(
            test_config,
            &mut options,
            &mut harness_options,
            current_directory,
            false, /*allowUnknownOptions*/
        );
    }
    (options, harness_options)
}

// Go: harnessutil.go:115 CompileFilesEx
pub fn compile_files_ex<R>(
    input_files: &[TestFile],
    other_files: &[TestFile],
    harness_options: &HarnessOptions,
    options: &TestOptions,
    current_directory: &str,
    symlinks: &BTreeMap<String, String>,
    body: impl FnOnce(CompilationResult<'_>) -> R,
) -> R {
    let mut program_file_names = Vec::new();
    for file in input_files {
        let file_name = to_rooted_path(&file.unit_name, current_directory);

        if !file_extension_is(&file_name, EXTENSION_JSON)
            && !file_extension_is(&file_name, EXTENSION_TS_BUILD_INFO)
        {
            program_file_names.push(file_name);
        }
    }

    // !!! Note: lib files are not going to be in `built/local`.
    // In addition, not all files that used to be in `built/local` are going to exist.
    // Files from built\local that are requested by test "@includeBuiltFiles" to be in the context.
    // Treat them as library files, so include them in build, but not in baselines.

    // Performance optimization; avoid copying in the /.lib folder if the test doesn't need it.
    let lib_folder_prefix = format!("{TEST_LIB_FOLDER}/");
    let mut include_lib_dir = input_files
        .iter()
        .any(|file| file.content.contains(&lib_folder_prefix));

    // Files from testdata\lib that are requested by "@libFiles"
    for lib_file in &harness_options.lib_files {
        if lib_file == "lib.d.ts" && !options.no_lib.is_true() {
            // We used to override lib with a custom lib.d.ts for some reason. Skip this unless it becomes necessary.
            continue;
        }
        // Go `currentDirectory.ResolveFile(tspath.CombinePaths(testLibFolder, libFile))`.
        program_file_names.push(to_rooted_path(
            &combine_paths(TEST_LIB_FOLDER, &[lib_file]),
            current_directory,
        ));
        include_lib_dir = true;
    }

    // The merged layout has no submodule and no skip here.
    if include_lib_dir
        && !is_merged_layout()
        && !type_script_submodule_path().join("package.json").exists()
    {
        skip("TypeScript submodule does not exist".to_string());
    }

    // Create fake FS for testing
    let mut testfs: BTreeMap<String, MapFile> = BTreeMap::new();
    for file in input_files {
        let file_name = get_normalized_absolute_path(&file.unit_name, current_directory);
        testfs.insert(file_name, MapFile::from(file.content.as_str()));
    }
    for file in other_files {
        let file_name = get_normalized_absolute_path(&file.unit_name, current_directory);
        testfs.insert(file_name, MapFile::from(file.content.as_str()));
    }
    for (src, target) in symlinks {
        let src_file_name = get_normalized_absolute_path(src, current_directory);
        let target_file_name = get_normalized_absolute_path(target, current_directory);
        testfs.insert(src_file_name, vfstest::symlink(&target_file_name));
    }

    if include_lib_dir {
        for (path, file) in test_lib_folder_map() {
            testfs.insert(path.clone(), file.clone());
        }
    }

    let fs = MapFs::from_map(testfs, harness_options.use_case_sensitive_file_names);
    install_global_fs(
        &fs,
        current_directory,
        harness_options.use_case_sensitive_file_names,
    );

    // ts#64159 (harnessutil.go:208): the base directory is the current
    // directory: the harness has no config file.
    let config = Rc::new(ProgramInput::new(
        Rc::new(options.compiler_options()),
        program_file_names,
        options.library(),
        current_directory.to_string(),
    ));
    let tracer_bytes: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let tracer_writer: Writer = tracer_bytes.clone();
    let tracer = Rc::new(RefCell::new(TracerForBaselining::new(
        ComparePathsOptions {
            use_case_sensitive_file_names: harness_options.use_case_sensitive_file_names,
            current_directory: current_directory.to_string(),
        },
        tracer_writer,
        Some(tracer_bytes),
    )));
    let host = create_compiler_host(current_directory, tracer.clone());
    compile_files_with_host(host, config, harness_options, options, |mut result| {
        result.symlinks = symlinks.clone();
        result.trace = tracer.borrow().string();
        body(result)
    })
}

// Go: harnessutil.go:238 testLibFolderMap
// The lib dir is `testdata/tests/lib` at the merged layout, the submodule's
// `tests/lib` before.
fn test_lib_folder_map() -> &'static BTreeMap<String, MapFile> {
    static MAP: OnceLock<BTreeMap<String, MapFile>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut testfs = BTreeMap::new();
        let root = if is_merged_layout() {
            test_data_path()
        } else {
            type_script_submodule_path()
        }
        .join("tests")
        .join("lib");
        fn walk(dir: &std::path::Path, rel: &str, testfs: &mut BTreeMap<String, MapFile>) {
            let mut entries: Vec<_> = std::fs::read_dir(dir)
                .unwrap_or_else(|err| panic!("Failed to read lib dir: {err}"))
                .map(|entry| entry.expect("lib dir entry"))
                .collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = if rel.is_empty() {
                    name.clone()
                } else {
                    format!("{rel}/{name}")
                };
                if entry.file_type().expect("lib dir entry type").is_dir() {
                    walk(&entry.path(), &path, testfs);
                } else {
                    let content = std::fs::read(entry.path())
                        .unwrap_or_else(|err| panic!("Failed to read lib dir: {err}"));
                    testfs.insert(format!("{TEST_LIB_FOLDER}/{path}"), MapFile::from(content));
                }
            }
        }
        walk(&root, "", &mut testfs);
        testfs
    })
}

// Go: harnessutil.go:263 SetOptionsFromTestConfig
pub fn set_options_from_test_config(
    test_config: &TestConfiguration,
    options: &mut TestOptions,
    harness_options: &mut HarnessOptions,
    current_directory: &str,
    allow_unknown_options: bool,
) {
    for (name, value) in test_config {
        if name == "typescriptversion" {
            continue;
        }

        if let Some(directive) = get_directive(name) {
            let parsed_value = get_option_value(directive, value, current_directory);
            // ts#64457 (harnessutil.go:271): Go `ParseCompilerOptions` returns
            // no errors, so there is no "Error parsing value" failure.
            options.set(directive.name, &parsed_value);
            continue;
        }
        if let Some(harness_option) = get_harness_option(name) {
            let parsed_value = get_option_value(harness_option, value, current_directory);
            parse_harness_option(harness_option.name, parsed_value, harness_options);
            continue;
        }
        if !allow_unknown_options {
            fatal(format!("Unknown compiler option '{name}'."));
        }
    }
}

// Go: harnessutil.go:309 harnessCommandLineOptions
static HARNESS_DIRECTIVES: &[Directive] = &[
    Directive {
        name: "useCaseSensitiveFileNames",
        kind: Kind::Boolean,
    },
    Directive {
        name: "baselineFile",
        kind: Kind::String,
    },
    Directive {
        name: "includeBuiltFile",
        kind: Kind::String,
    },
    Directive {
        name: "fileName",
        kind: Kind::String,
    },
    Directive {
        name: "libFiles",
        kind: Kind::StringList,
    },
    Directive {
        name: "noImplicitReferences",
        kind: Kind::Boolean,
    },
    Directive {
        name: "currentDirectory",
        kind: Kind::String,
    },
    Directive {
        name: "symlink",
        kind: Kind::String,
    },
    Directive {
        name: "link",
        kind: Kind::String,
    },
    Directive {
        name: "noTypesAndSymbols",
        kind: Kind::Boolean,
    },
    // Emitted js baseline will print full paths for every output file
    Directive {
        name: "fullEmitPaths",
        kind: Kind::Boolean,
    },
    // used to enable error collection in `transpile` baselines
    Directive {
        name: "reportDiagnostics",
        kind: Kind::Boolean,
    },
    // Adds suggestion diagnostics to error baselines
    Directive {
        name: "captureSuggestions",
        kind: Kind::Boolean,
    },
];

// Go: harnessutil.go:367 getHarnessOption
fn get_harness_option(name: &str) -> Option<&'static Directive> {
    HARNESS_DIRECTIVES
        .iter()
        .find(|option| option.name.eq_ignore_ascii_case(name))
}

// Go: harnessutil.go:373 parseHarnessOption
fn parse_harness_option(key: &str, value: Value, harness_options: &mut HarnessOptions) {
    let as_bool = |value: &Value| match value {
        Value::Bool(b) => *b,
        _ => panic!("interface conversion: interface {{}} is not bool"),
    };
    let as_string = |value: &Value| match value {
        Value::String(s) => s.clone(),
        _ => panic!("interface conversion: interface {{}} is not string"),
    };
    match key {
        "useCaseSensitiveFileNames" => {
            harness_options.use_case_sensitive_file_names = as_bool(&value);
        }
        "baselineFile" => harness_options.baseline_file = as_string(&value),
        "includeBuiltFile" => harness_options.include_built_file = as_string(&value),
        "fileName" => harness_options.file_name = as_string(&value),
        "libFiles" => {
            harness_options.lib_files = match value {
                Value::List(list) => list,
                Value::NilList => Vec::new(),
                _ => panic!("interface conversion: interface {{}} is not []interface {{}}"),
            };
        }
        "noImplicitReferences" => harness_options.no_implicit_references = as_bool(&value),
        // ts#64159 (harnessutil.go:395): rooted against the current one.
        "currentDirectory" => {
            harness_options.current_directory =
                to_rooted_path(&as_string(&value), &harness_options.current_directory);
        }
        "symlink" => harness_options.symlink = as_string(&value),
        "link" => harness_options.link = as_string(&value),
        "noTypesAndSymbols" => harness_options.no_types_and_symbols = as_bool(&value),
        "fullEmitPaths" => harness_options.full_emit_paths = as_bool(&value),
        "reportDiagnostics" => harness_options.report_diagnostics = as_bool(&value),
        "captureSuggestions" => harness_options.capture_suggestions = as_bool(&value),
        "typescriptVersion" => harness_options.typescript_version = as_string(&value),
        _ => fatal(format!("Unknown harness option '{key}'.")),
    }
}

// Go: harnessutil.go:415 getOptionValue
fn get_option_value(directive: &'static Directive, value: &str, cwd: &str) -> Value {
    match directive.kind {
        Kind::String => Value::String(value.to_string()),
        Kind::FilePath => Value::String(get_normalized_absolute_path(value, cwd)),
        Kind::Number => match go_atoi(value) {
            Some(num) => Value::Int(num),
            None => fatal(format!(
                "Value for option '{}' must be a number, got: {value}",
                directive.name
            )),
        },
        Kind::Boolean => match value.to_lowercase().as_str() {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            _ => fatal(format!(
                "Value for option '{}' must be a boolean, got: {value}",
                directive.name
            )),
        },
        Kind::Enum(values) => {
            let key = value.to_lowercase();
            match values.iter().find(|(name, _)| *name == key) {
                Some((_, number)) => Value::Int(*number),
                None => fatal(format!(
                    "Value for option '{}' must be one of {}, got: {value}",
                    directive.name,
                    values
                        .iter()
                        .map(|(name, _)| *name)
                        .collect::<Vec<_>>()
                        .join(",")
                )),
            }
        }
        Kind::FilePathList => match parse_list(directive, value).0 {
            // Go `core.Map` keeps a nil list nil.
            Value::List(list) => Value::List(
                list.into_iter()
                    .map(|item| get_normalized_absolute_path(&item, cwd))
                    .collect(),
            ),
            list => list,
        },
        Kind::StringList | Kind::LibList | Kind::ObjectList => {
            let (list, has_errors) = parse_list(directive, value);
            if has_errors {
                fatal(format!(
                    "Unknown value '{value}' for compiler option '{}'",
                    directive.name
                ));
            }
            list
        }
        Kind::Object => fatal(format!(
            "Object type options like '{}' are not supported",
            directive.name
        )),
    }
}

/// Go `strconv.Atoi`: an optional sign and decimal digits that fit a
/// 64-bit int.
fn go_atoi(value: &str) -> Option<i64> {
    let digits = value
        .strip_prefix('+')
        .or_else(|| value.strip_prefix('-'))
        .unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse::<i64>().ok()
}

// Go: harnessutil.go:460 cachedCompilerHost
// PORT: Go keeps a process-wide parse cache (`sourceFileCache`) so the
// programs of all tests share lib files. A test process here runs one
// configuration, so the host parses each file (Go `compiler.NewCompilerHost`).

// Go: harnessutil.go:590 createCompilerHost
// PORT: Go wraps the map file system in `bundled.WrapFS` and the output
// recorder. Here the host reads the shared map through bundled; nothing is
// emitted, so there is nothing to record.
fn create_compiler_host(
    current_directory: &str,
    tracer: Rc<RefCell<TracerForBaselining>>,
) -> Rc<dyn CompilerHost> {
    let fs = bundled::wrap_fs(global_fs().fs());
    new_compiler_host(
        current_directory,
        fs,
        &bundled::lib_path(),
        Some(Rc::new(move |msg: &'static Message, args: Vec<String>| {
            tracer.borrow_mut().trace(msg, args);
        })),
    )
}

// Go: harnessutil.go:602 compileFilesWithHost
fn compile_files_with_host<R>(
    host: Rc<dyn CompilerHost>,
    config: Rc<ProgramInput>,
    harness_options: &HarnessOptions,
    options: &TestOptions,
    body: impl FnOnce(CompilationResult<'_>) -> R,
) -> R {
    // !!!
    // if (compilerOptions.project || !rootFiles || rootFiles.length === 0) { ... readProject ... }

    let use_case_sensitive_file_names = host.fs().use_case_sensitive_file_names();

    let mut pre_compiler_options = (**config.compiler_options()).clone();
    pre_compiler_options.trace_resolution = Tristate::False;
    let pre_config = Rc::new(ProgramInput::new(
        Rc::new(pre_compiler_options),
        config.file_names().to_vec(),
        config.library.clone(),
        config.base_directory.clone(),
    ));
    let pre_program = create_program(host.clone(), pre_config);
    let mut pre_pool = CheckerPool::new(&pre_program);
    let pre_errors = tsprogram::sort_and_deduplicate_diagnostics(
        pre_program.ast(),
        get_program_like_diagnostics(&mut pre_pool, harness_options),
    );

    let post_program = create_program(host, config);
    let ast = post_program.ast();
    let mut post_pool = CheckerPool::new(&post_program);
    let post_errors = tsprogram::sort_and_deduplicate_diagnostics(
        ast,
        get_program_like_diagnostics(&mut post_pool, harness_options),
    );

    let errors = if post_errors.len() != pre_errors.len() {
        let pre_errors: Vec<Diagnostic> = pre_errors
            .iter()
            .map(|d| in_program(pre_program.ast(), ast, d))
            .collect();
        let (longer_errors, shorter_errors) = if pre_errors.len() > post_errors.len() {
            (&pre_errors, &post_errors)
        } else {
            (&post_errors, &pre_errors)
        };
        let mut diag = new_ad_hoc_compiler_diagnostic(format!(
            "Pre-emit ({}) and post-emit ({}) diagnostic counts do not match! This can indicate that a semantic _error_ was added by the emit resolver - such an error may not be reflected on the command line or in the editor, but may be captured in a baseline here!",
            pre_errors.len(),
            post_errors.len()
        ));
        diag.add_related_info(Some(new_ad_hoc_compiler_diagnostic(
            "The excess diagnostics are:".to_string(),
        )));
        for d in longer_errors {
            let matched = shorter_errors
                .iter()
                .any(|d2| ts_goport::ast::compare_diagnostics(ast, d, d2) == 0);
            if !matched {
                diag.add_related_info(Some(d.clone()));
            }
        }
        let mut errors = shorter_errors.clone();
        errors.push(diag);
        errors
    } else {
        post_errors
    };

    // ts#64159 (harnessutil.go:695): the result's current directory is the
    // harness option, not the host's.
    body(new_compilation_result(
        harness_options.current_directory.clone(),
        use_case_sensitive_file_names,
        post_pool,
        errors,
        harness_options,
        options,
    ))
}

/// `d`, a diagnostic of the program of `from`, as a diagnostic of the program of
/// `to`: each file is the file of `to` at the same path. A node id means
/// something only with its own `Ast`, so the pre program's diagnostics that
/// the result reports are read with the post program's files.
fn in_program(from: &Ast, to: &Ast, d: &Diagnostic) -> Diagnostic {
    let mut d = d.clone();
    d.file = same_file(from, to, d.file);
    d.message_chain = d
        .message_chain
        .iter()
        .map(|c| in_program(from, to, c))
        .collect();
    d.related_information = d
        .related_information
        .iter()
        .map(|r| in_program(from, to, r))
        .collect();
    d
}

/// The SourceFile node of `to` with the path of `file`, a SourceFile node of
/// `from`. Nil stays nil.
fn same_file(from: &Ast, to: &Ast, file: Node) -> Node {
    if file.is_nil() {
        return file;
    }
    let path = &ts_goport::ast::source_file_info(from, file).path;
    let copy = to.file_at_path(path);
    copy.map_or(Node::NIL, |copy| ts_goport::ast::go_file(to, copy).root)
}

/// The diagnostics that Go `compileFilesWithHost` collects from one program,
/// in its order. Go's `preProgram` reads the
/// suggestions before the declaration diagnostics (ts#64479,
/// harnessutil.go:643) and `postProgram` after them (:659); the declaration
/// diagnostics (Go `GetDeclarationDiagnostics` when the options emit
/// declarations) went with declaration emit (DEL-003), so both read the
/// same list in the same order.
// PORT: Go writes these lines out twice, for `preProgram` and `postProgram`.
fn get_program_like_diagnostics(
    pool: &mut CheckerPool<'_>,
    harness_options: &HarnessOptions,
) -> Vec<Diagnostic> {
    let program = pool.program();
    let capture_suggestions = harness_options.capture_suggestions;
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    diagnostics.extend(tsprogram::get_program_diagnostics(program));
    diagnostics.extend(tsprogram::get_syntactic_diagnostics(program, Node::NIL));
    diagnostics.extend(tsprogram::get_semantic_diagnostics(pool, Node::NIL));
    diagnostics.extend(tsprogram::get_global_diagnostics(pool));
    if capture_suggestions {
        diagnostics.extend(tsprogram::get_suggestion_diagnostics(pool, Node::NIL));
    }
    diagnostics
}

// Go: diagnostics/diagnostics.go:164 NewAdHocMessage, used as
// `ast.NewCompilerDiagnostic(diagnostics.NewAdHocMessage(message))`.
// PORT: `ts_goport::diagnostics::Message` has a `u32` code, so the Go code -1 is set
// on the diagnostic (`Diagnostic.code`, which the baselines print). A
// diagnostic holds a `&'static Message`, so the message is leaked. Decision
// (bump A queue #78): this test helper stays out of the shared
// `ts_goport::diagnostics` module.
// PORT: the key is "", not the Go "-1", as the port's ad hoc messages
// (`ast::new_diagnostic_from_text`): a message with code 0 and a key is the
// Go nil message of a serialized diagnostic (`ast::is_nil_message`), and
// `Localize` would look "-1" up in the catalog and panic. With "" the
// baseline prints the text, as Go does.
fn new_ad_hoc_compiler_diagnostic(message: String) -> Diagnostic {
    let text: &'static str = Box::leak(message.into_boxed_str());
    let message: &'static Message = Box::leak(Box::new(Message::new(
        0,
        ts_goport::diagnostics::Category::Error,
        "",
        text,
        false,
        false,
        false,
    )));
    let mut diag = ts_goport::ast::new_compiler_diagnostic(message, Vec::new());
    diag.code = -1;
    diag
}

// Go: harnessutil.go:698 CompilationResult
// PORT: `Program` is the caller's, with its checker pool. `Host` is kept as its
// case sensitivity. `inputsAndOutputs` is not kept: the
// compiler runner does not read it. Go's `JS`, `DTS`, `Maps`, `outputs` and
// `Repeat` held and remade the emitted files, which went with emit
// (DEL-003).
pub struct CompilationResult<'a> {
    pub diagnostics: Vec<Diagnostic>,
    pub program: &'a Program,
    /// The checker of `program`, which the baselines read after the
    /// diagnostics, so it keeps its ids.
    pub pool: RefCell<CheckerPool<'a>>,
    pub options: CompilerOptions,
    /// The configuration's `@pretty`.
    pub pretty: bool,
    pub harness_options: HarnessOptions,
    pub symlinks: BTreeMap<String, String>,
    inputs: Vec<TestFile>,
    pub trace: String,
    /// Go `currentDirectory` (`CurrentDirectory()`): the harness option
    /// `CurrentDirectory` (ts#64159; N read the host's).
    pub current_directory: String,
    /// Go `Host.FS().CaseSensitivity()`.
    pub use_case_sensitive_file_names: bool,
    /// The files of the compilation's file system.
    fs_state: crate::support::vfstest::MapFsState,
}

// Go: harnessutil.go:724 newCompilationResult
fn new_compilation_result<'a>(
    current_directory: String,
    use_case_sensitive_file_names: bool,
    pool: CheckerPool<'a>,
    diagnostics: Vec<Diagnostic>,
    harness_options: &HarnessOptions,
    options: &TestOptions,
) -> CompilationResult<'a> {
    let program = pool.program();
    let ast = program.ast();
    let mut c = CompilationResult {
        diagnostics,
        program,
        pool: RefCell::new(pool),
        options: program.options().clone(),
        pretty: options.pretty.is_true(),
        harness_options: harness_options.clone(),
        symlinks: BTreeMap::new(),
        inputs: Vec::new(),
        trace: String::new(),
        current_directory,
        use_case_sensitive_file_names,
        fs_state: global_fs().export_state(),
    };

    // The inputs in program order.
    for source_file in tsprogram::source_files(program) {
        let file_name = source_file_file_name(ast, source_file).to_string();
        let input = TestFile {
            unit_name: file_name.clone(),
            content: source_file_text(ast, source_file).to_string(),
        };
        c.inputs.push(input);
    }

    c
}

impl CompilationResult<'_> {
    // PORT: Go's `GetSourceFile(..).ContentMapper()`, the content-mapped
    // files and `Program.GetContentMapper` (tsgo#4712) went with the content
    // mappers (DEL-001).

    /// Makes the file system of the compilation the shared one.
    pub fn enter(&self) {
        global_fs().import_state(self.fs_state.clone());
    }

    /// Go `Program.GetSourceFile(fileName).FileName()`, or `None`.
    pub fn source_file_name(&self, file_name: &str) -> Option<String> {
        let ast = self.program.ast();
        let file = tsprogram::get_source_file(self.program, file_name);
        file.is_some()
            .then(|| source_file_file_name(ast, file).to_string())
    }

    /// Go `Program.GetSourceFile(fileName).Text()`, or `None`.
    pub fn source_file_text(&self, file_name: &str) -> Option<String> {
        let ast = self.program.ast();
        let file = tsprogram::get_source_file(self.program, file_name);
        file.is_some()
            .then(|| source_file_text(ast, file).to_string())
    }

    // Go: harnessutil.go:870 Inputs
    pub fn inputs(&self) -> &[TestFile] {
        &self.inputs
    }
}

// PORT: Go `testBuildInfoReader` (harnessutil.go:950) went with the
// incremental program (DEL-004).

// Go has no counterpart: its diagnostics hold a `*SourceFile`. A file id means
// something only with its `Ast`, and two programs can give one file two ids.
#[test]
fn a_diagnostic_moves_to_the_files_of_the_other_program() {
    let fs = |text: &str| {
        crate::support::vfstest::MapFs::from_map(
            vec![
                (
                    "/a.ts".to_string(),
                    crate::support::vfstest::MapFile::from(text),
                ),
                (
                    "/b.ts".to_string(),
                    crate::support::vfstest::MapFile::from("0;"),
                ),
            ],
            true,
        )
        .fs()
    };
    let program = |roots: [&str; 2]| {
        let host = new_cached_fs_compiler_host("/", fs("1;"), "/lib", None);
        let config = ProgramInput::new(
            Rc::default(),
            roots.map(str::to_string).to_vec(),
            None,
            "/".to_string(),
        );
        create_program(host, Rc::new(config))
    };
    let (first, second) = (program(["/a.ts", "/b.ts"]), program(["/b.ts", "/a.ts"]));
    let (from, to) = (first.ast(), second.ast());
    let file_of = |ast: &Ast, path: &str| {
        let file = ast.file_at_path(path).expect("a file of the program");
        ts_goport::ast::go_file(ast, file).root
    };
    let (a, b) = (file_of(from, "/a.ts"), file_of(from, "/b.ts"));
    assert_eq!(a, file_of(to, "/b.ts"), "one handle, two files");

    let mut related = new_ad_hoc_compiler_diagnostic("related".to_string());
    related.set_file(b);
    let mut d = new_ad_hoc_compiler_diagnostic("first".to_string());
    d.set_file(a);
    d.add_related_info(Some(related));
    let mut chained = new_ad_hoc_compiler_diagnostic("chained".to_string());
    chained.set_file(a);
    d.message_chain.push(chained);

    let moved = in_program(from, to, &d);
    assert_eq!(moved.file, file_of(to, "/a.ts"));
    assert_eq!(moved.related_information[0].file, file_of(to, "/b.ts"));
    assert_eq!(moved.message_chain[0].file, file_of(to, "/a.ts"));
    let no_file = new_ad_hoc_compiler_diagnostic("none".to_string());
    assert!(in_program(from, to, &no_file).file.is_nil());
}

// Go: harnessutil.go:967 createProgram
// PORT: Go makes an incremental program (`incremental.NewProgram` over the
// build info read back) when the options set `incremental`; the incremental
// program went with the command line (DEL-004), so the harness reads such a
// configuration through the plain program. No result changes: every corpus
// entry, the `incremental` configurations included, equals the base's
// (D-038 C).
fn create_program(host: Rc<dyn CompilerHost>, config: Rc<ProgramInput>) -> Program {
    // PORT: Go passes `SingleThreaded: testutil.TestProgramIsSingleThreaded()`
    // (true unless TS_TEST_PROGRAM_SINGLE_THREADED says otherwise or the
    // race detector runs). Every program is single-threaded here (D-005),
    // so the option and the variable went with the threads (DEL-006).
    let program_options = ProgramOptions {
        config,
        host,
        typings_location: String::new(),
        project_name: String::new(),
        create_module_resolver: None,
        skip_module_resolution: false,
    };
    Program::load(program_options).expect("a load gives new files")
}

// Go: harnessutil.go:987 EnumerateFiles
pub fn enumerate_files(
    folder: &str,
    test_regex: fn(&str) -> bool,
    recursive: bool,
) -> std::io::Result<Vec<String>> {
    let files = list_files_worker(test_regex, recursive, folder)?;
    Ok(files.iter().map(|path| normalize_slashes(path)).collect())
}

// Go: harnessutil.go:996 listFilesWorker
fn list_files_worker(
    spec: fn(&str) -> bool,
    recursive: bool,
    folder: &str,
) -> std::io::Result<Vec<String>> {
    let folder = get_normalized_absolute_path(
        folder,
        &crate::support::baseline::test_data_path().to_string_lossy(),
    );
    let mut entries: Vec<std::fs::DirEntry> =
        std::fs::read_dir(&folder)?.collect::<Result<_, _>>()?;
    // Go `os.ReadDir` sorts by file name.
    entries.sort_by_key(std::fs::DirEntry::file_name);
    let mut paths = Vec::new();
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = normalize_path(&format!("{folder}/{name}"));
        if !entry.file_type()?.is_dir() {
            if spec(&path) {
                paths.push(path);
            }
        } else if recursive {
            paths.extend(list_files_worker(spec, recursive, &path)?);
        }
    }
    Ok(paths)
}

// Go: harnessutil.go:1022 getFileBasedTestConfigurationDescription
fn get_file_based_test_configuration_description(config: &TestConfiguration) -> String {
    let mut output = String::new();
    // Go sorts the keys by bytes; `BTreeMap` keys are in that order.
    for (i, (key, value)) in config.iter().enumerate() {
        if i > 0 {
            output.push(',');
        }
        output.push_str(&format!("{key}={}", value.to_lowercase()));
    }
    output
}

// Go: harnessutil.go:1034 GetFileBasedTestConfigurations
// PORT: Go walks the settings map in random order; the configurations
// (and their names) do not depend on it. This walks in key order.
pub fn get_file_based_test_configurations(
    settings: &BTreeMap<String, String>,
    vary_by_options: &std::collections::HashSet<String>,
) -> Vec<NamedTestConfiguration> {
    // Each element slice has the option name as the first element, and the values as the rest
    let mut option_entries: Vec<Vec<String>> = Vec::new();
    let mut variation_count = 1usize;
    let mut non_varying_options: TestConfiguration = TestConfiguration::new();
    for (option, value) in settings {
        if vary_by_options.contains(option) {
            let entries = split_option_values(value, option);
            if entries.len() > 1 {
                variation_count *= entries.len();
                if variation_count > 25 {
                    fatal("Provided test options exceeded the maximum number of variations".into());
                }
                let mut entry = vec![option.clone()];
                entry.extend(entries);
                option_entries.push(entry);
            } else if entries.len() == 1 {
                non_varying_options.insert(option.clone(), entries[0].clone());
            }
        } else {
            // Variation is not supported for the option
            non_varying_options.insert(option.clone(), value.clone());
        }
    }

    let mut configurations = Vec::new();
    if !option_entries.is_empty() {
        // Merge varying and non-varying options
        let varying_configurations =
            compute_file_based_test_configuration_variations(variation_count, &option_entries);
        for mut varying_config in varying_configurations {
            let description = get_file_based_test_configuration_description(&varying_config);
            for (key, value) in &non_varying_options {
                varying_config.insert(key.clone(), value.clone());
            }
            configurations.push(NamedTestConfiguration {
                name: description,
                config: varying_config,
            });
        }
    } else if !non_varying_options.is_empty() {
        // Only non-varying options
        configurations.push(NamedTestConfiguration {
            name: String::new(),
            config: non_varying_options,
        });
    }
    configurations
}

// Go: harnessutil.go:1081 splitOptionValues
// Splits a string value into an array of strings, each corresponding to a unique value for the given option.
// Also handles the `*` value, which includes all possible values for the option, and exclusions using `-` or `!`.
// PORT: Go collects the map values in random order; only the set matters.
fn split_option_values(value: &str, option: &str) -> Vec<String> {
    if value.is_empty() {
        return Vec::new();
    }

    let mut star = false;
    let mut includes: Vec<&str> = Vec::new();
    let mut excludes: Vec<&str> = Vec::new();
    for s in value.split(',') {
        let s = s.trim();
        if s.is_empty() {
            continue;
        }
        if s == "*" {
            star = true;
        } else if let Some(rest) = s.strip_prefix('-').or_else(|| s.strip_prefix('!')) {
            excludes.push(rest);
        } else {
            includes.push(s);
        }
    }

    if includes.is_empty() && !star && excludes.is_empty() {
        return Vec::new();
    }

    // Dedupe the variations by their normalized values
    let mut variations: Vec<(Value, String)> = Vec::new();
    let mut add = |value: Value, include: &str| {
        if !variations.iter().any(|(v, _)| *v == value) {
            variations.push((value, include.to_string()));
        }
    };

    // add (and deduplicate) all included entries
    for include in &includes {
        let value = get_value_of_option_string(option, include);
        add(value, include);
    }

    let all_values = get_all_values_for_option(option);
    if star && !all_values.is_empty() {
        // add all entries
        for include in &all_values {
            let value = get_value_of_option_string(option, include);
            add(value, include);
        }
    }

    // remove all excluded entries
    for exclude in &excludes {
        let Some(value) = try_get_value_of_option_string(option, exclude) else {
            // The excluded value is not recognized (e.g., a removed option like "es3").
            // Just skip it since there's nothing to remove.
            continue;
        };
        variations.retain(|(v, _)| *v != value);
    }

    if variations.is_empty() {
        panic!("Variations in test option '@{option}' resulted in an empty set.");
    }
    variations.into_iter().map(|(_, include)| include).collect()
}

// Go: harnessutil.go:1146 getValueOfOptionString
fn get_value_of_option_string(option: &str, value: &str) -> Value {
    match try_get_value_of_option_string(option, value) {
        Some(result) => result,
        None => fatal(format!("Unknown value '{value}' for option '{option}'")),
    }
}

// Go: harnessutil.go:1154 tryGetValueOfOptionString
fn try_get_value_of_option_string(option: &str, value: &str) -> Option<Value> {
    let directive = get_directive(option)?;
    match directive.kind {
        Kind::Enum(values) => {
            let key = value.to_lowercase();
            values
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, number)| Value::Int(*number))
        }
        Kind::Boolean => match value.to_lowercase().as_str() {
            "true" => Some(Value::Bool(true)),
            "false" => Some(Value::Bool(false)),
            _ => None,
        },
        _ => Some(Value::String(value.to_string())),
    }
}

// Go: harnessutil.go:1184 getAllValuesForOption
fn get_all_values_for_option(option: &str) -> Vec<String> {
    let Some(directive) = get_directive(option) else {
        return Vec::new();
    };
    match directive.kind {
        Kind::Enum(values) => values.iter().map(|(name, _)| (*name).to_string()).collect(),
        Kind::Boolean => vec!["true".to_string(), "false".to_string()],
        _ => Vec::new(),
    }
}

// Go: harnessutil.go:1198 computeFileBasedTestConfigurationVariations
fn compute_file_based_test_configuration_variations(
    variation_count: usize,
    option_entries: &[Vec<String>],
) -> Vec<TestConfiguration> {
    let mut configurations = Vec::with_capacity(variation_count);
    compute_file_based_test_configuration_variations_worker(
        &mut configurations,
        option_entries,
        0,
        &mut TestConfiguration::new(),
    );
    configurations
}

// Go: harnessutil.go:1204 computeFileBasedTestConfigurationVariationsWorker
fn compute_file_based_test_configuration_variations_worker(
    configurations: &mut Vec<TestConfiguration>,
    option_entries: &[Vec<String>],
    index: usize,
    variation_state: &mut TestConfiguration,
) {
    if index >= option_entries.len() {
        configurations.push(variation_state.clone());
        return;
    }

    let option_key = &option_entries[index][0];
    let entries = &option_entries[index][1..];
    for entry in entries {
        // set or overwrite the variation, then compute the next variation
        variation_state.insert(option_key.clone(), entry.clone());
        compute_file_based_test_configuration_variations_worker(
            configurations,
            option_entries,
            index + 1,
            variation_state,
        );
    }
}

/// A configuration that Go `SkipUnsupportedCompilerOptions` does not
/// accept, with the Go message.
pub enum UnsupportedCompilerOptions {
    /// Go `t.Fatalf` of `failOnUnsupportedCompilerOptions` (ts#64122).
    Fail(String),
    /// Go `t.Skipf`.
    Skip(String),
}

// Go: tspath/rooted_path.go:29 ToRootedPath (ts#64159)
// ToRootedPath resolves path against currentDirectory and normalizes it.
// Go `ToRootedFilePath` (:120) and `ToRootedDirectoryPath` (:154) are this
// function with a typed result.
// PORT: only this runner uses it. Go normalizes with
// `getNormalizedAbsolutePathFromDirectory` (path.go:409), which gives the
// text of `get_normalized_absolute_path` for a rooted current directory.
pub fn to_rooted_path(path: &str, current_directory: &str) -> String {
    if path.is_empty() {
        go_panic("path must not be empty".to_string());
    }
    if has_rooted_url_suffix(path) {
        go_panic("path must not contain a URL query or fragment".to_string());
    }
    if get_encoded_root_length(path) == 0
        && has_url_root(current_directory)
        && path.contains(['?', '#'])
    {
        go_panic("relative URL path must not contain a query or fragment".to_string());
    }
    let mut normalized = get_normalized_absolute_path(path, current_directory);
    if get_encoded_root_length(&normalized) == 0 || has_rooted_url_suffix(&normalized) {
        go_panic("path must be rooted".to_string());
    }
    // Go: tspath/rooted_path.go:65 ensureRootedPathRootSeparator
    if get_root_length(&normalized) == normalized.len()
        && !has_trailing_directory_separator(&normalized)
    {
        normalized.push('/');
    }
    normalized
}

/// `target` and `ModuleKind` values the runner tests (the pin's `core`).
const TARGET_ES5: i64 = 1;
const MODULE_AMD: i64 = 2;
const MODULE_UMD: i64 = 3;
const MODULE_SYSTEM: i64 = 4;
/// `ModuleResolutionKind` values the runner tests.
const RESOLUTION_CLASSIC: i64 = 1;
const RESOLUTION_NODE10: i64 = 2;

// Go: harnessutil.go:1232 SkipUnsupportedCompilerOptions
// PORT: returns the Go `t.Fatalf` or `t.Skipf` message instead of failing
// or skipping. It reads the directives, which the compiler no longer has.
pub fn skip_unsupported_compiler_options(
    options: &TestOptions,
) -> Option<UnsupportedCompilerOptions> {
    if let Some(message) = fail_on_unsupported_compiler_options(options) {
        return Some(UnsupportedCompilerOptions::Fail(message));
    }
    let skip = |message: String| Some(UnsupportedCompilerOptions::Skip(message));
    if options.module == MODULE_UMD {
        return skip("unsupported module kind UMD".to_string());
    }
    if options.module == MODULE_SYSTEM {
        return skip("unsupported module kind System".to_string());
    }
    if options.module_resolution == RESOLUTION_NODE10
        || options.module_resolution == RESOLUTION_CLASSIC
    {
        return skip(format!(
            "unsupported module resolution kind {}",
            options.module_resolution
        ));
    }
    if options.es_module_interop.is_false() {
        return skip("esModuleInterop=false is unsupported".to_string());
    }
    if options.allow_synthetic_default_imports.is_false() {
        return skip("allowSyntheticDefaultImports=false is unsupported".to_string());
    }
    if !options.base_url.is_empty() {
        return skip(format!("unsupported baseUrl {}", options.base_url));
    }
    if options.target == TARGET_ES5 {
        return skip("unsupported target ES5".to_string());
    }
    if options.always_strict.is_false() {
        return skip("alwaysStrict=false is unsupported".to_string());
    }
    None
}

// Go: harnessutil.go:1261 failOnUnsupportedCompilerOptions (ts#64122)
fn fail_on_unsupported_compiler_options(options: &TestOptions) -> Option<String> {
    if options.module == MODULE_AMD {
        return Some("unsupported module kind AMD".to_string());
    }
    if !options.out_file.is_empty() {
        return Some(format!("unsupported outFile {}", options.out_file));
    }
    None
}

// ---------------------------------------------------------------------------
// The shared file system
// ---------------------------------------------------------------------------

static GLOBAL_FS: OnceLock<MapFs> = OnceLock::new();

/// The map file system that the OS override shows. The first compilation
/// makes it and installs the override.
pub fn global_fs() -> &'static MapFs {
    GLOBAL_FS
        .get()
        .expect("the compiler runner file system is installed by the first compilation")
}

/// Makes `fs` the files of the shared file system. The first call installs
/// the OS override with `current_directory`. Every compilation of a test
/// process has the same current directory and case sensitivity.
fn install_global_fs(fs: &MapFs, current_directory: &str, use_case_sensitive_file_names: bool) {
    static INSTALLED: OnceLock<(String, bool)> = OnceLock::new();
    let first = INSTALLED.get_or_init(|| {
        let global = MapFs::from_map(
            BTreeMap::<String, MapFile>::new(),
            use_case_sensitive_file_names,
        );
        assert!(GLOBAL_FS.set(global).is_ok(), "GLOBAL_FS set twice");
        install_os_override(OsOverride {
            fs: Arc::new(|| -> Rc<dyn Fs> { global_fs().fs() }),
            current_directory: current_directory.to_string(),
        });
        (current_directory.to_string(), use_case_sensitive_file_names)
    });
    assert!(
        first.0 == current_directory && first.1 == use_case_sensitive_file_names,
        "compiler runner: one test process has one current directory and case sensitivity"
    );
    global_fs().import_state(fs.export_state());
}
