//! What an import, a re-export or a namespace's member names, as far as the
//! program writes it (row `closure-parameter-default`, O-194, D-999), for a
//! question of the written types ([`super::written_types`]) that is asked
//! while the checker types a read.
//!
//! The checker's own answer (`resolveAlias`) may type an expression: an
//! `export default o.v` names what the type of `o` tells, and that type may
//! be the one being asked for, which gives a valid program a circularity.
//! So this module follows each alias's declaration to the module it names
//! and to that module's own table of exports, and through its `export *`s:
//! a default export of an expression that is no name, an `export =`, an
//! `import x = require(…)`, and a name that two `export *`s give, name nothing here.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::written_types::{WrittenNames, charge};
use crate::prelude::*;

/// Most aliases and modules that the way to one name passes.
pub(super) const WAY: usize = 256;

impl Checker<'_> {
    /// What `symbol` is past its aliases: none where a declaration on the
    /// way names nothing (the module documentation).
    pub(super) fn past_written_aliases(
        &mut self,
        symbol: SymbolId,
        names: &WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<SymbolId> {
        let ast = self.ast;
        let mut at = self.get_merged_symbol(symbol);
        loop {
            charge(budget)?;
            if at.is_nil() {
                return None;
            }
            if !self.sym(at).flags.intersects(SymbolFlags::ALIAS) {
                // (An exported variable's name in its module has a symbol of
                // its own.)
                return Some(self.get_export_symbol_of_value_symbol_if_exported(at));
            }
            let declaration = self.one_declaration(at)?;
            let next = match declaration.kind(ast) {
                SyntaxKind::ImportClause => {
                    self.imported_export(declaration, &Name::DEFAULT, names, budget)?
                }
                SyntaxKind::NamespaceImport | SyntaxKind::NamespaceExport => {
                    self.written_module(declaration)?
                }
                SyntaxKind::ImportSpecifier => {
                    let name = declaration.property_name_or_name(ast);
                    self.imported_export(declaration, &name.text_name(ast), names, budget)?
                }
                SyntaxKind::ExportSpecifier => {
                    let name = declaration.property_name_or_name(ast);
                    let export = declaration.parent(ast).parent(ast);
                    if export.module_specifier(ast).is_some() {
                        self.imported_export(declaration, &name.text_name(ast), names, budget)?
                    } else {
                        self.written_alias_or_value(name, names)?
                    }
                }
                SyntaxKind::ExportAssignment if !declaration.is_export_equals(ast) => {
                    self.written_alias_or_value(declaration.expression(ast), names)?
                }
                // (`import x = N.y;`: each step takes of the one budget, which
                // ends names that name each other.)
                SyntaxKind::ImportEqualsDeclaration
                    if declaration.module_reference(ast).kind(ast)
                        != SyntaxKind::ExternalModuleReference =>
                {
                    let name = declaration.module_reference(ast);
                    self.written_entity_name(name, names, budget)?
                }
                _ => return None,
            };
            at = self.get_merged_symbol(next);
        }
    }

    /// What the name `name` of a local export names, which may be an alias.
    fn written_alias_or_value(&mut self, name: Node, names: &WrittenNames<'_>) -> Option<SymbolId> {
        if name.kind(self.ast) != SyntaxKind::Identifier {
            return None;
        }
        let any = SymbolFlags::VALUE | SymbolFlags::TYPE | SymbolFlags::NAMESPACE;
        let named = self.name_of(name, any | SymbolFlags::EXPORT_VALUE, names);
        named.alias.or(named.symbol)
    }

    /// What the entity name `node` (`N.T`) names, through the exports of each
    /// namespace or module on the way.
    pub(super) fn written_entity_name(
        &mut self,
        node: Node,
        names: &WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<SymbolId> {
        let ast = self.ast;
        let mut rights = Vec::new();
        let mut at = node;
        while at.kind(ast) == SyntaxKind::QualifiedName {
            charge(budget)?;
            rights.push(at.right(ast));
            at = at.left(ast);
        }
        if rights.is_empty() {
            return self.written_alias_or_value(at, names);
        }
        let named = self.name_of(at, SymbolFlags::NAMESPACE, names);
        let first = named.alias.or(named.symbol)?;
        let mut found = self.past_written_aliases(first, names, budget)?;
        for right in rights.into_iter().rev() {
            let member =
                self.written_member_of_module(found, &right.text_name(ast), names, budget)?;
            found = self.past_written_aliases(member, names, budget)?;
        }
        Some(found)
    }

    /// The symbol of the module that the import or the re-export around
    /// `declaration` names.
    fn written_module(&mut self, declaration: Node) -> Option<SymbolId> {
        let ast = self.ast;
        let holder = find_ancestor(ast, declaration, |node| {
            matches!(
                node.kind(ast),
                SyntaxKind::ImportDeclaration | SyntaxKind::ExportDeclaration
            )
        });
        if holder.is_nil() || holder.module_specifier(ast).is_nil() {
            return None;
        }
        let specifier = holder.module_specifier(ast);
        let module = self.resolve_external_module_name(
            specifier,
            specifier,
            true, /*ignoreErrors*/
            TypeId::NIL,
        );
        module.is_some().then(|| self.get_merged_symbol(module))
    }

    /// The export `name` of the module that the import or the re-export
    /// around `declaration` names.
    fn imported_export(
        &mut self,
        declaration: Node,
        name: &Name,
        names: &WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<SymbolId> {
        let module = self.written_module(declaration)?;
        self.written_member_of_module(module, name, names, budget)
    }

    /// The export `name` of the module or the namespace `module`: its own,
    /// or the one that its `export *`s give; it may be an alias.
    pub(super) fn written_member_of_module(
        &mut self,
        module: SymbolId,
        name: &Name,
        names: &WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<SymbolId> {
        let mut found: Option<SymbolId> = None;
        let mut seen = FxHashSet::default();
        let mut pending = vec![module];
        while let Some(module) = pending.pop() {
            if !seen.insert(module) {
                continue;
            }
            charge(budget)?;
            let exports = self.sym(module).exports;
            if self.symbols.get(exports, &Name::EXPORT_EQUALS).is_some() {
                return None;
            }
            let own = self.symbols.get(exports, name);
            if own.is_some() {
                let own = self.get_merged_symbol(own);
                // (Of the module asked itself: no `export *` changes it.)
                if seen.len() == 1 {
                    return Some(own);
                }
                // (Two of them give one name where it is the same one's.)
                if let Some(found) = found.filter(|&found| found != own)
                    && self.past_written_aliases(found, names, budget)?
                        != self.past_written_aliases(own, names, budget)?
                {
                    return None;
                }
                found = Some(own);
                continue;
            }
            // (An `export *` gives no default.)
            let stars = self.symbols.get(exports, &Name::INTERNAL_EXPORT_STAR);
            if stars.is_nil() || *name == Name::DEFAULT {
                continue;
            }
            let stars: Vec<Node> = self
                .sym(stars)
                .declarations
                .iter()
                .copied()
                .take(WAY)
                .collect();
            for star in stars {
                charge(budget)?;
                pending.push(self.written_module(star)?);
            }
        }
        found
    }
}
