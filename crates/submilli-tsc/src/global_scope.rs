//! The global scope of an API compile from the runtime's
//! `PackageDeclaration`s (INT-002; D-009, D-104): `submilli` mode's only
//! library. No `lib.*.d.ts` reaches it.
//!
//! The declarations a compile infers with (the caller's for the
//! `typechecker::infer` entry points, the runtime's own for `compile`'s,
//! `runtime`) are rendered as declaration source (`render`) into library
//! files the program loads, under [`LIBRARY_DIRECTORY`], a path no module
//! name or relative import reaches:
//!
//! - `submilli.globals.d.ts`: what upstream's `populate_prelude` puts in
//!   scope, from `submilli:prelude` and the host packages;
//! - `submilli.internal.d.ts`: what the pin's checker needs beside them and
//!   what upstream's checker knows without a declaration (`internal`);
//! - `package.<nnn>.<name>.d.ts`: one ambient module per importable package (the
//!   caller's packages but the prelude) and per type-only transitive one,
//!   in the order of their names; for a name the pin finds no ambient module
//!   of (a pattern, a rooted path), or a module that imports from a package
//!   of a rooted name (the pin resolves no relative import of an ambient
//!   module), a module file instead, which the program's resolver names by
//!   the package's exact name ([`GlobalScope::package_files`], `modules`,
//!   D-138). A name upstream
//!   reads as a relative specifier (`./x`), which no program imports, and the
//!   empty name, which the pin never resolves, are not rendered;
//! - `test.<nnn>.<module>.d.ts`, for a package test of an owner
//!   ([`GlobalScope::with_test_modules`], row `test-visibility`): one module file
//!   per non-entry module of the owner, which the test imports by relative
//!   path ([`GlobalScope::test_module_files`], `modules`);
//! - `values.<nnn>.<name>.d.ts`, for a package that exports values of other
//!   exports as types alone: a module file of those, which the package's
//!   module exports by `export type *` and no program can name
//!   ([`GlobalScope::values_files`], D-1790).
//!
//! A package's `finalizer` is an export as any other, as in TypeScript,
//! where upstream shows it to the package itself alone (D-1791). The profile
//! hooks of the checker know the scope's package names and prelude namespaces
//! ([`GlobalScope::submilli_scope`]).
//!
//! The side table (`entries`) leads from a rendered declaration back to its
//! entry. An import of a type-only package is STC0028 and `submilli:prelude`
//! is no module a program imports (`modules`, INT-003; rows
//! `type-only-transitive`, `static-esm`).

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

mod aliases;
mod completed_statics;
mod entries;
mod internal;
mod names;
mod render;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]
mod round_trip_tests;
mod runtime;
mod well_formed;

use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::FxHashMap;
use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::mangle::PRELUDE_PACKAGE;
use submilli_front_end::{
    AccessorSig, MangledName, ModulePath, PackageDeclaration, TypeKind, TypeSymbol, ValueKind,
    VirtualDispatch,
};
use submilli_tsc_core::options::{ClassAccessor, ClassInterface, SubmilliScope};

pub(crate) use completed_statics::CompletedPackages;
pub(crate) use entries::{Entries, Entry, Key, Meaning, Symbol, path_of};
pub(crate) use internal::{CHECKER_ONLY, PLACEHOLDER_PREFIX};
pub(crate) use names::RESERVED_PREFIX;
pub(crate) use render::{HIDDEN_PREFIX, Hidden, type_variables, viewed_collection};
pub(crate) use runtime::RuntimeDeclarations;
pub(crate) use well_formed::{check_well_formed, type_kind_types, value_types};

use render::{HOST_PACKAGES, ModuleForm, RenderedModule, Renderer};

/// The prelude namespace upstream's checker knows without a declaration,
/// a compiler intrinsic (`prelude_namespace_names`).
const JSON_NAMESPACE: &str = "JSON";

/// The directory of the rendered library files.
pub(crate) const LIBRARY_DIRECTORY: &str = "submilli:///declarations";

/// Whether the program's file `file_name` is a library file.
pub(crate) fn is_library_file(file_name: &str) -> bool {
    file_name
        .strip_prefix(LIBRARY_DIRECTORY)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// The file of the global declarations.
pub(crate) const GLOBALS_FILE: &str = "submilli.globals.d.ts";

/// The prelude's `Date` value, of which a program may write `Date.UTC`
/// alone, and its type, which it may not name (`unavailable`, row
/// `absent-globals`, D-1003).
pub(crate) const DATE: &str = "Date";
pub(crate) const DATE_CONSTRUCTOR: &str = "DateConstructor";

/// The internal file.
pub(crate) const INTERNAL_FILE: &str = "submilli.internal.d.ts";

/// The index of the global file in [`GlobalScope::files`] and the side table.
pub(crate) const GLOBALS_INDEX: usize = 0;
/// The index of the internal file.
pub(crate) const INTERNAL_INDEX: usize = 1;
/// The index of the first ambient module's file; the others follow.
const FIRST_MODULE_INDEX: usize = 2;

/// One rendered library file.
#[derive(Debug)]
pub(crate) struct DeclarationFile {
    /// Its name in [`LIBRARY_DIRECTORY`].
    pub(crate) name: String,
    pub(crate) text: String,
}

/// The global scope of one compile.
#[derive(Debug)]
pub(crate) struct GlobalScope<'d> {
    files: Vec<DeclarationFile>,
    entries: Entries<'d>,
    /// The packages rendered as module files, by exact name, with their
    /// files' program paths (in the port form).
    package_files: BTreeMap<String, String>,
    /// The packages' values modules (`render::RenderedModule::values`), by
    /// name, with their files' program paths.
    values_files: BTreeMap<String, String>,
    /// The type-only packages' names.
    type_only: Vec<&'d str>,
    /// What the checker's profile hooks know of the scope.
    submilli_scope: SubmilliScope,
    /// A package test's modules, by path under `src/`, with their files'
    /// program paths (in the port form).
    test_module_files: BTreeMap<ModulePath, String>,
    /// The path of each of a package test's modules
    /// ([`Self::test_module_files`]), by the name of its file.
    test_module_names: BTreeMap<String, ModulePath>,
    /// The package under test, whose declarations those modules are.
    test_owner: Option<&'d str>,
    /// The function that evaluates each module of a package test's that
    /// the load of the package under test does not (the lowering's
    /// `evaluations`), by path under `src/`.
    test_evaluations: BTreeMap<&'d ModulePath, &'d MangledName>,
    /// The placeholders of the types no supplied package declares, each
    /// with the mangled name of the type it stands for.
    unsupplied: BTreeMap<String, String>,
    /// The placeholders of the aliases that are circular, each with the
    /// alias's mangled name.
    circular: BTreeMap<String, String>,
    /// The hidden declarations, by reserved name (DIA-006).
    hidden: BTreeMap<String, Hidden>,
    /// The (package, name) of each hidden declaration (DIA-006).
    hidden_names: BTreeSet<(String, String)>,
    /// The packages a program may import, by name (the prelude and the
    /// type-only ones are not), in name order (DIA-006).
    loaded: Vec<&'d str>,
    /// The functions and methods the packages list as generic at run time
    /// (`PackageDeclaration::runtime_generics`), whose calls pass their
    /// type arguments.
    runtime_generics: BTreeSet<&'d MangledName>,
    /// Every package's declaration, by name (the type-only ones included).
    declarations: BTreeMap<&'d str, &'d PackageDeclaration>,
    /// The entries whose statics were completed for this scope, as their
    /// packages wrote them, by mangled name ([`Self::of_completed`]).
    declared: FxHashMap<&'d MangledName, &'d TypeSymbol>,
    /// The functions of the virtual packages (`@mcp/<server>`, `@tools`:
    /// a declaration with a `virtual_dispatch`), by mangled name, each
    /// with its package's dispatch and its own name: a call of one is the
    /// package's host dispatch (`VirtualCall`), as no Wasm function is
    /// its own (upstream's `static_call_expr`).
    virtual_functions: BTreeMap<&'d MangledName, (&'d VirtualDispatch, &'d str)>,
}

impl<'d> GlobalScope<'d> {
    /// The global scope of `packages`, which must hold `submilli:prelude`,
    /// with the type-only `transitive` packages that `packages` does not
    /// name. As upstream keys packages by name, a later package replaces an
    /// earlier one of its name. The declarations must have passed
    /// `check_declaration_types` and, for a caller's, [`check_well_formed`].
    ///
    /// # Errors
    ///
    /// Upstream's internal failure when no package is the prelude; an
    /// internal failure for a declaration nested past the type limits.
    pub(crate) fn new(
        packages: &[&'d PackageDeclaration],
        transitive: &[&'d PackageDeclaration],
    ) -> Result<Self, CompilerFailure> {
        Self::with_test_modules(packages, transitive, &[])
    }

    /// [`Self::with_test_modules`] of completed declarations.
    ///
    /// # Errors
    ///
    /// As [`Self::new`]'s.
    pub(crate) fn of_completed(
        completed: &'d CompletedPackages<'d>,
        test_modules: &[(&'d ModulePath, &'d PackageDeclaration)],
    ) -> Result<Self, CompilerFailure> {
        let scope =
            Self::with_test_modules(&completed.packages(), &completed.transitive(), test_modules)?;
        Ok(Self {
            declared: completed.declared().clone(),
            ..scope
        })
    }

    /// The type `entry` of the scope as its package declares it, without
    /// the statics the scope completed it with: what a package that exports
    /// the type again publishes.
    pub(crate) fn entry_as_declared(&self, entry: &TypeSymbol) -> TypeSymbol {
        match self.declared.get(&entry.mangled_name) {
            Some(declared) => TypeSymbol {
                kind: declared.kind.clone(),
                ..entry.clone()
            },
            None => entry.clone(),
        }
    }

    /// [`Self::new`] for a test of a package, with `test_modules`: the
    /// package's non-entry modules by path under `src/`, each a declaration of
    /// its exports, rendered as a module file the test imports by relative
    /// path ([`GlobalScope::test_module_files`], row `test-visibility`).
    ///
    /// # Errors
    ///
    /// As [`Self::new`]'s.
    pub(crate) fn with_test_modules(
        packages: &[&'d PackageDeclaration],
        transitive: &[&'d PackageDeclaration],
        test_modules: &[(&'d ModulePath, &'d PackageDeclaration)],
    ) -> Result<Self, CompilerFailure> {
        let (by_name, type_only) = scope_packages(packages, transitive);
        let prelude =
            by_name
                .get(PRELUDE_PACKAGE)
                .copied()
                .ok_or_else(|| CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: "typechecker requires prelude package declaration".into(),
                })?;
        let host: Vec<&'d PackageDeclaration> = HOST_PACKAGES
            .iter()
            .filter_map(|name| by_name.get(name).copied())
            .collect();
        // A name upstream reads as a relative specifier, or the empty one,
        // is not rendered, and a reference to its types is an unknown type.
        // A type-only package's module declares its types only: no program
        // imports its values (upstream: "not a dependency"; an import of it
        // is STC0028, `modules`).
        let modules: Vec<(&'d PackageDeclaration, bool)> = by_name
            .values()
            .map(|declaration| (*declaration, false))
            .filter(|(declaration, _)| declaration.package_name != PRELUDE_PACKAGE)
            .chain(type_only.values().map(|declaration| (*declaration, true)))
            .filter(|(declaration, _)| is_importable_name(&declaration.package_name))
            .collect();

        let mut renderer = Renderer::new();
        renderer.place_globals(prelude, &host)?;

        renderer.choose_homes(&modules, FIRST_MODULE_INDEX);
        let mut plans = Vec::with_capacity(modules.len());
        for (index, (declaration, types_only)) in modules.iter().enumerate() {
            let file = first_module_file(FIRST_MODULE_INDEX, index)?;
            plans.push(renderer.place_module(file, declaration, *types_only)?);
        }
        for (declaration, _) in &modules {
            renderer.place_runtime_types(declaration)?;
        }
        // A test's modules come after every package, whose places their
        // types re-export.
        let first_test_file = first_module_file(FIRST_MODULE_INDEX, modules.len())?;
        let mut test_plans = Vec::with_capacity(test_modules.len());
        for (index, (path, declaration)) in test_modules.iter().enumerate() {
            let file = first_module_file(first_test_file, index)?;
            test_plans.push((*path, renderer.place_test_module(file, declaration)?));
        }
        renderer.find_circular_aliases()?;
        renderer.find_unimplemented_abstract();
        let globals = renderer.render_globals(GLOBALS_INDEX, prelude, &host)?;
        renderer.charge_file(&globals)?;
        let mut module_files = Vec::with_capacity(plans.len());
        let mut package_files = BTreeMap::new();
        let mut values_files = BTreeMap::new();
        let mut values_modules = Vec::new();
        for (index, plan) in plans.iter().enumerate() {
            let package = plan.declaration.package_name.as_str();
            let RenderedModule { text, form, values } = renderer.render_module(plan)?;
            renderer.charge_file(&text)?;
            let name = format!("package.{index:03}.{}.d.ts", file_safe(package));
            if form == ModuleForm::File {
                package_files.insert(
                    package.to_string(),
                    submilli_tsc_core::byte_text::port_form_from_utf8(format!(
                        "{LIBRARY_DIRECTORY}/{name}"
                    )),
                );
            }
            module_files.push(DeclarationFile { name, text });
            if let Some(text) = values {
                renderer.charge_file(&text)?;
                let name = format!("values.{index:03}.{}.d.ts", file_safe(package));
                values_files.insert(
                    render::values_module_name(package),
                    submilli_tsc_core::byte_text::port_form_from_utf8(format!(
                        "{LIBRARY_DIRECTORY}/{name}"
                    )),
                );
                values_modules.push(DeclarationFile { name, text });
            }
        }
        let mut test_module_files = BTreeMap::new();
        let mut test_module_names = BTreeMap::new();
        for (index, (path, plan)) in test_plans.iter().enumerate() {
            let text = renderer.render_test_module(plan)?;
            renderer.charge_file(&text)?;
            let name = format!("test.{index:03}.{}.d.ts", file_safe(path.as_str()));
            test_module_files.insert(
                (*path).clone(),
                submilli_tsc_core::byte_text::port_form_from_utf8(format!(
                    "{LIBRARY_DIRECTORY}/{name}"
                )),
            );
            test_module_names.insert(name.clone(), (*path).clone());
            module_files.push(DeclarationFile { name, text });
        }
        let mut internal = internal::render(&mut renderer, INTERNAL_INDEX, prelude)?;
        renderer.append_placeholders(&mut internal);
        renderer.charge_file(&internal)?;
        let unsupplied = renderer.unsupplied();
        let circular = renderer.circular();
        let hidden = renderer.hidden_declarations();
        let hidden_names = hidden
            .values()
            .map(|hidden| (hidden.package.clone(), hidden.name.clone()))
            .collect();
        let entries = renderer.into_entries();
        let mut files = vec![
            DeclarationFile {
                name: GLOBALS_FILE.to_string(),
                text: globals,
            },
            DeclarationFile {
                name: INTERNAL_FILE.to_string(),
                text: internal,
            },
        ];
        files.extend(module_files);
        // (Last: a file's index is its place in the side table, which holds
        // nothing of these.)
        files.extend(values_modules);
        let class_interfaces = class_interfaces(&entries, &files);
        let submilli_scope = SubmilliScope {
            packages: by_name
                .keys()
                .chain(type_only.keys())
                .map(|name| (*name).to_string())
                .collect(),
            prelude_namespaces: std::iter::once(prelude)
                .chain(host.iter().copied())
                .flat_map(|declaration| declaration.namespaces.keys().cloned())
                .chain(std::iter::once(JSON_NAMESPACE.to_string()))
                .collect(),
            class_interfaces,
        };

        Ok(Self {
            files,
            entries,
            package_files,
            values_files,
            type_only: type_only
                .keys()
                .copied()
                .filter(|name| is_importable_name(name))
                .collect(),
            submilli_scope,
            test_module_files,
            test_module_names,
            // A test's modules are declarations named after the package
            // under test (`compile`'s `test_module`).
            test_owner: test_modules
                .first()
                .map(|(_, declaration)| declaration.package_name.as_str()),
            test_evaluations: BTreeMap::new(),
            unsupplied,
            circular,
            hidden,
            hidden_names,
            loaded: by_name
                .keys()
                .copied()
                .filter(|name| *name != PRELUDE_PACKAGE && is_importable_name(name))
                .collect(),
            runtime_generics: by_name
                .values()
                .chain(type_only.values())
                .flat_map(|declaration| &declaration.runtime_generics)
                .collect(),
            declarations: by_name
                .iter()
                .chain(&type_only)
                .map(|(name, declaration)| (*name, *declaration))
                .collect(),
            declared: FxHashMap::default(),
            // (A type-only package's too: a program may import one through
            // another package's re-export of it.)
            virtual_functions: by_name
                .values()
                .chain(type_only.values())
                .filter_map(|declaration| {
                    declaration
                        .virtual_dispatch
                        .as_ref()
                        .map(|dispatch| (*declaration, dispatch))
                })
                .flat_map(|(declaration, dispatch)| {
                    declaration
                        .values
                        .iter()
                        .filter(|(_, value)| matches!(value.kind, ValueKind::Function { .. }))
                        .map(move |(name, value)| (&value.mangled_name, (dispatch, name.as_str())))
                })
                .collect(),
        })
    }

    /// The dispatch of the virtual package whose function `symbol` is, and
    /// the function's name as the dispatch calls it, if `symbol` is one
    /// ([`Self::virtual_functions`]).
    pub(crate) fn virtual_function(
        &self,
        symbol: &MangledName,
    ) -> Option<(&'d VirtualDispatch, &'d str)> {
        self.virtual_functions.get(symbol).copied()
    }

    /// Whether a package lists the function or method `symbol` as generic
    /// at run time (upstream's `is_runtime_generic_host`).
    pub(crate) fn is_runtime_generic(&self, symbol: &MangledName) -> bool {
        self.runtime_generics.contains(symbol)
    }

    /// Whether the Wasm of the package that `symbol` is of has a function
    /// or a global of that name.
    pub(crate) fn is_runtime_symbol(&self, symbol: &MangledName) -> bool {
        submilli_front_end::mangle::package_of(symbol)
            .and_then(|package| self.declarations.get(package.as_ref()))
            .is_some_and(|declaration| {
                declaration.runtime_functions.contains_key(symbol)
                    || declaration.runtime_globals.contains_key(symbol)
            })
    }

    /// The module files of a package test's modules ([`Self::with_test_modules`]),
    /// by path under `src/`, with their program paths (in the port form):
    /// what the program's resolver names by a test's relative specifier
    /// (`modules`).
    pub(crate) fn test_module_files(&self) -> &BTreeMap<ModulePath, String> {
        &self.test_module_files
    }

    /// Whether the rendered file of index `index` declares a package's
    /// names (an ambient module of a package, or a package test's module),
    /// not the prelude's globals ([`GLOBALS_FILE`], [`INTERNAL_FILE`]).
    pub(crate) fn is_package_file(&self, index: usize) -> bool {
        self.files
            .get(index)
            .is_some_and(|file| file.name != GLOBALS_FILE && file.name != INTERNAL_FILE)
    }

    /// The package under test whose module the rendered file `name` is,
    /// of a package test's modules ([`Self::with_test_modules`]); `None` for any
    /// other file.
    pub(crate) fn test_module_owner(&self, name: &str) -> Option<&'d str> {
        self.test_owner
            .filter(|_| self.test_module_names.contains_key(name))
    }

    /// The scope with the functions that evaluate the modules of a package
    /// test's that the load of the package under test does not, by path
    /// under `src/`.
    pub(crate) fn with_test_evaluations(
        self,
        test_evaluations: BTreeMap<&'d ModulePath, &'d MangledName>,
    ) -> Self {
        Self {
            test_evaluations,
            ..self
        }
    }

    /// The function that evaluates the module whose rendered file is
    /// `name`, of a package test's modules
    /// ([`Self::with_test_evaluations`]); `None` for one the package's load
    /// evaluates, and for any other file.
    pub(crate) fn test_module_evaluation(&self, name: &str) -> Option<&'d MangledName> {
        let path = self.test_module_names.get(name)?;
        self.test_evaluations.get(path).copied()
    }

    /// What the checker's profile hooks know of the scope: every package
    /// the compile resolves (the type-only ones included), and the
    /// prelude's and the host packages' namespaces with `JSON`.
    pub(crate) fn submilli_scope(&self) -> &SubmilliScope {
        &self.submilli_scope
    }

    /// The packages rendered as module files (a name the pin finds no
    /// ambient module of), by exact name, with their files' program paths:
    /// what the program's resolver names by a package's name (`modules`).
    pub(crate) fn package_files(&self) -> &BTreeMap<String, String> {
        &self.package_files
    }

    /// The modules that a library file alone names, by name, with their
    /// files' program paths: each a package's values that it exports as a type
    /// alone (`render::RenderedModule::values`).
    pub(crate) fn values_files(&self) -> &BTreeMap<String, String> {
        &self.values_files
    }

    /// The names of the type-only transitive packages a program can
    /// import (`is_importable_name`): those of the transitive packages that
    /// no direct package names.
    pub(crate) fn type_only_packages(&self) -> BTreeSet<&'d str> {
        self.type_only.iter().copied().collect()
    }

    /// The rendered files; a file's index in this list is its index in the
    /// side table.
    pub(crate) fn files(&self) -> &[DeclarationFile] {
        &self.files
    }

    /// The mangled name of the type that `placeholder`, a name of the
    /// internal file, stands for: a type no supplied package declares.
    pub(crate) fn unsupplied(&self, placeholder: &str) -> Option<&str> {
        self.unsupplied.get(placeholder).map(String::as_str)
    }

    /// The mangled name of the alias that `placeholder`, a name of the
    /// internal file, stands for: an alias that is circular, which
    /// TypeScript reads as `any`.
    pub(crate) fn circular(&self, placeholder: &str) -> Option<&str> {
        self.circular.get(placeholder).map(String::as_str)
    }

    /// The hidden declaration of the reserved name `name`.
    pub(crate) fn hidden(&self, name: &str) -> Option<&Hidden> {
        self.hidden.get(name)
    }

    /// Whether the package `package` declares a type `name` the renderer
    /// hid: one its declarations name that it does not export by that
    /// name (a module's type its signatures name, `entry-visibility`).
    pub(crate) fn hides(&self, package: &str, name: &str) -> bool {
        self.hidden_names
            .contains(&(package.to_string(), name.to_string()))
    }

    /// The packages a program may import (the prelude and the type-only
    /// ones are not), in name order: upstream's `packages_by_name` (its
    /// "packages loaded for this compilation").
    pub(crate) fn loaded_packages(&self) -> &[&'d str] {
        &self.loaded
    }

    /// The package under test of a package test's compile.
    pub(crate) fn test_owner(&self) -> Option<&'d str> {
        self.test_owner
    }

    /// The side table, which the lowering reads (`lowering::declared`).
    pub(crate) fn entries(&self) -> &Entries<'d> {
        &self.entries
    }

    /// The index of the file a program names `file_name`
    /// (`<LIBRARY_DIRECTORY>/<name>`).
    pub(crate) fn file_index(&self, file_name: &str) -> Option<usize> {
        let name = file_name
            .strip_prefix(LIBRARY_DIRECTORY)?
            .strip_prefix('/')?;
        self.files.iter().position(|file| file.name == name)
    }
}

/// The packages of a scope by name: those it reads in whole, and the
/// type-only ones.
type ScopePackages<'d> = (
    BTreeMap<&'d str, &'d PackageDeclaration>,
    BTreeMap<&'d str, &'d PackageDeclaration>,
);

/// The classes rendered as interfaces beside a value of their name
/// (D-703): each class entry with a value entry at its path of names in its
/// file, as the renderer's `type_declaration` writes such a class
/// (`class_interface`), by the file's program path (under
/// [`LIBRARY_DIRECTORY`]) and the path, with its accessors: what the
/// checker's row `nominal-classes` reads as a class (O-30, D-924,
/// `SubmilliScope::class_interfaces`), and `class_rules` as a class's
/// getter (O-159, INT-132).
fn class_interfaces(
    entries: &Entries<'_>,
    files: &[DeclarationFile],
) -> BTreeMap<(String, Vec<String>), ClassInterface> {
    entries
        .iter()
        .filter_map(|((file, path, meaning), entry)| {
            let Symbol::Type(TypeSymbol {
                mangled_name,
                kind: TypeKind::Class { accessors, .. },
                ..
            }) = entry.symbol
            else {
                return None;
            };
            if meaning != Meaning::Type || entries.at(file, &path, Meaning::Value).is_none() {
                return None;
            }
            let name = format!("{LIBRARY_DIRECTORY}/{}", files.get(file)?.name);
            Some(((name, path), class_interface(mangled_name, accessors)))
        })
        .collect()
}

/// The accessors that the prelude declares for what JavaScript has as a data
/// property of each instance's own, by class and name (ECMA-262's
/// `RegExpAlloc`; I-629).
const OWN_DATA_PROPERTIES: [(&str, &str); 1] = [("RegExp", "lastIndex")];

/// Whether a class of the prelude has a data property of each instance's own
/// of the name `name`.
pub(crate) fn is_own_data_name(name: &str) -> bool {
    OWN_DATA_PROPERTIES
        .iter()
        .any(|(_, property)| *property == name)
}

/// The accessors `accessors` of the class `class`, by name.
fn class_interface(class: &MangledName, accessors: &[AccessorSig]) -> ClassInterface {
    let mut by_name: BTreeMap<String, ClassAccessor> = BTreeMap::new();
    for half in accessors {
        let accessor = by_name
            .entry(half.name().to_string())
            .or_insert(ClassAccessor {
                is_abstract: true,
                ..ClassAccessor::default()
            });
        match half {
            AccessorSig::Getter { .. } => accessor.getter = true,
            AccessorSig::Setter { .. } => accessor.setter = true,
        }
        accessor.is_abstract &= half.abstract_member();
        accessor.is_own_data = OWN_DATA_PROPERTIES.iter().any(|(owner, name)| {
            *name == half.name() && *class == submilli_front_end::mangle::prelude(owner)
        });
    }
    ClassInterface { accessors: by_name }
}

/// The packages a scope of `packages` and `transitive` holds, each by its
/// name: those of `packages`, a later one replacing an earlier one of its
/// name as upstream keys them, and the type-only `transitive` ones that
/// `packages` does not name. `GlobalScope::with_test_modules` and
/// `well_formed::check_well_formed` read the same packages so.
fn scope_packages<'d>(
    packages: &[&'d PackageDeclaration],
    transitive: &[&'d PackageDeclaration],
) -> ScopePackages<'d> {
    let by_name: BTreeMap<&str, &'d PackageDeclaration> = packages
        .iter()
        .map(|declaration| (declaration.package_name.as_str(), *declaration))
        .collect();
    let type_only = transitive
        .iter()
        .map(|declaration| (declaration.package_name.as_str(), *declaration))
        .filter(|(name, _)| !by_name.contains_key(name))
        .collect();
    (by_name, type_only)
}

/// Whether a program can import a package named `name`: upstream reads a
/// relative specifier (`./x`, `../x`) as a module of the package, and the
/// pin never resolves an empty one.
fn is_importable_name(name: &str) -> bool {
    !name.is_empty() && !submilli_front_end::source::is_relative_specifier(name)
}

/// Whether the pin finds an ambient module declared as `name`: not empty,
/// not a pattern (`*`), and not what `tryFindAmbientModule` skips, a name
/// relative or rooted (`tspath.IsExternalModuleNameRelative`).
fn is_ambient_module_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('*')
        && !crate::frontend::tspath::is_external_module_name_relative(name)
}

/// The file index of the `index`th ambient module.
fn first_module_file(first: usize, index: usize) -> Result<usize, CompilerFailure> {
    first
        .checked_add(index)
        .ok_or_else(|| CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "too many packages to number their files".into(),
        })
}

/// `name` as part of a file name: ASCII letters, digits, `.`, `_` and `-`,
/// every other character `-`.
fn file_safe(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect()
}
