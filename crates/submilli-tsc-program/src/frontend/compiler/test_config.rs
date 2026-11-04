//! Test support: the program input of a test's `tsconfig.json`. The library
//! reads no configuration file (D-049); the unit tests keep their project
//! files, and this reads the keys they use.

use crate::frontend::json::json_unmarshal;
use crate::frontend::packagejson::{JSONValue, JSONValueType};
use crate::frontend::prelude::*;

/// The default library of a project without `noLib`.
const DEFAULT_LIBRARY: &str = "lib.es2026.full.d.ts";

fn tristate(value: &JSONValue) -> Tristate {
    if value.is_falsy() {
        Tristate::False
    } else {
        Tristate::True
    }
}

/// The program input of the project of `config_file`.
pub fn input_of(config_file: &str) -> ProgramInput {
    let text = std::fs::read_to_string(config_file).unwrap_or_else(|err| {
        panic!("{config_file}: {err}");
    });
    input_of_text(&text, &get_directory_path(config_file))
}

/// The program input of a project with the config text `text` in `directory`.
pub(crate) fn input_of_text(text: &str, directory: &str) -> ProgramInput {
    let mut config = JSONValue::default();
    json_unmarshal(text.as_bytes(), &mut config, &[])
        .unwrap_or_else(|err| panic!("{directory}: {err:?}"));
    let mut options = CompilerOptions::default();
    let mut no_lib = false;
    let mut lib = None;
    let mut files = None;
    let mut include = vec![".".to_string()];
    for (key, value) in config.as_object() {
        match key.as_str() {
            "compilerOptions" => {
                for (name, value) in value.as_object() {
                    match name.as_str() {
                        "noLib" => no_lib = !value.is_falsy(),
                        "lib" => {
                            let names = value.as_array().iter();
                            lib = Some(
                                names
                                    .filter_map(|name| get_lib_file_name(name.as_string()))
                                    .map(str::to_string)
                                    .collect::<Vec<_>>(),
                            );
                        }
                        "strict" => options.strict = tristate(value),
                        "strictNullChecks" => options.strict_null_checks = tristate(value),
                        "strictBindCallApply" => {
                            options.strict_bind_call_apply = tristate(value);
                        }
                        "noErrorTruncation" => options.no_error_truncation = tristate(value),
                        "skipLibCheck" => options.skip_lib_check = tristate(value),
                        "resolveJsonModule" => options.resolve_json_module = tristate(value),
                        "noUnusedLocals" => options.no_unused_locals = tristate(value),
                        "types" => {
                            let types = value.as_array().iter();
                            options.types =
                                Some(types.map(|t| t.as_string().to_string()).collect());
                        }
                        // Removed options with no effect on these tests.
                        "noEmit" | "module" | "moduleResolution" | "target" | "singleThreaded" => {}
                        _ => panic!("unknown option {name}"),
                    }
                }
            }
            "files" => {
                let names = value.as_array().iter();
                files = Some(
                    names
                        .map(|file| get_normalized_absolute_path(file.as_string(), directory))
                        .collect::<Vec<_>>(),
                );
            }
            "include" => {
                assert_eq!(value.type_, JSONValueType::ARRAY);
                include = value
                    .as_array()
                    .iter()
                    .map(|spec| spec.as_string().to_string())
                    .collect();
            }
            _ => panic!("unknown key {key}"),
        }
    }
    let root_files = files.unwrap_or_else(|| {
        let mut files = Vec::new();
        for spec in &include {
            let base = spec.split('*').next().unwrap_or_default();
            walk(&get_normalized_absolute_path(base, directory), &mut files);
        }
        files
    });
    let library = (!no_lib).then(|| lib.unwrap_or_else(|| vec![DEFAULT_LIBRARY.to_string()]));
    ProgramInput::new(Rc::new(options), root_files, library, directory.to_string())
}

/// The `.ts` files under `directory`, in name order.
fn walk(directory: &str, files: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(directory)
        .unwrap_or_else(|err| panic!("{directory}: {err}"))
        .map(|entry| entry.expect("a directory entry"))
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in &entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = combine_paths(directory, &[name.as_str()]);
        if entry.file_type().expect("an entry type").is_dir() {
            if name != "node_modules" {
                walk(&path, files);
            }
        } else if name.ends_with(".ts") {
            files.push(path);
        }
    }
}

/// Writes `files` (path, text) to a new dir under the system temp dir
/// and returns the dir with `/` separators. `name` names the dir.
pub fn write_project(name: &str, files: &[(&str, &str)]) -> String {
    let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir.to_string_lossy().replace('\\', "/")
}
