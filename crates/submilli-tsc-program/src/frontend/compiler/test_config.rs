//! Test support: the program input of a test's `tsconfig.json`. The library
//! reads no configuration file (D-049); the unit tests keep their project
//! files, and this reads the keys they use.

use crate::frontend::json::json_unmarshal;
use crate::frontend::packagejson::{JSONValue, JSONValueType};
use crate::frontend::prelude::*;
use submilli_tsc_core::hashing::KeyedState;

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
///
/// # Errors
///
/// A config file that cannot be read or that holds a key or an option these
/// tests do not use.
pub fn input_of(config_file: &str) -> Result<ProgramInput, String> {
    let text =
        std::fs::read_to_string(config_file).map_err(|err| format!("{config_file}: {err}"))?;
    input_of_text(&text, &get_directory_path(config_file))
}

/// The strings of a JSON array value (the other values give none).
fn strings(value: &JSONValue) -> impl Iterator<Item = &str> {
    value
        .as_array()
        .unwrap_or_default()
        .iter()
        .filter_map(JSONValue::as_string)
}

/// The program input of a project with the config text `text` in `directory`.
///
/// # Errors
///
/// As `input_of`.
pub(crate) fn input_of_text(text: &str, directory: &str) -> Result<ProgramInput, String> {
    let mut config = JSONValue::default();
    let keys = KeyedState::from_entropy().map_err(|err| format!("{directory}: {err}"))?;
    json_unmarshal(text.as_bytes(), &mut config, &[], &keys)
        .map_err(|err| format!("{directory}: {err:?}"))?;
    let mut options = CompilerOptions::default();
    let mut no_lib = false;
    let mut lib = None;
    let mut files = None;
    let mut include = vec![".".to_string()];
    for (key, value) in config.as_object().into_iter().flatten() {
        match key.as_str() {
            "compilerOptions" => {
                for (name, value) in value.as_object().into_iter().flatten() {
                    match name.as_str() {
                        "noLib" => no_lib = !value.is_falsy(),
                        "lib" => {
                            lib = Some(
                                strings(value)
                                    .filter_map(get_lib_file_name)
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
                            options.types = Some(strings(value).map(str::to_string).collect());
                        }
                        // Removed options with no effect on these tests.
                        "noEmit" | "module" | "moduleResolution" | "target" | "singleThreaded" => {}
                        _ => return Err(format!("unknown option {name}")),
                    }
                }
            }
            "files" => {
                files = Some(
                    strings(value)
                        .map(|file| get_normalized_absolute_path(file, directory))
                        .collect::<Vec<_>>(),
                );
            }
            "include" => {
                if value.type_ != JSONValueType::ARRAY {
                    return Err(format!("{directory}: include is not an array"));
                }
                include = strings(value).map(str::to_string).collect();
            }
            _ => return Err(format!("unknown key {key}")),
        }
    }
    let root_files = match files {
        Some(files) => files,
        None => {
            let mut files = Vec::new();
            for spec in &include {
                let base = spec.split('*').next().unwrap_or_default();
                walk(&get_normalized_absolute_path(base, directory), &mut files)?;
            }
            files
        }
    };
    let library = (!no_lib).then(|| lib.unwrap_or_else(|| vec![DEFAULT_LIBRARY.to_string()]));
    Ok(ProgramInput::new(
        Rc::new(options),
        root_files,
        library,
        directory.to_string(),
    ))
}

/// The `.ts` files under `directory`, in name order, depth first: the
/// order of a recursive walk, with a stack of the directories open.
fn walk(directory: &str, files: &mut Vec<String>) -> Result<(), String> {
    let mut open = vec![sorted_entries(directory)?.into_iter()];
    while let Some(entries) = open.last_mut() {
        let Some((path, name, is_dir)) = entries.next() else {
            open.pop();
            continue;
        };
        if is_dir {
            if name != "node_modules" {
                open.push(sorted_entries(&path)?.into_iter());
            }
        } else if name.ends_with(".ts") {
            files.push(path);
        }
    }
    Ok(())
}

/// The entries of `directory` in name order: path, name, and whether it is a
/// directory.
fn sorted_entries(directory: &str) -> Result<Vec<(String, String, bool)>, String> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(|err| format!("{directory}: {err}"))? {
        entries.push(entry.map_err(|err| format!("{directory}: {err}"))?);
    }
    entries.sort_by_key(std::fs::DirEntry::file_name);
    entries
        .iter()
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = combine_paths(directory, &[name.as_str()]);
            let is_dir = entry
                .file_type()
                .map_err(|err| format!("{path}: {err}"))?
                .is_dir();
            Ok((path, name, is_dir))
        })
        .collect()
}

/// Writes `files` (path, text) to a new dir under the system temp dir
/// and returns the dir with `/` separators. `name` names the dir.
///
/// # Errors
///
/// The file system's, when a file cannot be written.
pub fn write_project(name: &str, files: &[(&str, &str)]) -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("{}: {err}", parent.display()))?;
        }
        std::fs::write(&path, text).map_err(|err| format!("{}: {err}", path.display()))?;
    }
    Ok(dir.to_string_lossy().replace('\\', "/"))
}
