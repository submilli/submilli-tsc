//! A property written through a value that holds instances of several
//! classes, or a class's instance beside other values (INT-065, D-443):
//! `u.x = v` of an `A | B` that declare `x` apart, `r.kind = "ok"` of an
//! `E | { kind: string }`.
//!
//! JavaScript writes the property of whatever object the value is. Each
//! class's instances are told apart by `instanceof` of the class, as their
//! reads are (`dispatch`'s `Reading::Class`): after `member_writes` held
//! the receiver (`#object_n`) and the value (`#assigned_n`), a chain of
//! `if (#object_n instanceof A) { … } else { … }` whose blocks each write
//! the property on the held receiver viewed as the group's values (a
//! `Cast` with no check: the test proved it; the objects of no class, by
//! name, the last group, untested):
//!
//! ```text
//! if (#object_n instanceof A) { (#object_n as A).x = #assigned_n }
//! else { (#object_n as B).x = #assigned_n }
//! ```
//!
//! The groups and their order are the read's (`dispatch`'s
//! `member_groups`: a subclass's before its bases', each class's before
//! the objects of no class), so a compound write's read and its write
//! take the same route. A receiver a class's route views as one class's
//! instance (every value of it an instance of the class that declares the
//! property, `classes`' `view_class_receiver`, or of one class that every
//! value's class extends, `common_declaring_class`) is that route's.

use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{Ident, Span, StmtId, Type};

use super::classes::{ClassMember, ClassMemberKind, ClassReceiver, Holding};
use super::dispatch::{Group, Reading, Temporary, Use};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SyntaxKind};

/// The groups of a write that the value's class decides
/// ([`Lowerer::class_write`]).
pub(super) struct ClassWrite<'l> {
    /// The written property's name, at the target's name.
    name: Ident,
    /// The groups of the receiver's values, in the order of their tests:
    /// each class's instances, and the objects of no class last.
    groups: Vec<Group<'l>>,
}

impl<'l> Lowerer<'l, '_> {
    /// The write of the property access or the element access by a
    /// literal key `node` (the target of an assignment) where its
    /// receiver's value decides it: the receiver may hold instances of
    /// several classes, or of a class beside other objects, that no one
    /// class's view reads, and the property is a class's field (a field,
    /// a parameter property, an accessor's property). `None` for any other
    /// target, whose store is `elements`'.
    pub(super) fn class_write(&mut self, node: Node) -> Step<Option<ClassWrite<'l>>> {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            return Ok(None);
        }
        let Some(symbol) = self.expression_facts(node).and_then(|facts| facts.symbol) else {
            return Ok(None);
        };
        let Some(member) = self.class_member(symbol) else {
            return Ok(None);
        };
        if !matches!(member.kind, ClassMemberKind::Field(..)) {
            return Ok(None);
        }
        let left = node.expression(ast);
        if self.is_class_instance(left, member.owner) {
            return Ok(None);
        }
        // (Each a view the store's route takes again, `elements`'
        // `view_member_receiver`.)
        if !matches!(
            self.view_class_receiver(left, symbol, member.owner)?,
            ClassReceiver::Other
        ) || self.common_declaring_class(node, left, member)?.is_some()
        {
            return Ok(None);
        }
        if !matches!(
            self.may_hold_class_instance(left),
            Holding::Classes | Holding::Mixed
        ) {
            return Ok(None);
        }
        let name = match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression => self.ident(node.name(ast))?,
            _ => match self.member_key(node)? {
                Some((name, _)) => name,
                None => return Ok(None),
            },
        };
        let Some(groups) = self.member_groups(left, &name.name, Use::Read) else {
            return Ok(None);
        };
        // A class whose instances hold it as a method: an own property over
        // the prototype's method written (CD-022, INT-070), refused as of
        // one class's instance (`classes`' `refuse_class_method_write`).
        if let Some(owner) = groups.iter().find_map(|group| match group.reading {
            Reading::Class(ClassMember {
                owner,
                kind: ClassMemberKind::Method(..),
                ..
            }) => Some(owner),
            _ => None,
        }) {
            let construct = format!(
                "the method `{}` of the class `{}` written",
                name.name, owner.name
            );
            return Err(self.refuse(node, &construct));
        }
        let written = |group: &Group<'l>| match group.reading {
            Reading::Class(ClassMember {
                kind: ClassMemberKind::Field(..),
                ..
            }) => group.class.is_some(),
            Reading::Field => group.class.is_none(),
            _ => false,
        };
        if groups.len() < 2
            || !groups.iter().any(|group| group.class.is_some())
            || !groups.iter().all(written)
        {
            return Ok(None);
        }
        Ok(Some(ClassWrite { name, groups }))
    }

    /// The write `write` of the value held in `assigned` to the target
    /// `target`, whose receiver `member_writes` holds: the chain of the
    /// module documentation, after `stmts`, at the current level.
    pub(super) fn write_by_class(
        &mut self,
        target: Node,
        write: &ClassWrite<'l>,
        assigned: &Temporary,
        span: Span,
        stmts: &mut Vec<StmtId>,
    ) -> Step<()> {
        let left = super::expressions::skip_parentheses(self.ast, target.expression(self.ast));
        // A defence: `member_writes` holds the receiver of every target it
        // writes.
        let Some(receiver) = self.held_operand(left) else {
            return Err(self.refuse_kind(target));
        };
        let statement =
            self.class_write_chain(target, write, &write.groups, &receiver, assigned, span)?;
        stmts.push(statement);
        Ok(())
    }

    /// The chain of the writes of `groups`, at the current level: the
    /// first group's write where its test holds, the rest's otherwise; the
    /// last group's untested.
    fn class_write_chain(
        &mut self,
        target: Node,
        write: &ClassWrite<'l>,
        groups: &[Group<'l>],
        receiver: &Temporary,
        assigned: &Temporary,
        span: Span,
    ) -> Step<StmtId> {
        let Some((first, rest)) = groups.split_first() else {
            // A defence: a class's write has two groups at least.
            return Err(self.refuse_kind(target));
        };
        if rest.is_empty() {
            return self.class_group_write(target, write, first, receiver, assigned, span);
        }
        // A defence: every group but the last is a class's (the objects of
        // no class are last, `in_test_order`).
        if first.class.is_none() {
            return Err(self.refuse_kind(target));
        }
        self.enter(target)?;
        let built = self
            .instance_test(target, receiver, first)
            .and_then(|condition| {
                let then_block = self.class_write_block(target, span, |lowerer| {
                    lowerer.class_group_write(target, write, first, receiver, assigned, span)
                })?;
                let else_block = self.class_write_block(target, span, |lowerer| {
                    lowerer.class_write_chain(target, write, rest, receiver, assigned, span)
                })?;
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

    /// The block of the one statement `write` builds, at the current
    /// level, the statement a level below it.
    fn class_write_block(
        &mut self,
        target: Node,
        span: Span,
        write: impl FnOnce(&mut Self) -> Step<StmtId>,
    ) -> Step<StmtId> {
        self.enter(target)?;
        let written = write(self);
        self.leave();
        self.push_stmt(TypedStmtKind::Block(vec![written?]), span)
    }

    /// The write of the held value to the property on the held receiver
    /// viewed as `group`'s values, at the current level: `AssignField`,
    /// its receiver's view and its value a level below it, the view's read
    /// of the receiver two.
    fn class_group_write(
        &mut self,
        target: Node,
        write: &ClassWrite<'l>,
        group: &Group<'l>,
        receiver: &Temporary,
        assigned: &Temporary,
        span: Span,
    ) -> Step<StmtId> {
        let view = self.class_group_view(target, group)?;
        // What one class's instance refuses of the write (a property only a
        // getter declares, `classes`), refused so of its group.
        self.refuse_undeclared_class_write(target, &view, &write.name.name)?;
        match (group.class, &view) {
            (Some(class), _) => {
                self.externals
                    .class_fields
                    .insert((class.mangled_name.clone(), write.name.name.clone()));
            }
            (None, view) => {
                self.externals.fields.insert(write.name.name.clone());
                self.note_interface_field(view, &write.name);
            }
        }
        self.enter(target)?;
        let built = self.enter(target).and_then(|()| {
            let read = self.read_temporary(span, receiver);
            self.leave();
            let read = read?;
            let viewed = self.push_expr(
                TypedExprKind::Cast {
                    value: read,
                    target_ty: view.clone(),
                    check: None,
                },
                span,
                view,
            )?;
            let value = self.read_temporary(span, assigned)?;
            Ok((viewed, value))
        });
        self.leave();
        let (viewed, value) = built?;
        self.push_stmt(
            TypedStmtKind::AssignField {
                receiver: viewed,
                name: write.name.clone(),
                value,
            },
            span,
        )
    }
}
