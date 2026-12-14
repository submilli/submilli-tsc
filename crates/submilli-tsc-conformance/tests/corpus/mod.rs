//! The pin's corpus as the product reads it, shared by the `typed_ast` and
//! `submilli_mode` tests: the cases (`testdata/tests/cases/compiler` and
//! `conformance` of `TS_PIN_DIR`), each read as the pin's compiler runner
//! reads it (`compiler_runner::test_case_parser`, osvfs decoding), the
//! runtime's declarations a script is checked against, and the cases run
//! on every core.
//!
//! What it does not own: what a test does with a script.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use submilli_front_end::{PackageDeclaration, ScriptRequest};

/// The pin's compiler runner's reading of a case, shared with the
/// `baselines` test.
#[allow(clippy::pedantic, clippy::collapsible_if, dead_code)]
#[path = "../baselines/compiler_runner"]
pub mod compiler_runner {
    pub mod patterns;
    pub mod test_case_parser;
}

/// This crate's directory.
pub const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// The corpus directories, under the pin's `testdata/tests/cases`.
const CORPUS: &[&str] = &["compiler", "conformance"];

/// A case: its path under the corpus root, as the counts and the committed
/// files name it, and its file.
pub struct Case {
    pub name: String,
    pub path: PathBuf,
}

/// What a case holds, as the product reads it.
pub enum CaseFile {
    /// One `.ts` file: a script, its text and its directives (the case's
    /// own options, which the product does not read).
    Script {
        text: String,
        #[allow(
            dead_code,
            reason = "the `submilli_mode` test reads it, the `typed_ast` test does not"
        )]
        settings: Vec<(String, String)>,
    },
    /// Several files: not checked until INT-129 checks them as a package.
    MultiFile,
    /// A file that is no Submilli script, by its extension.
    NotScript(String),
    /// A case whose text the API cannot take: it holds an unpaired UTF-16
    /// surrogate, which no `String` does.
    NotText,
}

/// The pin's `testdata/tests/cases`.
pub fn corpus_root() -> PathBuf {
    let pin = std::env::var("TS_PIN_DIR").map_or_else(
        |_| {
            let home = std::env::var("HOME").expect("HOME or TS_PIN_DIR");
            Path::new(&home).join("git/refs/typescript/tsc")
        },
        PathBuf::from,
    );
    pin.join("testdata/tests/cases")
}

/// Every case of the corpus, in name order, narrowed by `filter`.
pub fn find_cases(root: &Path, filter: Option<&str>) -> Vec<Case> {
    let mut paths = Vec::new();
    for dir in CORPUS {
        collect_files(&root.join(dir), &mut paths);
    }
    let mut cases: Vec<Case> = paths
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "ts" || e == "tsx"))
        .map(|path| Case {
            name: path
                .strip_prefix(root)
                .expect("a case under the corpus root")
                .to_string_lossy()
                .replace('\\', "/"),
            path,
        })
        .filter(|case| filter.is_none_or(|f| case.name.contains(f)))
        .collect();
    cases.sort_by(|a, b| a.name.cmp(&b.name));
    assert!(!cases.is_empty(), "no case under {}", root.display());
    cases
}

/// Every file under `dir`, at any depth, added to `out`.
pub fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("read_dir({}): {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// The runtime's prelude, host and standard-library declarations at the
/// contract pin (`submilli-tsc`'s `declarations/`), in the groups a request
/// takes them.
pub fn runtime_declarations() -> [Vec<PackageDeclaration>; 3] {
    let dir = Path::new(ROOT).join("../submilli-tsc/declarations");
    ["prelude", "host", "stdlib"].map(|group| {
        let mut files: Vec<_> = fs::read_dir(dir.join(group))
            .expect("the runtime's declarations")
            .map(|entry| entry.expect("dir entry").path())
            .collect();
        files.sort();
        files
            .iter()
            .map(|file| {
                let json = fs::read_to_string(file).expect("a declaration");
                serde_json::from_str(&json).expect("a PackageDeclaration")
            })
            .collect()
    })
}

/// The cases a filter picks, by a substring of their name. An empty one is
/// none: it would pick every case and skip the checks of the whole corpus.
pub fn case_filter(value: Option<String>) -> Option<String> {
    value.filter(|filter| !filter.is_empty())
}

/// `f` of the request of a script against the runtime's `declarations`
/// (its prelude, host and standard library), as a case is checked.
pub fn with_request<T>(
    declarations: &[Vec<PackageDeclaration>; 3],
    f: impl FnOnce(&ScriptRequest<'_>) -> T,
) -> T {
    let [prelude, host, stdlib] = declarations;
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    f(&ScriptRequest {
        stdlib: &stdlib,
        ..ScriptRequest::new(&prelude, &host)
    })
}

/// `run` of each case, in case order, computed on every core.
pub fn run_all<T: Send>(cases: &[Case], run: impl Fn(&Case) -> T + Sync) -> Vec<(&Case, T)> {
    let next = AtomicUsize::new(0);
    let outcomes: Vec<Mutex<Option<T>>> = cases.iter().map(|_| Mutex::new(None)).collect();
    let jobs = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(case) = cases.get(index) else {
                        break;
                    };
                    let outcome = run(case);
                    *outcomes[index].lock().expect("an outcome") = Some(outcome);
                }
            });
        }
    });
    cases
        .iter()
        .zip(outcomes)
        .map(|(case, outcome)| {
            let outcome = outcome.into_inner().expect("an outcome");
            (case, outcome.expect("every case ran"))
        })
        .collect()
}

/// A case read as the pin's runner reads it (`read_test_file`): a byte
/// order mark removed and UTF-16 decoded, in port form; then split into
/// its units.
pub fn read_script(case: &Case) -> CaseFile {
    let (text, read) =
        submilli_tsc::frontend::vfs::osvfs_fs().read_file(&case.path.to_string_lossy());
    assert!(read, "read {}", case.path.display());
    if text.contains(submilli_tsc_core::byte_text::UNIT_MARKER) {
        return CaseFile::NotText;
    }
    let file_name = case
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let parsed = compiler_runner::test_case_parser::make_units_from_test(
        &text,
        file_name.as_deref().unwrap_or_default(),
    );
    let [unit] = parsed.test_unit_data.as_slice() else {
        return CaseFile::MultiFile;
    };
    let extension = Path::new(&unit.name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    if extension.as_deref() != Some("ts") || unit.name.to_ascii_lowercase().ends_with(".d.ts") {
        let kind = if unit.name.to_ascii_lowercase().ends_with(".d.ts") {
            ".d.ts".to_string()
        } else {
            extension.map_or_else(String::new, |e| format!(".{e}"))
        };
        return CaseFile::NotScript(kind);
    }
    let settings = compiler_runner::test_case_parser::extract_compiler_settings(&text)
        .into_iter()
        .collect();
    CaseFile::Script {
        text: unit.content.clone(),
        settings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `read_script` of a case file holding `text`.
    fn read(name: &str, text: &str) -> CaseFile {
        let dir = std::env::temp_dir().join(format!("corpus-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(name);
        std::fs::write(&path, text).expect("write case");
        let read = read_script(&Case {
            name: name.to_string(),
            path: path.clone(),
        });
        let _ = std::fs::remove_file(&path);
        read
    }

    #[test]
    fn a_case_is_read_by_its_units() {
        let CaseFile::Script { text, settings } = read("a.ts", "// @strict: false\nconst x = 1;\n")
        else {
            panic!("one `.ts` unit is a script");
        };
        assert_eq!(text, "const x = 1;\n");
        assert_eq!(settings, [("strict".to_string(), "false".to_string())]);
        let two = "// @filename: a.ts\nexport const a = 1;\n// @filename: b.ts\nimport { a } from \"./a\";\n";
        assert!(matches!(read("b.ts", two), CaseFile::MultiFile));
        let kind = |name: &str, text: &str| match read(name, text) {
            CaseFile::NotScript(kind) => Some(kind),
            _ => None,
        };
        assert_eq!(kind("c.js", "var x = 1;\n").as_deref(), Some(".js"));
        assert_eq!(
            kind("d.d.ts", "declare const x: number;\n").as_deref(),
            Some(".d.ts")
        );
        assert_eq!(
            kind("e.ts", "// @filename: e\nconst x = 1;\n").as_deref(),
            Some("")
        );
    }
}
