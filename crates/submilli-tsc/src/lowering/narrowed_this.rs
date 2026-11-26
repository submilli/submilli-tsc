//! A member of a `this` narrowed to what is no subclass of its class that
//! the class does not declare (INT-065, D-428, D-443): `this.z` after
//! `"z" in this`, `this.tag` after a `this is I` guard.
//!
//! JavaScript reads the member of whatever object `this` is. An instance
//! of the class has it only where its own class declares it: a subclass
//! of the script that declares it (a field, a parameter property, an
//! accessor's property, a method), itself or through a class between it
//! and the class. So the member is decided by the value as a member of a
//! union of classes is (`dispatch`'s `Reading::Class`): `this` is held
//! (`#member_n`, the instance at its class's type, `receivers`), each
//! subclass that declares the member is a group told apart by
//! `instanceof`, its member read on the held value viewed as the
//! subclass's instance, and the rest (an instance of the class itself or
//! of a subclass that does not declare it) reads `undefined`, and its call
//! throws JavaScript's `TypeError` (`dispatch`'s `absent_call`):
//!
//! ```text
//! Sequence { const #member_n = this; } #member_n instanceof D ? (#member_n as D).z : undefined
//! ```
//!
//! Where TypeScript's type of the read does not hold `undefined` (`this.tag`
//! of a `this is I` guard, whose body TypeScript trusts), a value that is no
//! subclass declaring it reads what TypeScript types otherwise: refused
//! (I-373, owner PRF-006, row `user-predicates`: a guard whose body proves
//! its predicate never returns true for such a value). A subclass of type
//! parameters that declares the member is viewed at no instance: refused
//! (I-374, owner INT-075).

use submilli_front_end::{Type, TypeKind};

use super::dispatch::{Group, Groups, Reading, Tag, Use};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SyntaxKind};

impl<'l> Lowerer<'l, '_> {
    /// The groups of the member `name` of the receiver `left` of the
    /// access `access`, used as `used`, where `left` is a `this` narrowed
    /// to what is no subclass of its class (`receivers`'
    /// `this_narrowed_to_no_subclass`) and the class does not have the
    /// member: each subclass of the script that declares it, and the rest,
    /// which have it not ([`Reading::Absent`]), in the order of their
    /// tests. `None` for any other receiver or member.
    pub(super) fn narrowed_this_groups(
        &mut self,
        access: Node,
        left: Node,
        name: &str,
        used: Use,
    ) -> Step<Option<Vec<Group<'l>>>> {
        let ast = self.ast;
        let this = super::expressions::skip_parentheses(ast, left);
        if this.kind(ast) != SyntaxKind::ThisKeyword {
            return Ok(None);
        }
        let Some(instance) = self.this_narrowed_to_no_subclass(this)? else {
            return Ok(None);
        };
        let Type::ClassRef { mangled, .. } = instance.peel() else {
            return Ok(None);
        };
        let Some((class, _)) = self.library.type_by_mangled(mangled) else {
            return Ok(None);
        };
        let Some(declared) = self.script_class_type(class) else {
            return Ok(None);
        };
        // A member the class has (its own, a base's, `Object`'s): its
        // route's (`receivers`' `receives_own_class_member`, the value's
        // interface).
        let apparent = self.checker.get_apparent_type_exported(declared);
        if !self
            .checker
            .get_property_of_type_exported(apparent, name)
            .is_nil()
        {
            return Ok(None);
        }
        let mut groups = Vec::new();
        for subclass in self.script_subclasses(class) {
            let Some(sub) = self.script_class_type(subclass) else {
                continue;
            };
            let Some((entry, member)) = self.class_reading(sub, name) else {
                continue;
            };
            // Through the subclass that declares it, whose `instanceof` its
            // subclasses pass too.
            if member.owner.mangled_name != subclass.mangled_name {
                continue;
            }
            if matches!(&subclass.kind, TypeKind::Class { generics, .. } if !generics.is_empty()) {
                let construct = format!(
                    "the member `{name}` of `this` narrowed, which the generic class `{}` declares",
                    subclass.name
                );
                return Err(self.refuse(access, &construct));
            }
            groups.push(Group {
                tag: Tag::Object,
                class: Some(entry),
                types: vec![sub],
                reading: Reading::Class(member),
            });
        }
        // The rest read `undefined`, where TypeScript's type of the read
        // holds it.
        if used == Use::Read
            && let Some(read) = self.expression_facts(access).map(|facts| facts.ty)
            && !self.admits_undefined(read)
        {
            let text = self.source_text(access);
            let construct = format!(
                "the member `{text}` of `this` narrowed, which an instance of `{}` that no subclass declaring it is reads as `undefined`",
                class.name
            );
            return Err(self.refuse(access, &construct));
        }
        groups.push(Group {
            tag: Tag::Object,
            class: None,
            types: vec![declared],
            reading: Reading::Absent,
        });
        Ok(Some(self.in_test_order(groups)))
    }

    /// The read `node` of the member of the narrowed `this` `left` that
    /// `groups` read ([`Self::narrowed_this_groups`]): the dispatch over
    /// them, `this` held at its class's instance.
    pub(super) fn read_narrowed_this(
        &mut self,
        node: Node,
        left: Node,
        name: submilli_front_end::Ident,
        groups: Vec<Group<'l>>,
    ) -> Step<(submilli_front_end::typed_ast::TypedExprKind, Type)> {
        let this = super::expressions::skip_parentheses(self.ast, left);
        self.holding_narrowed_this(this, |lowerer| {
            lowerer.lower_narrowable_access(node, |lowerer, ty| {
                lowerer.read_by_groups(node, left, name, Groups::of(groups), ty)
            })
        })
    }

    /// The call `node` of the member `callee` of the narrowed `this` that
    /// `groups` call ([`Self::narrowed_this_groups`]).
    pub(super) fn call_narrowed_this(
        &mut self,
        node: Node,
        callee: Node,
        groups: Vec<Group<'l>>,
    ) -> Step<(submilli_front_end::typed_ast::TypedExprKind, Type)> {
        let this = super::expressions::skip_parentheses(self.ast, callee.expression(self.ast));
        self.holding_narrowed_this(this, |lowerer| lowerer.call_by_groups(node, callee, groups))
    }

    /// `lower` with the narrowed `this` `this` lowered as its class's
    /// instance where it is a member's receiver (`receivers`' `lower_this`):
    /// the dispatch holds it.
    fn holding_narrowed_this<T>(
        &mut self,
        this: Node,
        lower: impl FnOnce(&mut Self) -> Step<T>,
    ) -> Step<T> {
        let saved = self.dispatch_state.narrowed_this.replace(this);
        let lowered = lower(self);
        self.dispatch_state.narrowed_this = saved;
        lowered
    }

    /// The checker's declared type of the class `class` of the script.
    fn script_class_type(
        &mut self,
        class: &'l submilli_front_end::TypeSymbol,
    ) -> Option<crate::prelude::TypeId> {
        let symbol = self.library.script()?.of_entry(class)?.symbol;
        Some(self.checker.get_declared_type_of_symbol(symbol))
    }
}
