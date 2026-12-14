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
//! none of it (row `delete`, which PRF-013 rejects with STC0008): a required
//! property whose type holds `undefined`, `any` or `unknown`, a key read
//! through an index signature, a key of no one literal type, an element of
//! an array or a tuple (an optional tuple element too, and one an object
//! type beside the array in a union or an intersection declares optional:
//! its removal makes a hole). Until PRF-013 each is refused as "the
//! `delete` of `<x>`", with a note of why and of the repairs (a key of no
//! one literal type has its own). A `delete` in an optional chain
//! (`delete o?.p`) is `true` where a `?.` finds no value, and this
//! `DeleteField` on the value the chain holds otherwise (`chains`,
//! INT-062).
//!
//! A member of a `this` narrowed to no subclass that its class does not
//! declare (`delete this.z` after a `this is { z?: number }` guard, I-430)
//! is removed from whatever object `this` is: `narrowed_this`'s dispatch,
//! each branch a `DeleteField` (a subclass that declares it as a required
//! field is refused by row `narrowed-this-member-write`; one that declares
//! it as a method or an accessor, which JavaScript keeps on the prototype,
//! removes the own property alone, as the rest do, I-448).
//!
//! A key of a type parameter or of a union of names (`delete p[k]` of a
//! `K extends "a"`, a `k: "a" | "b"`), for which TypeScript resolves no
//! property and checks none, removes the property of the key's name where
//! each of its names (its bound's) is an optional property (I-365): one
//! name as a key of one literal type does, several by the key's name
//! tested over the held receiver ([`Lowerer::deleted_key_names`]).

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
        // A member of a `this` narrowed to no subclass that its class does
        // not declare (I-430): removed from whatever object `this` is, by
        // `narrowed_this`'s groups.
        if let Some(deleted) = self.delete_narrowed_this(node, operand)? {
            return Ok(deleted);
        }
        // A key of a type parameter, or of a union of literals, whose names
        // each name an optional property (I-365): the property of the
        // key's name removed (one name: as a key of one literal type's;
        // several: the key's name tested, `class_keys`' chain).
        let names = self.deleted_key_names(operand)?;
        let named = match self.deleted_name(operand)? {
            Some(named) => Some(named),
            None => match names {
                Some(mut names) if names.len() == 1 => names
                    .pop()
                    .map(|name| (name, Some(operand.argument_expression(ast)))),
                Some(names) => return self.lower_delete_by_key_name(node, operand, &names),
                None => None,
            },
        };
        let Some((name, key)) = named else {
            let text = self.source_text(operand);
            let note = if self.is_key_of_no_one_literal(operand) {
                format!(
                    "`delete` removes only an optional property (`p?: T`, the operator's \
                     O-77), which its key names: the key of `{text}` may name a property \
                     that is not optional, an element or none; delete each property by a \
                     literal key, or keep the keys in a `Map` and call `map.delete(key)`"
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

    /// The `delete` `node` of the member `operand` of a `this` narrowed to
    /// no subclass that its class does not declare, which the access names
    /// as an optional property ([`Self::deleted_name`], I-430): JavaScript
    /// removes the own property of whatever object `this` is, so the
    /// dispatch over `narrowed_this`'s groups, `this` held (and a key of
    /// one literal type run after it, `held_key`), each group's branch the
    /// `DeleteField` of the name on the held value viewed as its values:
    /// a subclass's instance that declares the member (where its
    /// declaration is an optional property too,
    /// [`Self::refuse_required_deleted`]), and
    /// the rest's own property on the object view of it alone (`own_view`),
    /// the instances of a subclass that declares it as a method or an
    /// accessor among them: JavaScript keeps the prototype's member and
    /// removes an own property a write gave the instance (CD-022 (2)), if
    /// any, and gives `true` (I-448). `None` for any other operand.
    fn delete_narrowed_this(
        &mut self,
        node: Node,
        operand: Node,
    ) -> Step<Option<(TypedExprKind, Type)>> {
        let ast = self.ast;
        let left = operand.expression(ast);
        let Some(this) = super::narrowed_this::this_through_commas(ast, left) else {
            return Ok(None);
        };
        let Some((name, key)) = self.deleted_name(operand)? else {
            return Ok(None);
        };
        let Some(groups) = self.narrowed_this_groups(
            operand,
            left,
            &name.name,
            super::narrowed_this::ThisUse::Delete,
        )?
        else {
            return Ok(None);
        };
        // A subclass that declares it as a method or an accessor holds it on
        // its prototype, which the `delete` keeps: its instances remove
        // their own property alone, as the rest's do (I-448).
        let mut kept = Vec::with_capacity(groups.len());
        for group in groups {
            if !self.refuse_required_deleted(node, operand, &group, &name.name)? {
                kept.push(group);
            }
        }
        let groups = kept;
        let ty = self.recorded_type(node)?;
        let site = super::dispatch::Site {
            node,
            left,
            arguments: Vec::new(),
            used: super::dispatch::Use::Read,
            ty,
            callee: None,
            held: None,
            optional: false,
        };
        if let Some(key) = key {
            self.held_key(left, key);
        }
        let deleted = self.holding_narrowed_this(this, |lowerer| {
            lowerer.dispatch(&site, &groups, &mut |lowerer, _, receiver| {
                // A defence: a read's branch has its view.
                let Some(receiver) = receiver else {
                    return Err(lowerer.refuse_kind(operand));
                };
                Ok((
                    TypedExprKind::DeleteField {
                        receiver,
                        name: name.clone(),
                    },
                    Type::Boolean,
                ))
            })
        });
        // A dispatch that held no receiver would skip the key: a defence.
        let left_behind = key.is_some() && self.drop_held_key();
        match (deleted, key) {
            (Ok(_), Some(key)) if left_behind => Err(self.refuse_kind(key)),
            (deleted, _) => deleted.map(Some),
        }
    }

    /// The refusal of the `delete` `node` of the member `name` of a narrowed
    /// `this` (the operand `operand`) where `group` is a subclass's whose
    /// declaration of it is no optional property. A required one: the
    /// `delete` removes what the subclass's type claims its instance
    /// holds, as a write of a value its declaration does not hold does
    /// (row `narrowed-this-member-write`, `Proposed`, PRF-005, a planned
    /// refusal with the row in its note). Gives whether the group is of a
    /// method or an accessor, whose prototype's member JavaScript keeps (it
    /// removes an own property alone, I-448): the caller drops such a group,
    /// its instances read as the rest's.
    fn refuse_required_deleted(
        &mut self,
        node: Node,
        operand: Node,
        group: &super::dispatch::Group<'_>,
        name: &str,
    ) -> Step<bool> {
        let (Some(class), Some(view)) = (group.class(), group.types.first().copied()) else {
            return Ok(false);
        };
        let member = self
            .checker
            .get_property_of_type_exported(view, &crate::sources::port_text(name));
        if member.is_nil() {
            // A defence: a subclass's group declares the member.
            return Err(self.refuse_kind(operand));
        }
        let flags = self.checker.sym(member).flags;
        let text = self.source_text(operand);
        if !flags.intersects(SymbolFlags::PROPERTY)
            || flags.intersects(SymbolFlags::GET_ACCESSOR | SymbolFlags::SET_ACCESSOR)
        {
            return Ok(true);
        }
        if flags.intersects(SymbolFlags::OPTIONAL) {
            return Ok(false);
        }
        let construct = format!(
            "the `delete` of `{text}` of `this` narrowed, which the class `{}` declares required",
            class.name
        );
        let note = format!(
            "TypeScript types the member of a `this` narrowed to no subclass by its narrowing (an optional `{name}`) and lets the `delete` remove the property the class `{}`'s instance holds by its declaration, which a read of it then gives at the declared type: Submilli's decision on row `narrowed-this-member-write` is pending (owner PRF-005); declare `{name}` optional in `{}` (`{name}?: T`), or delete it through another class's instance after `this instanceof`",
            class.name, class.name
        );
        Err(self.refuse_with_note(node, &construct, note))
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

    /// The names of the properties the key of the element access
    /// `operand` may name, where the key is of a type parameter (its base
    /// constraint's) or of a union, each a string or a number literal that
    /// names a property of the receiver's apparent type declared optional,
    /// none of them an element of a receiver that may hold elements, in the
    /// key's order (I-365); `None` for any other key, refused by its route.
    /// TypeScript resolves no property for such a key, so checks none of
    /// them (`checkDeleteExpressionMustBeOptional`); O-77 allows the
    /// optional ones only (row `delete`).
    fn deleted_key_names(&mut self, operand: Node) -> Step<Option<Vec<Ident>>> {
        let ast = self.ast;
        if operand.kind(ast) != SyntaxKind::ElementAccessExpression
            || self
                .expression_facts(operand)
                .is_some_and(|facts| facts.symbol.is_some())
        {
            return Ok(None);
        }
        let left = super::expressions::skip_parentheses(ast, operand.expression(ast));
        let key = super::expressions::skip_parentheses(ast, operand.argument_expression(ast));
        let (Some(receiver_ty), Some(key_ty)) = (
            self.expression_facts(left).map(|facts| facts.ty),
            self.expression_facts(key).map(|facts| facts.ty),
        ) else {
            return Ok(None);
        };
        let key_ty = if self.checker.is_generic_index_type(key_ty) {
            self.checker.get_base_constraint_of_type(key_ty)
        } else {
            key_ty
        };
        // (A circular bound, the pin's TS2313 under a directive, has none.)
        if key_ty.is_nil() {
            return Ok(None);
        }
        let parts = match &self.checker.ty(key_ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![key_ty],
        };
        let literal =
            crate::prelude::TypeFlags::STRING_LITERAL | crate::prelude::TypeFlags::NUMBER_LITERAL;
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        let span = self.span(key)?;
        let mut names = Vec::with_capacity(parts.len());
        // Linear in the key's names, each looked up once.
        let mut seen = std::collections::BTreeSet::new();
        for part in parts {
            if !self.checker.ty(part).flags.intersects(literal) {
                return Ok(None);
            }
            let name = crate::sources::literal_text(
                &self.checker.get_property_name_from_type_exported(part),
            );
            let property = self
                .checker
                .get_property_of_type_exported(apparent, &crate::sources::port_text(&name));
            if property.is_nil()
                || !self
                    .checker
                    .sym(property)
                    .flags
                    .intersects(SymbolFlags::OPTIONAL)
            {
                return Ok(None);
            }
            if seen.insert(name.clone()) {
                names.push(Ident { name, span });
            }
        }
        if names.is_empty()
            || (names
                .iter()
                .any(|name| super::elements::array_index(&name.name).is_some())
                && self.may_hold_elements(left))
        {
            return Ok(None);
        }
        Ok(Some(names))
    }

    /// The `delete` `node` of the element `operand` by a key of the names
    /// `names` (two at least, [`Self::deleted_key_names`]): JavaScript
    /// evaluates the receiver, then the key, and removes the property of
    /// the key's name, so the receiver is held, then the key by its name,
    /// and the name tested: `Sequence { const #member_n = o; const #key_n =
    /// k; } #key_n === "a" ? <delete o.a> : <delete o.b>`, the last name
    /// removed untested (the key's type holds the names), each branch a
    /// `DeleteField` of the held receiver.
    fn lower_delete_by_key_name(
        &mut self,
        node: Node,
        operand: Node,
        names: &[Ident],
    ) -> Step<(TypedExprKind, Type)> {
        let ty = self.recorded_type(node)?;
        let span = self.span(node)?;
        self.enter(node)?;
        let mark = self.held_operands.len();
        let built = self.delete_by_key_name_in(operand, names, &ty, span);
        self.held_operands.truncate(mark);
        self.leave();
        let (stmts, result) = built?;
        Ok((TypedExprKind::Sequence { stmts, result }, ty))
    }

    /// The statements and the value of [`Self::lower_delete_by_key_name`],
    /// at the statements' level.
    fn delete_by_key_name_in(
        &mut self,
        operand: Node,
        names: &[Ident],
        ty: &Type,
        span: submilli_front_end::Span,
    ) -> Step<(Vec<submilli_front_end::StmtId>, submilli_front_end::ExprId)> {
        let ast = self.ast;
        let left = super::expressions::skip_parentheses(ast, operand.expression(ast));
        let key = super::expressions::skip_parentheses(ast, operand.argument_expression(ast));
        let mut stmts = Vec::with_capacity(2);
        self.hold_operand(left, super::dispatch::MEMBER_TEMPORARY, &mut stmts)?;
        let value = self.lower_property_key(key)?;
        let held_key = self.declare_temporary(
            super::dispatch::KEY_TEMPORARY,
            value,
            Type::String,
            span,
            &mut stmts,
        )?;
        self.held_operands.push((key, held_key.clone()));
        let result = self.delete_key_chain(operand, names, &held_key, ty, span)?;
        Ok((stmts, result))
    }

    /// The chain of the tests of the held key's name over `names`, at the
    /// current level, each test two levels of the tree deeper than the one
    /// before (`enter`): one call a name.
    fn delete_key_chain(
        &mut self,
        operand: Node,
        names: &[Ident],
        key: &super::dispatch::Temporary,
        ty: &Type,
        span: submilli_front_end::Span,
    ) -> Step<submilli_front_end::ExprId> {
        let Some((first, rest)) = names.split_first() else {
            return Err(self.refuse_kind(operand));
        };
        if rest.is_empty() {
            return self.deleted_key_field(operand, first, ty, span);
        }
        self.enter(operand)?;
        let built = self
            .key_test(operand, span, key, &first.name)
            .and_then(|cond| {
                let then_ = self.deleted_key_field(operand, first, ty, span)?;
                let else_ = self.delete_key_chain(operand, rest, key, ty, span)?;
                Ok((cond, then_, else_))
            });
        self.leave();
        let (cond, then_, else_) = built?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            ty.clone(),
        )
    }

    /// The `DeleteField` of `name` from the held receiver of `operand`, at
    /// the current level, the receiver's read a level below it.
    fn deleted_key_field(
        &mut self,
        operand: Node,
        name: &Ident,
        ty: &Type,
        span: submilli_front_end::Span,
    ) -> Step<submilli_front_end::ExprId> {
        let left = super::expressions::skip_parentheses(self.ast, operand.expression(self.ast));
        self.enter(operand)?;
        let receiver = self.lower_expression(left);
        self.leave();
        let (receiver, _) = receiver?;
        self.push_expr(
            TypedExprKind::DeleteField {
                receiver,
                name: name.clone(),
            },
            span,
            ty.clone(),
        )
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
            name: crate::sources::literal_text(self.ast.names.text(&self.checker.sym(member).name)),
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
