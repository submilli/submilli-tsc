//! The dev-only table of `// @option` directives (D-049). The compiler has
//! checking options only; this table keeps every option name of the pin, so
//! the corpus's directives still parse, vary configurations and select what
//! the harness supplies. A directive of a removed option has no effect on
//! the program: `target` chooses the default library and the class field
//! default, `lib` and `noLib` the library, and the unsupported values skip
//! their configuration as the pin's runner does. Any other removed option is
//! accepted and ignored. A configuration whose result depends on one is
//! listed in `conformance/exclusions.tsv` as `option:<name>`.
//!
//! Go: `tsoptions/declarations_generated.go` (the names, kinds and enum maps),
//! `tsoptions/parsinghelpers.go` (`ParseCompilerOptions`) and
//! `tsoptions/commandlineparser.go` (`ParseListTypeOption`).

use submilli_tsc::frontend::bundled::LIB_MAP;
use submilli_tsc::frontend::prelude::*;

/// The names of the `lib` directive and their files.
pub static LIB_VALUES: &[(&str, &str)] = LIB_MAP;

/// What a directive's text holds.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Boolean,
    String,
    FilePath,
    Number,
    Enum(&'static [(&'static str, i64)]),
    StringList,
    FilePathList,
    /// The `lib` list: names of `bundled::LIB_MAP`.
    LibList,
    ObjectList,
    Object,
}

/// One option of the pin.
#[derive(Clone, Copy, Debug)]
pub struct Directive {
    pub name: &'static str,
    pub kind: Kind,
}

/// A directive's parsed value (Go `any`).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    String(String),
    /// A non-nil `[]string`.
    List(Vec<String>),
    /// A nil `[]string`: the option stays unset.
    NilList,
}

// Go: tsoptions/declarations_generated.go, the enum maps.
const TARGET_VALUES: &[(&str, i64)] = &[
    ("es5", 1),
    ("es6", 2),
    ("es2015", 2),
    ("es2016", 3),
    ("es2017", 4),
    ("es2018", 5),
    ("es2019", 6),
    ("es2020", 7),
    ("es2021", 8),
    ("es2022", 9),
    ("es2023", 10),
    ("es2024", 11),
    ("es2025", 12),
    ("es2026", 13),
    ("esnext", 99),
];

const MODULE_VALUES: &[(&str, i64)] = &[
    ("commonjs", 1),
    ("amd", 2),
    ("system", 4),
    ("umd", 3),
    ("es6", 5),
    ("es2015", 5),
    ("es2020", 6),
    ("es2022", 7),
    ("esnext", 99),
    ("node16", 100),
    ("node18", 101),
    ("node20", 102),
    ("nodenext", 199),
    ("preserve", 200),
];

const MODULE_RESOLUTION_VALUES: &[(&str, i64)] = &[
    ("node16", 3),
    ("nodenext", 99),
    ("bundler", 100),
    ("classic", 1),
    ("node", 2),
    ("node10", 2),
];

const NEW_LINE_VALUES: &[(&str, i64)] = &[("crlf", 1), ("lf", 2)];

const MODULE_DETECTION_VALUES: &[(&str, i64)] = &[("auto", 1), ("legacy", 2), ("force", 3)];

// Go: tsoptions/declarations_generated.go:1370 targetToLibMap
const TARGET_TO_LIB: &[(i64, &str)] = &[
    (99, "lib.esnext.full.d.ts"),
    (13, "lib.es2026.full.d.ts"),
    (12, "lib.es2025.full.d.ts"),
    (11, "lib.es2024.full.d.ts"),
    (10, "lib.es2023.full.d.ts"),
    (9, "lib.es2022.full.d.ts"),
    (8, "lib.es2021.full.d.ts"),
    (7, "lib.es2020.full.d.ts"),
    (6, "lib.es2019.full.d.ts"),
    (5, "lib.es2018.full.d.ts"),
    (4, "lib.es2017.full.d.ts"),
    (3, "lib.es2016.full.d.ts"),
    (2, "lib.es6.d.ts"), // We don't use lib.es2015.full.d.ts due to breaking change.
];

// Go: core `ScriptTargetLatestStandard`, the pin's default target.
const LATEST_STANDARD_TARGET: i64 = 13;
const ES2022: i64 = 9;

/// Every option of the pin, then the harness's four internal ones (Go
/// harnessutil.go:287 `compilerOptions`).
pub static DIRECTIVES: &[Directive] = &[
    Directive {
        name: "help",
        kind: Kind::Boolean,
    },
    Directive {
        name: "help",
        kind: Kind::Boolean,
    },
    Directive {
        name: "watch",
        kind: Kind::Boolean,
    },
    Directive {
        name: "preserveWatchOutput",
        kind: Kind::Boolean,
    },
    Directive {
        name: "listFiles",
        kind: Kind::Boolean,
    },
    Directive {
        name: "explainFiles",
        kind: Kind::Boolean,
    },
    Directive {
        name: "listEmittedFiles",
        kind: Kind::Boolean,
    },
    Directive {
        name: "pretty",
        kind: Kind::Boolean,
    },
    Directive {
        name: "traceResolution",
        kind: Kind::Boolean,
    },
    Directive {
        name: "diagnostics",
        kind: Kind::Boolean,
    },
    Directive {
        name: "extendedDiagnostics",
        kind: Kind::Boolean,
    },
    Directive {
        name: "generateCpuProfile",
        kind: Kind::FilePath,
    },
    Directive {
        name: "generateTrace",
        kind: Kind::FilePath,
    },
    Directive {
        name: "incremental",
        kind: Kind::Boolean,
    },
    Directive {
        name: "declaration",
        kind: Kind::Boolean,
    },
    Directive {
        name: "declarationMap",
        kind: Kind::Boolean,
    },
    Directive {
        name: "emitDeclarationOnly",
        kind: Kind::Boolean,
    },
    Directive {
        name: "sourceMap",
        kind: Kind::Boolean,
    },
    Directive {
        name: "inlineSourceMap",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noCheck",
        kind: Kind::Boolean,
    },
    Directive {
        name: "deduplicatePackages",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noEmit",
        kind: Kind::Boolean,
    },
    Directive {
        name: "assumeChangesOnlyAffectDirectDependencies",
        kind: Kind::Boolean,
    },
    Directive {
        name: "quiet",
        kind: Kind::Boolean,
    },
    Directive {
        name: "singleThreaded",
        kind: Kind::Boolean,
    },
    Directive {
        name: "pprofDir",
        kind: Kind::FilePath,
    },
    Directive {
        name: "checkers",
        kind: Kind::Number,
    },
    Directive {
        name: "runExternalCode",
        kind: Kind::Boolean,
    },
    Directive {
        name: "all",
        kind: Kind::Boolean,
    },
    Directive {
        name: "version",
        kind: Kind::Boolean,
    },
    Directive {
        name: "init",
        kind: Kind::Boolean,
    },
    Directive {
        name: "project",
        kind: Kind::FilePath,
    },
    Directive {
        name: "showConfig",
        kind: Kind::Boolean,
    },
    Directive {
        name: "listFilesOnly",
        kind: Kind::Boolean,
    },
    Directive {
        name: "ignoreConfig",
        kind: Kind::Boolean,
    },
    Directive {
        name: "target",
        kind: Kind::Enum(TARGET_VALUES),
    },
    Directive {
        name: "module",
        kind: Kind::Enum(MODULE_VALUES),
    },
    Directive {
        name: "lib",
        kind: Kind::LibList,
    },
    Directive {
        name: "outFile",
        kind: Kind::FilePath,
    },
    Directive {
        name: "outDir",
        kind: Kind::FilePath,
    },
    Directive {
        name: "rootDir",
        kind: Kind::FilePath,
    },
    Directive {
        name: "composite",
        kind: Kind::Boolean,
    },
    Directive {
        name: "tsBuildInfoFile",
        kind: Kind::FilePath,
    },
    Directive {
        name: "removeComments",
        kind: Kind::Boolean,
    },
    Directive {
        name: "importHelpers",
        kind: Kind::Boolean,
    },
    Directive {
        name: "downlevelIteration",
        kind: Kind::Boolean,
    },
    Directive {
        name: "isolatedModules",
        kind: Kind::Boolean,
    },
    Directive {
        name: "verbatimModuleSyntax",
        kind: Kind::Boolean,
    },
    Directive {
        name: "isolatedDeclarations",
        kind: Kind::Boolean,
    },
    Directive {
        name: "erasableSyntaxOnly",
        kind: Kind::Boolean,
    },
    Directive {
        name: "libReplacement",
        kind: Kind::Boolean,
    },
    Directive {
        name: "strict",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noImplicitAny",
        kind: Kind::Boolean,
    },
    Directive {
        name: "strictNullChecks",
        kind: Kind::Boolean,
    },
    Directive {
        name: "strictFunctionTypes",
        kind: Kind::Boolean,
    },
    Directive {
        name: "strictBindCallApply",
        kind: Kind::Boolean,
    },
    Directive {
        name: "strictPropertyInitialization",
        kind: Kind::Boolean,
    },
    Directive {
        name: "strictBuiltinIteratorReturn",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noImplicitThis",
        kind: Kind::Boolean,
    },
    Directive {
        name: "useUnknownInCatchVariables",
        kind: Kind::Boolean,
    },
    Directive {
        name: "alwaysStrict",
        kind: Kind::Boolean,
    },
    Directive {
        name: "stableTypeOrdering",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noUnusedLocals",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noUnusedParameters",
        kind: Kind::Boolean,
    },
    Directive {
        name: "exactOptionalPropertyTypes",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noImplicitReturns",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noFallthroughCasesInSwitch",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noUncheckedIndexedAccess",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noImplicitOverride",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noPropertyAccessFromIndexSignature",
        kind: Kind::Boolean,
    },
    Directive {
        name: "moduleResolution",
        kind: Kind::Enum(MODULE_RESOLUTION_VALUES),
    },
    Directive {
        name: "baseUrl",
        kind: Kind::FilePath,
    },
    Directive {
        name: "paths",
        kind: Kind::Object,
    },
    Directive {
        name: "rootDirs",
        kind: Kind::FilePathList,
    },
    Directive {
        name: "typeRoots",
        kind: Kind::FilePathList,
    },
    Directive {
        name: "types",
        kind: Kind::StringList,
    },
    Directive {
        name: "allowSyntheticDefaultImports",
        kind: Kind::Boolean,
    },
    Directive {
        name: "esModuleInterop",
        kind: Kind::Boolean,
    },
    Directive {
        name: "preserveSymlinks",
        kind: Kind::Boolean,
    },
    Directive {
        name: "allowUmdGlobalAccess",
        kind: Kind::Boolean,
    },
    Directive {
        name: "moduleSuffixes",
        kind: Kind::StringList,
    },
    Directive {
        name: "allowImportingTsExtensions",
        kind: Kind::Boolean,
    },
    Directive {
        name: "rewriteRelativeImportExtensions",
        kind: Kind::Boolean,
    },
    Directive {
        name: "resolvePackageJsonExports",
        kind: Kind::Boolean,
    },
    Directive {
        name: "resolvePackageJsonImports",
        kind: Kind::Boolean,
    },
    Directive {
        name: "customConditions",
        kind: Kind::StringList,
    },
    Directive {
        name: "noUncheckedSideEffectImports",
        kind: Kind::Boolean,
    },
    Directive {
        name: "sourceRoot",
        kind: Kind::String,
    },
    Directive {
        name: "mapRoot",
        kind: Kind::String,
    },
    Directive {
        name: "inlineSources",
        kind: Kind::Boolean,
    },
    Directive {
        name: "resolveJsonModule",
        kind: Kind::Boolean,
    },
    Directive {
        name: "allowArbitraryExtensions",
        kind: Kind::Boolean,
    },
    Directive {
        name: "skipDefaultLibCheck",
        kind: Kind::Boolean,
    },
    Directive {
        name: "emitBOM",
        kind: Kind::Boolean,
    },
    Directive {
        name: "newLine",
        kind: Kind::Enum(NEW_LINE_VALUES),
    },
    Directive {
        name: "noErrorTruncation",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noLib",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noResolve",
        kind: Kind::Boolean,
    },
    Directive {
        name: "stripInternal",
        kind: Kind::Boolean,
    },
    Directive {
        name: "disableSizeLimit",
        kind: Kind::Boolean,
    },
    Directive {
        name: "disableSourceOfProjectReferenceRedirect",
        kind: Kind::Boolean,
    },
    Directive {
        name: "disableSolutionSearching",
        kind: Kind::Boolean,
    },
    Directive {
        name: "disableReferencedProjectLoad",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noEmitHelpers",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noEmitOnError",
        kind: Kind::Boolean,
    },
    Directive {
        name: "preserveConstEnums",
        kind: Kind::Boolean,
    },
    Directive {
        name: "declarationDir",
        kind: Kind::FilePath,
    },
    Directive {
        name: "skipLibCheck",
        kind: Kind::Boolean,
    },
    Directive {
        name: "allowUnusedLabels",
        kind: Kind::Boolean,
    },
    Directive {
        name: "allowUnreachableCode",
        kind: Kind::Boolean,
    },
    Directive {
        name: "forceConsistentCasingInFileNames",
        kind: Kind::Boolean,
    },
    Directive {
        name: "useDefineForClassFields",
        kind: Kind::Boolean,
    },
    Directive {
        name: "plugins",
        kind: Kind::ObjectList,
    },
    Directive {
        name: "moduleDetection",
        kind: Kind::Enum(MODULE_DETECTION_VALUES),
    },
    Directive {
        name: "ignoreDeprecations",
        kind: Kind::String,
    },
    Directive {
        name: "allowNonTsExtensions",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noErrorTruncation",
        kind: Kind::Boolean,
    },
    Directive {
        name: "suppressOutputPathCheck",
        kind: Kind::Boolean,
    },
    Directive {
        name: "noCheck",
        kind: Kind::Boolean,
    },
];

// Go: harnessutil.go:1178 getCommandLineOption
pub fn get_directive(name: &str) -> Option<&'static Directive> {
    DIRECTIVES
        .iter()
        .find(|directive| directive.name.eq_ignore_ascii_case(name))
}

/// The options of a configuration: what the compiler reads, and the pin's
/// removed options that the harness itself reads.
#[derive(Clone, Debug, Default)]
pub struct TestOptions {
    pub compiler: CompilerOptions,
    /// `target`, 0 when unset.
    pub target: i64,
    /// `module`, 0 when unset.
    pub module: i64,
    /// `moduleResolution`, 0 when unset.
    pub module_resolution: i64,
    /// `lib`: the library's file names.
    pub lib: Option<Vec<String>>,
    pub no_lib: Tristate,
    pub pretty: Tristate,
    pub es_module_interop: Tristate,
    pub allow_synthetic_default_imports: Tristate,
    pub always_strict: Tristate,
    pub base_url: String,
    pub out_file: String,
}

fn tristate(value: &Value) -> Tristate {
    match value {
        Value::Bool(true) => Tristate::True,
        Value::Bool(false) => Tristate::False,
        _ => Tristate::Unknown,
    }
}

fn string_list(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::List(list) => Some(list.clone()),
        _ => None,
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        _ => String::new(),
    }
}

fn int(value: &Value) -> i64 {
    match value {
        Value::Int(number) => *number,
        _ => 0,
    }
}

/// The boolean field of the checking option `name`.
fn tristate_field<'a>(options: &'a mut CompilerOptions, name: &str) -> Option<&'a mut Tristate> {
    Some(match name {
        "allowArbitraryExtensions" => &mut options.allow_arbitrary_extensions,
        "allowImportingTsExtensions" => &mut options.allow_importing_ts_extensions,
        "allowNonTsExtensions" => &mut options.allow_non_ts_extensions,
        "allowUmdGlobalAccess" => &mut options.allow_umd_global_access,
        "allowUnreachableCode" => &mut options.allow_unreachable_code,
        "allowUnusedLabels" => &mut options.allow_unused_labels,
        "deduplicatePackages" => &mut options.deduplicate_packages,
        "erasableSyntaxOnly" => &mut options.erasable_syntax_only,
        "exactOptionalPropertyTypes" => &mut options.exact_optional_property_types,
        "forceConsistentCasingInFileNames" => &mut options.force_consistent_casing_in_file_names,
        "isolatedModules" => &mut options.isolated_modules,
        "noCheck" => &mut options.no_check,
        "noErrorTruncation" => &mut options.no_error_truncation,
        "noFallthroughCasesInSwitch" => &mut options.no_fallthrough_cases_in_switch,
        "noImplicitAny" => &mut options.no_implicit_any,
        "noImplicitThis" => &mut options.no_implicit_this,
        "noImplicitReturns" => &mut options.no_implicit_returns,
        "noPropertyAccessFromIndexSignature" => {
            &mut options.no_property_access_from_index_signature
        }
        "noUncheckedIndexedAccess" => &mut options.no_unchecked_indexed_access,
        "noUnusedLocals" => &mut options.no_unused_locals,
        "noUnusedParameters" => &mut options.no_unused_parameters,
        "noResolve" => &mut options.no_resolve,
        "noImplicitOverride" => &mut options.no_implicit_override,
        "noUncheckedSideEffectImports" => &mut options.no_unchecked_side_effect_imports,
        "preserveConstEnums" => &mut options.preserve_const_enums,
        "preserveSymlinks" => &mut options.preserve_symlinks,
        "resolveJsonModule" => &mut options.resolve_json_module,
        "resolvePackageJsonExports" => &mut options.resolve_package_json_exports,
        "resolvePackageJsonImports" => &mut options.resolve_package_json_imports,
        "skipLibCheck" => &mut options.skip_lib_check,
        "skipDefaultLibCheck" => &mut options.skip_default_lib_check,
        "strict" => &mut options.strict,
        "strictBindCallApply" => &mut options.strict_bind_call_apply,
        "strictBuiltinIteratorReturn" => &mut options.strict_builtin_iterator_return,
        "strictFunctionTypes" => &mut options.strict_function_types,
        "strictNullChecks" => &mut options.strict_null_checks,
        "strictPropertyInitialization" => &mut options.strict_property_initialization,
        "traceResolution" => &mut options.trace_resolution,
        "useDefineForClassFields" => &mut options.use_define_for_class_fields,
        "useUnknownInCatchVariables" => &mut options.use_unknown_in_catch_variables,
        "verbatimModuleSyntax" => &mut options.verbatim_module_syntax,
        _ => return None,
    })
}

/// The list field of the checking option `name`.
fn list_field<'a>(
    options: &'a mut CompilerOptions,
    name: &str,
) -> Option<&'a mut Option<Vec<String>>> {
    Some(match name {
        "customConditions" => &mut options.custom_conditions,
        "moduleSuffixes" => &mut options.module_suffixes,
        "rootDirs" => &mut options.root_dirs,
        "typeRoots" => &mut options.type_roots,
        "types" => &mut options.types,
        _ => return None,
    })
}

impl TestOptions {
    // Go: tsoptions/parsinghelpers.go ParseCompilerOptions
    /// Sets the option `name` of the table.
    pub fn set(&mut self, name: &str, value: &Value) {
        if let Some(field) = tristate_field(&mut self.compiler, name) {
            *field = tristate(value);
            return;
        }
        if let Some(field) = list_field(&mut self.compiler, name) {
            *field = string_list(value);
            return;
        }
        match name {
            "moduleDetection" => {
                let kind = i32::try_from(int(value)).expect("a module detection kind");
                self.compiler.module_detection = ModuleDetectionKind(kind);
            }
            "target" => self.target = int(value),
            "module" => self.module = int(value),
            "moduleResolution" => self.module_resolution = int(value),
            "lib" => self.lib = string_list(value),
            "noLib" => self.no_lib = tristate(value),
            "pretty" => self.pretty = tristate(value),
            "esModuleInterop" => self.es_module_interop = tristate(value),
            "allowSyntheticDefaultImports" => {
                self.allow_synthetic_default_imports = tristate(value);
            }
            "alwaysStrict" => self.always_strict = tristate(value),
            "baseUrl" => self.base_url = text(value),
            "outFile" => self.out_file = text(value),
            // A removed option with no effect (see the module comment).
            _ => {}
        }
    }

    /// The checking options of the configuration. The pin's default for
    /// `useDefineForClassFields` follows `target`; the compiler's follows
    /// its fixed language level, so a lower target sets the option.
    pub fn compiler_options(&self) -> CompilerOptions {
        let mut compiler = self.compiler.clone();
        let target = if self.target == 0 {
            LATEST_STANDARD_TARGET
        } else {
            self.target
        };
        if compiler.use_define_for_class_fields == Tristate::Unknown && target < ES2022 {
            compiler.use_define_for_class_fields = Tristate::False;
        }
        compiler
    }

    /// The library's file names, or `None` under `noLib` (Go
    /// `fileLoader`'s lib tasks and `GetDefaultLibFileName`).
    pub fn library(&self) -> Option<Vec<String>> {
        if self.no_lib.is_true() {
            return None;
        }
        if let Some(lib) = &self.lib {
            return Some(lib.clone());
        }
        let target = if self.target == 0 {
            LATEST_STANDARD_TARGET
        } else {
            self.target
        };
        let default = TARGET_TO_LIB
            .iter()
            .find(|(value, _)| *value == target)
            .map_or("lib.d.ts", |(_, file)| *file);
        Some(vec![default.to_string()])
    }
}

// Go: tsoptions/commandlineparser.go:344 ParseListTypeOption
/// The list value of `value` and whether an element was invalid.
pub fn parse_list(directive: &Directive, value: &str) -> (Value, bool) {
    let value = value.trim();
    if value.starts_with('-') || value.is_empty() {
        return (Value::List(Vec::new()), false);
    }
    let values = value.split(',');
    let mut elements = Vec::new();
    let mut has_errors = false;
    match directive.kind {
        Kind::StringList | Kind::FilePathList => {
            elements.extend(values.filter(|v| !v.is_empty()).map(ToString::to_string));
        }
        Kind::LibList => {
            for v in values {
                let v = v.trim_matches(is_white_space_like);
                if v.is_empty() {
                    continue;
                }
                let key = v.to_lowercase();
                match LIB_MAP.iter().find(|(name, _)| *name == key) {
                    Some((_, file)) => elements.push((*file).to_string()),
                    None => has_errors = true,
                }
            }
        }
        _ => panic!("List of {} is not yet supported.", directive.name),
    }
    // Go `core.MapFiltered` returns a nil slice when it keeps no element.
    if elements.is_empty() {
        (Value::NilList, has_errors)
    } else {
        (Value::List(elements), has_errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(directives: &[(&str, Value)]) -> TestOptions {
        let mut options = TestOptions::default();
        for (name, value) in directives {
            options.set(name, value);
        }
        options
    }

    // The default library follows `@target`, as Go's GetDefaultLibFileName.
    #[test]
    fn the_library_follows_the_directives() {
        let library = |directives: &[(&str, Value)]| options(directives).library();
        assert_eq!(library(&[]), Some(vec!["lib.es2026.full.d.ts".to_string()]));
        assert_eq!(
            library(&[("target", Value::Int(2))]),
            Some(vec!["lib.es6.d.ts".to_string()])
        );
        assert_eq!(
            library(&[("target", Value::Int(1))]),
            Some(vec!["lib.d.ts".to_string()])
        );
        let lib = Value::List(vec!["lib.es5.d.ts".to_string()]);
        assert_eq!(
            library(&[("lib", lib.clone())]),
            Some(vec!["lib.es5.d.ts".to_string()])
        );
        assert_eq!(library(&[("lib", lib), ("noLib", Value::Bool(true))]), None);
    }

    // Below ES2022 the pin's `useDefineForClassFields` defaults to false; the
    // compiler's default is true.
    #[test]
    fn a_lower_target_turns_class_field_define_off() {
        let define = |directives: &[(&str, Value)]| {
            options(directives)
                .compiler_options()
                .use_define_for_class_fields
        };
        assert_eq!(define(&[]), Tristate::Unknown);
        assert_eq!(define(&[("target", Value::Int(9))]), Tristate::Unknown);
        assert_eq!(define(&[("target", Value::Int(2))]), Tristate::False);
        let explicit = ("useDefineForClassFields", Value::Bool(true));
        assert_eq!(
            define(&[("target", Value::Int(2)), explicit]),
            Tristate::True
        );
    }

    // A removed option is accepted, and sets nothing the compiler reads.
    #[test]
    fn a_removed_option_changes_no_compiler_option() {
        for name in ["declaration", "outDir", "importHelpers", "noEmit"] {
            let directive = get_directive(name).expect("the table has it");
            let value = match directive.kind {
                Kind::Boolean => Value::Bool(true),
                _ => Value::String("x".to_string()),
            };
            assert_eq!(
                options(&[(directive.name, value)]).compiler_options(),
                CompilerOptions::default()
            );
        }
    }

    #[test]
    fn a_list_directive_keeps_the_pin_s_nil_and_empty_lists() {
        let types = get_directive("types").expect("the table has it");
        assert_eq!(parse_list(types, ""), (Value::List(Vec::new()), false));
        assert_eq!(parse_list(types, ","), (Value::NilList, false));
        let lib = get_directive("lib").expect("the table has it");
        assert_eq!(
            parse_list(lib, "ES5, dom"),
            (
                Value::List(vec!["lib.es5.d.ts".to_string(), "lib.dom.d.ts".to_string()]),
                false
            )
        );
        assert_eq!(parse_list(lib, "es1"), (Value::NilList, true));
    }
}
