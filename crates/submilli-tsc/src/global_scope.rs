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
//!   empty name, which the pin never resolves, are not rendered.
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

use std::collections::{BTreeMap, BTreeSet};

use submilli_tsc_contract::PackageDeclaration;
use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};
use submilli_tsc_contract::mangle::PRELUDE_PACKAGE;

pub(crate) use entries::{Entries, Entry, Key, Meaning, Symbol, path_of};
pub(crate) use internal::{CHECKER_ONLY, PLACEHOLDER_PREFIX};
pub(crate) use names::RESERVED_PREFIX;
pub(crate) use runtime::{RuntimeDeclarations, stdlib};

use render::{HOST_PACKAGES, ModuleForm, Renderer};

/// The directory of the rendered library files.
pub(crate) const LIBRARY_DIRECTORY: &str = "submilli:///declarations";

/// The file of the global declarations.
pub(crate) const GLOBALS_FILE: &str = "submilli.globals.d.ts";

/// The internal file.
pub(crate) const INTERNAL_FILE: &str = "submilli.internal.d.ts";

/// The index of the global file in [`GlobalScope::files`] and the side table.
const GLOBALS_INDEX: usize = 0;
/// The index of the internal file.
const INTERNAL_INDEX: usize = 1;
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
    /// The type-only packages' names.
    type_only: Vec<&'d str>,
}

impl<'d> GlobalScope<'d> {
    /// The global scope of `packages`, which must hold `submilli:prelude`,
    /// with the type-only `transitive` packages that `packages` does not
    /// name. As upstream keys packages by name, a later package replaces an
    /// earlier one of its name. The declarations must have passed
    /// `check_declaration_types`.
    ///
    /// # Errors
    ///
    /// Upstream's internal failure when no package is the prelude; an
    /// internal failure for a declaration nested past the type limits.
    pub(crate) fn new(
        packages: &[&'d PackageDeclaration],
        transitive: &[&'d PackageDeclaration],
    ) -> Result<Self, CompilerFailure> {
        let by_name: BTreeMap<&str, &'d PackageDeclaration> = packages
            .iter()
            .map(|declaration| (declaration.package_name.as_str(), *declaration))
            .collect();
        let type_only: BTreeMap<&str, &'d PackageDeclaration> = transitive
            .iter()
            .map(|declaration| (declaration.package_name.as_str(), *declaration))
            .filter(|(name, _)| !by_name.contains_key(name))
            .collect();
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

        let mut plans = Vec::with_capacity(modules.len());
        for (index, (declaration, types_only)) in modules.iter().enumerate() {
            let file = first_module_file(FIRST_MODULE_INDEX, index)?;
            plans.push(renderer.place_module(file, declaration, *types_only)?);
        }
        for (declaration, _) in &modules {
            renderer.place_runtime_types(declaration)?;
        }
        renderer.find_circular_aliases()?;
        let globals = renderer.render_globals(GLOBALS_INDEX, prelude, &host)?;
        renderer.charge_file(&globals)?;
        let mut module_files = Vec::with_capacity(plans.len());
        let mut package_files = BTreeMap::new();
        for (index, plan) in plans.iter().enumerate() {
            let package = plan.declaration.package_name.as_str();
            let (text, form) = renderer.render_module(plan)?;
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
        }
        let mut internal = internal::render(&mut renderer, INTERNAL_INDEX, prelude)?;
        renderer.append_placeholders(&mut internal);
        renderer.charge_file(&internal)?;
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
        Ok(Self {
            files,
            entries,
            package_files,
            type_only: type_only
                .keys()
                .copied()
                .filter(|name| is_importable_name(name))
                .collect(),
        })
    }

    /// The packages rendered as module files (a name the pin finds no
    /// ambient module of), by exact name, with their files' program paths:
    /// what the program's resolver names by a package's name (`modules`).
    pub(crate) fn package_files(&self) -> &BTreeMap<String, String> {
        &self.package_files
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

    /// The side table. Until the lowering reads it (INT-004), the round
    /// trip is its only reader.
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

/// Whether a program can import a package named `name`: upstream reads a
/// relative specifier (`./x`, `../x`) as a module of the package, and the
/// pin never resolves an empty one.
fn is_importable_name(name: &str) -> bool {
    !name.is_empty() && !submilli_tsc_contract::source::is_relative_specifier(name)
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
