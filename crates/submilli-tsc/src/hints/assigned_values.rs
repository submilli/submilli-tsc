//! The note of a member that a source of `Object.assign` has and the call's
//! value has not (PRF-061, rows `object-assign-nullish-source`, O-216, and
//! `object-assign-instance-source`, O-217): TypeScript types the call as
//! the target and each source, so a program written for it reads members the
//! value may lack. The note is at the error of the read, of the call itself or
//! of a `const` it initializes.

use super::{Family, Hinter};
use crate::ast::skip_parentheses;
use crate::copy_rules::const_value;
use crate::diagnostic::Help;
use crate::prelude::{Diagnostic, Node, SyntaxKind, TypeFlags};

impl Hinter<'_, '_, '_, '_> {
    /// The note of the error `diagnostic` at `node`, where that is of a member
    /// read off the value of a call of `Object.assign`.
    pub(super) fn assigned_note(&mut self, diagnostic: &Diagnostic, node: Node) -> Option<Help> {
        let ast = self.ast;
        let access = node.parent(ast);
        if !matches!(Family::of(diagnostic.code), Some(Family::Member))
            || access.is_nil()
            || access.kind(ast) != SyntaxKind::PropertyAccessExpression
            || access.name(ast) != node
        {
            return None;
        }
        let mut value = skip_parentheses(ast, access.expression(ast));
        if value.kind(ast) == SyntaxKind::Identifier {
            let (_, initializer) = const_value(self.checker, ast, value)?;
            value = skip_parentheses(ast, initializer);
        }
        if value.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let signature = self.checker.typed_facts().expression(value)?.signature?;
        if !self.checker.is_object_assign(signature)
            || self.checker.signature_has_rest_parameter(signature)
        {
            return None;
        }
        self.checker.begin_query();
        let name = ast.names.intern(node.text(ast));
        for position in 1..self.checker.get_parameter_count(signature) {
            let source = self.checker.get_type_at_position(signature, position);
            let present = self.checker.get_non_nullable_type(source);
            if self.checker.get_property_of_type(present, &name).is_nil() {
                continue;
            }
            // (A member of its class's, or of a built-in's, no copy has.)
            let own = self.checker.own_properties(present);
            let is_own = self.checker.get_property_of_type(own, &name).is_some();
            let text = if is_own && self.checker.maybe_type_of_kind(source, TypeFlags::NULLABLE) {
                "`Object.assign` copies nothing of a source that is `undefined` or `null`, so its value may lack that source's members (row `object-assign-nullish-source`); spread the source instead, which types them as optional: `{ ...target, ...source }`"
            } else {
                "`Object.assign` copies the own properties only of a source, not its class's methods and accessors nor a built-in value's (row `object-assign-instance-source`); call the member on the source itself, or assign onto an instance of the class"
            };
            return Some(Help::Note {
                text: text.to_string(),
            });
        }
        None
    }
}
