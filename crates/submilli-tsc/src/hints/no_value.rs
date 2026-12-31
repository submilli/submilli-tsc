//! The hints of a member read of a value that has none to read (DIA-008): the
//! pin's message names the type `never` or `{}`, neither of which the program
//! writes.
//!
//! - `x?.a` of an `x` that is always `null` or `undefined`: the chain reads
//!   nothing.
//! - `x.a` of an `x` whose type the checks before it leave nothing of.
//! - `x?.a` of an `unknown`, from which the `?.` takes `null` and `undefined`
//!   alone: the test the read needs.

use super::Hinter;
use super::repairs::scope::written_type;
use crate::ast::skip_parentheses;
use crate::prelude::{Node, TypeFlags, TypeId};
use crate::quoting::code;

impl Hinter<'_, '_, '_, '_> {
    /// Why the value `object`, of the type `ty`, has no member to read, and
    /// what to do.
    pub(super) fn no_value(&mut self, object: Node, ty: TypeId) -> Option<String> {
        let ast = self.ast;
        let root = crate::ast::get_source_file_of_node(ast, object);
        let flags = self.checker.ty(ty).flags;
        if flags.intersects(TypeFlags::UNKNOWN) {
            let is_path = self.is_narrowable(object);
            let name = self.short_source(root, object).filter(|_| is_path);
            return self.unknown_test(name, root, object);
        }
        let shown = self.short_source(root, object);
        if flags.intersects(TypeFlags::NEVER) {
            if !self.is_narrowable(object) {
                return Some(
                    "an expression of the type `never` gives no value, so there is no member to read: remove the read, or correct the type of the expression"
                        .to_string(),
                );
            }
            let name = shown.map_or_else(|| "the value".to_string(), code);
            let Some(other) = self.other_type(object) else {
                return Some(format!(
                    "the type of {name} is `never`, which no value has: correct the type where {name} is declared, or that of what gives it its value (the elements of an array, the result of a call)"
                ));
            };
            return Some(format!(
                "the type of {name} is `never` here: the tests and the assignments before this leave none of the types it is declared with, and TypeScript counts no assignment that a callback or a called function makes. Correct the test that rules out too much; or, where such an assignment gives the value, hold {held} in a `const` before the tests and test that",
                held = code(other)
            ));
        }
        if flags.intersects(TypeFlags::INTERSECTION) {
            let reduced = self.checker.get_reduced_type(ty);
            return self
                .checker
                .ty(reduced)
                .flags
                .intersects(TypeFlags::NEVER)
                .then(|| {
                    "no value is of both types of an `A & B` whose members differ: declare it by `A | B`, or by the one type it has"
                        .to_string()
                });
        }
        // (Past a `?.`: any other read of it is an error of its own.)
        let present = self.checker.get_non_nullable_type(ty);
        if !self.checker.ty(present).flags.intersects(TypeFlags::NEVER) {
            return None;
        }
        let null = self.checker.maybe_type_of_kind(ty, TypeFlags::NULL);
        let undefined = self.checker.maybe_type_of_kind(ty, TypeFlags::UNDEFINED);
        let word = match (null, undefined) {
            (true, true) => "`null` or `undefined`",
            (true, false) => "`null`",
            (false, true) => "`undefined`",
            (false, false) => return None,
        };
        let name = shown.map_or_else(|| "the value".to_string(), code);
        Some(match self.other_type(object) {
            Some(other) => format!(
                "TypeScript takes {name} as {word} here, by the assignments and the tests before this; it counts no assignment that a callback or a called function makes. Where one gives {name} its value, read it by its declared type, {read}; else the `?.` reads no member, so give {name} another value first",
                read = code(format!("({other})?."))
            ),
            None => format!(
                "the type of {name} is {word} alone, so the `?.` reads no member and gives `undefined`: remove the read, or declare {name} by a type that has a value"
            ),
        })
    }

    /// The cast of the variable or the property `object` to the type it is
    /// declared with, where that has a value besides `null` and `undefined`.
    fn other_type(&mut self, object: Node) -> Option<String> {
        if !self.is_narrowable(object) {
            return None;
        }
        let root = crate::ast::get_source_file_of_node(self.ast, object);
        let read = skip_parentheses(self.ast, object);
        let declared = self.declared_type(read)?;
        let present = self.checker.get_non_nullable_type(declared);
        if self.checker.ty(present).flags.intersects(TypeFlags::NEVER) {
            return None;
        }
        let source = self
            .short_source(root, read)
            .unwrap_or_else(|| "value".to_string());
        let ty = written_type(self.checker, &mut self.work, declared, read)
            .unwrap_or_else(|| "T".to_string());
        Some(format!("{source} as {ty}"))
    }
}
