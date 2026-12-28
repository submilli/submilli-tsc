//! The pin's corpus as the product reads it, shared by the `typed_ast` and
//! `submilli_mode` tests: the cases (`testdata/tests/cases/compiler` and
//! `conformance` of `TS_PIN_DIR`), each read as the pin's compiler runner
//! reads it (`compiler_runner::test_case_parser`, osvfs decoding), the
//! runtime's declarations a case is checked against, and the cases run on
//! every core.
//!
//! A case is one program of the product (INT-129, D-1218). A case of one
//! `.ts` file is a script (which may export), or, where its check as one
//! stops at its being a module (`CaseScript::is_stopped_as_module`), a
//! package of that file; a case of several is a package of its files (`FrontEnd::check_package`): each file the module of
//! its `@filename`, the last the root module. A case with a file that is no
//! `.ts` source is none of the product's programs.
//!
//! What it does not own: what a test does with a program.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use submilli_front_end::{
    FileId, ModulePath, PackageDeclaration, PackageModule, PackageRequest, PackageSurface,
    ScriptRequest, Sources,
};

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
    /// A program of the product, and the case's directives: its own options,
    /// which the product does not read.
    Program {
        program: CaseProgram,
        #[allow(
            dead_code,
            reason = "the `submilli_mode` test reads it, the `typed_ast` test does not"
        )]
        settings: Vec<(String, String)>,
    },
    /// A case with a file that is no Submilli source, by the extension of the
    /// first.
    NotScript(String),
    /// A case whose text the API cannot take: it holds an unpaired UTF-16
    /// surrogate, which no `String` does.
    NotText,
}

/// The program a case is checked as.
pub enum CaseProgram {
    /// One file: a script.
    Script(CaseScript),
    /// A package of the case's files.
    Package(CasePackage),
}

/// A case of one file.
pub struct CaseScript {
    name: String,
    pub text: String,
}

impl CaseScript {
    pub fn new(name: &str, text: &str) -> Self {
        CaseScript {
            name: name.to_string(),
            text: text.to_string(),
        }
    }

    /// Whether the script's check, which reported `messages`, stopped at its
    /// being a module: at what a script may not import or export
    /// (`refused_as_module`), or at an import of itself, which names no
    /// module where the file is a script.
    pub fn is_stopped_as_module<'m>(&self, mut messages: impl Iterator<Item = &'m str>) -> bool {
        messages.any(|message| refused_as_module(message) || self.is_own_import(message))
    }

    /// Whether `message` is the pin's TS2307 of an import of the file itself.
    fn is_own_import(&self, message: &str) -> bool {
        message
            .strip_prefix("Cannot find module './")
            .and_then(|rest| rest.split_once("' or its corresponding type declarations."))
            .is_some_and(|(specifier, _)| module_path(specifier) == module_path(&self.name))
    }

    /// The file as a package of one module, its root.
    pub fn as_package(&self) -> CasePackage {
        CasePackage::new(&[(&self.name, &self.text)])
    }
}

/// Whether the refusal `message` of a script is of its being a module: of an
/// `export` or an import the lowering of a script does not take, or of a
/// relative import.
fn refused_as_module(message: &str) -> bool {
    let Some(construct) = refused_construct(message) else {
        return false;
    };
    matches!(construct, "an `ExportKeyword`" | "an `ImportDeclaration`")
        || construct.starts_with("an import of the relative module `")
}

/// The construct an STC0025 error's `message` names
/// (`lowering::not_lowered`).
pub fn refused_construct(message: &str) -> Option<&str> {
    message
        .strip_prefix("this compiler cannot lower ")?
        .strip_suffix(" to the runtime's typed AST yet")
}

/// A case's files as the modules of a package.
pub struct CasePackage {
    /// The module of each file, in the case's order; the last is the root.
    modules: Vec<(ModulePath, FileId)>,
    /// The name of each file, by its id, as the case writes it.
    names: Vec<String>,
    sources: Sources,
}

/// The file id of a case's script.
pub const CASE_FILE: FileId = FileId(0);

/// The text of a case, in which a span has its file.
pub struct CaseText<'a> {
    pub files: BTreeMap<FileId, &'a str>,
    /// The files' names, by id; none of a script.
    pub names: &'a [String],
}

impl<'a> CaseText<'a> {
    pub fn of_script(source: &'a str) -> Self {
        CaseText {
            files: BTreeMap::from([(CASE_FILE, source)]),
            names: &[],
        }
    }

    pub fn of_package(package: &'a CasePackage) -> Self {
        CaseText {
            files: package.files().into_iter().collect(),
            names: &package.names,
        }
    }
}

/// The name of the package a case is checked as.
const CASE_PACKAGE: &str = "@pin/case";

impl CasePackage {
    /// The package of `files`, at least one, each a name and a text. Of two
    /// files of one module the later is the case's: of one path written
    /// twice, as in the pin's harness, whose file system holds a path once,
    /// and of `a.ts` and `/a.ts`, which are two files there and one module
    /// here (no case has both).
    pub fn new(files: &[(&str, &str)]) -> Self {
        let mut last: BTreeMap<ModulePath, usize> = BTreeMap::new();
        for (index, (name, _)) in files.iter().enumerate() {
            last.insert(module_path(name), index);
        }
        let mut package = CasePackage {
            modules: Vec::new(),
            names: Vec::new(),
            sources: Sources::new(),
        };
        for (index, (name, text)) in files.iter().enumerate() {
            let path = module_path(name);
            if last.get(&path) != Some(&index) {
                continue;
            }
            let file = package
                .sources
                .add(path.clone(), text)
                .expect("a file of the corpus is within the source limits");
            package.modules.push((path, file));
            package.names.push((*name).to_string());
        }
        package
    }

    /// Each file's id and text, in the case's order.
    pub fn files(&self) -> Vec<(FileId, &str)> {
        self.sources
            .iter()
            .map(|(file, source)| (file, source.text()))
            .collect()
    }

    /// `check` of the package's request, against the declarations of
    /// `script`, a script's request.
    pub fn with_request<T>(
        &self,
        script: &ScriptRequest<'_>,
        check: impl FnOnce(&PackageRequest<'_>) -> T,
    ) -> T {
        let modules: Vec<PackageModule<'_>> = self
            .modules
            .iter()
            .map(|(path, file)| PackageModule { path, file: *file })
            .collect();
        let (root_module, _) = self.modules.last().expect("a case has a file");
        check(&PackageRequest {
            name: CASE_PACKAGE,
            root_module,
            modules: &modules,
            sources: &self.sources,
            prelude: script.prelude,
            host: script.host,
            stdlib: script.stdlib,
            dependencies: &[],
            transitive: &[],
            config: None,
            surface: PackageSurface::Public,
        })
    }
}

/// The module a file of a case is: its name without the leading `/` or `./`,
/// its separators `/`, and without its `.ts`.
fn module_path(name: &str) -> ModulePath {
    let name = name.replace('\\', "/");
    let relative = name.trim_start_matches("./").trim_start_matches('/');
    ModulePath::from(relative.strip_suffix(".ts").unwrap_or(relative))
}

/// A line of a case, as the committed files name it: `12`, or `b.ts:12` in a
/// case of several files, the line counted in the file.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub file: Option<String>,
    pub line: usize,
}

impl Place {
    /// The line `line` of the file `file` of a case whose files `names`
    /// names: with the file's name where the case has several.
    pub fn of(names: &[String], file: FileId, line: usize) -> Self {
        let name = usize::try_from(file.0).ok().and_then(|at| names.get(at));
        Place {
            file: name.filter(|_| names.len() > 1).cloned(),
            line,
        }
    }
}

impl From<usize> for Place {
    fn from(line: usize) -> Self {
        Place { file: None, line }
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.file {
            Some(file) => write!(f, "{file}:{}", self.line),
            None => write!(f, "{}", self.line),
        }
    }
}

impl std::str::FromStr for Place {
    type Err = std::num::ParseIntError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        // (A name may hold a `:`, as `C:/a.ts` does.)
        let (file, line) = match text.rsplit_once(':') {
            Some((file, line)) => (Some(file.to_string()), line),
            None => (None, text),
        };
        Ok(Place {
            file,
            line: line.parse()?,
        })
    }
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
pub fn read_case(case: &Case) -> CaseFile {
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
    let files: Vec<(&str, &str)> = parsed
        .test_unit_data
        .iter()
        .map(|unit| (unit.name.as_str(), unit.content.as_str()))
        .filter(|(name, _)| !is_configuration(name))
        .collect();
    if let Some(kind) = files.iter().find_map(|(name, _)| other_kind(name)) {
        return CaseFile::NotScript(kind);
    }
    // (Options alone.)
    if files.is_empty() {
        return CaseFile::NotScript(".json".to_string());
    }
    let settings = compiler_runner::test_case_parser::extract_compiler_settings(&text)
        .into_iter()
        .collect();
    let program = match files.as_slice() {
        [(name, text)] => CaseProgram::Script(CaseScript::new(name, text)),
        files => CaseProgram::Package(CasePackage::new(files)),
    };
    CaseFile::Program { program, settings }
}

/// Whether the file `name` holds a case's options, as its directives do:
/// `tsconfig.json`, or one it extends (`tsconfig.base.json`).
fn is_configuration(name: &str) -> bool {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    name.starts_with("tsconfig")
        && Path::new(name)
            .extension()
            .is_some_and(|extension| extension == "json")
}

/// The kind of the file `name` where it is no Submilli source: its
/// extension, `.d.ts` for a declaration file.
fn other_kind(name: &str) -> Option<String> {
    let name = name.to_ascii_lowercase();
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    match base.rsplit_once('.') {
        // (`a.d.html.ts` declares `a.html`: the pin's
        // `isDeclarationFileName`. And `.ts`, of an empty stem, is a source
        // as `a.ts` is.)
        Some((stem, "ts")) => stem
            .split('.')
            .skip(1)
            .any(|part| part == "d")
            .then(|| ".d.ts".to_string()),
        Some((_, other)) => Some(format!(".{other}")),
        None => Some("no extension".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `read_case` of a case file holding `text`.
    fn read(name: &str, text: &str) -> CaseFile {
        let dir = std::env::temp_dir().join(format!("corpus-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(name);
        std::fs::write(&path, text).expect("write case");
        let read = read_case(&Case {
            name: name.to_string(),
            path: path.clone(),
        });
        let _ = std::fs::remove_file(&path);
        read
    }

    /// The modules of `package`, each with its text, and its root module.
    fn modules(package: &CasePackage) -> (Vec<(String, String)>, String) {
        with_request(&[Vec::new(), Vec::new(), Vec::new()], |script| {
            package.with_request(script, |request| {
                let modules = request
                    .modules
                    .iter()
                    .map(|module| {
                        let source = request.sources.get(module.file).expect("a source");
                        (module.path.to_string(), source.text().to_string())
                    })
                    .collect();
                (modules, request.root_module.to_string())
            })
        })
    }

    /// [`modules`] of a case read as a package.
    fn package(name: &str, text: &str) -> (Vec<(String, String)>, String) {
        let CaseFile::Program {
            program: CaseProgram::Package(package),
            ..
        } = read(name, text)
        else {
            panic!("{name} is no package");
        };
        modules(&package)
    }

    fn texts(modules: &[(&str, &str)]) -> Vec<(String, String)> {
        modules
            .iter()
            .map(|(path, text)| ((*path).to_string(), (*text).to_string()))
            .collect()
    }

    #[test]
    fn a_case_of_one_file_is_a_script_and_a_package_of_it() {
        let CaseFile::Program {
            program: CaseProgram::Script(script),
            settings,
        } = read("a.b.ts", "// @strict: false\nexport const x = 1;\n")
        else {
            panic!("one `.ts` file is a script");
        };
        assert_eq!(script.text, "export const x = 1;\n");
        assert_eq!(settings, [("strict".to_string(), "false".to_string())]);
        assert_eq!(
            modules(&script.as_package()),
            (
                texts(&[("a.b", "export const x = 1;\n")]),
                "a.b".to_string()
            )
        );
    }

    #[test]
    fn a_module_s_imports_and_exports_are_what_a_script_refuses_of_it() {
        let refusal = |construct: &str| {
            format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
        };
        let is_stopped = |message: &str| {
            CaseScript::new("a.b.ts", "").is_stopped_as_module(["other", message].into_iter())
        };
        for construct in [
            "an `ExportKeyword`",
            "an `ImportDeclaration`",
            "an import of the relative module `./b`",
        ] {
            assert!(is_stopped(&refusal(construct)), "{construct}");
        }
        assert!(!is_stopped(&refusal("a `FunctionDeclaration`")));
        assert!(!is_stopped("an `ExportKeyword`"));
        // An import of the file itself, and of no other.
        let missing = |specifier: &str| {
            format!("Cannot find module '{specifier}' or its corresponding type declarations.")
        };
        assert!(is_stopped(&missing("./a.b")));
        assert!(!is_stopped(&missing("./a")));
        assert!(!is_stopped(&missing("a.b")));
    }

    #[test]
    fn a_case_of_several_files_is_a_package_whose_last_file_is_the_root() {
        let two = "// @filename: /lib/a.ts\nexport const a = 1;\n// @filename: ./b.ts\nimport { a } from \"./lib/a\";\n";
        assert_eq!(
            package("two.ts", two),
            (
                texts(&[
                    ("lib/a", "export const a = 1;"),
                    ("b", "import { a } from \"./lib/a\";\n")
                ]),
                "b".to_string()
            )
        );
        // Files of no import or export are modules of a package too.
        let globals = "// @filename: C:\\d\\a.ts\nvar a;\n// @filename: b.ts\na;\n";
        let (modules, _) = package("globals.ts", globals);
        assert_eq!(modules, texts(&[("C:/d/a", "var a;"), ("b", "a;\n")]));
        // A path written twice holds the later text, at its place.
        let twice = "// @filename: a.ts\n1;\n// @filename: b.ts\n2;\n// @filename: a.ts\n3;\n";
        assert_eq!(
            package("twice.ts", twice),
            (texts(&[("b", "2;"), ("a", "3;\n")]), "a".to_string())
        );
        // And so do two paths of one module.
        let rooted = "// @filename: /a.ts\n1;\n// @filename: b.ts\n2;\n// @filename: a.ts\n3;\n";
        assert_eq!(package("rooted.ts", rooted), package("twice.ts", twice));
    }

    #[test]
    fn a_configuration_file_is_no_file_of_the_program() {
        let text = "// @filename: /tsconfig.json\n{}\n// @filename: a.ts\nexport {};\n// @filename: b.ts\nexport {};\n";
        let (modules, _) = package("configured.ts", text);
        assert_eq!(
            modules,
            texts(&[("a", "export {};"), ("b", "export {};\n")])
        );
    }

    #[test]
    fn a_case_with_a_file_of_another_kind_is_no_program() {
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
            Some("no extension")
        );
        // A file of an empty stem is what its extension says.
        assert_eq!(kind("f.ts", "// @filename: a/.ts\n1;\n"), None);
        assert_eq!(
            kind("g.ts", "// @filename: a/.d.ts\n").as_deref(),
            Some(".d.ts")
        );
        let html = "// @filename: d.d/a.ts\n1;\n// @filename: a.d.html.ts\n";
        assert_eq!(kind("html.ts", html).as_deref(), Some(".d.ts"));
        assert_eq!(kind("dir.ts", "// @filename: d.d.x/a.ts\n1;\n"), None);
        let mixed = "// @filename: a.ts\n1;\n// @filename: b.D.ts\n// @filename: c.js\n";
        assert_eq!(kind("mixed.ts", mixed).as_deref(), Some(".d.ts"));
        let data = "// @filename: a.ts\n1;\n// @filename: data.json\n{}\n";
        assert_eq!(kind("data.ts", data).as_deref(), Some(".json"));
        let options = "// @filename: tsconfig.json\n{}\n";
        assert_eq!(kind("options.ts", options).as_deref(), Some(".json"));
    }

    #[test]
    fn a_place_names_its_file_in_a_case_of_several() {
        let names = ["a.ts".to_string(), "C:/b.ts".to_string()];
        let place = Place::of(&names, FileId(1), 12);
        assert_eq!(place.to_string(), "C:/b.ts:12");
        assert_eq!("C:/b.ts:12".parse(), Ok(place));
        let alone = Place::of(&names[..1], FileId(0), 12);
        assert_eq!(alone, Place::from(12));
        assert_eq!(alone.to_string(), "12");
        assert_eq!("12".parse(), Ok(alone));
        assert!("b.ts:".parse::<Place>().is_err());
    }
}
