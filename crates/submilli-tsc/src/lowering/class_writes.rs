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
use crate::prelude::{Node, SyntaxKind, TypeFlags};

/// The groups of a write that the value's class decides
/// ([`Lowerer::class_write`]).
pub(super) struct ClassWrite<'l> {
    /// The written property's name, at the target's name.
    name: Ident,
    /// The groups of the receiver's values, in the order of their tests:
    /// each class's instances, and the objects of no class last.
    groups: Vec<Group<'l>>,
}

impl ClassWrite<'_> {
    /// The written property's name.
    pub(super) fn name(&self) -> &str {
        &self.name.name
    }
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
        // A member of a `this` narrowed to no subclass that its class does
        // not declare (`narrowed_this`, I-377): its groups.
        if let Some(write) = self.narrowed_this_write(node)? {
            return Ok(Some(write));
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
        if self.writes_narrowed_arrays(node, symbol)? {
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
        if !is_class_write(&groups) || self.is_through_bound(left, &groups) {
            return Ok(None);
        }
        Ok(Some(ClassWrite { name, groups }))
    }

    /// Whether a value of `groups`, of the receiver `left`, is read through the
    /// bound of a generic form of its type (`Box<string> | (T & {})`, `Box<string>
    /// | Required<T>` of an interface that extends a class): a read alone is
    /// (I-598). The write is a union's, which row `union-member-write` rejects.
    fn is_through_bound(&mut self, left: Node, groups: &[Group<'l>]) -> bool {
        let members = self
            .expression_facts(left)
            .map(|facts| facts.ty)
            .map(|ty| self.union_members(ty))
            .unwrap_or_default();
        // (A type parameter's own bound is viewed as such, `class_group_write`.)
        let mut bounds = Vec::new();
        for member in &members {
            let flags = self.checker.ty(*member).flags;
            if flags.intersects(TypeFlags::TYPE_PARAMETER) {
                bounds.push(self.checker.get_base_constraint_of_type(*member));
            }
        }
        groups.iter().flat_map(|group| &group.types).any(|ty| {
            self.is_read_through_bound(*ty)
                || !members.contains(ty)
                    && (self.is_interface_of_class(*ty) || !bounds.contains(ty))
        })
    }

    /// The writes of the element access `node` by a key of several names
    /// `names` (`u[k] = v` of an `A | B`, `k: "x" | "y"`, `keyed`'s
    /// `write_by_key_name`): for each name, the groups its write by name
    /// takes ([`Self::class_write`]'s criterion: two groups at least, a
    /// class's among them, each a class's field or method or the objects'
    /// field), in the key's order. `None` where a name's are not such a
    /// write's, which the key's route then refuses.
    pub(super) fn class_key_writes(
        &mut self,
        node: Node,
        names: &[(String, crate::prelude::TypeId)],
    ) -> Step<Option<Vec<ClassWrite<'l>>>> {
        let ast = self.ast;
        let left = node.expression(ast);
        let span = self.span(node.argument_expression(ast))?;
        let mut writes = Vec::with_capacity(names.len());
        for (name, _) in names {
            let Some(groups) = self.member_groups(left, name, Use::Read) else {
                return Ok(None);
            };
            if !is_class_write(&groups) || self.is_through_bound(left, &groups) {
                return Ok(None);
            }
            let name = Ident {
                name: name.clone(),
                span,
            };
            writes.push(ClassWrite { name, groups });
        }
        Ok(Some(writes))
    }

    /// The statement of the write `write` of the value held in `assigned`
    /// to the target `target` on the receiver held in `receiver`, at the
    /// current level: the chain of the module documentation.
    pub(super) fn class_write_statement(
        &mut self,
        target: Node,
        write: &ClassWrite<'l>,
        receiver: &Temporary,
        assigned: &Temporary,
        span: Span,
    ) -> Step<StmtId> {
        self.class_write_chain(target, write, &write.groups, receiver, assigned, span)
    }

    /// The write of the member of a narrowed `this` that its class does
    /// not declare, the target `node` (by its name or a literal key):
    /// `narrowed_this`'s groups, each subclass's that declares it and the
    /// rest's own property (I-377). A value a subclass's declaration does
    /// not hold, which TypeScript lets the write give it (the member of
    /// `"z" in this` is `unknown`), is refused, under
    /// the error of row `narrowed-this-member-write` (O-173, STC0081:
    /// `narrowing_rules`' `this_writes`, the same criterion).
    /// `None` for any other target.
    pub(super) fn narrowed_this_write(&mut self, node: Node) -> Step<Option<ClassWrite<'l>>> {
        let Some(write) = self.narrowed_this_write_groups(node)? else {
            return Ok(None);
        };
        let class = self.narrowed_this_class(node.expression(self.ast))?;
        for group in &write.groups {
            self.refuse_narrowed_write_value(node, group, &write.name.name, class)?;
        }
        Ok(Some(write))
    }

    /// The groups of [`Self::narrowed_this_write`], its values unchecked:
    /// what holds the receiver asks, before an assignment pattern's target
    /// knows the value it writes (`assignment_patterns`).
    pub(super) fn narrowed_this_write_groups(
        &mut self,
        node: Node,
    ) -> Step<Option<ClassWrite<'l>>> {
        let ast = self.ast;
        // (Of a receiver that is `this`, in parentheses or after commas,
        // alone.)
        if !super::narrowed_this::is_this_through_commas(ast, node.expression(ast)) {
            return Ok(None);
        }
        let name = match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression
                if node.name(ast).kind(ast) == SyntaxKind::Identifier =>
            {
                self.ident(node.name(ast))?
            }
            // (By a key of one literal type that is no literal too, which
            // `member_writes` holds after the receiver, I-434.)
            SyntaxKind::ElementAccessExpression => match self.member_key(node)? {
                Some((name, _)) => name,
                None => return Ok(None),
            },
            _ => return Ok(None),
        };
        let left = node.expression(ast);
        let Some(groups) = self.narrowed_this_groups(
            node,
            left,
            &name.name,
            super::narrowed_this::ThisUse::Write,
        )?
        else {
            return Ok(None);
        };
        Ok(Some(ClassWrite { name, groups }))
    }

    /// The refusal of the write `node` of the member `name` of a narrowed
    /// `this` of the class whose declared type is `narrowed` where `group` is
    /// a subclass's whose declaration of it does not hold the written value
    /// (`static_copies`' `written_value_type`, a pattern's element's and a
    /// loop head's too), or the value's type is not known (row
    /// `narrowed-this-member-write`), as `this_writes`' `holds` compares
    /// them (a value of the class's `T` or `U` fits a `z: V` of an
    /// `E<V> extends C<V, V>`, I-435, and of a `z: number` of an `F extends
    /// C<number>`).
    fn refuse_narrowed_write_value(
        &mut self,
        node: Node,
        group: &Group<'l>,
        name: &str,
        narrowed: Option<crate::prelude::TypeId>,
    ) -> Step<()> {
        let Some(class) = group.class() else {
            return Ok(());
        };
        let Some(declared) = self
            .library
            .script()
            .and_then(|script| script.of_entry(class))
            .map(|script_type| script_type.symbol)
            .map(|symbol| self.checker.get_declared_type_of_symbol(symbol))
        else {
            // A defence: a group's class is the script's.
            return Err(self.refuse_kind(node));
        };
        let fits = match self.written_value_type(node) {
            Some(value) => crate::narrowing_rules::this_writes::holds(
                self.checker,
                value,
                declared,
                name,
                narrowed,
            ),
            None => false,
        };
        if fits {
            return Ok(());
        }
        let text = self.source_text(node);
        let construct = format!(
            "a write of `{text}` of `this` narrowed, of a value the class `{}` that declares it does not hold",
            class.name
        );
        let note = format!(
            "TypeScript types the member of a `this` narrowed to no subclass by its narrowing (`unknown` after `\"{name}\" in this`) and lets the write give the class `{}`'s instance a value its declaration excludes, which a read of it then gives at the declared type (row `narrowed-this-member-write`); write through the class's instance after `this instanceof {}`, or a value of the declared type",
            class.name, class.name
        );
        Err(self.refuse_with_note(node, &construct, note))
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
        if first.class().is_none() {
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
        if let Reading::Own { ty } = group.reading {
            return self.own_property_write(target, write, ty, receiver, assigned, span);
        }
        let view = self.class_group_view(target, receiver, group)?;
        // An array's element at an array index (`u[0] = v` of an `A |
        // number[]`, I-467): stored by index, at the element's type, on the
        // group's values viewed through their bounds where a type
        // parameter's are (`A | T`, `T extends number[]`), as the read
        // views them (`dispatch`' `group_view`).
        let view = match group.reading {
            Reading::Element { .. } => match self.group_bounds(target, group)? {
                Some(bounds) => self.refinement_within_limits(target, view, bounds)?,
                None => view,
            },
            _ => view,
        };
        let element = match group.reading {
            Reading::Element { index: at, .. } => Some((
                at,
                self.group_member_type(target, &group.types, &write.name.name)?,
            )),
            _ => None,
        };
        // What one class's instance refuses of the write (a property only a
        // getter declares, `classes`), refused so of its group.
        if element.is_none() {
            self.refuse_undeclared_class_write(target, &view, &write.name.name)?;
        }
        match (group.class(), &view) {
            _ if element.is_some() => {}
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
            let index = match &element {
                Some((at, _)) => {
                    Some(self.push_expr(TypedExprKind::Number(*at), span, Type::Number)?)
                }
                None => None,
            };
            Ok((viewed, value, index))
        });
        self.leave();
        let (viewed, value, index) = built?;
        let statement = match (index, element) {
            (Some(index), Some((_, elem_ty))) => TypedStmtKind::AssignIndex {
                receiver: viewed,
                index,
                value,
                elem_ty,
            },
            _ => TypedStmtKind::AssignField {
                private_name: None,
                receiver: viewed,
                name: write.name.clone(),
                value,
            },
        };
        self.push_stmt(statement, span)
    }

    /// The write of the held value to the own property of the held
    /// receiver, the rest of a narrowed `this` (`Reading::Own`, I-377), at
    /// the current level: `AssignField` on the receiver held at an object
    /// type of the property alone (`own_view`), as JavaScript defines it on
    /// an instance whose class does not declare it; the view and the value
    /// a level below it.
    fn own_property_write(
        &mut self,
        target: Node,
        write: &ClassWrite<'l>,
        ty: crate::prelude::TypeId,
        receiver: &Temporary,
        assigned: &Temporary,
        span: Span,
    ) -> Step<StmtId> {
        self.externals.fields.insert(write.name.name.clone());
        let viewed = self.own_view(target, span, receiver, ty)?;
        self.enter(target)?;
        let value = self.read_temporary(span, assigned);
        self.leave();
        let value = value?;
        self.push_stmt(
            TypedStmtKind::AssignField {
                private_name: None,
                receiver: viewed,
                name: write.name.clone(),
                value,
            },
            span,
        )
    }
}

/// Whether `groups` (a member's, by `dispatch`'s `member_groups`) are a
/// write the value's class decides: two at least, a class's among them,
/// each a class's field or method (a method: an own property over the
/// prototype's written, as of one class's instance, CD-022 (2)) or the
/// objects' field (an array's element at an array index, I-467).
fn is_class_write(groups: &[Group<'_>]) -> bool {
    let written = |group: &Group<'_>| match group.reading {
        Reading::Class(ClassMember {
            kind: ClassMemberKind::Field(..) | ClassMemberKind::Method(..),
            ..
        }) => group.class().is_some(),
        Reading::Field | Reading::Element { .. } => group.class().is_none(),
        _ => false,
    };
    groups.len() >= 2
        && groups.iter().any(|group| group.class().is_some())
        && groups.iter().all(written)
}
