//! Calls of a value's members by a key of several names (I-401, I-413):
//! `s[k]()` of a `k: "toUpperCase" | "toLowerCase"`, `xs[k](3)` of a `k:
//! "push" | "unshift"`, `c[k]()` of a class's instance and a `k: "a" | "b"`
//! that names two of its methods, or a method and a field that holds a
//! function; of a key of a type parameter whose bound is one name or
//! several (`c[k]()` of a `K extends "m"`, I-400).
//!
//! JavaScript reads the property of the key's name off the receiver, then
//! evaluates the arguments, and calls the function with the receiver as
//! `this`. A method is no value the tree holds (a built-in's or a class's
//! read as a value is CD-020 (a)'s, EXT-001), so the call is one call per
//! name: the receiver is held, then the key by its name, then the function
//! each name a field holds names (read only where the key is that name,
//! `undefined` otherwise: no other property is read), then the arguments
//! (as a dispatch holds them, `dispatch`), and the key's name is tested,
//! each branch the call of the member it names on the held receiver, with
//! the held arguments, as the receiver's values call that member (a
//! group's branch, or the chain of the groups' tests; a class's instance
//! viewed as the class): a method by its `MethodCall`, a field's function
//! held, with the receiver as `this` (CD-020 (b)):
//!
//! ```text
//! Sequence { const #member_n = o; const #key_n = k; const #callee_n = #key_n === "b" ? (#member_n as P).b : undefined; } #key_n === "a" ? <#member_n.a()> : <#callee_n!(this: #member_n)>
//! ```
//!
//! The order is JavaScript's but for a method's read, which no read
//! observes: the receiver, the key, the field's function, the arguments,
//! the call. The key's type holds the names, so its last name is called
//! untested. A call through `?.` whose callee may be absent (a field that
//! may hold none, a class's bodyless optional method) tests the held
//! functions where the key names them, as the dispatch tests its held
//! callee (I-349): `undefined` where none is held, before the arguments.
//! A key that names an element is not this module's, nor one whose names
//! are all fields (a function a property holds), called as the value its
//! read reads (`keyed`).

use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Ident, Span, StmtId, Type};

use super::classes::{ClassMember, ClassMemberKind};
use super::declared::{InterfaceMember, MemberKind};
use super::dispatch::{
    CALLEE_TEMPORARY, Group, HeldReceiver, Reading, Site, Tag, Temporary, Use, group_method,
};
use super::members::PropertyRead;
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SyntaxKind};

/// What a call by a key of several names is ([`Lowerer::key_name_calls`]).
enum KeyedCall<'l> {
    /// The call of each name's member.
    Names(Vec<NamedCall<'l>>),
    /// A type parameter's value of a bound of several classes (`c[k]()` of
    /// a `T extends A | B`) by a key of several names: refused (I-443).
    GenericClasses,
}

/// A member a key's name names, as the receiver's values call it.
struct NamedCall<'l> {
    /// The name.
    name: String,
    /// The groups of the receiver's values for the member, each of which
    /// calls it as a method of no type parameters or as a field's
    /// function.
    groups: Vec<Group<'l>>,
}

impl NamedCall<'_> {
    /// Whether a group of its values holds it in a field, whose function
    /// is read before the arguments.
    fn reads_field(&self) -> bool {
        self.groups.iter().any(|group| group.reading.reads_field())
    }
}

impl<'l> Lowerer<'l, '_> {
    /// Whether the call `node` of the callee `callee` is a call by a key of
    /// several names ([`Self::lower_call_by_key_names`]): an element access
    /// by a key that is no literal, whose values are strings that name
    /// members alone, two at least (one, of a type parameter's key), each
    /// of which every value of the receiver calls as a method of no type
    /// parameters (an interface's, a part's of its intersection or a
    /// class's) or as a field's function, a method among them. As many
    /// lookups as the key's names.
    pub(super) fn calls_by_key_names(&mut self, node: Node, callee: Node) -> bool {
        self.key_name_calls(node, callee).is_some()
    }

    /// [`Self::key_name_calls`]' calls of each name, `None` where it is no
    /// such call or a refused one.
    fn key_name_members(&mut self, call: Node, callee: Node) -> Option<Vec<NamedCall<'l>>> {
        match self.key_name_calls(call, callee)? {
            KeyedCall::Names(calls) => Some(calls),
            KeyedCall::GenericClasses => None,
        }
    }

    /// Whether the call `node` of the callee `callee` is a call by a key of
    /// several names ([`Self::calls_by_key_names`]) one of whose names a
    /// field holds: its `?.` tests the function held where the key names
    /// it (`chains`, as the dispatch's `is_optional_dispatched_call`).
    pub(super) fn calls_key_name_fields(&mut self, call: Node, callee: Node) -> bool {
        self.key_name_members(call, callee)
            .is_some_and(|calls| calls.iter().any(NamedCall::reads_field))
    }

    /// The members the key of the callee `callee` of the call `call` names
    /// ([`Self::calls_by_key_names`]); `None` where it names no method,
    /// or a name some values have as a generic method (whose call through
    /// the key's union of generic function types is row
    /// `generic-value-conversions`' STC0036, O-141) or have not at all:
    /// called as the value its read reads. Through `?.` or `!`, a name
    /// whose objects read it as its property's value (`own_calls`' rule,
    /// D-502) is read so ([`Self::own_key_groups`]).
    fn key_name_calls(&mut self, call: Node, callee: Node) -> Option<KeyedCall<'l>> {
        let ast = self.ast;
        if callee.kind(ast) != SyntaxKind::ElementAccessExpression {
            return None;
        }
        let key = super::expressions::skip_parentheses(ast, callee.argument_expression(ast));
        if super::elements::is_literal_key(ast, key) {
            return None;
        }
        let names = self.key_names(key)?;
        // (One name is a key of a type parameter's, `K extends "m"`, I-400;
        // of one class's instance, the class's route reads it by the key's
        // name, `generic_classes`.)
        if !names.elements.is_empty()
            || (names.members.len() < 2
                && (!self.is_type_parameter_key(key) || self.is_generic_class_key(callee)))
        {
            return None;
        }
        let left = callee.expression(ast);
        // (A name of the global scope's members by such a key are
        // `key_names`' reads, called as the value they read.)
        if self.named_receiver(left).is_some() {
            return None;
        }
        // Only where the key's read reads a method as a value (a
        // built-in's, a class's), which the read's route refuses: a key
        // whose values read every name by name (an object's fields, a
        // script interface's members) is called as the value its read
        // reads.
        if !self.key_reads_a_method(left, &names.members) {
            return None;
        }
        // Whether the call tests or asserts its callee present (`o[k]?.()`,
        // `o[k]!()`), as the property's read `own_calls` takes.
        let tested = call.question_dot_token(ast).is_some()
            || super::expressions::skip_parentheses(ast, call.expression(ast)).kind(ast)
                == SyntaxKind::NonNullExpression;
        // (A type parameter's value is called by its bound's one class
        // alone, `class_named`: a dispatch over a bound's classes, `T
        // extends A | B`, views no type parameter's value. By a key of
        // several names it is refused, I-443; by a key of one, the
        // element's route by the key's name, `generic_classes`.)
        let generic = self.is_generic_element_receiver(left);
        let several = names.members.len() > 1;
        let mut calls = Vec::with_capacity(names.members.len());
        for (name, key_ty) in names.members {
            let groups = match self.class_named(left, &name) {
                Some(group) => vec![group],
                None if generic && several => return Some(KeyedCall::GenericClasses),
                None if generic => return None,
                None => self.member_groups(left, &name, Use::Call)?,
            };
            if groups.is_empty() {
                return None;
            }
            let groups = if tested {
                self.own_key_groups(left, key_ty, groups)?
            } else {
                groups
            };
            let called = groups.iter().all(|group| {
                match group_method(group.reading, key) {
                    Some(method) => method.sig.generics.is_empty(),
                    // (A value of no such member, `Absent`, a hidden
                    // error's: not this route's.)
                    None => group.reading.reads_field(),
                }
            });
            if !called {
                return None;
            }
            calls.push(NamedCall { name, groups });
        }
        Some(KeyedCall::Names(calls))
    }

    /// Whether a value of the receiver `left` reads one of the key's names
    /// `names` as a method no read holds as a value: a one class's
    /// instance's method, or by the read's groups, an interface's method
    /// read off the prototype or a class's (`dispatch`' readings).
    fn key_reads_a_method(
        &mut self,
        left: Node,
        names: &[(String, crate::prelude::TypeId)],
    ) -> bool {
        names.iter().any(|(name, _)| {
            self.class_named(left, name)
                .is_some_and(|group| group_method(group.reading, left).is_some())
                || self
                    .member_groups(left, name, Use::Read)
                    .is_some_and(|groups| {
                        groups.iter().any(|group| match group.reading {
                            Reading::Method(_) => true,
                            Reading::Class(_) => group_method(group.reading, left).is_some(),
                            _ => false,
                        })
                    })
        })
    }

    /// The groups of a name of the key of a call through `?.` or `!`
    /// whose objects read it as its property's value, by `own_calls`' rule
    /// (D-502): a class's of the script has it as a method, and that method
    /// is optional (`m?() { … }`, which a write may replace by an own
    /// property, maybe `undefined`) or another value has it otherwise (a
    /// field, a bodyless optional method, an object type's member, a
    /// vtable interface's, a primitive's method): the objects one group,
    /// read by name on the object view of the member alone (`Reading::Own`,
    /// of TypeScript's type of the name's read, `key_ty` the key's value
    /// that names it), the primitives' groups kept; `groups` as they are
    /// otherwise. `None` where an object reads it in no way a read by name
    /// finds (a built-in's prototype's member) or a package's class has it
    /// as a method (I-437): the call is the route's after.
    fn own_key_groups(
        &mut self,
        left: Node,
        key_ty: crate::prelude::TypeId,
        groups: Vec<Group<'l>>,
    ) -> Option<Vec<Group<'l>>> {
        let (mut class_method, mut optional, mut other) = (false, false, false);
        // (A package's class's method, and an object no read by name finds
        // the member of.)
        let (mut of_package, mut by_name) = (false, true);
        for group in &groups {
            if group.tag != Tag::Object {
                other = true;
                continue;
            }
            match group.reading {
                Reading::Class(ClassMember {
                    owner,
                    kind: ClassMemberKind::Method(_, sig),
                    ..
                }) => {
                    of_package |= self
                        .library
                        .script()
                        .and_then(|script| script.of_entry(owner))
                        .is_none();
                    class_method = true;
                    optional |= sig.optional;
                }
                Reading::Class(ClassMember {
                    kind: ClassMemberKind::Field(..),
                    ..
                })
                | Reading::Field => other = true,
                Reading::Interface(InterfaceMember {
                    owner,
                    kind: MemberKind::Method(..),
                }) if PropertyRead::of(owner) == Some(PropertyRead::Field)
                    && !submilli_front_end::mangle::is_builtin(&owner.mangled_name) =>
                {
                    other = true;
                }
                _ => by_name = false,
            }
        }
        if !class_method || !(optional || other) {
            return Some(groups);
        }
        if of_package || !by_name {
            return None;
        }
        let receiver_ty = self
            .expression_facts(super::expressions::skip_parentheses(self.ast, left))
            .map(|facts| facts.ty)?;
        let ty = self.indexed_checker_type(
            receiver_ty,
            key_ty,
            crate::prelude::AccessFlags::EXPRESSION_POSITION,
        )?;
        let (objects, mut kept): (Vec<Group<'l>>, Vec<Group<'l>>) = groups
            .into_iter()
            .partition(|group| group.tag == Tag::Object);
        kept.push(Group {
            tag: Tag::Object,
            class: None,
            types: objects.into_iter().flat_map(|group| group.types).collect(),
            reading: Reading::Own { ty },
        });
        Some(kept)
    }

    /// The member `name` of the receiver `left` where its value is one
    /// class's instance that has it: its group, the class's as a dispatch
    /// over classes reads it (`Reading::Class`), a method called on the
    /// receiver viewed as the class's instance, a property (a field, an
    /// accessor's, a bodyless optional method's) read on it. `None` for
    /// any other receiver or member.
    fn class_named(&mut self, left: Node, name: &str) -> Option<Group<'l>> {
        let values = self.receiver_values(left)?;
        let [(value, Tag::Object)] = values.as_slice() else {
            return None;
        };
        // (A type parameter's value through its bound, a class's instance,
        // as the class's route reads it: `t[k]()` of a `T extends P`.)
        let value = match self.generic_constraint(*value) {
            Some(constraint) => constraint,
            None => *value,
        };
        let (class, member) = self.class_reading(value, name)?;
        Some(Group {
            tag: Tag::Object,
            class: Some(class),
            types: vec![value],
            reading: Reading::Class(member),
        })
    }

    /// The call `node` of a member of the receiver of the callee `callee`
    /// by a key of several names ([`Self::calls_by_key_names`]; see the
    /// module documentation): a `Sequence` that holds the receiver, the key
    /// by its name, each field's function and the arguments, then the
    /// chain of the tests of the key's name, each branch the call of the
    /// member it names. The `Sequence` is at the node's level of the tree;
    /// its declarations and its chain one below it.
    pub(super) fn lower_call_by_key_names(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let calls = match self.key_name_calls(node, callee) {
            Some(KeyedCall::Names(calls)) => calls,
            Some(KeyedCall::GenericClasses) => {
                let text = self.source_text(callee);
                let construct = format!(
                    "a call of `{text}` by a key of several names, of a type parameter's value whose bound holds several classes"
                );
                let note = format!(
                    "JavaScript calls the member of the key's name of whatever object the value is; the lowering calls each name's member by the value's class, and a type parameter's value is not yet viewed as each class of its bound (owner INT-076, I-443): call it on a `const` of the bound's type that holds `{left}`",
                    left = self.source_text(callee.expression(self.ast)),
                );
                return Err(self.refuse_with_note(node, &construct, note));
            }
            // A defence: the call's route asks first.
            None => return Err(self.refuse_kind(node)),
        };
        // (An overloaded method, which TypeScript calls by the overload the
        // arguments fit, is refused as its call is; a class's or an
        // interface's overloads are refused at their declaration first.)
        let ast = self.ast;
        let key = callee.argument_expression(ast);
        for call in &calls {
            for group in &call.groups {
                if let Some(called) = group_method(group.reading, key) {
                    self.refuse_overloaded_method(node, &called)?;
                }
            }
        }
        // The pin rejects type arguments to a callee of no type parameter
        // (TS2558), which a method's is (`key_name_calls`); a field's
        // function beside it is called by the key's union of function
        // types, of no one signature to take them. Reached under a
        // suppression directive alone, refused as the base refuses a
        // method's call so (I-444, owner PRF-002).
        if !node.type_arguments(ast).is_empty() {
            return Err(self.refuse_kind(node));
        }
        let ty = self.recorded_type(node)?;
        let site = Site {
            node,
            left: callee.expression(ast),
            arguments: self.call_arguments(node),
            used: Use::Call,
            ty: ty.clone(),
            callee: None,
            held: None,
            optional: self.chains.is_dispatched(node),
        };
        // (Of the chain whose rest the call builds where it calls a
        // function, I-394: the chain's type.)
        let ty = self.chains.link_type(node).unwrap_or(ty);
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.key_name_calls_in(&site, (callee, key), span, &calls);
        self.leave();
        let (stmts, result) = built?;
        Ok((TypedExprKind::Sequence { stmts, result }, ty))
    }

    /// The held receiver, key, functions and arguments of
    /// [`Self::lower_call_by_key_names`] and its chain, at its statements'
    /// level.
    fn key_name_calls_in(
        &mut self,
        site: &Site,
        (callee, key): (Node, Node),
        span: Span,
        calls: &[NamedCall<'l>],
    ) -> Step<(Vec<StmtId>, ExprId)> {
        let (mut stmts, receiver) = self.hold_receiver(site, span)?;
        let (held_key, held_name) = self.hold_key_name(key, span)?;
        stmts.push(held_key);
        let key_span = self.span(key)?;
        let mut callees = Vec::with_capacity(calls.len());
        for call in calls {
            if call.reads_field() {
                let (held, temporary) =
                    self.hold_named_callee(site, &receiver, call, (&held_name, key_span))?;
                stmts.push(held);
                callees.push(Some(temporary));
            } else {
                callees.push(None);
            }
        }
        let mut held_calls = KeyNameCalls {
            site,
            receiver: &receiver,
            key: &held_name,
            key_node: key,
            key_span,
            callee,
            held: &[],
            callees: &callees,
        };
        if !site.optional {
            self.note_held_packed_slots(site.node);
            let held = self.hold_arguments(&site.arguments, &mut stmts)?;
            held_calls.held = &held;
            let chain = self.key_name_chain(&held_calls, calls)?;
            return Ok((stmts, chain));
        }
        let result = self.optional_key_name_call(&held_calls, calls, span)?;
        Ok((stmts, result))
    }

    /// Holds the function the field `call.name` holds where the key names
    /// it, at the current level: `const #callee_n = #key_n === "<name>" ?
    /// <its read> : undefined`, the read the dispatch's held callee's
    /// (`callee_chain`: the objects' and classes' fields read on their
    /// views, asserted present under `!`; a method's values give
    /// `undefined`), the test and its branches a level below the
    /// declaration and the read's chain two.
    fn hold_named_callee(
        &mut self,
        site: &Site,
        receiver: &HeldReceiver,
        call: &NamedCall<'l>,
        (key, key_span): (&Temporary, Span),
    ) -> Step<(StmtId, Temporary)> {
        let node = site.node;
        let span = self.span(node)?;
        let named = Ident {
            name: call.name.clone(),
            span: key_span,
        };
        self.enter(node)?;
        let built = self.key_test(node, span, key, &call.name).and_then(|test| {
            self.enter(node)?;
            let branches = self
                .with_own_name(&call.name, |lowerer| {
                    lowerer.callee_chain(site, receiver, &call.groups, &named, 0)
                })
                .and_then(|(read, ty)| {
                    let none = self.push_expr(TypedExprKind::Undefined, span, Type::Undefined)?;
                    Ok((read, none, ty))
                });
            self.leave();
            let (then_, else_, ty) = branches?;
            let value = self.push_expr(
                TypedExprKind::Ternary {
                    cond: test,
                    then_,
                    else_,
                },
                span,
                ty.clone(),
            )?;
            Ok((value, ty))
        });
        self.leave();
        let (value, ty) = built?;
        let temporary = Temporary {
            name: self.temporary(CALLEE_TEMPORARY, span),
            ty,
        };
        let held = self.push_stmt(
            TypedStmtKind::Const {
                name: temporary.name.clone(),
                ty: temporary.ty.clone(),
                value,
                doc: None,
            },
            span,
        )?;
        Ok((held, temporary))
    }

    /// The value of a call by a key of several names whose `?.` tests its
    /// callee (`site.optional`), at the current level: `<absent> ? undefined
    /// : Sequence { <held arguments> } <chain>`, where `<absent>` is
    /// whether the member the key names holds no function
    /// ([`Self::key_name_absence`]), before the arguments, which JavaScript
    /// then does not evaluate; where the chain goes on after the call
    /// (I-394), its rest built after the call's value (`continue_after_call`).
    fn optional_key_name_call(
        &mut self,
        calls: &KeyNameCalls<'_>,
        named: &[NamedCall<'l>],
        span: Span,
    ) -> Step<ExprId> {
        let node = calls.site.node;
        let ty = self
            .chains
            .link_type(node)
            .unwrap_or_else(|| calls.site.ty.clone());
        let link = self.chains.take_link(node);
        let end = link
            .as_ref()
            .map_or(super::chains::ChainEnd::Value, super::chains::Link::end);
        self.enter(node)?;
        let built = self.key_name_absence(calls, named).and_then(|test| {
            let absent = self.chain_absent(node, span, &ty, end)?;
            self.enter(node)?;
            let present = self.present_key_name_call(calls, named, link, span);
            self.leave();
            Ok((test, absent, present?))
        });
        self.leave();
        let (cond, then_, else_) = built?;
        self.push_expr(TypedExprKind::Ternary { cond, then_, else_ }, span, ty)
    }

    /// The call of [`Self::optional_key_name_call`] where a function is
    /// held, at the current level: the held arguments and the chain of
    /// calls, and the rest of a chain the call goes on to (`link`).
    fn present_key_name_call(
        &mut self,
        calls: &KeyNameCalls<'_>,
        named: &[NamedCall<'l>],
        link: Option<super::chains::Link>,
        span: Span,
    ) -> Step<ExprId> {
        let node = calls.site.node;
        let mut stmts = Vec::new();
        // (Where the rest of a chain follows, the call's value is the
        // value of its held declaration, `#called_n`, a level below where
        // it would be the sequence's result.)
        let below = u32::from(link.is_some());
        let chain = self.below(node, below, |lowerer| {
            lowerer.note_held_packed_slots(calls.site.node);
            let held = lowerer.hold_arguments(&calls.site.arguments, &mut stmts)?;
            let calls = KeyNameCalls {
                held: &held,
                ..*calls
            };
            lowerer.key_name_chain(&calls, named)
        })?;
        let (result, ty) = match link {
            Some(link) => {
                self.continue_after_call(node, (chain, &calls.site.ty), &mut stmts, link)?
            }
            None => (chain, calls.site.ty.clone()),
        };
        self.push_expr(TypedExprKind::Sequence { stmts, result }, span, ty)
    }

    /// Whether the member the held key names holds no function to call,
    /// at the current level: `#key_n === "<name>" ? <its absence> : <the
    /// rest>` over the names a field holds, `false` after them (a method
    /// is always there); a name's absence the dispatch's of its groups and
    /// its held function (`absence_test`). Each test a level of the tree
    /// deeper than the one before (`enter`).
    fn key_name_absence(
        &mut self,
        calls: &KeyNameCalls<'_>,
        named: &[NamedCall<'l>],
    ) -> Step<ExprId> {
        let node = calls.site.node;
        let span = self.span(node)?;
        let Some(at) = calls.callees.iter().position(Option::is_some) else {
            return self.push_expr(TypedExprKind::Boolean(false), span, Type::Boolean);
        };
        let (Some(call), Some(Some(callee))) = (named.get(at), calls.callees.get(at)) else {
            // A defence: each name has its entry.
            return Err(self.refuse_kind(node));
        };
        let next = at.saturating_add(1);
        let rest = named.get(next..).unwrap_or_default();
        let rest_callees = calls.callees.get(next..).unwrap_or_default();
        self.enter(node)?;
        let built = self
            .key_test(node, span, calls.key, &call.name)
            .and_then(|test| {
                let absent =
                    self.absence_test(node, calls.receiver, &call.groups, (callee, &call.name))?;
                let rest_calls = KeyNameCalls {
                    callees: rest_callees,
                    ..*calls
                };
                let otherwise = self.key_name_absence(&rest_calls, rest)?;
                Ok((test, absent, otherwise))
            });
        self.leave();
        let (cond, then_, else_) = built?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            Type::Boolean,
        )
    }

    /// The chain of the tests of the held key's name, at the current
    /// level: `#key_n === "<name>" ? <call> : <the rest>`, its test and
    /// branches a level below it; the last member's call untested. One call
    /// a member, each a level of the tree deeper (`enter`).
    fn key_name_chain(
        &mut self,
        calls: &KeyNameCalls<'_>,
        named: &[NamedCall<'l>],
    ) -> Step<ExprId> {
        let node = calls.site.node;
        let (Some((first, rest)), Some((callee, rest_callees))) =
            (named.split_first(), calls.callees.split_first())
        else {
            // A defence: a key of several names names a member, each with
            // its held function or none.
            return Err(self.refuse_kind(node));
        };
        if rest.is_empty() {
            return self.key_name_call(calls, first, callee.as_ref());
        }
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self
            .key_test(node, span, calls.key, &first.name)
            .and_then(|test| {
                let then = self.key_name_call(calls, first, callee.as_ref())?;
                let rest_calls = KeyNameCalls {
                    callees: rest_callees,
                    ..*calls
                };
                let otherwise = self.key_name_chain(&rest_calls, rest)?;
                Ok((test, then, otherwise))
            });
        self.leave();
        let (cond, then_, else_) = built?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            calls.site.ty.clone(),
        )
    }

    /// The call of the member `call` on the held receiver with the held
    /// arguments, at the current level: its one group's call, or the chain
    /// of its groups' tests; a method's on the receiver's view, a field's
    /// function the one held in `callee`, with the receiver as `this`.
    fn key_name_call(
        &mut self,
        calls: &KeyNameCalls<'_>,
        call: &NamedCall<'l>,
        callee: Option<&Temporary>,
    ) -> Step<ExprId> {
        let node = calls.site.node;
        let key = calls.key_node;
        let callee_node = calls.callee;
        let site = Site {
            node,
            left: calls.site.left,
            arguments: Vec::new(),
            used: Use::Call,
            ty: calls.site.ty.clone(),
            callee: None,
            held: None,
            optional: false,
        };
        let name = Ident {
            name: call.name.clone(),
            span: calls.key_span,
        };
        let held = calls.held;
        let mut branch = |lowerer: &mut Self, group: &Group<'l>, viewed: Option<ExprId>| {
            match (group_method(group.reading, key), viewed) {
                (Some(called), Some(receiver)) => lowerer.held_method_call(
                    node,
                    (&called, &group.types, &name.name),
                    None,
                    receiver,
                    held,
                ),
                // A field's function, held before the arguments.
                (None, None) if group.reading.reads_field() && callee.is_some() => {
                    lowerer.held_field_call(node, callee_node, group, &name, held)
                }
                // A defence: a method's branch has its view, and a field's
                // call its held function (`key_name_calls`).
                _ => Err(lowerer.refuse_kind(node)),
            }
        };
        let receiver = calls.receiver;
        self.with_own_name(&call.name, |lowerer| {
            lowerer.with_held_callee(receiver, callee.cloned(), |lowerer| {
                match call.groups.as_slice() {
                    [group] => lowerer.branch(&site, receiver, group, &mut branch),
                    groups => lowerer.chain(&site, receiver, groups, &mut branch),
                }
            })
        })
    }
}

/// What a call by a key of several names holds: the site, the held
/// receiver, the key by its name, each name's function and the arguments.
#[derive(Clone, Copy)]
struct KeyNameCalls<'c> {
    site: &'c Site,
    receiver: &'c HeldReceiver,
    key: &'c Temporary,
    /// The key as written, which each method's span names.
    key_node: Node,
    /// The key's span, each name's.
    key_span: Span,
    /// The callee as written (`o[k]`).
    callee: Node,
    held: &'c [Temporary],
    /// Each name's held function (a field's), in the names' order: `None`
    /// for a name every value has as a method.
    callees: &'c [Option<Temporary>],
}
