//! A project of a test: the options and root files of its `tsconfig.json`,
//! read by test code. The library reads no configuration file (D-049); the
//! tests keep their project files, and this reads the keys they use.

use std::rc::Rc;

use submilli_tsc::frontend::compiler::ProgramInput;
use submilli_tsc::frontend::json::json_unmarshal;
use submilli_tsc::frontend::packagejson::{JSONValue, JSONValueType};
use submilli_tsc::frontend::tspath::{
    combine_paths, get_directory_path, get_normalized_absolute_path,
};
use submilli_tsc::frontend::vfs::Fs;
use submilli_tsc::prelude::IndexMap;

use super::directives::{Kind, LIB_VALUES, TestOptions, Value, get_directive};

/// The extensions of a root file that an `include` finds.
const ROOT_EXTENSIONS: [&str; 3] = [".ts", ".mts", ".cts"];

/// The value of `value` for the directive `name`.
fn value_of(name: &str, kind: Kind, value: &JSONValue, directory: &str) -> Value {
    match (kind, value.type_) {
        (_, JSONValueType::BOOLEAN) => Value::Bool(!value.is_falsy()),
        (Kind::Enum(values), JSONValueType::STRING) => {
            let key = value.as_string().unwrap().to_lowercase();
            let (_, number) = values
                .iter()
                .find(|(name, _)| *name == key)
                .unwrap_or_else(|| panic!("unknown value {key} of option {name}"));
            Value::Int(*number)
        }
        (Kind::FilePath, JSONValueType::STRING) => Value::String(get_normalized_absolute_path(
            value.as_string().unwrap(),
            directory,
        )),
        (_, JSONValueType::STRING) => Value::String(value.as_string().unwrap().to_string()),
        (Kind::LibList, JSONValueType::ARRAY) => Value::List(
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|lib| {
                    let key = lib.as_string().unwrap().to_lowercase();
                    let (_, file) = LIB_VALUES
                        .iter()
                        .find(|(name, _)| *name == key)
                        .unwrap_or_else(|| panic!("unknown lib {key}"));
                    (*file).to_string()
                })
                .collect(),
        ),
        (Kind::FilePathList, JSONValueType::ARRAY) => Value::List(
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|path| get_normalized_absolute_path(path.as_string().unwrap(), directory))
                .collect(),
        ),
        (_, JSONValueType::ARRAY) => Value::List(
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item.as_string().unwrap().to_string())
                .collect(),
        ),
        _ => panic!("unsupported value of option {name}"),
    }
}

/// The `paths` option.
fn paths_of(value: &JSONValue) -> IndexMap<String, Option<Vec<String>>> {
    value
        .as_object()
        .unwrap()
        .iter()
        .map(|(pattern, substitutions)| {
            let substitutions = substitutions.as_array().unwrap().iter();
            (
                pattern.clone(),
                Some(
                    substitutions
                        .map(|s| s.as_string().unwrap().to_string())
                        .collect(),
                ),
            )
        })
        .collect()
}

/// The files with a root extension in `directory`, in name order.
fn walk(fs: &dyn Fs, directory: &str, files: &mut Vec<String>) {
    let entries = fs.get_accessible_entries(directory);
    for name in &entries.files {
        if ROOT_EXTENSIONS.iter().any(|ext| name.ends_with(ext)) {
            files.push(combine_paths(directory, &[name.as_str()]));
        }
    }
    for name in &entries.directories {
        if name != "node_modules" && !name.starts_with('.') {
            walk(fs, &combine_paths(directory, &[name.as_str()]), files);
        }
    }
}

/// The root files that `include` finds under `directory`: each spec is a
/// directory, or a directory followed by `**/*...`.
fn included_files(fs: &dyn Fs, directory: &str, include: &[String]) -> Vec<String> {
    let mut files = Vec::new();
    for spec in include {
        let base = spec.split('*').next().unwrap_or_default();
        walk(
            fs,
            &get_normalized_absolute_path(base, directory),
            &mut files,
        );
    }
    files
}

/// The options and root files of the project of `config_file`. `extra`
/// holds command line options of the test, which override the file's.
pub fn read_test_project(
    fs: &dyn Fs,
    config_file: &str,
    extra: &[(&str, Value)],
) -> (TestOptions, Vec<String>) {
    let (text, ok) = fs.read_file(config_file);
    assert!(ok, "cannot read {config_file}");
    let mut config = JSONValue::default();
    json_unmarshal(
        text.as_bytes(),
        &mut config,
        &[],
        &submilli_tsc::hashing::KeyedState::for_tests(),
    )
    .unwrap_or_else(|err| panic!("{config_file}: {err:?}"));
    let directory = get_directory_path(config_file);
    let mut options = TestOptions::default();
    let mut files = None;
    let mut include = vec![".".to_string()];
    for (key, value) in config.as_object().unwrap() {
        match key.as_str() {
            "compilerOptions" => {
                for (name, value) in value.as_object().unwrap() {
                    if name == "paths" {
                        options.compiler.paths = Some(paths_of(value));
                        continue;
                    }
                    let directive = get_directive(name)
                        .unwrap_or_else(|| panic!("unknown option {name} in {config_file}"));
                    options.set(
                        directive.name,
                        &value_of(directive.name, directive.kind, value, &directory),
                    );
                }
            }
            "files" => {
                let names = value.as_array().unwrap().iter().map(|file| {
                    get_normalized_absolute_path(file.as_string().unwrap(), &directory)
                });
                files = Some(names.collect::<Vec<_>>());
            }
            "include" => {
                include = value
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|spec| spec.as_string().unwrap().to_string())
                    .collect();
            }
            _ => panic!("unknown key {key} in {config_file}"),
        }
    }
    for (name, value) in extra {
        options.set(name, value);
    }
    let root_files = files.unwrap_or_else(|| included_files(fs, &directory, &include));
    (options, root_files)
}

/// The program input of the project of `config_file`, whose paths resolve
/// against its directory.
pub fn test_project_input(fs: &dyn Fs, config_file: &str, extra: &[(&str, Value)]) -> ProgramInput {
    let (options, root_files) = read_test_project(fs, config_file, extra);
    ProgramInput::new(
        Rc::new(options.compiler_options()),
        root_files,
        options.library(),
        get_directory_path(config_file),
    )
}
