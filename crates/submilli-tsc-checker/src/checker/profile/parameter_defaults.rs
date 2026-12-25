//! Row `closure-parameter-default` (the operator's O-194, D-995; from
//! INT-141's review): the type of a read, in a closure, of a parameter that
//! has a default.
//!
//! The pin types such a read, whose flow walk starts at the closure's own
//! start, by the parameter's declared type less `undefined`
//! (`removeOptionalityFromDeclaredType`): the default takes the
//! `undefined` a caller passes. An assignment of the function may store
//! `undefined` after that, before the closure runs. In `submilli` mode the
//! read then starts at the declared type
//! ([`Checker::hook_parameter_default_undone`]), as row
//! `narrowing-across-calls` (O-127) gives a variable that another function
//! assigns no narrowing. A read that this other row gives the declared type
//! keeps the default's where no assignment may store `undefined`
//! ([`Checker::hook_declared_read`], I-881): no one narrowed it.
//!
//! Which assignment may store it is told by what the program writes, as
//! the analysis of the writers is ([`super::stability`]): asking the
//! checker for the type of an assigned value while a read is checked could
//! read that value's own type (`p = f(() => p)`). Where the written types
//! do not tell ([`super::defined_values`]) the assignment may store
//! `undefined` and the read has the declared type.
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

use super::RefusedNarrowing;
use super::stability::{past_assertions, written_value};
use super::written_types::WrittenNames;
use crate::prelude::*;

/// The writes of the program's parameters that have a default.
#[derive(Default)]
pub(super) struct DefaultWrites {
    /// By parameter: its writes, each an identifier.
    writes: FxHashMap<SymbolId, Vec<Node>>,
    /// By parameter asked about: a write that may store `undefined`.
    asked: FxHashMap<SymbolId, Option<Node>>,
}

impl DefaultWrites {
    /// Keeps the write `at` of the variable `symbol`, declared by
    /// `declaration`, where that is a parameter with a default.
    pub(super) fn add(&mut self, ast: &Ast, (symbol, declaration): (SymbolId, Node), at: Node) {
        if declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::Parameter
            && declaration.initializer(ast).is_some()
        {
            self.writes.entry(symbol).or_default().push(at);
        }
    }
}

impl Checker<'_> {
    /// Row `closure-parameter-default` (O-194): in `submilli` mode, whether
    /// the read `node` of the parameter `symbol`, whose flow walk starts in
    /// another container than the parameter's, may find an `undefined` that
    /// an assignment of the parameter stored: the read then starts at the
    /// parameter's declared type (the module documentation). `false` in
    /// `pin` mode.
    pub(crate) fn hook_parameter_default_undone(&mut self, node: Node, symbol: SymbolId) -> bool {
        if self.compiler_options.submilli_scope().is_none() {
            return false;
        }
        let undone = self.undone_default(symbol);
        if let Some(at) = undone {
            self.refused_narrowings
                .entry(node)
                .or_insert(RefusedNarrowing::DefaultUndone { at });
        }
        undone.is_some()
    }

    /// Row `narrowing-across-calls` (O-127): the type of a read of the
    /// variable `symbol`, declared by `declaration` at the type `declared`,
    /// which another function assigns: `declared`, but of a parameter with a
    /// default without the `undefined` that the default takes, where no
    /// assignment of the program may store one (row
    /// `closure-parameter-default`).
    pub(crate) fn hook_declared_read(
        &mut self,
        declared: TypeId,
        declaration: Node,
        symbol: SymbolId,
    ) -> TypeId {
        let defaulted = self.remove_optionality_from_declared_type(declared, declaration);
        if defaulted == declared || self.undone_default(symbol).is_some() {
            return declared;
        }
        defaulted
    }

    /// The first write of the parameter with a default `symbol` that may
    /// store `undefined`.
    fn undone_default(&mut self, symbol: SymbolId) -> Option<Node> {
        let defaults = &self.stability().defaults;
        if let Some(&known) = defaults.asked.get(&symbol) {
            return known;
        }
        let writes = defaults.writes.get(&symbol).cloned().unwrap_or_default();
        let mut names = self.written_names();
        names.follow_aliases();
        let undone = writes
            .into_iter()
            .find(|&at| !self.writes_defined(at, symbol, &mut names));
        self.stability().defaults.asked.insert(symbol, undone);
        undone
    }

    /// Whether the write whose target is the identifier `at`, of the
    /// parameter `symbol`, surely stores a value that is not `undefined`,
    /// where each other write of the parameter does.
    fn writes_defined(&mut self, at: Node, symbol: SymbolId, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        let (_, write) = past_assertions(ast, at);
        // (`[p = 1] = xs` stores the element, or its default.)
        if get_assignment_target_kind(ast, write) != AssignmentKind::NONE {
            return false;
        }
        match written_value(ast, at) {
            Some(Some(value)) => self.is_written_defined(value, symbol, names),
            // (An arithmetic assignment or an update makes its value.)
            Some(None) => true,
            None => self.iterates_defined(at, symbol, names),
        }
    }
}
