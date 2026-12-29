//! The hints of a module specifier that names nothing (TS2307, the pin's
//! TS2591 and TS2580 for a Node.js module's name, TS6137 for an `@types`
//! package): the runtime's unknown-package family (F4 of
//! `docs/diagnostics-parity.tsv`, DIA-006).
//!
//! The runtime says why a specifier names nothing, in its order
//! (`populate_imports`, `populate_relative_import`,
//! `populate_test_module_import`, `reject_relative_import`): a relative
//! specifier that climbs above the root, one of a script (which has no
//! other module), one of a package that names none of its modules (the
//! modules listed), one of a package test outside its owner's `src/` or
//! naming its entry module; an MCP server absent from the catalog, `@tools`
//! in a session of no tools, a prelude namespace imported, a package
//! restricted to tests or functions or offered only by some harnesses; and
//! otherwise the packages loaded for this compilation. The command line's
//! resolver takes a file by the exact case of its names and through no
//! symbolic link (D-139): a file of the name in another case, or a link on
//! the way, is said (I-059).

use submilli_front_end::ModulePath;
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::mangle::{PRELUDE_PACKAGE, TOOLS_PACKAGE};
use submilli_front_end::source::{RelativeImportError, is_relative_specifier};

use super::exports::last_segment;
use super::rank::count;
use super::{CANDIDATES, Hinter, candidates};
use crate::diagnostic::{CandidateKind, Help};
use crate::frontend::diagnosticwriter::FileLike;
use crate::modules::{FileMiss, Modules, file_miss};
use crate::prelude::{Node, SyntaxKind};
use crate::sources::text_of;

/// The prefix of an MCP server's package (upstream's `@mcp/<server>`).
const MCP_PREFIX: &str = "@mcp/";

/// The packages only some programs may import, with why (upstream's
/// `stdlib::unavailable_import`): the test package, the functions'
/// package, and the packages only some harnesses provide
/// (`OptionalPackage`).
const RESTRICTED: [(&str, &str); 4] = [
    (
        "submilli:test",
        "`submilli:test` is only available to test files run via `submilli build test`; it is not importable from a program run with `submilli run`",
    ),
    (
        "submilli:functions",
        "`submilli:functions` is only available to functions compiled into `@functions`; it is not importable from a program or package",
    ),
    (
        "submilli:agents",
        "package `submilli:agents` is not available in this harness: `submilli:agents` exists only where the harness running the program provides it",
    ),
    (
        "submilli:skills",
        "package `submilli:skills` is not available in this harness: `submilli:skills` exists only where the harness running the program provides it",
    ),
];

/// The functions' package and the start of its modules' names
/// (upstream's `FUNCTIONS_PACKAGE`, `FUNCTIONS_MODULE_PREFIX`).
const FUNCTIONS_PACKAGE: &str = "@functions";
const FUNCTIONS_PREFIX: &str = "@functions/";

/// A package's entry module below `src/`, which a test imports by its
/// package's name.
const ENTRY_MODULE: &str = "src/lib";

impl Hinter<'_, '_, '_, '_> {
    /// The hints of the module specifier `node` that `diagnostic` reports
    /// names nothing.
    pub(super) fn package(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        root: Node,
        node: Node,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        if !is_module_specifier(ast, node) {
            return Ok(Vec::new());
        }
        let specifier = text_of(node.text(ast));
        self.work.spend(count(specifier.len()));
        let mut helps = if diagnostic.code == 6137 {
            vec![Help::Note {
                text: "Submilli has no `@types` packages: TypeScript reads a specifier of the `@types` scope as its declaration package, so no program imports one (row `types-scope`)".to_string(),
            }]
        } else if is_relative_specifier(&specifier) || matches!(specifier.as_str(), "." | "..") {
            // (TypeScript's `pathIsRelative` reads `.` and `..` so too, I-741.)
            self.relative(root, node, &specifier)?
        } else {
            self.unknown_package(node, &specifier)
        };
        // The pin's advice to install Node.js's types answered.
        if matches!(diagnostic.code, 2591 | 2580) {
            helps.push(Help::Note {
                text: format!(
                    "Submilli has no Node.js modules and no `@types` packages, so installing type definitions does not help: `{specifier}` is no package of this compilation; import a Submilli package instead"
                ),
            });
        }
        Ok(helps)
    }

    /// Why the relative `specifier` (`node`, in the file `root`) names no
    /// module.
    fn relative(
        &mut self,
        root: Node,
        node: Node,
        specifier: &str,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let file_name = FileLike::Source(root).file_name(self.ast).to_string();
        // Each reason below reads the importer's path (its resolution, its
        // relative specifiers): spent per diagnostic, so a deep module's
        // many misses run out of budget, not time.
        self.work.spend(count(file_name.len()));
        let resolution = self.resolution;
        match resolution.modules() {
            Modules::Script => Ok(vec![
                match ModulePath::from("").resolve_relative(specifier) {
                    Err(RelativeImportError::EscapesRoot) => Help::Note {
                        text: format!(
                            "`{specifier}` climbs above the package's top-level module: a relative import may not use `..` to leave the package; import a package specifier (e.g. `submilli:http`) or a module at or below the root instead"
                        ),
                    },
                    Ok(_) => Help::Note {
                        text: format!(
                            "this package has no sibling modules: `{specifier}` refers to another file, but this is a single-file program; inline the code you need, or import from a package specifier (e.g. `submilli:http`): relative-path imports require a multi-file package"
                        ),
                    },
                },
            ]),
            Modules::Package(table) => {
                let Some(importer) = table.module(&file_name) else {
                    return Ok(Vec::new());
                };
                self.work.spend(count(importer.as_str().len()));
                let target = match importer.resolve_relative(specifier) {
                    Ok(target) => target,
                    Err(RelativeImportError::EscapesRoot) => {
                        return Ok(vec![escapes(specifier)]);
                    }
                };
                let modules: Vec<ModulePath> = table.module_paths().cloned().collect();
                Ok(self.module_list(importer, &target, modules, "", None))
            }
            Modules::Test(table) => Ok(self.test_relative(table.facts(), specifier, node)?),
            Modules::Files => {
                let below = below_root(&file_name);
                if ModulePath::from(below).resolve_relative(specifier).is_err() {
                    return Ok(vec![Help::Note {
                        text: format!(
                            "`{specifier}` climbs above the root: a relative import may not use `..` to leave it"
                        ),
                    }]);
                }
                // The command line's resolver reads the file system.
                let fs = self.program.host().fs();
                // (Each segment of the specifier reads its directory: its
                // entries are spent.)
                self.work.spend(count(specifier.len()).saturating_mul(64));
                let (miss, read_entries) = file_miss(fs.as_ref(), &file_name, node.text(self.ast));
                self.work.spend(count(read_entries).saturating_mul(16));
                Ok(match miss {
                    Some(FileMiss::Case {
                        written,
                        found,
                        last,
                    }) => {
                        let mut helps = Vec::new();
                        // The file's own name: the specifier with it as
                        // found (without `.ts`). A name of another case of
                        // `.ts` (`util.TS`) is no module's file: none.
                        if last && let Some(found_stem) = found.strip_suffix(".ts") {
                            let name = match specifier.rsplit_once('/') {
                                Some((head, _)) => format!("{head}/{found_stem}"),
                                None => found_stem.to_string(),
                            };
                            helps.push(Help::DidYouMean { name });
                        }
                        helps.push(Help::Note {
                            text: format!(
                                "`{specifier}` names `{written}`, which is `{found}` on disk: a module is named by the exact case of its file's names"
                            ),
                        });
                        helps
                    }
                    Some(FileMiss::Link { segment }) => vec![Help::Note {
                        text: format!(
                            "`{segment}` on the way of `{specifier}` is a symbolic link: a module is named by its file's own path, through no link"
                        ),
                    }],
                    None => Vec::new(),
                })
            }
        }
    }

    /// Why the relative `specifier` (`node`) of a package test names no
    /// module of its owner (upstream's `populate_test_module_import`).
    fn test_relative(
        &mut self,
        facts: &crate::modules::TestFacts,
        specifier: &str,
        node: Node,
    ) -> Result<Vec<Help>, CompilerFailure> {
        self.work.spend(count(facts.importer.as_str().len()));
        let Ok(resolved) = facts.importer.resolve_relative(specifier) else {
            return Ok(vec![Help::Note {
                text: format!(
                    "`{specifier}` climbs above the package root: a test may import only its own package's `src/` modules by relative path; import another package by name: `import {{ … }} from \"@org/pkg\"`"
                ),
            }]);
        };
        let to_src = src_prefix(&facts.importer);
        if resolved.as_str() == ENTRY_MODULE {
            let owner = &facts.owner;
            let mut helps = Vec::new();
            if let Some(span) = self.span_of(node)? {
                helps.push(Help::Rewrite {
                    span,
                    replacement: format!("{owner:?}"),
                    label: format!(
                        "`{specifier}` is the package's entry module: import it by name"
                    ),
                });
            } else {
                helps.push(Help::Note {
                    text: format!(
                        "`{specifier}` is the package's entry module: import it by name: `from {owner:?}`"
                    ),
                });
            }
            return Ok(helps);
        }
        let Some(_) = resolved.as_str().strip_prefix("src/") else {
            let file = resolved
                .as_str()
                .rsplit('/')
                .next()
                .unwrap_or(resolved.as_str());
            return Ok(vec![Help::Note {
                text: format!(
                    "`{specifier}` resolves to `{resolved}`, outside the package's `src/`: move shared code into `src/` (e.g. `{to_src}{file}`) or import the other package by name",
                    resolved = resolved.as_str(),
                ),
            }]);
        };
        // The owner's non-entry modules, as the test names them.
        let modules: Vec<ModulePath> = self
            .scope
            .test_module_files()
            .keys()
            .filter(|module| module.as_str() != "lib")
            .map(|module| ModulePath::from(format!("src/{}", module.as_str())))
            .collect();
        if modules.is_empty() {
            return Ok(vec![Help::Note {
                text: "`src/` has no modules besides the entry module".to_string(),
            }]);
        }
        Ok(self.module_list(&facts.importer, &resolved, modules, "src/", Some(&to_src)))
    }

    /// The modules `modules` a relative specifier of `importer` may name,
    /// ranked by their likeness to the `target` it names, as specifiers
    /// of `importer` (`./util`): the nearest as the near miss, the list as
    /// `Candidates { Modules }`. A test's (`prefix` `src/`, shown with
    /// `to_src`) lists them as upstream's "modules in src/".
    fn module_list(
        &mut self,
        importer: &ModulePath,
        target: &ModulePath,
        modules: Vec<ModulePath>,
        prefix: &str,
        to_src: Option<&str>,
    ) -> Vec<Help> {
        if !self.work.charge_each(modules.len(), 64) {
            return Vec::new();
        }
        let names: Vec<String> = modules
            .iter()
            .map(|module| module.as_str().to_string())
            .filter(|module| module != importer.as_str())
            .collect();
        for name in &names {
            self.work.spend(count(name.len()));
        }
        // No module but the importer (upstream lists the importer alone).
        if names.is_empty() {
            return vec![Help::Note {
                text: format!(
                    "`{}` is this package's only module: a relative import names another module of the package, so add the module `{}` or import a package specifier",
                    importer.as_str(),
                    target.as_str()
                ),
            }];
        }
        let mut helps = Vec::new();
        if let Some(near) = super::rank::closest_match(
            target.as_str(),
            names.iter().map(String::as_str),
            &mut self.work,
        ) {
            self.work
                .spend(count(importer.as_str().len().saturating_add(near.len())));
            helps.push(Help::DidYouMean {
                name: relative_specifier(importer, &ModulePath::from(near)),
            });
        }
        let total = names.len();
        let ranked = super::rank::ranked(target.as_str(), names, |name| name, &mut self.work);
        // (Each item written from the importer's path.)
        for name in ranked.iter().take(CANDIDATES) {
            self.work
                .spend(count(importer.as_str().len().saturating_add(name.len())));
        }
        let items: Vec<String> = ranked
            .into_iter()
            .take(CANDIDATES)
            .map(|name| match (to_src, name.strip_prefix(prefix)) {
                (Some(to_src), Some(below)) if !prefix.is_empty() => format!("{to_src}{below}"),
                _ => relative_specifier(importer, &ModulePath::from(name.as_str())),
            })
            .collect();
        helps.extend(candidates(CandidateKind::Modules, items, total));
        helps
    }

    /// Why the package specifier `specifier` (`node`) names nothing.
    fn unknown_package(&mut self, node: Node, specifier: &str) -> Vec<Help> {
        let scope = self.scope;
        let loaded: Vec<&str> = scope.loaded_packages().to_vec();
        for name in &loaded {
            self.work.spend(count(name.len()).saturating_add(64));
        }
        if let Some(server) = specifier.strip_prefix(MCP_PREFIX) {
            let servers: Vec<String> = loaded
                .iter()
                .filter(|name| name.starts_with(MCP_PREFIX))
                .map(|name| (*name).to_string())
                .collect();
            let mut helps = vec![Help::Note {
                text: format!(
                    "MCP server `{server}` is unavailable: `{specifier}` is absent from the discovered catalog; check the blueprint's `mcp:` block and discovery warnings"
                ),
            }];
            if servers.is_empty() {
                helps.push(Help::Note {
                    text: "no MCP servers are currently available; declared servers may need authentication or may have failed discovery".to_string(),
                });
            } else {
                let total = servers.len();
                let ranked = super::rank::ranked(specifier, servers, |name| name, &mut self.work);
                helps.extend(candidates(
                    CandidateKind::Packages,
                    ranked.into_iter().take(CANDIDATES).collect(),
                    total,
                ));
            }
            return helps;
        }
        if specifier == TOOLS_PACKAGE {
            return vec![Help::Note {
                text: "`@tools` is unavailable: this session offers no application tools; application tools exist only in an HTTP session whose harness declared them, under a blueprint with a `tools.call` rule".to_string(),
            }];
        }
        if let Some(namespace) = self.prelude_namespace_import(node, specifier) {
            let mut namespaces: Vec<&String> =
                scope.submilli_scope().prelude_namespaces.iter().collect();
            namespaces.sort_unstable();
            let list = namespaces
                .iter()
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(", ");
            self.work.spend(count(list.len()));
            return vec![Help::Note {
                text: format!(
                    "`{namespace}` is built in: remove the import and use it directly; the prelude namespaces ({list}) are in scope in every module, never imported"
                ),
            }];
        }
        // The prelude is in scope, never imported (`prelude-import`,
        // D-140): no near miss.
        if specifier == PRELUDE_PACKAGE {
            return vec![Help::Note {
                text: "`submilli:prelude` is no module a program imports: the prelude's names are in scope in every module, so remove the import and use them directly".to_string(),
            }];
        }
        if let Some((_, why)) = RESTRICTED.iter().find(|(name, _)| *name == specifier) {
            return vec![Help::Note {
                text: (*why).to_string(),
            }];
        }
        if specifier == FUNCTIONS_PACKAGE || specifier.starts_with(FUNCTIONS_PREFIX) {
            return vec![Help::Note {
                text: format!(
                    "package `{specifier}` is not available: `@functions` is only available to a program when the harness provides functions, and functions cannot import `@functions`"
                ),
            }];
        }
        // A package loaded under the last segment of the name (`node:fs`,
        // `fs` → `submilli:fs`), else the nearest name.
        let segment = last_segment(specifier);
        let near = loaded
            .iter()
            .find(|name| last_segment(name) == segment)
            .map(|name| (*name).to_string())
            .or_else(|| {
                super::rank::closest_match(specifier, loaded.iter().copied(), &mut self.work)
                    .map(str::to_string)
            });
        let mut helps: Vec<Help> = near
            .map(|name| Help::DidYouMean { name })
            .into_iter()
            .collect();
        let total = loaded.len();
        let ranked = super::rank::ranked(
            specifier,
            loaded.into_iter().map(str::to_string).collect(),
            |name| name,
            &mut self.work,
        );
        helps.extend(candidates(
            CandidateKind::Packages,
            ranked.into_iter().take(CANDIDATES).collect(),
            total,
        ));
        helps.push(Help::Note {
            text: "the packages listed are those loaded for this compilation, not the full catalog: use your package-discovery tool to list available packages, or check the blueprint configuration".to_string(),
        });
        helps
    }

    /// The prelude namespace the import of `specifier` (`node`) names
    /// (upstream's `prelude_namespace_import`): the namespace whose name
    /// is the specifier in any case (`"temporal"`), or, of an import of
    /// names alone, one it names (`import { Temporal as T } from "x"`).
    fn prelude_namespace_import(&mut self, node: Node, specifier: &str) -> Option<String> {
        let ast = self.ast;
        let namespaces = &self.scope.submilli_scope().prelude_namespaces;
        if let Some(found) = namespaces
            .iter()
            .find(|name| name.eq_ignore_ascii_case(specifier))
        {
            return Some(found.clone());
        }
        let declaration = node.parent(ast);
        if declaration.kind(ast) != SyntaxKind::ImportDeclaration {
            return None;
        }
        let clause = declaration.import_clause(ast);
        if clause.is_nil() || !clause.name(ast).is_nil() {
            return None;
        }
        let bindings = clause.named_bindings(ast);
        if bindings.is_nil() || bindings.kind(ast) != SyntaxKind::NamedImports {
            return None;
        }
        let elements = bindings.elements(ast);
        self.work.spend(count(elements.len()).saturating_mul(64));
        elements.iter().find_map(|element| {
            let imported = if element.property_name(ast).is_nil() {
                element.name(ast)
            } else {
                element.property_name(ast)
            };
            let text = text_of(imported.text(ast));
            namespaces.contains(&text).then_some(text)
        })
    }
}

/// The help of a relative specifier of a package that climbs above its
/// root.
fn escapes(specifier: &str) -> Help {
    Help::Note {
        text: format!(
            "`{specifier}` climbs above the package root: a relative import may not use `..` to leave the package; import a package specifier or a module at or below the root instead"
        ),
    }
}

/// Whether `node` is a module specifier: of an import or export
/// declaration, an import type, an `import()` call or `import x =
/// require(…)`.
fn is_module_specifier(ast: &crate::ast::Ast, node: Node) -> bool {
    if !matches!(
        node.kind(ast),
        SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
    ) {
        return false;
    }
    let parent = node.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::ImportDeclaration | SyntaxKind::ExportDeclaration => {
            parent.module_specifier(ast) == node
        }
        SyntaxKind::LiteralType => parent.parent(ast).kind(ast) == SyntaxKind::ImportType,
        SyntaxKind::ExternalModuleReference => true,
        SyntaxKind::CallExpression => parent.expression(ast).kind(ast) == SyntaxKind::ImportKeyword,
        _ => false,
    }
}

/// The path of a command line's file below its root (`work/a.ts` of
/// `/work/a.ts`), the module the resolver reads it as (D-139).
fn below_root(file_name: &str) -> &str {
    let root = crate::frontend::tspath::get_root_length(file_name);
    let below = file_name.get(root..).unwrap_or(file_name);
    below.strip_suffix(".ts").unwrap_or(below)
}

/// The relative path from a test file's directory to its package's
/// `src/` (upstream's `test_relative_src_prefix`): `../src/` for
/// `tests/paths.test`.
fn src_prefix(importer: &ModulePath) -> String {
    let depth = importer.as_str().matches('/').count();
    // (One `../` per segment of the path, so no longer than it.)
    let mut prefix = if depth == 0 {
        "./".to_string()
    } else {
        std::iter::repeat_n("../", depth).collect()
    };
    prefix.push_str("src/");
    prefix
}

/// The relative specifier by which a module at `importer` names the
/// module `target` (`./util`, `../lib/x`).
pub(super) fn relative_specifier(importer: &ModulePath, target: &ModulePath) -> String {
    let directory: Vec<&str> = importer
        .as_str()
        .rsplit_once('/')
        .map_or(Vec::new(), |(directory, _)| directory.split('/').collect());
    let segments: Vec<&str> = target.as_str().split('/').collect();
    let folders = segments.len().saturating_sub(1);
    let common = directory
        .iter()
        .zip(segments.iter().take(folders))
        .take_while(|(a, b)| a == b)
        .count();
    let ups = directory.len().saturating_sub(common);
    let rest = segments.get(common..).unwrap_or(&[]).join("/");
    if ups == 0 {
        format!("./{rest}")
    } else {
        // (One `../` per segment of the importer's directory.)
        let mut specifier: String = std::iter::repeat_n("../", ups).collect();
        specifier.push_str(&rest);
        specifier
    }
}
