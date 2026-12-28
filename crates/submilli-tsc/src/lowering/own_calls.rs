//! Calls through `?.` or `!` of a member read as its property's value
//! (I-375, I-387): `u.m?.()` and `u.m!()` of a `u: A | B` whose classes do
//! not all have `m` as a method (one a method, another a field or a bodyless
//! optional method), `c.m?.()` and `c.m!()` of a class's optional method
//! `m?() { … }`, and those of a `this` narrowed to what its class does not
//! declare (`this.greet?.()` after a `this is G` guard).
//!
//! JavaScript reads the property `m` off the receiver, whatever object it
//! is: the instance's own property where it has one (a field, or one a
//! write gave it over the prototype's method: `c.m = undefined`, an alias's
//! write, `Object.assign(c, { m: undefined })`, CD-022 (2)), else the
//! prototype's method, else `undefined` (a bodyless optional method defines
//! nothing); `?.` gives `undefined` where that value is `null` or
//! `undefined`, `!` asserts it present (O-42), and the call passes the
//! receiver as `this`. The tree says so with the dispatch's group of a
//! property read by name on an object view of the receiver
//! (`Reading::Own`, INT-075's form for a narrowed `this`'s own property),
//! the objects' one group:
//!
//! ```text
//! Sequence { const #member_n = u; const #callee_n = Sequence { const #own_n: { m?: F } = #member_n } #own_n.m; #callee_n === undefined ? undefined : #callee_n(…) with this #member_n }
//! ```
//!
//! The back end converts the receiver to the object type keeping the
//! object, and its read of the name finds the own property first, then the
//! method bound to the instance (measured at the pin), so the call's
//! receiver is the one JavaScript passes. The `?.` is the dispatch's test
//! of the held function (`dispatch`'s `optional_call`, I-349), which the
//! chain leaves to the call (`chains`' `dispatched`).
//!
//! A primitive the receiver may hold (D-234) calls its interface's method,
//! no property to read: its group, told apart by `typeof`, is the
//! dispatch's by tag (I-349), before the objects'. A receiver every value of
//! which calls the member as a required method of its class keeps the
//! class's route (a method call by name, which finds an own property first
//! too, CD-022 (1)); a plain call of `Object`'s member of objects that hold
//! it by name or inherit it is `Object`'s method's call on them (I-453). A
//! package's class is read so as the script's are (I-437): the back end's
//! read by name finds its prototype's method bound too (`submilli:git`'s
//! `Repository`, run by the parity crate).

use super::classes::{ClassMember, ClassMemberKind};
use super::declared::{InterfaceMember, MemberKind};
use super::dispatch::{Group, Reading, Tag, Test};
use super::expressions::skip_parentheses;
use super::members::PropertyRead;
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{Node, SyntaxKind, TypeData, TypeId};
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{Type, TypeSymbol};

/// Which calls [`Lowerer::own_groups`] takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OwnRule {
    /// A call through `?.` or `!` ([`Lowerer::own_call_groups`]).
    Asserted,
    /// A plain call the dispatch has no groups for
    /// ([`Lowerer::own_plain_call_groups`]).
    Plain,
}

/// Whether a walk down a callee's wrappers goes past `!`s
/// ([`Lowerer::member_under_wrappers`]).
#[derive(Clone, Copy)]
pub(super) enum Assertions {
    /// Past them: a `!` call's member (`(c.m as F)!()`).
    Through,
    /// Not past them: a `?.` call's tested member, which a `!` asserts.
    Stop,
}

impl<'l> Lowerer<'l, '_> {
    /// The member access the call `call` calls through `?.` or `!`, where
    /// its receiver's values read it as its property's value
    /// ([`Self::own_call_groups`]): the callee in parentheses for a `?.`
    /// (`(c.m)?.()`), past the `!`s and the parentheses around them for a
    /// `!` (`c.m!()`, `(c.m)!()`). `None` for any other call, and for a
    /// `?.` call the chain does not leave to the call's dispatch
    /// (`chains`' `dispatched`, which asks [`Self::own_call_tested`]).
    pub(super) fn own_call_member(&mut self, call: Node, callee: Node) -> Step<Option<Node>> {
        let ast = self.ast;
        if call.kind(ast) != SyntaxKind::CallExpression {
            return Ok(None);
        }
        let written = skip_parentheses(ast, callee);
        let mut member = if written.kind(ast) == SyntaxKind::NonNullExpression {
            super::classes::skip_parentheses_and_assertions(ast, written)
        } else if call.question_dot_token(ast).is_some() && self.chains.is_dispatched(call) {
            written
        } else {
            return Ok(None);
        };
        // (Under a `satisfies` or a cast inside the `!`.)
        member = self.member_under_wrappers(member, Assertions::Through);
        Ok(self.reads_own_property(member)?.then_some(member))
    }

    /// The member access the `?.` call `call` calls (`u.m?.()`, `(u.m)?.()`,
    /// under a `satisfies`, through a cast whose call is the member's, `(c.m
    /// as F | undefined)?.()`, I-340), where its receiver's values read it as its property's value
    /// ([`Self::own_call_groups`]): the chain leaves its `?.` to the call's
    /// dispatch, which tests the held function. `None` for any other call.
    pub(super) fn own_call_tested(&mut self, call: Node) -> Step<Option<Node>> {
        let ast = self.ast;
        if call.kind(ast) != SyntaxKind::CallExpression || call.question_dot_token(ast).is_nil() {
            return Ok(None);
        }
        // (Not past a `!`, which asserts the member's value: its call's `?.`
        // tests nothing.)
        let member = self.member_under_wrappers(call.expression(ast), Assertions::Stop);
        Ok(self.reads_own_property(member)?.then_some(member))
    }

    /// The member access under `node`'s parentheses and the wrappers a
    /// call's route steps through to it: a `satisfies`, a cast to its own
    /// type, a cast whose call is the member's (I-340); past `!`s too where
    /// `assertions` says so. Down the source: bounded by its size.
    pub(super) fn member_under_wrappers(&mut self, node: Node, assertions: Assertions) -> Node {
        let ast = self.ast;
        let skip = |node: Node| match assertions {
            Assertions::Through => super::classes::skip_parentheses_and_assertions(ast, node),
            Assertions::Stop => skip_parentheses(ast, node),
        };
        let mut member = skip(node);
        while let Some(operand) = self
            .transparent_operand(member)
            .or_else(|| self.viewed_cast_member(member))
        {
            member = skip(operand);
        }
        member
    }

    /// Whether the member access `member` is one [`Self::own_call_groups`]
    /// reads as its property's value. A question: what its groups' walk
    /// refused (a narrowed `this`'s generic subclass whose member is not of
    /// the access's type, a type with no lowering) is taken back, and the
    /// access is the route's, whose own walk reports it once; an internal
    /// failure or a limit (`Stop::Failed`) is the program's, passed on.
    pub(super) fn reads_own_property(&mut self, member: Node) -> Step<bool> {
        let mark = self.refusal_mark();
        match self.own_call_groups(member) {
            Ok(groups) => Ok(groups.is_some()),
            Err(Stop::Failed(failure)) => Err(Stop::Failed(failure)),
            Err(Stop::Refused | Stop::Covered) => {
                self.take_back_refusals(mark);
                Ok(true)
            }
        }
    }

    /// The groups of the call of the member access `callee` (by name, or
    /// by a literal key or a key of one literal type) through `?.` or `!`,
    /// where its receiver's objects read it as its property's value: one is
    /// an instance of a class (of the script or a package's, I-437) that
    /// has it as a method, and either that method is optional (`m?() { …
    /// }`, which a write may replace by an own property, maybe `undefined`)
    /// or another value has it otherwise (a field, a bodyless optional method, an object type's
    /// member, a primitive's method); or the receiver is a `this` narrowed
    /// to what its class does not declare (`narrowed_this`), whose values
    /// are read so whatever their class. The objects are one group, read by
    /// name on the object view of the member alone (`Reading::Own`, of
    /// TypeScript's type of the access); the primitives the receiver may
    /// hold (D-234) call their interface's method, a group per tag, told
    /// apart by `typeof` before it. `None` for any other access, whose call
    /// keeps its route.
    pub(super) fn own_call_groups(&mut self, callee: Node) -> Step<Option<Vec<Group<'l>>>> {
        self.own_groups(callee, OwnRule::Asserted)
    }

    /// The groups of the plain call of the member access `callee` (by name,
    /// or by a literal key or a key of one literal type) whose receiver's
    /// objects read it in ways no one call names (`dispatch`'s
    /// `groups_of_values` gives none), where they all hold it by name and one
    /// is a script's or a caller's interface's method (I-441): `u.m(1)` of a
    /// `u: I | B`, `I`'s method beside `B`'s property, which `typeof` does
    /// not tell apart. JavaScript reads the property off whatever object the
    /// value is and calls it with the receiver: the objects one group, read
    /// by name on the object view of the member alone (`Reading::Own`), as
    /// [`Self::own_call_groups`] reads them; the primitives' groups kept.
    /// A member of `Object`'s (`toString` of an `I | B` whose objects hold
    /// it by name or inherit it from `Object.prototype`, I-453) is called
    /// as `Object`'s method on the objects, which the back end dispatches
    /// to an own property or a class's method; a member some objects hold
    /// as a generic method is refused naming row `generic-value-conversions`
    /// (O-141). One group read by name where a value reads the member off
    /// `Object.prototype`, or a built-in's, beside an object's own of
    /// another type (`x.toString()` of an `Error | { toString: (k?: number)
    /// => string }`, INT-131). `None` for any other access, whose call keeps
    /// its refusal.
    pub(super) fn own_plain_call_groups(&mut self, callee: Node) -> Step<Option<Vec<Group<'l>>>> {
        self.own_groups(callee, OwnRule::Plain)
    }

    /// [`Self::own_call_groups`] or [`Self::own_plain_call_groups`], by
    /// `rule`.
    fn own_groups(&mut self, callee: Node, rule: OwnRule) -> Step<Option<Vec<Group<'l>>>> {
        let ast = self.ast;
        let named = match callee.kind(ast) {
            SyntaxKind::PropertyAccessExpression => {
                callee.name(ast).kind(ast) == SyntaxKind::Identifier
            }
            SyntaxKind::ElementAccessExpression => {
                self.names_member_by_key(callee) || matches!(self.member_key(callee), Ok(Some(_)))
            }
            _ => false,
        };
        if !named {
            return Ok(None);
        }
        let Some(access_ty) = self.expression_facts(callee).map(|facts| facts.ty) else {
            return Ok(None);
        };
        let left = callee.expression(ast);
        // A member through `super` is the base's prototype's, whatever own
        // property the instance holds: the route's direct call of the
        // base's method (`inheritance`).
        if skip_parentheses(ast, left).kind(ast) == SyntaxKind::SuperKeyword {
            return Ok(None);
        }
        let name = self.callee_member_text(callee);
        // A narrowed `this`'s values (an instance of the class, or of a
        // subclass that declares the member or not): its own property's
        // group, of the checker's type of the narrowed `this`, which has the
        // member.
        // (A plain call of one is `narrowed_this`'s route's, before.)
        if rule == OwnRule::Asserted
            && let Some(groups) =
                self.narrowed_this_groups(callee, left, &name, super::narrowed_this::ThisUse::Call)?
        {
            return Ok(groups
                .into_iter()
                .find(|group| matches!(group.reading, Reading::Own { .. }))
                .map(|group| vec![group]));
        }
        let Some(receiver_ty) = self
            .expression_facts(skip_parentheses(ast, left))
            .map(|facts| facts.ty)
        else {
            return Ok(None);
        };
        // Past a `?.` of the access itself (`w?.m?.()`), the values it lets
        // pass. (A value of a type parameter: its bound's values, which
        // `values_of` reads.)
        let receiver_ty = if callee.question_dot_token(ast).is_some() {
            self.checker.get_non_nullable_type(receiver_ty)
        } else {
            receiver_ty
        };
        // (Of a `this` narrowed to a subclass, `this & B`, a generic
        // intersection whose base constraint is no instance of a class:
        // its apparent type, the classes' instances it reads members of.)
        let receiver_ty = match self.generic_constraint(receiver_ty) {
            Some(constraint) => constraint,
            None if self.checker.is_generic_object_type(receiver_ty) => {
                self.checker.get_apparent_type_exported(receiver_ty)
            }
            None => receiver_ty,
        };
        let values = self.values_of(receiver_ty);
        let (objects, primitives): (Vec<_>, Vec<_>) =
            values.into_iter().partition(|(_, tag)| *tag == Tag::Object);
        let mut class_method = false;
        let mut optional = false;
        let mut other = !primitives.is_empty();
        // (An interface's method its object holds by name.)
        let mut interface_method = false;
        // (A class's property of the name, which the instance holds over
        // the prototype's; and `Object`'s member a value has of its own,
        // read off `Object.prototype`, I-453.)
        let mut class_field = false;
        // (And an object that holds no member of the name, which inherits
        // `Object`'s.)
        let mut inherits = false;
        // (And a built-in's value that reads `Object`'s member's name off
        // its interface, `toString` of a `number[]`: `Object`'s method
        // reaches it, which the back end runs as the value's own, I-470.)
        let mut built_in = false;
        // (And the arrays and byte arrays that read it off their prototype.)
        let mut kinds: Vec<TypeId> = Vec::new();
        let object_member = rule == OwnRule::Plain && self.is_object_member(&name);
        for (value, _) in &objects {
            match self.class_reading_of_parts(*value, &name) {
                Some((
                    _,
                    ClassMember {
                        kind: ClassMemberKind::Method(_, sig),
                        ..
                    },
                )) => {
                    // (A class of the script's or of a package's: the back
                    // end reads either's method off its prototype, I-437.
                    // The global scope's classes, `Error`'s, have no method.)
                    class_method = true;
                    optional |= sig.optional;
                }
                // A class's property (a field, a bodyless optional method).
                Some((
                    _,
                    ClassMember {
                        kind: ClassMemberKind::Field(..),
                        ..
                    },
                )) => {
                    other = true;
                    class_field = true;
                }
                // Any other object's own property: an object type's member,
                // an interface's dispatched through a vtable (the script's,
                // a caller's: its property, or its method, which its object
                // holds by name, as its read as a value reads it, INT-052).
                // A member a value reads off a built-in's prototype keeps the
                // plain call's route (`dispatch`), but for `Object`'s.
                _ => {
                    let by_name = match self.reading_of(
                        *value,
                        &name,
                        Tag::Object,
                        super::dispatch::Use::Call,
                    ) {
                        Some(Reading::Field) => true,
                        // `Object`'s own member, which the value inherits.
                        Some(Reading::Interface(InterfaceMember { owner, .. }))
                            if object_member
                                && owner.mangled_name
                                    == submilli_front_end::mangle::prelude("Object") =>
                        {
                            inherits = true;
                            true
                        }
                        Some(Reading::Interface(InterfaceMember {
                            owner,
                            kind: MemberKind::Method(..),
                        })) if object_member
                            && submilli_front_end::mangle::is_builtin(&owner.mangled_name) =>
                        {
                            built_in = true;
                            true
                        }
                        Some(Reading::Interface(InterfaceMember {
                            owner,
                            kind: MemberKind::Method(..),
                        })) => {
                            let held = super::members::holds_methods_by_name(owner);
                            interface_method |= held;
                            // (A built-in's value that reads the name off
                            // its prototype, `at` of a `number[]`: through
                            // `?.` or `!` beside a class's method, an array
                            // or a byte array by its kind, below, another by
                            // name too, INT-131.)
                            if !held && rule == OwnRule::Asserted {
                                match self.kind_test(*value) {
                                    Test::Array | Test::Bytes => kinds.push(*value),
                                    Test::Tag | Test::Class(_) => {}
                                }
                                other = true;
                                continue;
                            }
                            held
                        }
                        _ => false,
                    };
                    if !by_name {
                        return Ok(None);
                    }
                    other = true;
                }
            }
        }
        // (A plain call of a member some object declares generic, `f<U>` of
        // an `Err<0> | Ok<2>`, passes each method its type arguments, which
        // a read by name cannot: refused below, naming row
        // `generic-value-conversions`, I-453.)
        // (Of `Object`'s member, a class's field of its name is no own
        // property `Object`'s method finds: read by name, as another
        // member. `Object`'s method is called only where each object's
        // member is of its type (`isTypeIdenticalTo`): an object's
        // `toString(x?: string)` takes arguments `Object`'s does not, so
        // its call is the read by name of the property JavaScript reads,
        // and the call of it (I-470). A member a value inherits, or a
        // built-in's value reads off its prototype, is read by name too
        // where another object's is not `Object`'s (INT-131): the property
        // JavaScript finds there, which the back end's read does not
        // (SUB-2526).)
        let object_member =
            object_member && !class_field && self.objects_hold_object_member(&objects, &name);
        let taken = match rule {
            OwnRule::Asserted => class_method && (optional || other),
            OwnRule::Plain => interface_method || object_member || built_in || inherits,
        };
        if !taken {
            return Ok(None);
        }
        if rule == OwnRule::Plain && self.has_generic_call_signature(access_ty) {
            let construct = format!(
                "a call of `{}`, a member some values of a union hold by name as a generic method",
                self.source_text(callee)
            );
            let note = "TypeScript calls each object's method at type arguments of its own, which a call through the member's read by name cannot pass: a call of a union-typed value with a generic member, row `generic-value-conversions` (O-141), until upstream's reified generics reach it (owner INT-047, I-453); to run it now, tell the objects apart before the call (a test of a property only one of them has) and call each one's method, or give the members one signature".to_string();
            return Err(self.refuse_with_note(callee, &construct, note));
        }
        // A member of `Object`'s (`toString` of an `I | B` whose values are
        // objects that hold it by name or inherit it from
        // `Object.prototype`, I-453): every object's call of it is
        // `Object`'s method, which the back end dispatches to the object's
        // own property, or its class's method, where it has one, as
        // JavaScript reads the property; no read by name finds an inherited
        // member in the back end (I-397).
        let reading = if object_member {
            let object = self.checker.global_object_type;
            let property = self
                .checker
                .get_property_of_type_exported(object, &crate::sources::port_text(&name));
            match self.interface_member(property) {
                Some(found) => Reading::Interface(found),
                None => return Ok(None),
            }
        } else {
            Reading::Own { ty: access_ty }
        };
        // The primitives the receiver may hold (D-234) call their
        // interface's method, by their tag (`dispatch`'s groups), before
        // the objects' group.
        let mut groups = if primitives.is_empty() {
            Vec::new()
        } else {
            match self.groups_of_values(primitives, &name, super::dispatch::Use::Call) {
                Some(groups) => groups,
                None => return Ok(None),
            }
        };
        let by_kind: rustc_hash::FxHashSet<TypeId> = kinds.iter().copied().collect();
        let others: Vec<TypeId> = objects
            .into_iter()
            .map(|(value, _)| value)
            .filter(|value| !by_kind.contains(value))
            .collect();
        if !kinds.is_empty() {
            let Some(arrays) = self.kind_groups(&kinds, &name, &others) else {
                return Ok(None);
            };
            groups.extend(arrays);
        }
        groups.push(Group {
            tag: Tag::Object,
            test: Test::Tag,
            types: others,
            reading,
            admits: false,
        });
        Ok(Some(groups))
    }

    /// Whether each of the values `objects` has the member `name` of the
    /// type the prelude's `Object` declares it (`isTypeIdenticalTo` of its
    /// property's type): `Object`'s method is that member's call. As many
    /// looks as the values.
    fn objects_hold_object_member(&mut self, objects: &[(TypeId, Tag)], name: &str) -> bool {
        let object = self.checker.global_object_type;
        let declared = self
            .checker
            .get_type_of_property_of_type_exported(object, &crate::sources::port_text(name));
        if declared.is_nil() {
            return false;
        }
        objects.iter().all(|(value, _)| {
            let apparent = self.checker.get_apparent_type_exported(*value);
            let held = self
                .checker
                .get_type_of_property_of_type_exported(apparent, &crate::sources::port_text(name));
            !held.is_nil() && self.checker.is_type_identical_to(held, declared)
        })
    }

    /// Whether the checker's type `ty`, or a member of its union, has a call
    /// signature of type parameters. As many looks as the union's members.
    fn has_generic_call_signature(&mut self, ty: TypeId) -> bool {
        let members = match &self.checker.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        };
        members.into_iter().any(|member| {
            self.checker
                .get_signatures_of_type_exported(member, crate::prelude::SignatureKind::CALL)
                .iter()
                .any(|signature| !self.checker.sig(*signature).type_parameters.is_empty())
        })
    }

    /// [`Self::class_reading`] of the value of the checker's type `ty`, or,
    /// of an intersection the contract writes as no class's instance (a
    /// `this` narrowed to a subclass, `this & B`, whose apparent type is
    /// `A & B`), of its first part that is a class's instance and reads the
    /// member. The parts are as many as the checker made, each looked at
    /// once.
    fn class_reading_of_parts(
        &mut self,
        ty: TypeId,
        name: &str,
    ) -> Option<(&'l TypeSymbol, ClassMember<'l>)> {
        if let Some(found) = self.class_reading(ty, name) {
            return Some(found);
        }
        let TypeData::Intersection(intersection) = &self.checker.ty(ty).data else {
            return None;
        };
        let parts = intersection.union_or_intersection.types.to_vec();
        parts
            .into_iter()
            .find_map(|part| self.class_reading(part, name))
    }

    /// The call `node` of the member access `member` that
    /// [`Self::own_call_member`] found: the dispatch's call over its groups
    /// ([`Self::own_call_groups`]), a narrowed `this` held as its class's
    /// instance (`narrowed_this`).
    pub(super) fn lower_own_property_call(
        &mut self,
        node: Node,
        member: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let Some(groups) = self.own_call_groups(member)? else {
            // A defence: `own_call_member` found the groups.
            return Err(self.refuse_kind(node));
        };
        let left = member.expression(self.ast);
        // (A narrowed `this` is held as its class's instance; inside another
        // narrowed `this`'s call too, `this.g!(this.h!())`, whose holding the
        // inner one's replaces while it is lowered.)
        let this = super::narrowed_this::this_through_commas(self.ast, left);
        let narrowed = match this {
            Some(_) => self.narrowed_this_class(left)?.is_some(),
            None => false,
        };
        // A key of one literal type that is no literal (`u[key()]?.()`) runs
        // after the receiver, as JavaScript evaluates it before it reads the
        // member: the dispatch holds it (`held_key`), as a keyed call's route
        // does (`lower_keyed_member_call`). A call that held no receiver
        // would skip it: a defence refuses it.
        let key = match member.kind(self.ast) {
            SyntaxKind::ElementAccessExpression => match self.member_key(member)? {
                Some((_, key)) => key,
                None => None,
            },
            _ => None,
        };
        if let Some(key) = key {
            self.held_key(left, key);
        }
        let call = match this {
            Some(this) if narrowed => self.holding_narrowed_this(this, |lowerer| {
                lowerer.call_by_groups(node, member, groups)
            }),
            _ => self.call_by_groups(node, member, groups),
        };
        let left_behind = key.is_some() && self.drop_held_key();
        match (call, key) {
            (Ok(_), Some(key)) if left_behind => Err(self.refuse_kind(key)),
            (call, _) => call,
        }
    }
}
