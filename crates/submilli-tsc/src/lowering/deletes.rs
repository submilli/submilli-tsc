//! `delete` of an optional property (INT-035, CD-009, the operator's
//! O-77): `delete o.p`, and `delete o["p"]` by a key that names the
//! property, is the contract's `DeleteField { receiver, name }`, of the
//! type `boolean` (TypeScript's of `delete`, `checkDeleteExpression`).
//! JavaScript evaluates the receiver, then the key, then removes the
//! object's own property, and gives `true` (a script's object has no
//! property it cannot remove; a built-in's fixed one throws `TypeError` in
//! strict mode, which the back end's removal does too).
//!
//! The node is written only where the pin's check accepts the operand and
//! the property it resolved is declared optional ([`Lowerer::deleted_name`]
//! decides it, by TypeScript's own criterion: the resolved symbol's
//! `Optional` flag, which `checkDeleteExpressionMustBeOptional` tests under
//! `exactOptionalPropertyTypes`). The receiver is the value as it is (the
//! back end boxes it and removes the property by name, whatever the value
//! holds), and a key that is no literal but of one literal type (`o[k]`, `k`
//! a constant of the type `"p"`) runs after it while it is held
//! (`dispatch`'s `hold_for_key`), as JavaScript runs it.
//!
//! What TypeScript accepts besides is no optional property, and O-77 allows
//! none of it (row `delete`, which PRF-001 rejects with STC0008): a required
//! property whose type holds `undefined`, `any` or `unknown`, a key read
//! through an index signature, a key of no one literal type, an element of
//! an array or a tuple (an optional tuple element too, and one an object
//! type beside the array in a union or an intersection declares optional:
//! its removal makes a hole). Until PRF-001 each is refused as "the
//! `delete` of `<x>`", with a note of why and of the repairs (a key of no
//! one literal type has its own). A `delete` in an optional chain
//! (`delete o?.p`) is `true` where a `?.` finds no value, and this
//! `DeleteField` on the value the chain holds otherwise (`chains`,
//! INT-062).

use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{Ident, Type};

use super::script::{Lowerer, Step, Stop};
use crate::prelude::{Node, SymbolFlags, SyntaxKind, TypeData, TypeId};

impl Lowerer<'_, '_> {
    /// The `delete` expression `node`: the `DeleteField` of its operand's
    /// receiver and the optional property its operand names.
    pub(super) fn lower_delete(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let operand = super::expressions::skip_parentheses(ast, node.expression(ast));
        // What the pin rejects at the operand (TS2703, TS2704, TS2790,
        // TS18011) is the error of the whole `delete`: a placeholder.
        if self.is_reported_at(operand)? {
            return Err(Stop::Covered);
        }
        if !matches!(
            operand.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            // The pin's TS2703 is at every other operand; with its error
            // hidden by a suppression directive, PRF-002's.
            return Err(self.refuse_kind(node));
        }
        // A `delete` in an optional chain (`delete o?.p`, `chains`):
        // `true` where a `?.` finds no value.
        if self.starts_optional_chain(operand) {
            return self.lower_optional_chain(node, super::chains::ChainEnd::Delete);
        }
        let Some((name, key)) = self.deleted_name(operand)? else {
            let text = self.source_text(operand);
            let note = if self.is_key_of_no_one_literal(operand) {
                format!(
                    "`delete` removes only an optional property (`p?: T`, the operator's \
                     O-77), which its key names: the key of `{text}` may name more than one \
                     property or none; delete each property by a literal key, or keep the \
                     keys in a `Map` and call `map.delete(key)`"
                )
            } else {
                format!(
                    "`delete` removes only an optional property (`p?: T`, the operator's \
                     O-77); `{text}` is a required property, an index signature's key or an \
                     element: declare the property optional, or keep the keys in a `Map` \
                     and call `map.delete(key)`"
                )
            };
            let construct = format!("the `delete` of `{text}`");
            return Err(self.refuse_with_note(node, &construct, note));
        };
        let left = operand.expression(ast);
        let ((receiver, receiver_ty), reached) =
            self.reach(|lowerer| lowerer.lower_expression(left))?;
        let receiver = match key {
            // A placeholder is held by no temporary (`Type::Error`): the
            // `delete` is the placeholder, as a held receiver's read is
            // (`calls`' `lower_held_receiver`).
            Some(key) => {
                super::calls::covered_view(&receiver_ty)?;
                self.hold_for_key(left, receiver, receiver_ty, reached, key)?
            }
            None => receiver,
        };
        let ty = self.recorded_type(node)?;
        Ok((TypedExprKind::DeleteField { receiver, name }, ty))
    }

    /// The name of the optional property that the operand `operand` of a
    /// `delete` (a property or an element access) names, at its name or its
    /// key, with the key where it must run (an element's key that is no
    /// literal); `None` where it names none: the property the checker
    /// resolved is not declared optional, or is an element (a numeric name
    /// of a receiver that may hold elements), or the checker
    /// resolved none (an index signature's key, an element of an array), or
    /// the key is of no one literal type.
    fn deleted_name(&mut self, operand: Node) -> Step<Option<(Ident, Option<Node>)>> {
        let ast = self.ast;
        let member = self
            .expression_facts(operand)
            .and_then(|facts| facts.symbol);
        let Some(member) = member.filter(|member| {
            self.checker
                .sym(*member)
                .flags
                .intersects(SymbolFlags::OPTIONAL)
        }) else {
            return Ok(None);
        };
        let named = if operand.kind(ast) == SyntaxKind::PropertyAccessExpression {
            let name = operand.name(ast);
            // A defence: a private name is a class's (TS18011 at it).
            if name.kind(ast) != SyntaxKind::Identifier {
                return Ok(None);
            }
            let span = self.span(name)?;
            Some((self.deleted_property(member, span), None))
        } else {
            self.member_key(operand)?
        };
        let Some((name, key)) = named else {
            return Ok(None);
        };
        if super::elements::array_index(&name.name).is_some()
            && self.may_hold_elements(operand.expression(ast))
        {
            return Ok(None);
        }
        Ok(Some((name, key)))
    }

    /// Whether the operand `operand` is an element access whose key is
    /// neither a literal nor of one literal type (`o[k]`, `k: "a" | "b"`):
    /// it names no one property (`elements`' `member_key`).
    fn is_key_of_no_one_literal(&self, operand: Node) -> bool {
        let ast = self.ast;
        if operand.kind(ast) != SyntaxKind::ElementAccessExpression {
            return false;
        }
        let key = operand.argument_expression(ast);
        !super::elements::is_literal_key(ast, key)
            && !self.is_key_of_one_literal(super::expressions::skip_parentheses(ast, key))
    }

    /// The name of the property `member` at `span`: the checker's name of
    /// it, the text a key or an escaped identifier means.
    fn deleted_property(
        &self,
        member: crate::prelude::SymbolId,
        span: submilli_front_end::Span,
    ) -> Ident {
        Ident {
            name: crate::sources::text_of(self.ast.names.text(&self.checker.sym(member).name)),
            span,
        }
    }

    /// Whether a value the receiver `receiver` may hold has elements,
    /// which a numeric name reads: a member of its apparent type, through
    /// unions, intersections and the bounds of type parameters, is a tuple
    /// type or has a number index signature (an array, a read-only array,
    /// a string's `String`, a typed array). Each type is looked at once.
    fn may_hold_elements(&mut self, receiver: Node) -> bool {
        let receiver = super::expressions::skip_parentheses(self.ast, receiver);
        let Some(ty) = self.expression_facts(receiver).map(|facts| facts.ty) else {
            return false;
        };
        let mut pending = vec![ty];
        let mut seen = std::collections::BTreeSet::<TypeId>::new();
        while let Some(ty) = pending.pop() {
            if !seen.insert(ty) {
                continue;
            }
            let apparent = self.checker.get_apparent_type_exported(ty);
            if self.checker.is_tuple_type_exported(apparent)
                || !self
                    .checker
                    .get_index_info_of_type_exported(apparent, self.checker.number_type)
                    .is_nil()
            {
                return true;
            }
            match &self.checker.ty(apparent).data {
                TypeData::Union(union) => {
                    pending.extend(union.union_or_intersection.types.iter().copied());
                }
                TypeData::Intersection(intersection) => {
                    pending.extend(intersection.union_or_intersection.types.iter().copied());
                }
                _ => {}
            }
        }
        false
    }
}
