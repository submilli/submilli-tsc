//! Elements of a class's instance and of a class by a key of several names
//! (INT-066): `c[k]` of a `k: "x" | "y"`, `C[k]` of a `k: "s" | "t"`.
//!
//! JavaScript reads the property of the key's name. So the receiver (an
//! instance's; a class is named, with no value) is held, then the key, and
//! the key's name is tested, each branch the read of the member it names as
//! its property access reads it (`classes`: a field or an accessor's
//! property by `FieldAccess`, a static field's global, a static accessor's
//! getter), on the held receiver:
//!
//! ```text
//! Sequence { const #member_n = c; const #key_n = k; } #key_n === "x" ? <c.x> : <c.y>
//! ```
//!
//! The key's type holds the names, so its last name is read untested. A
//! write tests the name the same way, after `member_writes` held the
//! receiver, the key and the value: `if (#key_n === "x") { <store of x> }
//! else { <store of y> }`, each block the store an `=` of that member
//! writes, as `keyed`'s chain of a key that names a member writes
//! (`write_by_key_name`). A method among the names is a method read as a
//! value (D-433, owner EXT-001), refused by the member's route, or
//! written, the instance's own property over the prototype's method
//! (CD-022 (2)), as by its name.

use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Ident, Span, StmtId, Type};

use super::classes::ClassMember;
use super::dispatch::{KEY_TEMPORARY, MEMBER_TEMPORARY, Temporary};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SymbolId, TypeData, TypeFlags, TypeId};

/// A member a name of a key of several names names.
struct KeyMember<'l> {
    /// Its name, at the key's span.
    name: Ident,
    member: ClassMember<'l>,
    /// The checker's symbol of the receiver's property.
    property: SymbolId,
    /// The type of its read.
    ty: Type,
}

/// The members a key of several names of a class's element names
/// ([`Lowerer::class_key_names`]).
pub(super) struct ClassKeyNames<'l> {
    /// Each name's member, in the key's order.
    members: Vec<KeyMember<'l>>,
    /// Whether the receiver is the class itself (its statics), named with
    /// no value.
    of_class: bool,
}

impl<'l> Lowerer<'l, '_> {
    /// The members the key of the element access `node` names, where the
    /// receiver is a class's instance or a class named, and the key's type
    /// (the checker's) is a union of string and number literals, each the
    /// name of a member of the class or of a class it extends. `None` for
    /// any other element (a key of one name is the member route's,
    /// `classes`).
    pub(super) fn class_key_names(&mut self, node: Node) -> Step<Option<ClassKeyNames<'l>>> {
        let ast = self.ast;
        let left = super::expressions::skip_parentheses(ast, node.expression(ast));
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let (Some(receiver_ty), Some(key_ty)) = (
            self.expression_facts(left).map(|facts| facts.ty),
            self.expression_facts(key).map(|facts| facts.ty),
        ) else {
            return Ok(None);
        };
        let Some(names) = self.names_of_key(left, key_ty) else {
            return Ok(None);
        };
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        let key_span = self.span(key)?;
        let mut members = Vec::with_capacity(names.len());
        let mut of_class = None;
        for name in names {
            let property = self
                .checker
                .get_property_of_type_exported(apparent, &crate::sources::port_text(&name));
            if property.is_nil() {
                return Ok(None);
            }
            let Some(member) = self.class_member_at(node, left, property)? else {
                return Ok(None);
            };
            // One receiver: the class's instance, or the class.
            let is_static = member.is_static();
            if *of_class.get_or_insert(is_static) != is_static {
                return Ok(None);
            }
            let read = self.checker.get_type_of_symbol(property);
            let ty = self.lower_type_at(read, node)?;
            let name = Ident {
                name,
                span: key_span,
            };
            members.push(KeyMember {
                name,
                member,
                property,
                ty,
            });
        }
        Ok(Some(ClassKeyNames {
            members,
            of_class: of_class.unwrap_or(false),
        }))
    }

    /// The names a key of the type `key_ty` of an element of `left` holds,
    /// where that is a union of string and number literals (or, of a class
    /// `left` names, a type parameter bounded by literals); `None` for any
    /// other key.
    fn names_of_key(&mut self, left: Node, key_ty: TypeId) -> Option<Vec<String>> {
        // A key of a type parameter of the class itself (`C[k]`, `k: K`,
        // `K extends "x" | "y"`): its statics are globals, read by the
        // names of the key's bound, each value of the key one of them
        // (an instance's is read by the key's name, `generic_classes`).
        // (A bound of one name too: the member route reads no key of a
        // type parameter.)
        let generic_static =
            self.checker.is_generic_index_type(key_ty) && self.is_class_constructor(left);
        let key_ty = if generic_static {
            self.checker.get_base_constraint_of_type(key_ty)
        } else {
            key_ty
        };
        // A circular bound (`K extends K`, the pin's TS2313) has no base
        // constraint: no names.
        if key_ty.is_nil() {
            return None;
        }
        // Each a string's or a number's literal, named as the checker
        // names a property by it (`getPropertyNameFromType`: a number by
        // its canonical text, which JavaScript's ToPropertyKey gives).
        let parts = match &self.checker.ty(key_ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ if generic_static => vec![key_ty],
            _ => return None,
        };
        let mut names = Vec::with_capacity(parts.len());
        for part in parts {
            let literal = self
                .checker
                .ty(part)
                .flags
                .intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL);
            if !literal {
                return None;
            }
            names.push(crate::sources::literal_text(
                &self.checker.get_property_name_from_type_exported(part),
            ));
        }
        Some(names)
    }

    /// The checker's properties of the class that the element access `node`
    /// names (`C[k]`) that a key of several names names; none of any other
    /// element, nor by a key of a type parameter (one whose bound names a
    /// `private` static is the pin's TS2536).
    pub(super) fn static_key_properties(&mut self, node: Node) -> Vec<SymbolId> {
        let ast = self.ast;
        let left = super::expressions::skip_parentheses(ast, node.expression(ast));
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        if !self.is_class_constructor(left) {
            return Vec::new();
        }
        let (Some(receiver_ty), Some(key_ty)) = (
            self.expression_facts(left).map(|facts| facts.ty),
            self.expression_facts(key).map(|facts| facts.ty),
        ) else {
            return Vec::new();
        };
        if self.checker.is_generic_index_type(key_ty) {
            return Vec::new();
        }
        let names = self.names_of_key(left, key_ty).unwrap_or_default();
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        names
            .iter()
            .map(|name| {
                self.checker
                    .get_property_of_type_exported(apparent, &crate::sources::port_text(name))
            })
            .filter(|property| property.is_some())
            .collect()
    }

    /// The read `node` of an element by the key of several names `names`,
    /// of the type `ty` (`None`: the checker's type of the read): the
    /// `Sequence` of the module documentation, its statements a level below
    /// it and their values two.
    pub(super) fn lower_class_key_read(
        &mut self,
        node: Node,
        names: &ClassKeyNames<'l>,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        let ty = match ty {
            Some(ty) => ty,
            None if names.of_class => self.static_key_read_type(node)?,
            None => self.access_type(node, None)?,
        };
        self.enter(node)?;
        let mark = self.held_operands.len();
        let built = self.class_key_read_in(node, names, &ty, span);
        self.held_operands.truncate(mark);
        self.leave();
        let (stmts, result) = built?;
        Ok((TypedExprKind::Sequence { stmts, result }, ty))
    }

    /// The type of the read `node` of a class's statics by a key: the
    /// checker's, or, where it is the indexed access of the class's value
    /// by a key of a type parameter (`(typeof C)[K]`, of the class's value,
    /// which no type of the tree is), its base constraint (the union of
    /// the statics' types the key's bound names), by which TypeScript
    /// relates the read (`getBaseConstraintOfType`).
    fn static_key_read_type(&mut self, node: Node) -> Step<Type> {
        let Some(read) = self.expression_facts(node).map(|facts| facts.ty) else {
            return self.access_type(node, None);
        };
        if !self
            .checker
            .ty(read)
            .flags
            .intersects(TypeFlags::INDEXED_ACCESS)
        {
            return self.access_type(node, None);
        }
        let constraint = self.checker.get_base_constraint_of_type(read);
        // A defence: the read's key is bounded by the statics' names
        // (`class_key_names`), so the read has their types' constraint.
        if constraint.is_nil() {
            return self.access_type(node, None);
        }
        self.lower_type_at(constraint, node)
    }

    /// The statements and the value of [`Self::lower_class_key_read`], at
    /// the statements' level.
    fn class_key_read_in(
        &mut self,
        node: Node,
        names: &ClassKeyNames<'l>,
        ty: &Type,
        span: Span,
    ) -> Step<(Vec<StmtId>, ExprId)> {
        let ast = self.ast;
        let left = super::expressions::skip_parentheses(ast, node.expression(ast));
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let mut stmts = Vec::with_capacity(2);
        if !names.of_class {
            self.hold_operand(left, MEMBER_TEMPORARY, &mut stmts)?;
        }
        // The key by its name (a number's by ToString, `elements`'
        // `lower_property_key`), which every later lowering of it reads.
        let value = self.lower_property_key(key)?;
        let held_key =
            self.declare_temporary(KEY_TEMPORARY, value, Type::String, span, &mut stmts)?;
        self.held_operands.push((key, held_key.clone()));
        let result = self.class_key_chain(node, &names.members, &held_key, ty, span)?;
        Ok((stmts, result))
    }

    /// The chain of the tests of the held key's name over `members`, at
    /// the current level: `#key_n === "<name>" ? <its read> : <the rest>`,
    /// the last name read untested. Each test two levels of the tree
    /// deeper than the one before (`enter`).
    fn class_key_chain(
        &mut self,
        node: Node,
        members: &[KeyMember<'l>],
        key: &Temporary,
        ty: &Type,
        span: Span,
    ) -> Step<ExprId> {
        let Some((first, rest)) = members.split_first() else {
            return Err(self.refuse_kind(node));
        };
        if rest.is_empty() {
            return self.class_key_member_read(node, first, span);
        }
        self.enter(node)?;
        let built = self
            .key_test(node, span, key, &first.name.name)
            .and_then(|cond| {
                let then_ = self.class_key_member_read(node, first, span)?;
                let else_ = self.class_key_chain(node, rest, key, ty, span)?;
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

    /// The read of the member `member` that a name of the key names, at the
    /// current level, as its property access reads it, on the held
    /// receiver (viewed as the member's class where it is no one class's
    /// instance, `classes`' `view_class_receiver`: each branch its own
    /// view).
    fn class_key_member_read(
        &mut self,
        node: Node,
        member: &KeyMember<'l>,
        span: Span,
    ) -> Step<ExprId> {
        let left = node.expression(self.ast);
        self.view_member_receiver(node, member.property)?;
        let (kind, ty) = self.lower_class_member_read_named(
            node,
            left,
            member.name.clone(),
            member.member,
            Some(member.ty.clone()),
        )?;
        self.push_expr(kind, span, ty)
    }

    /// The write of the value held in `assigned` to the element `target`
    /// by the key of several names `names`, after `stmts` at the current
    /// level (`member_writes` held the receiver and the key): the chain of
    /// the module documentation, each block the store an `=` of its member
    /// writes.
    pub(super) fn write_by_class_key(
        &mut self,
        target: Node,
        names: &ClassKeyNames<'l>,
        assigned: &Temporary,
        span: Span,
        stmts: &mut Vec<StmtId>,
    ) -> Step<()> {
        let ast = self.ast;
        let key = super::expressions::skip_parentheses(ast, target.argument_expression(ast));
        // A defence: `member_writes` holds a key that is no literal.
        if self.held_operand(key).is_none() {
            return Err(self.refuse_kind(target));
        }
        // (By its name: a number's by ToString.)
        let value = self.lower_property_key(key)?;
        let held_key = Temporary {
            name: self.key_temporary(span),
            ty: Type::String,
        };
        stmts.push(self.push_stmt(
            TypedStmtKind::Const {
                name: held_key.name.clone(),
                ty: Type::String,
                value,
                doc: None,
            },
            span,
        )?);
        let chain =
            self.class_key_write_chain(target, &names.members, &held_key, assigned, span)?;
        stmts.push(chain);
        Ok(())
    }

    /// The chain of [`Self::write_by_class_key`] over `members` as a
    /// statement at the current level: `if (#key_n === "<name>") { <its
    /// store> } else { <the rest> }`, its test and blocks a level below it
    /// and their stores two; the last name's store untested.
    fn class_key_write_chain(
        &mut self,
        target: Node,
        members: &[KeyMember<'l>],
        key: &Temporary,
        assigned: &Temporary,
        span: Span,
    ) -> Step<StmtId> {
        let Some((first, rest)) = members.split_first() else {
            return Err(self.refuse_kind(target));
        };
        if rest.is_empty() {
            return self.class_key_member_write(target, first, assigned, span);
        }
        self.enter(target)?;
        let built = self
            .key_test(target, span, key, &first.name.name)
            .and_then(|condition| {
                let then_block = self.class_key_block(
                    target,
                    |lowerer| lowerer.class_key_member_write(target, first, assigned, span),
                    span,
                )?;
                let else_block = self.class_key_block(
                    target,
                    |lowerer| lowerer.class_key_write_chain(target, rest, key, assigned, span),
                    span,
                )?;
                Ok((condition, then_block, else_block))
            });
        self.leave();
        let (condition, then_block, else_block) = built?;
        self.push_stmt(
            TypedStmtKind::If {
                condition,
                then_block,
                else_block: Some(else_block),
            },
            span,
        )
    }

    /// The block of the one statement `write` builds, at the current level,
    /// the statement a level below it.
    fn class_key_block(
        &mut self,
        target: Node,
        write: impl FnOnce(&mut Self) -> Step<StmtId>,
        span: Span,
    ) -> Step<StmtId> {
        self.enter(target)?;
        let written = write(self);
        self.leave();
        self.push_stmt(TypedStmtKind::Block(vec![written?]), span)
    }

    /// The store of the held value to the member a name of the key names,
    /// at the current level: a field's `AssignField` on the held receiver
    /// (its receiver and value a level below it), a static field's
    /// `AssignGlobal`, a static accessor's setter's call.
    fn class_key_member_write(
        &mut self,
        target: Node,
        key_member: &KeyMember<'l>,
        assigned: &Temporary,
        span: Span,
    ) -> Step<StmtId> {
        let ast = self.ast;
        let name = &key_member.name;
        if let Some(written) = self.static_member_written(target, key_member.member, name)? {
            return self.write_static(target, written, assigned, span);
        }
        self.view_member_receiver(target, key_member.property)?;
        let (receiver, receiver_ty) = self.lower_receiver(target.expression(ast))?;
        self.refuse_undeclared_class_write(target, &receiver_ty, &name.name)?;
        self.note_class_field(&receiver_ty, &name.name);
        self.enter(target)?;
        let value = self.read_temporary(span, assigned);
        self.leave();
        self.push_stmt(
            TypedStmtKind::AssignField {
                private_name: None,
                receiver,
                name: name.clone(),
                value: value?,
            },
            span,
        )
    }
}
