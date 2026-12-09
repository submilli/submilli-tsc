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
//! of a subclass that does not declare it) reads its own property of the
//! name, which a write may have given it, or `undefined` (`dispatch`'s
//! `Reading::Own`, I-377), and a call calls the function the property
//! holds with the instance as `this`, as a field's call is (JavaScript's
//! `TypeError` where it holds none):
//!
//! ```text
//! Sequence { const #member_n = this; }
//!   #member_n instanceof D ? (#member_n as D).z
//!     : Sequence { const #own_n: { z?: unknown } = #member_n; } #own_n.z
//! ```
//!
//! A write takes the same groups (`class_writes`, I-377): each subclass's
//! property on its view, the rest's own property by name on the value held
//! at an object type of the member alone, as JavaScript defines it.
//!
//! A `delete` takes them too (`deletes`, I-430): each subclass's optional
//! property removed on its view, the rest's own property on the object
//! view, as JavaScript removes the own property of whatever object `this`
//! is. A key of one literal type that is no literal (`this[K]`,
//! `this[key("z")]`, I-434) names the member as its name does, run once
//! after `this` is held, as JavaScript evaluates it.
//!
//! The receiver may be `this` in parentheses or after commas (`(log +=
//! "x", this).z`, I-380): the held receiver evaluates the commas' left
//! operands first, as JavaScript does.
//!
//! Where TypeScript's type of the read does not hold `undefined` (`this.tag`
//! of a `this is I` guard, whose body TypeScript trusts), a value that is no
//! subclass declaring it reads what TypeScript types otherwise: refused
//! (I-373, owner PRF-006, row `user-predicates`: a guard whose body proves
//! its predicate never returns true for such a value). A subclass of type
//! parameters that declares the member (I-374) is viewed at the class's
//! type parameters its `extends` maps and its other type parameters'
//! constraints (`unknown` where none), which `instanceof` tests whatever
//! its arguments are, where the member's type there is TypeScript's type
//! of the access (a read of a `z: T` as `unknown`); otherwise the value it
//! reads or the call it makes is no type TypeScript gives the access
//! (only a guard that lies reaches it): refused, owner PRF-006 (I-373).

use submilli_front_end::{Type, TypeKind};

use super::dispatch::{Group, Groups, Reading, Tag, Use};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SyntaxKind, TypeId};

/// The temporary that holds a narrowed `this` at an object type of an own
/// property alone (`#own_<n>`, [`Lowerer::own_view`]).
pub(super) const OWN_TEMPORARY: &str = "own";

/// The levels an own property's view takes in the tree (`own_view`): the
/// `Sequence`, its declaration's value and the held receiver's read under
/// it.
pub(super) const OWN_VIEW_LEVELS: u32 = 3;

/// The field type of an own property no class declares
/// ([`Lowerer::own_property_type`]): its type without `undefined`, the
/// field optional.
pub(super) struct OwnProperty(Type);

impl OwnProperty {
    /// The type its read gives: with `undefined`.
    pub(super) fn read(self) -> Type {
        submilli_front_end::ObjectField::widen_optional(true, self.0)
    }
}

/// What the member of a narrowed `this` is used for
/// ([`Lowerer::narrowed_this_groups`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ThisUse {
    Read,
    Call,
    /// The target of a write (`class_writes`).
    Write,
    /// The operand of a `delete` (`deletes`, I-430).
    Delete,
}

impl<'l> Lowerer<'l, '_> {
    /// The groups of the member `name` of the receiver `left` of the
    /// access `access`, used as `used`, where `left` is a `this` narrowed
    /// to what is no subclass of its class (`receivers`'
    /// `this_narrowed_to_no_subclass`), in parentheses or after commas,
    /// and the class does not have the member: each subclass of the script
    /// that declares it, and the rest, which have it as an own property or
    /// not ([`Reading::Own`], read, called and written alike, of the
    /// checker's type of the narrowed `this`), in the order of their tests.
    /// `None` for any other receiver or member.
    pub(super) fn narrowed_this_groups(
        &mut self,
        access: Node,
        left: Node,
        name: &str,
        used: ThisUse,
    ) -> Step<Option<Vec<Group<'l>>>> {
        let Some((class, declared)) = self.narrowed_this_lacking(left, name)? else {
            return Ok(None);
        };
        let Some(this) = this_through_commas(self.ast, left) else {
            // A defence: the receiver is `this`.
            return Ok(None);
        };
        // TypeScript's type of the access before the flow walk narrows it
        // (the guard's, `unknown` of `"z" in this`): a narrowing after it
        // (a write, a `typeof` test) holds of the value every group reads,
        // and is the read's `Narrowed` (`lower_narrowable_access`).
        let access_ty = self.unnarrowed_type(access);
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
            let viewed = if matches!(&subclass.kind, TypeKind::Class { generics, .. } if !generics.is_empty())
            {
                self.generic_subclass_view(
                    access,
                    (sub, declared),
                    name,
                    used,
                    access_ty,
                    subclass,
                )?
            } else {
                sub
            };
            groups.push(Group {
                tag: Tag::Object,
                test: super::dispatch::Test::Class(entry),
                types: vec![viewed],
                reading: Reading::Class(member),
            });
        }
        // The rest read their own property or `undefined`, where
        // TypeScript's type of the read holds `undefined` before the flow
        // walk: where it does not (a guard's member of no `undefined`), an
        // instance of no own property reads what TypeScript types otherwise
        // (I-373).
        if used == ThisUse::Read
            && let Some(read) = access_ty
            && !self.admits_undefined(read)
        {
            let text = self.source_text(access);
            let construct = format!(
                "the member `{text}` of `this` narrowed, which an instance of `{}` that no subclass declaring it is reads as `undefined`",
                class.name
            );
            return Err(self.refuse(access, &construct));
        }
        // (Of the checker's type of the narrowed `this`, which has the
        // member, as TypeScript types it: `unknown` of `"z" in this`, a
        // guard's member's type.)
        let narrowed = self.expression_facts(this).map(|facts| facts.ty);
        let (types, reading) = match (access_ty, narrowed) {
            (Some(ty), Some(narrowed)) => (vec![narrowed], Reading::Own { ty }),
            // A defence: the checker records an access and its receiver.
            _ => (vec![declared], Reading::Absent),
        };
        groups.push(Group {
            tag: Tag::Object,
            test: super::dispatch::Test::Tag,
            types,
            reading,
        });
        Ok(Some(self.in_test_order(groups)))
    }

    /// The class (its entry and its declared type) whose `this`, the
    /// receiver `left` (in parentheses or after commas), is narrowed to
    /// what is no subclass of it, where the class does not have the member
    /// `name` (its own, a base's, `Object`'s: those are their route's,
    /// `receivers`' `receives_own_class_member`, the value's interface):
    /// the receivers [`Self::narrowed_this_groups`] takes. `None` for any
    /// other receiver or member.
    fn narrowed_this_lacking(
        &mut self,
        left: Node,
        name: &str,
    ) -> Step<Option<(&'l submilli_front_end::TypeSymbol, TypeId)>> {
        let Some(this) = this_through_commas(self.ast, left) else {
            return Ok(None);
        };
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
        let apparent = self.checker.get_apparent_type_exported(declared);
        if !self
            .checker
            .get_property_of_type_exported(apparent, &crate::sources::port_text(name))
            .is_nil()
        {
            return Ok(None);
        }
        Ok(Some((class, declared)))
    }

    /// Whether the receiver `left` is a narrowed `this` whose member
    /// `name` its class does not have ([`Self::narrowed_this_lacking`]):
    /// a call of it by a key of one literal type is the member's call
    /// (`calls`' `names_member_by_key_name`, I-434).
    pub(super) fn is_narrowed_this_lacking(&mut self, left: Node, name: &str) -> bool {
        matches!(self.narrowed_this_lacking(left, name), Ok(Some(_)))
    }

    /// The instance of the generic subclass `subclass` (whose declared
    /// type is `sub`) that declares the member `name` of a narrowed `this`
    /// of the class whose declared type is `class` a group views its values
    /// as (I-374): at the class's type parameters its `extends` maps and
    /// its other type parameters' constraints (`instance_at_constraints`),
    /// where the member's type there is assignable to TypeScript's type of
    /// the access `access_ty` (a read's, a called method's); a write's
    /// value `class_writes` holds to the member's type at the subclass's
    /// own type parameters. Refused otherwise, as I-373's lying guard is.
    fn generic_subclass_view(
        &mut self,
        access: Node,
        (sub, class): (TypeId, TypeId),
        name: &str,
        used: ThisUse,
        access_ty: Option<TypeId>,
        subclass: &'l submilli_front_end::TypeSymbol,
    ) -> Step<TypeId> {
        let Some(view) = self.instance_at_constraints(sub, class) else {
            // A defence: a generic class's declared type has its type
            // parameters.
            return Err(self.refuse_kind(access));
        };
        // (A write's value is checked by `class_writes`; a `delete` reads
        // and writes none.)
        if matches!(used, ThisUse::Write | ThisUse::Delete) {
            return Ok(view);
        }
        let member = self.group_member_checker_type(access, &[view], name)?;
        let fits = access_ty.is_some_and(|expected| {
            self.checker
                .is_type_assignable_to_exported(member, expected)
        });
        if !fits {
            let construct = format!(
                "the member `{name}` of `this` narrowed, which the generic class `{}` declares at a type of its type parameters that is not the access's",
                subclass.name
            );
            return Err(self.refuse(access, &construct));
        }
        Ok(view)
    }

    /// The instance of the generic subclass whose declared type is
    /// `declared` that a `this` of the class whose declared type is `class`
    /// may be: each type parameter its `extends` names alone as an argument
    /// of the class the class's own type parameter there
    /// (`subclass_at_class_parameters`: `D<T>` in `C<T>`'s members, of a
    /// `D<V> extends C<V>`), each other one its base constraint, the widest
    /// argument TypeScript lets an instance have (`unknown` for one of no
    /// constraint, or of one that names another type parameter); `None`
    /// where it has none.
    fn instance_at_constraints(&mut self, declared: TypeId, class: TypeId) -> Option<TypeId> {
        let parameters = self
            .checker
            .ty(declared)
            .data
            .as_interface_type()?
            .type_parameters()
            .to_vec();
        if parameters.is_empty() {
            return None;
        }
        let mapped = self.subclass_at_class_parameters(declared, class);
        let mapped_arguments = self.checker.type_arguments_of(mapped).to_vec();
        let unknown = self.checker.get_unknown_type();
        let mut arguments = Vec::with_capacity(parameters.len());
        for (index, parameter) in parameters.iter().enumerate() {
            // (The class's parameter, where the mapping replaced its own.)
            if let Some(argument) = mapped_arguments.get(index)
                && argument != parameter
            {
                arguments.push(*argument);
                continue;
            }
            let constraint = self.checker.get_base_constraint_of_type(*parameter);
            let argument =
                if constraint.is_nil() || self.checker.could_contain_type_variables(constraint) {
                    unknown
                } else {
                    constraint
                };
            arguments.push(argument);
        }
        Some(self.checker.create_type_reference(declared, &arguments))
    }

    /// The field of the own property of the access `node` of the checker's
    /// type `ty` ([`Reading::Own`]): optional, of `ty` without its
    /// `undefined`.
    pub(super) fn own_property_type(&mut self, node: Node, ty: TypeId) -> Step<OwnProperty> {
        let lowered = self.lower_type_at(ty, node)?;
        Ok(OwnProperty(super::structures::without_undefined(lowered)))
    }

    /// The held receiver `receiver` viewed as an object of the own
    /// property the access `node` names alone, of the checker's type `ty`
    /// ([`Reading::Own`]), a level below the current one: `Sequence { const
    /// #own_n: { z?: T } = #member_n; } #own_n`, which the back end
    /// converts keeping the object (a write through it is the instance's),
    /// the read of the temporary a level below the sequence, the held
    /// receiver's two.
    pub(super) fn own_view(
        &mut self,
        node: Node,
        span: submilli_front_end::Span,
        receiver: &super::dispatch::Temporary,
        ty: TypeId,
    ) -> Step<submilli_front_end::ExprId> {
        let Some(name) = self.own_property_name(node) else {
            // A defence: the groups are of a member named by its name or a
            // literal key.
            return Err(self.refuse_kind(node));
        };
        let field = self.own_property_type(node, ty)?;
        let mut fields = std::collections::BTreeMap::new();
        fields.insert(
            name,
            submilli_front_end::ObjectField {
                ty: field.0,
                optional: true,
                readonly: false,
                method: false,
            },
        );
        let object = Type::Object {
            fields,
            index: None,
            more_indexes: Vec::new(),
        };
        self.enter(node)?;
        let built = self.enter(node).and_then(|()| {
            let held = self.enter(node).and_then(|()| {
                let read = self.read_temporary(span, receiver);
                self.leave();
                read
            });
            let declared = held.and_then(|held| {
                let mut stmts = Vec::with_capacity(1);
                let own =
                    self.declare_temporary(OWN_TEMPORARY, held, object.clone(), span, &mut stmts)?;
                let result = self.read_temporary(span, &own)?;
                Ok((stmts, result))
            });
            self.leave();
            declared
        });
        let viewed = built.and_then(|(stmts, result)| {
            self.push_expr(
                submilli_front_end::typed_ast::TypedExprKind::Sequence { stmts, result },
                span,
                object.clone(),
            )
        });
        self.leave();
        viewed
    }

    /// The checker's type of the access `node` before the flow walk
    /// narrows it, as `narrowing`'s `access_narrowing` takes it: the
    /// member's symbol's where the walk narrowed inside it, else the
    /// declared type the record keeps, else the recorded type.
    fn unnarrowed_type(&mut self, node: Node) -> Option<TypeId> {
        let facts = self.expression_facts(node)?;
        if facts.narrowed_inside
            && let Some(member) = facts.symbol
        {
            return Some(self.checker.get_type_of_symbol(member));
        }
        Some(facts.declared.unwrap_or(facts.ty))
    }

    /// The name of the member the access `node` names (or the callee of
    /// the call `node`, a dispatch's site, through the `!`s, the
    /// `satisfies` and the casts whose call is the member's, `own_calls`;
    /// or the operand of the `delete` `node`, `deletes`, I-430): its name,
    /// or its key's (a literal's text, or the name of one literal type).
    fn own_property_name(&mut self, node: Node) -> Option<String> {
        // (A name of a key of several names, which its call's branch reads,
        // `keyed_calls`.)
        if let Some(name) = &self.dispatch_state.own_name {
            return Some(name.clone());
        }
        let ast = self.ast;
        let node = match node.kind(ast) {
            SyntaxKind::CallExpression => self
                .member_under_wrappers(node.expression(ast), super::own_calls::Assertions::Through),
            SyntaxKind::DeleteExpression => {
                super::expressions::skip_parentheses(ast, node.expression(ast))
            }
            _ => node,
        };
        match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression => {
                Some(crate::sources::literal_text(node.name(ast).text(ast)))
            }
            // By a key: the name of the property it names (a number's,
            // `this[0]`, its property name, the checker's; a key of one
            // literal type's, I-434).
            SyntaxKind::ElementAccessExpression => {
                let symbol = self.expression_facts(node).and_then(|facts| facts.symbol)?;
                Some(crate::sources::literal_text(
                    self.ast.names.text(&self.checker.sym(symbol).name),
                ))
            }
            _ => None,
        }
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
        let Some(this) = this_through_commas(self.ast, left) else {
            // A defence: the groups are of a narrowed `this`.
            return Err(self.refuse_kind(node));
        };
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
        let Some(this) = this_through_commas(self.ast, callee.expression(self.ast)) else {
            // A defence: the groups are of a narrowed `this`.
            return Err(self.refuse_kind(node));
        };
        self.holding_narrowed_this(this, |lowerer| lowerer.call_by_groups(node, callee, groups))
    }

    /// `lower` with the narrowed `this` `this` lowered as its class's
    /// instance where it is a member's receiver (`receivers`' `lower_this`):
    /// the dispatch holds it.
    pub(super) fn holding_narrowed_this<T>(
        &mut self,
        this: Node,
        lower: impl FnOnce(&mut Self) -> Step<T>,
    ) -> Step<T> {
        let saved = self.dispatch_state.narrowed_this.replace(this);
        let lowered = lower(self);
        self.dispatch_state.narrowed_this = saved;
        lowered
    }

    /// The `this` of the receiver of the write target `target` where the
    /// write is of a member of a narrowed `this` that its class does not
    /// declare (`class_writes`' groups, I-377); `None` for any other
    /// target.
    pub(super) fn narrowed_this_receiver(&mut self, target: Node) -> Step<Option<Node>> {
        let Some(this) = this_through_commas(self.ast, target.expression(self.ast)) else {
            return Ok(None);
        };
        Ok(self.narrowed_this_write_groups(target)?.map(|_| this))
    }

    /// The declared type of the class whose `this`, the receiver `left`
    /// (in parentheses or after commas), is narrowed to no subclass;
    /// `None` for any other receiver.
    pub(super) fn narrowed_this_class(&mut self, left: Node) -> Step<Option<TypeId>> {
        let Some(this) = this_through_commas(self.ast, left) else {
            return Ok(None);
        };
        let Some(instance) = self.this_narrowed_to_no_subclass(this)? else {
            return Ok(None);
        };
        let Type::ClassRef { mangled, .. } = instance.peel() else {
            return Ok(None);
        };
        let Some((class, _)) = self.library.type_by_mangled(mangled) else {
            return Ok(None);
        };
        Ok(self.script_class_type(class))
    }

    /// The declared type `sub` of a subclass of the class whose declared
    /// type is `class`, with each type parameter its `extends` names alone
    /// as an argument of the class (`instance_of_class`) the class's own
    /// type parameter there: the subclass's instance the class's `this`
    /// is, as far as the class's type parameters decide it (`E<V> extends
    /// C<V>` is `E<T>` in `C<T>`'s members); its other type parameters its
    /// own. `sub` where none is named so.
    pub(super) fn subclass_at_class_parameters(&mut self, sub: TypeId, class: TypeId) -> TypeId {
        let parameters = |lowerer: &mut Self, declared: TypeId| {
            lowerer
                .checker
                .ty(declared)
                .data
                .as_interface_type()
                .map(|interface| interface.type_parameters().to_vec())
                .unwrap_or_default()
        };
        let own = parameters(self, sub);
        let class_parameters = parameters(self, class);
        let Some(through) = self.instance_of_class(sub, class) else {
            return sub;
        };
        let arguments = self.checker.type_arguments_of(through).to_vec();
        let mut sources = Vec::new();
        let mut targets = Vec::new();
        for (argument, parameter) in arguments.iter().zip(&class_parameters) {
            if own.contains(argument) && !sources.contains(argument) {
                sources.push(*argument);
                targets.push(*parameter);
            }
        }
        if sources.is_empty() {
            return sub;
        }
        let mapper = self.checker.new_type_mapper(&sources, &targets);
        self.checker.instantiate_type(sub, mapper)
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

/// The `this` the receiver `left` is, in parentheses, under `satisfies` or
/// `!` (I-450) or as the right operand of commas (`(log += "x", this).z`,
/// I-380), whose left operands the held receiver evaluates first, as
/// JavaScript does; `None` for any other receiver. A pattern's value too
/// (`patterns`, `assignment_patterns`, `receivers`' `narrowed_this_part`,
/// as its `pattern_of_value` finds the pattern of a `this`). Down the
/// source, one step per parenthesis, `satisfies`, `!` or comma.
pub(super) fn this_through_commas(ast: &crate::ast::Ast, left: Node) -> Option<Node> {
    let mut at = left;
    loop {
        match at.kind(ast) {
            SyntaxKind::ThisKeyword => return Some(at),
            // (A `satisfies` is its operand, `expressions`'
            // `transparent_operand`, I-450.)
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression => {
                at = at.expression(ast);
            }
            SyntaxKind::BinaryExpression
                if at.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
            {
                at = at.right(ast);
            }
            _ => return None,
        }
    }
}

/// Whether the receiver `left` is `this`, in parentheses or after commas
/// ([`this_through_commas`]).
pub(super) fn is_this_through_commas(ast: &crate::ast::Ast, left: Node) -> bool {
    this_through_commas(ast, left).is_some()
}
