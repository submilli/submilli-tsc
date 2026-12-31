//! Members of a name of the global scope by a key of several names
//! (I-270): `Number[k]` of a `k: "isInteger" | "isFinite"`, `Math[k]` of a
//! `k: "abs" | "max"`, `typeof console[k]` of a `k: "log" | "error"`.
//!
//! JavaScript reads the property of the key's name. A name of the global
//! scope (a namespace, a built-in value of an interface of static
//! dispatch) has no value of its own to read the member off, only the
//! effects of the operands around it (`function_values`' `named_receiver`):
//! so they run, then the key is held by its name, and the name tested,
//! each branch the read of the member it names as that member's property
//! access reads it (a function or an intrinsic as a value, a static method
//! as its function, a value as its global, a constant of the built-in's
//! interface by the interface), at its own type:
//!
//! ```text
//! Sequence { const #key_n = k; } #key_n === "isInteger" ? <Number.isInteger> : <Number.isFinite>
//! ```
//!
//! The key's type holds the names, so its last name is read untested. A
//! member of a built-in's value by such a key (`typeof m[k]` of a `Map`) is
//! `keyed`'s chain over the held receiver; this module owns the members of
//! a name, which nothing holds. A class of the script below a built-in's
//! constructor (`this[k]`, `Day[k]`) is such a name too: a static of its own
//! or of a class between them is read as a class's (`class_keys`).

use submilli_front_end::narrowing::{BindingId, ReferencePath};
use submilli_front_end::typed_ast::{Intrinsic, TypedExprKind};
use submilli_front_end::{ExprId, Ident, MemberKey, Span, Type, ValueKind, ValueSymbol};

use super::declared::{InterfaceMember, MemberKind};
use super::dispatch::{KEY_TEMPORARY, Temporary};
use super::members::PropertyRead;
use super::script::{Lowerer, Step};
use crate::prelude::{Node, TypeData, TypeFlags};

/// How a member of a name of the global scope is read as a value.
#[derive(Clone, Copy)]
enum NamedRead<'l> {
    /// A function of a namespace or of the global scope: its reference.
    Function(&'l ValueSymbol),
    /// An intrinsic: the tree's function that calls it.
    Intrinsic(Intrinsic),
    /// A method of an interface of static dispatch read off the built-in
    /// itself (`Number.isInteger`): its function.
    StaticMethod(&'l submilli_front_end::TypeSymbol),
    /// A value of the global scope (`Math.PI`): its global.
    Value(&'l ValueSymbol),
    /// A constant of an interface of static dispatch
    /// (`Number.MAX_SAFE_INTEGER`), named by the interface off the
    /// built-in's name (a name with no operands around it).
    Constant(&'l submilli_front_end::TypeSymbol),
    /// A static that a class of the script declares, of a receiver whose
    /// other statics are a built-in's constructor's (`this[k]` of a `k:
    /// "from" | "mine"`, or of a name a class below redeclares, I-1584).
    ClassStatic(super::classes::ClassMember<'l>),
}

/// A member a name of a key of several names names.
struct NamedKeyMember<'l> {
    /// Its name, at the key's span.
    name: Ident,
    read: NamedRead<'l>,
    /// The type of its read (TypeScript's indexed access of the name by
    /// the name's literal).
    ty: Type,
}

impl<'l> Lowerer<'l, '_> {
    /// The receiver `left` of a member by a key of several names, where it
    /// names the global scope, or the class a static member runs on, whose
    /// statics are a built-in's constructor's (`this[k]`, `host_statics`).
    fn receiver_of_names(&mut self, left: Node) -> Option<super::function_values::NamedReceiver> {
        match self.named_receiver(left) {
            None if self.is_host_receiver(left) => {
                Some(super::function_values::NamedReceiver::plain())
            }
            named => named,
        }
    }

    /// The members the key of the element access `node` names, where the
    /// receiver names the global scope ([`Self::named_receiver`]) and the
    /// key's type (or its bound's) is a union of string literals (or, of a
    /// type parameter's key, one), each the
    /// name of a function, an intrinsic, a value, a static method or a
    /// constant of it; `None`
    /// for any other element, which its route reads or refuses. Linear in
    /// the key's names.
    fn named_key_members(&mut self, node: Node) -> Step<Option<Vec<NamedKeyMember<'l>>>> {
        let ast = self.ast;
        let left = node.expression(ast);
        let Some(named) = self.receiver_of_names(left) else {
            return Ok(None);
        };
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let (Some(receiver_ty), Some(key_ty)) = (
            self.expression_facts(super::expressions::skip_parentheses(ast, left))
                .map(|facts| facts.ty),
            self.expression_facts(key).map(|facts| facts.ty),
        ) else {
            return Ok(None);
        };
        let generic = self.checker.is_generic_index_type(key_ty);
        let key_ty = if generic {
            self.checker.get_base_constraint_of_type(key_ty)
        } else {
            key_ty
        };
        if key_ty.is_nil() {
            return Ok(None);
        }
        let parts = match &self.checker.ty(key_ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            // A type parameter's key of one name (`Number[k]` of a `K
            // extends "EPSILON"`, I-407), which no route of a key of one
            // literal type reads (the access has no property the checker
            // resolved): its one member, read untested.
            _ if generic => vec![key_ty],
            _ => return Ok(None),
        };
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        let span = self.span(key)?;
        let mut members = Vec::with_capacity(parts.len());
        for part in parts {
            if !self
                .checker
                .ty(part)
                .flags
                .intersects(TypeFlags::STRING_LITERAL)
            {
                return Ok(None);
            }
            let name = crate::sources::literal_text(
                &self.checker.get_property_name_from_type_exported(part),
            );
            let property = self
                .checker
                .get_property_of_type_exported(apparent, &crate::sources::port_text(&name));
            if property.is_nil() {
                // The pin's error at the key (TS2551 of a name of no
                // member) covers the read (INT-026; review round 1).
                let node_span = self.span(node)?;
                if self.covering().is_within(node_span) {
                    return Err(super::script::Stop::Covered);
                }
                return Ok(None);
            }
            let read = if let Some(intrinsic) = self.intrinsic(property) {
                NamedRead::Intrinsic(intrinsic)
            } else if let Some(value) = self.declared_value(property) {
                match value.kind {
                    ValueKind::Function { .. } => NamedRead::Function(value),
                    ValueKind::Let { .. } | ValueKind::Const { .. } => NamedRead::Value(value),
                }
            } else if self.is_host_receiver(left)
                && let Some(member) = self.class_member_at(node, left, property)?
                && member.is_static()
            {
                NamedRead::ClassStatic(member)
            } else {
                match self.member_of_one_interface(left, property) {
                    Ok(Some(InterfaceMember {
                        owner,
                        kind: MemberKind::Method(MemberKey::Named(_), _),
                    })) if super::function_values::is_static_method(owner, &name)
                        && !self.redeclares_host_static(left, &name) =>
                    {
                        NamedRead::StaticMethod(owner)
                    }
                    Ok(Some(InterfaceMember {
                        owner,
                        kind: MemberKind::Property(_),
                    })) if PropertyRead::of(owner) == Some(PropertyRead::Constant)
                        && named.name.is_some() =>
                    {
                        NamedRead::Constant(owner)
                    }
                    _ => return Ok(None),
                }
            };
            let ty = self.indexed_type(node, receiver_ty, part)?;
            members.push(NamedKeyMember {
                name: Ident { name, span },
                read,
                ty,
            });
        }
        Ok(Some(members))
    }

    /// The read `node` of a member of a name of the global scope by a key
    /// of several names (see the module documentation); `None` where the
    /// element is no such read. A read the flow walk narrowed is held and
    /// narrowed in turn (`narrow_held`), as a class's by such a key is.
    pub(super) fn lower_named_key_access(
        &mut self,
        node: Node,
    ) -> Step<Option<(TypedExprKind, Type)>> {
        let Some(members) = self.named_key_members(node)? else {
            return Ok(None);
        };
        let read = match self.access_narrowing(node)? {
            Some((declared, narrowed)) => {
                let path = self.named_key_path(node, &members);
                self.narrow_held(node, declared, narrowed, path, |lowerer, ty| {
                    lowerer.named_key_read(node, &members, ty)
                })?
            }
            None => self.named_key_read(node, &members, None)?,
        };
        Ok(Some(read))
    }

    /// The path of the read `node` of `members` where a value is one of
    /// them, which other code may write: a name of the global scope has no
    /// binding, so its root is that value's, then the key's step. `None`
    /// where every member is a constant or a function.
    fn named_key_path(
        &mut self,
        node: Node,
        members: &[NamedKeyMember<'l>],
    ) -> Option<ReferencePath> {
        let value = members.iter().find_map(|member| match member.read {
            NamedRead::Value(value) if matches!(value.kind, ValueKind::Let { .. }) => Some(value),
            _ => None,
        })?;
        let step = self.key_element(node.argument_expression(self.ast))?;
        Some(ReferencePath {
            root: BindingId::Global(value.mangled_name.clone()),
            chain: vec![step],
        })
    }

    /// [`Self::lower_named_key_access`]'s read of `members`, of the type
    /// `ty` (`None`: the checker's): the operands around the name for their
    /// effects, then the `Sequence`.
    fn named_key_read(
        &mut self,
        node: Node,
        members: &[NamedKeyMember<'l>],
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let left = node.expression(self.ast);
        // A defence: the members are of a named receiver.
        let Some(named) = self.receiver_of_names(left) else {
            return Err(self.refuse_kind(node));
        };
        // (A type parameter's key of one name: the read is of its member's
        // type, the access's base constraint, as `keyed` reads such a key's
        // member at it, I-442; TypeScript's `NumberConstructor[K]` is no
        // type the constant's value has in the tree.)
        let ty = match (ty, members) {
            (None, [only]) => only.ty.clone(),
            (ty, _) => self.access_type(node, ty)?,
        };
        self.after_host_class(node, left, |lowerer| {
            lowerer.after_receiver_effects(node, &named.effects, |lowerer| {
                lowerer.named_key_sequence(node, members, &ty)
            })
        })
    }

    /// The `Sequence` of the module documentation, its statement a level
    /// below it and the key two.
    fn named_key_sequence(
        &mut self,
        node: Node,
        members: &[NamedKeyMember<'l>],
        ty: &Type,
    ) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.named_key_sequence_in(node, members, ty, span);
        self.leave();
        let (stmts, result) = built?;
        Ok((TypedExprKind::Sequence { stmts, result }, ty.clone()))
    }

    /// The statement and the value of [`Self::named_key_sequence`], at the
    /// statement's level.
    fn named_key_sequence_in(
        &mut self,
        node: Node,
        members: &[NamedKeyMember<'l>],
        ty: &Type,
        span: Span,
    ) -> Step<(Vec<submilli_front_end::StmtId>, ExprId)> {
        let key =
            super::expressions::skip_parentheses(self.ast, node.argument_expression(self.ast));
        let mut stmts = Vec::with_capacity(1);
        let value = self.lower_property_key(key)?;
        let held_key =
            self.declare_temporary(KEY_TEMPORARY, value, Type::String, span, &mut stmts)?;
        let result = self.named_key_chain(node, members, &held_key, ty, span)?;
        Ok((stmts, result))
    }

    /// The chain of the tests of the held key's name over `members`, at the
    /// current level: `#key_n === "<name>" ? <its read> : <the rest>`, the
    /// last name read untested. Each test two levels of the tree deeper
    /// than the one before (`enter`): one call a name.
    fn named_key_chain(
        &mut self,
        node: Node,
        members: &[NamedKeyMember<'l>],
        key: &Temporary,
        ty: &Type,
        span: Span,
    ) -> Step<ExprId> {
        let Some((first, rest)) = members.split_first() else {
            return Err(self.refuse_kind(node));
        };
        if rest.is_empty() {
            return self.named_key_member_read(node, first, span);
        }
        self.enter(node)?;
        let built = self
            .key_test(node, span, key, &first.name.name)
            .and_then(|cond| {
                let then_ = self.named_key_member_read(node, first, span)?;
                let else_ = self.named_key_chain(node, rest, key, ty, span)?;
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

    /// The read of the member `member`, at the current level, of its own
    /// type, as its property access reads it.
    fn named_key_member_read(
        &mut self,
        node: Node,
        member: &NamedKeyMember<'l>,
        span: Span,
    ) -> Step<ExprId> {
        let name = member.name.clone();
        let declared = Some(member.ty.clone());
        let (kind, ty) = match member.read {
            NamedRead::Function(value) => {
                self.lower_function_value_at(node, name, value, declared)?
            }
            NamedRead::Intrinsic(intrinsic) => {
                self.intrinsic_value_at(node, name, intrinsic, declared)?
            }
            NamedRead::StaticMethod(owner) => {
                let left = node.expression(self.ast);
                self.note_host_static_use(node, left, (owner, &name.name))?;
                self.lower_static_method_value_at(node, owner, name, declared)?
            }
            NamedRead::Value(value) => self.global_reference(value, name, member.ty.clone())?,
            NamedRead::ClassStatic(found) => {
                let left = node.expression(self.ast);
                self.lower_class_member_read_named(node, left, name, found, declared)?
            }
            NamedRead::Constant(owner) => {
                self.named_constant_read(node, owner, name, member.ty.clone())?
            }
        };
        self.push_expr(kind, span, ty)
    }

    /// The read `node` of the constant `name` of the interface `owner` of
    /// static dispatch, off the built-in's name its receiver names after
    /// the operands of commas, whose effects the caller ran
    /// ([`Self::after_receiver_effects`]): `InterfacePropertyAccess` of
    /// the name, a level below the read, which has no effect, of the type
    /// `ty` (`Number.EPSILON` of a `(g(), Number)["EPSILON"]`, I-407).
    pub(super) fn named_constant_read(
        &mut self,
        node: Node,
        owner: &submilli_front_end::TypeSymbol,
        name: Ident,
        ty: Type,
    ) -> Step<(TypedExprKind, Type)> {
        let left = node.expression(self.ast);
        // A defence: the receiver names the built-in.
        let Some(built_in) = self.named_receiver(left).and_then(|named| named.name) else {
            return Err(self.refuse_kind(node));
        };
        self.enter(node)?;
        let receiver = self.lower_expression(built_in);
        self.leave();
        let (receiver, _) = receiver?;
        let ty = super::members::declared_where_generic(owner, &name.name, ty);
        let Some(kind) = self.interface_property_of(receiver, owner, name) else {
            return Err(self.refuse_kind(node));
        };
        Ok((kind, ty))
    }
}
